// SPDX-License-Identifier: AGPL-3.0-only
//! `atermon attach`: this terminal becomes one more client of the session. Snapshot first, then the
//! live stream (queries stripped: the host already answered them), raw keystrokes forwarded as input.
//! Works over any transport the client supports (local socket, `--remote ssh://...`).
// SPDX-License-Identifier: AGPL-3.0-only

use atermon_protocol::client::Client;
use atermon_protocol::{self as p, Event};
use serde_json::json;
use std::io::{Read, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

const DETACH: u8 = 0x1d; // Ctrl-]

#[cfg(unix)]
pub fn terminal_size() -> Option<(u16, u16)> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ fills a winsize struct we own.
    (unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) } == 0 && ws.ws_col > 0)
        .then_some((ws.ws_col, ws.ws_row))
}

#[cfg(windows)]
pub fn terminal_size() -> Option<(u16, u16)> {
    use windows_sys::Win32::System::Console::*;
    // SAFETY: fills a struct we own.
    unsafe {
        let mut i: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        (GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut i) != 0)
            .then(|| ((i.srWindow.Right - i.srWindow.Left + 1) as u16, (i.srWindow.Bottom - i.srWindow.Top + 1) as u16))
    }
}

#[cfg(unix)]
struct RawMode(libc::termios);
#[cfg(unix)]
impl RawMode {
    fn enter() -> std::io::Result<Self> {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr/cfmakeraw/tcsetattr on our own stdin.
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut t) } != 0 {
            return Err(std::io::Error::other("attach needs a terminal (stdin is not a tty)"));
        }
        let saved = t;
        unsafe {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &t);
        }
        Ok(RawMode(saved))
    }
    fn restore(&self) {
        // SAFETY: restores the attributes we saved.
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.0) };
    }
}

/// Windows console: VT sequences in both directions, no line editing, echo or Ctrl-C processing.
#[cfg(windows)]
struct RawMode(u32, u32);
#[cfg(windows)]
impl RawMode {
    fn enter() -> std::io::Result<Self> {
        use windows_sys::Win32::System::Console::*;
        // SAFETY: console mode calls on our own standard handles.
        unsafe {
            let (i, o) = (GetStdHandle(STD_INPUT_HANDLE), GetStdHandle(STD_OUTPUT_HANDLE));
            let (mut im, mut om) = (0, 0);
            if GetConsoleMode(i, &mut im) == 0 || GetConsoleMode(o, &mut om) == 0 {
                return Err(std::io::Error::other("attach needs a console (stdin or stdout is redirected)"));
            }
            SetConsoleMode(i, ENABLE_VIRTUAL_TERMINAL_INPUT);
            SetConsoleMode(o, om | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN);
            Ok(RawMode(im, om))
        }
    }
    fn restore(&self) {
        use windows_sys::Win32::System::Console::*;
        // SAFETY: restores the modes we saved.
        unsafe {
            SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), self.0);
            SetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), self.1);
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // undo modes the application may have left on in *our* terminal
        let _ = std::io::stdout().write_all(
            b"\x1b[0m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[?1l\x1b[?25h\x1b[?1049l\x1b[<u",
        );
        let _ = std::io::stdout().flush();
        self.restore();
    }
}

enum Done {
    Detached,
    Exited(Option<i32>),
    Lost,
}

