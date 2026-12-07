// SPDX-License-Identifier: AGPL-3.0-only
//! atermon: launch a terminal application once, then use it from terminals, browsers and programs.

mod attach;
mod engine;
mod keys;
mod queries;
mod server;
mod session;
mod web;

use atermon_protocol::{self as p, client::Client, client::default_socket_path};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "atermon",
    version,
    about = "Make any terminal application accessible to humans, browsers and programs"
)]
struct Cli {
    /// Daemon socket (default: $ATERMON_SOCKET, $XDG_RUNTIME_DIR/atermon/atermon.sock, /tmp/atermon-$UID/atermon.sock)
    #[arg(long, global = true)]
    socket: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the daemon in the foreground (other commands start it on demand)
    Daemon {
        /// Also serve the browser client / WebSocket on this address
        #[arg(long)]
        web: Option<String>,
        /// Allow a non-loopback --web address (only behind a TLS-terminating proxy)
        #[arg(long)]
        allow_remote: bool,
    },
    /// Launch an application in a new persistent session and attach to it
    #[command(alias = "expose")]
    Run {
        #[arg(short, long)]
        name: Option<String>,
        /// Don't attach; print the session id
        #[arg(short, long)]
        detach: bool,
        #[arg(long)]
        cols: Option<u16>,
        #[arg(long)]
        rows: Option<u16>,
        #[arg(long)]
        cwd: Option<String>,
        /// Extra environment, KEY=VALUE
        #[arg(short, long)]
        env: Vec<String>,
        #[arg(trailing_var_arg = true, required = true)]
        command: Vec<String>,
    },
    /// Attach this terminal to a session (detach with Ctrl-])
    Attach {
        session: String,
        /// Observe only, never take input control
        #[arg(long)]
        read_only: bool,
        /// Take control even if another client holds it
        #[arg(long)]
        take: bool,
    },
    /// List sessions
    Ls {
        #[arg(long)]
        json: bool,
    },
    /// Print the current screen
    Show {
        session: String,
        /// Print the VT snapshot instead of text
        #[arg(long)]
        vt: bool,
        #[arg(long)]
        json: bool,
    },
    /// Send input. Keys are named: enter, tab, esc, up, ctrl+c, alt+x, f5, ...
    Send {
        session: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        paste: Option<String>,
        /// Reject if the screen changed since this revision
        #[arg(long)]
        expect_revision: Option<u64>,
        /// Take input control for this command (needed when another client holds it)
        #[arg(long)]
        take: bool,
        keys: Vec<String>,
    },
    /// Wait until a condition holds (any of the given ones)
    Wait {
        session: String,
        #[arg(long)]
        text: Vec<String>,
        #[arg(long)]
        regex: Vec<String>,
        /// Text that must disappear
        #[arg(long)]
        gone: Vec<String>,
        /// No output for this many ms
        #[arg(long)]
        quiet: Option<u64>,
        #[arg(long)]
        exit: bool,
        #[arg(long, default_value_t = 10_000)]
        timeout: u64,
    },
    /// Send a signal (default TERM)
    Kill {
        session: String,
        #[arg(short, long)]
        signal: Option<String>,
    },
    /// Remove a session (hangs up the application if it is still running)
    Rm { session: String },
    /// Take or release input control
    Control {
        session: String,
        #[arg(value_parser = ["take", "release"])]
        action: String,
        #[arg(long)]
        force: bool,
    },
    /// Resize a session
    Resize {
        session: String,
        cols: u16,
        rows: u16,
    },
    /// Start the browser client (loopback) and print its URL
    Web {
        #[arg(long, default_value = "127.0.0.1:7681")]
        addr: String,
    },
    /// Experimental: kernel hints about the foreground process (not a readiness guarantee)
    Inspect { session: String },
    /// Stop the daemon and all sessions
    Shutdown,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let socket = cli.socket.clone().unwrap_or_else(default_socket_path);
    let res = match cli.cmd {
        Cmd::Daemon { web, allow_remote } => run_daemon(socket, web, allow_remote),
        cmd => run_client(&socket, cmd),
    };
    match res {
        Ok(code) => code,
        Err(e) => {
            eprintln!("atermon: {e}");
            ExitCode::from(1)
        }
    }
}

type Res = Result<ExitCode, Box<dyn std::error::Error>>;

fn run_daemon(socket: PathBuf, web_addr: Option<String>, allow_remote: bool) -> Res {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let daemon = server::Daemon::new(allow_remote);
        if let Some(addr) = web_addr {
            let url = web::start(daemon.clone(), addr)
                .await
                .map_err(|e| e.message)?;
            eprintln!("atermon: browser client at {url}");
        }
        let listener = tokio::spawn(server::listen_unix(daemon.clone(), socket.clone()));
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            r = listener => { r??; }
            _ = daemon.shutdown.notified() => {}
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        daemon.kill_all();
        let _ = std::fs::remove_file(&socket);
        tokio::time::sleep(Duration::from_millis(100)).await; // let the shutdown response flush
        Ok::<_, Box<dyn std::error::Error>>(())
    })?;
    std::process::exit(0); // don't wait for blocked PTY reader threads
}

/// Connect, starting the daemon in the background if nobody is listening.
pub fn connect(socket: &PathBuf, name: &str) -> Result<Client, Box<dyn std::error::Error>> {
    if let Ok(c) = Client::connect(socket, name) {
        return Ok(c);
    }
    use std::os::unix::process::CommandExt;
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("--socket")
        .arg(socket)
        .arg("daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    // keep daemon errors visible somewhere: next to the socket
    if let Some(dir) = socket.parent() {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("daemon.log"))
        {
            cmd.stderr(f);
        }
    }
    // SAFETY: setsid in the child before exec: the daemon must not die with this terminal.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match Client::connect(socket, name) {
            Ok(c) => return Ok(c),
            Err(e) if Instant::now() > deadline => {
                return Err(format!("daemon did not start: {e}").into());
            }
            Err(_) => std::thread::sleep(Duration::from_millis(30)),
        }
    }
}

