//! `atermon attach`: this terminal becomes one more client of the session. Snapshot first, then the
//! live stream (queries stripped: the host already answered them), raw keystrokes forwarded as input.
// SPDX-License-Identifier: AGPL-3.0-only

use atermon_protocol::{self as p, Event, ServerMessage};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const DETACH: u8 = 0x1d; // Ctrl-]

pub fn terminal_size() -> Option<(u16, u16)> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ fills a winsize struct we own.
    (unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) } == 0 && ws.ws_col > 0)
        .then_some((ws.ws_col, ws.ws_row))
}

struct RawMode(libc::termios);
impl RawMode {
    fn enter() -> std::io::Result<Self> {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr/cfmakeraw/tcsetattr on our own stdin.
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut t) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let saved = t;
        unsafe {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &t);
        }
        Ok(RawMode(saved))
    }
}
impl Drop for RawMode {
    fn drop(&mut self) {
        // undo modes the application may have left on in *our* terminal
        let _ = std::io::stdout().write_all(b"\x1b[0m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[?1l\x1b[?25h\x1b[?1049l\x1b[<u");
        let _ = std::io::stdout().flush();
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.0) };
    }
}

struct Conn {
    w: Mutex<UnixStream>,
    next: AtomicU64,
}
impl Conn {
    fn send(&self, method: &str, params: Value) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut line =
            serde_json::to_vec(&json!({ "id": id, "method": method, "params": params })).unwrap();
        line.push(b'\n');
        let _ = self.w.lock().unwrap().write_all(&line);
        id
    }
}

enum Done {
    Detached,
    Exited(Option<i32>),
    Lost,
}

pub fn run(
    socket: &Path,
    session: &str,
    read_only: bool,
    take: bool,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let stream = UnixStream::connect(socket)?;
    let conn = Arc::new(Conn {
        w: Mutex::new(stream.try_clone()?),
        next: AtomicU64::new(1),
    });
    let mut reader = BufReader::new(stream);
    // synchronous setup: one request at a time
    let mut call = |method: &str, params: Value| -> Result<Value, Box<dyn std::error::Error>> {
        let id = conn.send(method, params);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Err("daemon closed the connection".into());
            }
            if let Ok(ServerMessage::Response {
                id: rid,
                result,
                error,
            }) = serde_json::from_str(&line)
                && rid == id
            {
                return match error {
                    Some(e) => Err(format!("{}: {}", e.code, e.message).into()),
                    None => Ok(result.unwrap_or(Value::Null)),
                };
            }
        }
    };
    let hello: p::HelloResult =
        serde_json::from_value(call("hello", json!({ "client": "atermon-attach" }))?)?;
    let info: p::SessionInfo =
        serde_json::from_value(call("session.get", json!({ "session": session }))?)?;
    let me = hello.client_id;
    let controlling = Arc::new(AtomicBool::new(false));
    let mut notice = String::new();
    if !read_only {
        match call(
            "control.acquire",
            json!({ "session": info.id, "force": take }),
        ) {
            Ok(_) => controlling.store(true, Ordering::Relaxed),
            Err(e) => {
                notice = format!(
                    "[atermon: observing only ({e}); re-attach with --take to take control]\r\n"
                )
            }
        }
    }
    let local = terminal_size();
    if controlling.load(Ordering::Relaxed)
        && let Some((c, r)) = local
        && (c, r) != (info.cols, info.rows)
    {
        let _ = call(
            "session.resize",
            json!({ "session": info.id, "cols": c, "rows": r }),
        );
    }
    let snap: p::Snapshot = serde_json::from_value(call(
        "session.attach",
        json!({ "session": info.id, "output": true, "strip_queries": true }),
    )?)?;

    let raw = RawMode::enter()?;
    let mut out = std::io::stdout();
    out.write_all(b"\x1b[H\x1b[2J")?;
    out.write_all(snap.vt.unwrap_or_default().as_bytes())?;
    out.write_all(notice.as_bytes())?;
    out.flush()?;

    let (done_tx, done_rx) = mpsc::channel::<Done>();

    // daemon -> terminal
    {
        let done = done_tx.clone();
        let controlling = controlling.clone();
        std::thread::spawn(move || {
            let mut out = std::io::stdout();
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        let _ = done.send(Done::Lost);
                        return;
                    }
                    Ok(_) => {}
                }
                let Ok(ServerMessage::Event(ev)) = serde_json::from_str(&line) else {
                    continue;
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
                    Event::Control { controller, .. } => {
                        controlling.store(controller == Some(me), Ordering::Relaxed)
                    }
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
        let conn = conn.clone();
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
                    conn.send("input", json!({ "session": id, "bytes": p::b64(data) }));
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
        let conn = conn.clone();
        let controlling = controlling.clone();
        let id = info.id.clone();
        std::thread::spawn(move || {
            let mut last = local;
            loop {
                std::thread::sleep(Duration::from_millis(250)); // ponytail: poll instead of a SIGWINCH handler
                let now = terminal_size();
                if now != last
                    && controlling.load(Ordering::Relaxed)
                    && let Some((c, r)) = now
                {
                    conn.send(
                        "session.resize",
                        json!({ "session": id, "cols": c, "rows": r }),
                    );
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