pub fn run(mut c: Client, session: &str, read_only: bool, take: bool) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let info: p::SessionInfo = c.call_as("session.get", json!({ "session": session }))?;
    let me = c.client_id;
    let can_write = c.scope.as_ref().is_none_or(|s| s.write);
    let controlling = Arc::new(AtomicBool::new(false));
    let mut notice = String::new();
    if !read_only && can_write {
        match c.call("control.acquire", json!({ "session": info.id, "force": take })) {
            Ok(_) => controlling.store(true, Ordering::Relaxed),
            Err(e) => notice = format!("[atermon: observing only ({e}); re-attach with --take to take control]\r\n"),
        }
    }
    let local = terminal_size();
    if controlling.load(Ordering::Relaxed)
        && let Some((cols, rows)) = local
        && (cols, rows) != (info.cols, info.rows)
    {
        let _ = c.call("session.resize", json!({ "session": info.id, "cols": cols, "rows": rows }));
    }
    let snap: p::Snapshot =
        c.call_as("session.attach", json!({ "session": info.id, "output": true, "strip_queries": true }))?;

    let raw = RawMode::enter()?;
    let mut out = std::io::stdout();
    out.write_all(b"\x1b[H\x1b[2J")?;
    out.write_all(snap.vt.unwrap_or_default().as_bytes())?;
    out.write_all(notice.as_bytes())?;
    out.flush()?;

    let (done_tx, done_rx) = mpsc::channel::<Done>();
    let sender = c.sender();

    // daemon -> terminal
    {
        let done = done_tx.clone();
        let controlling = controlling.clone();
        std::thread::spawn(move || {
            let mut out = std::io::stdout();
            loop {
                let ev = match c.next_event(None) {
                    Ok(Some(ev)) => ev,
                    Ok(None) => continue,
                    Err(_) => {
                        let _ = done.send(Done::Lost);
                        return;
                    }
                };
                match ev {
                    Event::Output { data, .. } => {
                        let _ = out.write_all(&p::unb64(&data).unwrap_or_default());
                        let _ = out.flush();
                    }
                    Event::Resync { snapshot, .. } => {
                        let _ = out.write_all(b"\x1b[H\x1b[2J");
                        let _ = out.write_all(snapshot.vt.unwrap_or_default().as_bytes());
                        let _ = out.flush();
                    }
                    Event::Control { controller, .. } => controlling.store(controller == Some(me), Ordering::Relaxed),
                    Event::Exited { exit_code, .. } => {
                        let _ = done.send(Done::Exited(exit_code));
                        return;
                    }
                    _ => {}
                }
            }
        });
    }

    // terminal -> daemon
    {
        let done = done_tx.clone();
        let sender = sender.clone();
        let controlling = controlling.clone();
        let id = info.id.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut stdin = std::io::stdin();
            loop {
                let n = match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        let _ = done.send(Done::Detached);
                        return;
                    }
                    Ok(n) => n,
                };
                let chunk = &buf[..n];
                let (data, detach) = match chunk.iter().position(|&b| b == DETACH) {
                    Some(i) => (&chunk[..i], true),
                    None => (chunk, false),
                };
                if !data.is_empty() && controlling.load(Ordering::Relaxed) {
                    let _ = sender.send("input", json!({ "session": id, "bytes": p::b64(data) }));
                }
                if detach {
                    let _ = done.send(Done::Detached);
                    return;
                }
            }
        });
    }

    // follow local window size while we control the session
    {
        let controlling = controlling.clone();
        let id = info.id.clone();
        std::thread::spawn(move || {
            let mut last = local;
            loop {
                std::thread::sleep(Duration::from_millis(250)); // simplification: poll instead of a SIGWINCH handler
                let now = terminal_size();
                if now != last
                    && controlling.load(Ordering::Relaxed)
                    && let Some((cols, rows)) = now
                {
                    let _ = sender.send("session.resize", json!({ "session": id, "cols": cols, "rows": rows }));
                }
                last = now;
            }
        });
    }

    let done = done_rx.recv().unwrap_or(Done::Lost);
    drop(raw);
    Ok(match done {
        Done::Detached => {
            eprintln!(
                "\r\n[atermon: detached from {} ({}); `atermon attach {}` to return]",
                info.name, info.id, info.name
            );
            ExitCode::SUCCESS
        }
        Done::Exited(code) => {
            eprintln!(
                "\r\n[atermon: {} exited{}]",
                info.name,
                code.map_or(String::new(), |c| format!(" with code {c}"))
            );
            ExitCode::from(code.unwrap_or(1).clamp(0, 255) as u8)
        }
        Done::Lost => {
            eprintln!("\r\n[atermon: lost connection to the daemon]");
            ExitCode::from(1)
        }
    })
}