fn run_client(socket: &PathBuf, cmd: Cmd) -> Res {
    let mut c = connect(socket, "atermon-cli")?;
    match cmd {
        Cmd::Daemon { .. } => unreachable!(),
        Cmd::Run {
            name,
            detach,
            cols,
            rows,
            cwd,
            env,
            command,
        } => {
            let (tc, tr) = attach::terminal_size().unwrap_or((80, 24));
            let env = env
                .iter()
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let cwd = cwd.or_else(|| {
                std::env::current_dir()
                    .ok()
                    .map(|d| d.to_string_lossy().into_owned())
            });
            let info = c.create(p::CreateParams {
                argv: command,
                name,
                cwd,
                env,
                cols: Some(cols.unwrap_or(tc)),
                rows: Some(rows.unwrap_or(tr)),
            })?;
            if detach {
                println!("{}", info.name);
                return Ok(ExitCode::SUCCESS);
            }
            drop(c);
            attach::run(socket, &info.id, false, false)
        }
        Cmd::Attach {
            session,
            read_only,
            take,
        } => {
            drop(c);
            attach::run(socket, &session, read_only, take)
        }
        Cmd::Ls { json } => {
            let list = c.list()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                println!(
                    "{:<5} {:<16} {:<8} {:>7} {:>5} {:<10} COMMAND",
                    "ID", "NAME", "PID", "SIZE", "REV", "STATE"
                );
                for s in list {
                    let state = if s.exited {
                        format!("exit {}", s.exit_code.map_or("?".into(), |c| c.to_string()))
                    } else {
                        "running".into()
                    };
                    println!(
                        "{:<5} {:<16} {:<8} {:>7} {:>5} {:<10} {}",
                        s.id,
                        s.name,
                        s.pid.map_or("-".into(), |p| p.to_string()),
                        format!("{}x{}", s.cols, s.rows),
                        s.revision,
                        state,
                        s.argv.join(" ")
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Show { session, vt, json } => {
            let snap = c.snapshot(&session, if vt { p::Format::Vt } else { p::Format::Text })?;
            if json {
                println!("{}", serde_json::to_string_pretty(&snap)?);
            } else if vt {
                print!("{}", snap.vt.unwrap_or_default());
            } else {
                let mut rows = snap.text.unwrap_or_default();
                while rows.last().is_some_and(|r| r.is_empty()) {
                    rows.pop();
                }
                println!("{}", rows.join("\n"));
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Send {
            session,
            text,
            paste,
            expect_revision,
            take,
            keys,
        } => {
            if take {
                c.call(
                    "control.acquire",
                    json!({ "session": session, "force": true }),
                )?;
            }
            let mut p = p::InputParams {
                session: session.clone(),
                expect_revision,
                ..Default::default()
            };
            match (text, paste, keys.is_empty()) {
                (Some(t), None, true) => p.text = Some(t),
                (None, Some(t), true) => p.paste = Some(t),
                (None, None, false) => p.keys = Some(keys),
                _ => return Err("give exactly one of --text, --paste, or key names".into()),
            }
            let r = c.input(p)?; // control taken with --take is released when this connection closes
            println!("{}", r.revision);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Wait {
            session,
            text,
            regex,
            gone,
            quiet,
            exit,
            timeout,
        } => {
            let mut any: Vec<p::Condition> = Vec::new();
            any.extend(text.into_iter().map(|t| p::Condition {
                text: Some(t),
                ..Default::default()
            }));
            any.extend(regex.into_iter().map(|t| p::Condition {
                regex: Some(t),
                ..Default::default()
            }));
            any.extend(gone.into_iter().map(|t| p::Condition {
                gone: Some(t),
                ..Default::default()
            }));
            if let Some(q) = quiet {
                any.push(p::Condition {
                    quiet_ms: Some(q),
                    ..Default::default()
                });
            }
            if exit {
                any.push(p::Condition {
                    exit: Some(true),
                    ..Default::default()
                });
            }
            let r = c.wait(&session, any, timeout)?;
            println!(
                "matched {} at revision {} after {} ms",
                r.matched, r.revision, r.elapsed_ms
            );
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Kill { session, signal } => {
            c.call(
                "session.kill",
                json!({ "session": session, "signal": signal }),
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Rm { session } => {
            c.call("session.remove", json!({ "session": session }))?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Control {
            session,
            action,
            force,
        } => {
            let m = if action == "take" {
                "control.acquire"
            } else {
                "control.release"
            };
            let r: p::ControlResult =
                c.call_as(m, json!({ "session": session, "force": force }))?;
            println!(
                "controller: {}",
                r.controller.map_or("none".into(), |c| c.to_string())
            );
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Resize {
            session,
            cols,
            rows,
        } => {
            c.call(
                "session.resize",
                json!({ "session": session, "cols": cols, "rows": rows }),
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Web { addr } => {
            let r: p::WebResult = c.call_as("web.start", json!({ "addr": addr }))?;
            println!("{}", r.url);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Inspect { session } => {
            let r = c.call("inspect", json!({ "session": session }))?;
            println!("{}", serde_json::to_string_pretty(&r)?);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Shutdown => {
            c.call("daemon.shutdown", json!({}))?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
