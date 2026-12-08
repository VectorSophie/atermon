// SPDX-License-Identifier: AGPL-3.0-only
//! atermon: launch a terminal application once, then use it from terminals, browsers and programs.

mod apps;
mod attach;
mod cli_apps;
mod engine;
mod keys;
mod queries;
mod server;
mod session;
mod view;
#[cfg(feature = "web")]
mod web;

use atermon_protocol::{
    self as p,
    client::{Client, default_socket_path, ssh_bridge_argv},
};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "atermon",
    version,
    about = "Make any terminal application accessible to humans, browsers and programs",
    after_help = "Examples:\n  atermon run -- htop                 launch and attach (Ctrl-] detaches)\n  atermon share htop                  view-only browser link for one app\n  atermon --remote ssh://box attach htop\n  atermon send htop --text q && atermon wait htop --exit"
)]
struct Cli {
    /// Daemon socket (default: $ATERMON_SOCKET, $XDG_RUNTIME_DIR/atermon/atermon.sock, <tmp>/atermon-$UID/atermon.sock)
    #[arg(long, global = true)]
    socket: Option<PathBuf>,
    /// Use the daemon on another machine over SSH: ssh://[user@]host[:port]
    #[arg(long, global = true, env = "ATERMON_REMOTE")]
    remote: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args, Clone)]
struct WebArgs {
    /// Listen address (loopback unless --allow-remote)
    #[arg(long, default_value = "127.0.0.1:7681")]
    addr: String,
    /// Allow a non-loopback address. Plain HTTP: only on a network you trust (e.g. a tailnet)
    #[arg(long)]
    allow_remote: bool,
    /// Accept this Host name (for a TLS proxy such as `tailscale serve` in front of the loopback listener)
    #[arg(long = "allow-host")]
    allow_hosts: Vec<String>,
    /// Base URL to print in links, e.g. https://box.tailnet.ts.net (its host is accepted too)
    #[arg(long)]
    public_url: Option<String>,
}

impl WebArgs {
    fn params(&self) -> p::WebParams {
        p::WebParams {
            addr: Some(self.addr.clone()),
            allow_remote: self.allow_remote,
            allow_hosts: self.allow_hosts.clone(),
            public_url: self.public_url.clone(),
        }
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the daemon in the foreground (other commands start it on demand)
    Daemon {
        /// Also serve the browser client
        #[arg(long)]
        web: bool,
        #[command(flatten)]
        web_args: WebArgs,
    },
    /// Launch an application in a new persistent session and attach to it
    #[command(alias = "expose")]
    Run {
        #[arg(short, long)]
        name: Option<String>,
        /// Don't attach; print the session name
        #[arg(short, long)]
        detach: bool,
        #[arg(long)]
        cols: Option<u16>,
        #[arg(long)]
        rows: Option<u16>,
        /// Working directory (default: the current one, when local)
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
    /// What an agent sees: numbered rows plus elements (highlights, boxes, key hints, ...) with refs.
    /// Refs belong to one connection, so they cannot be reused by a later CLI call.
    Observe {
        session: String,
        /// Also show up to N scrollback lines
        #[arg(long)]
        history: Option<u32>,
        /// Include styled spans
        #[arg(long)]
        spans: bool,
        /// brief | normal | full | outline (default: brief for a plain command line, else normal). outline:
        /// panels, the focus and how it is known, key hints, and the operations available now
        #[arg(long)]
        detail: Option<String>,
        /// Only rows TOP-BOTTOM, e.g. 5-12
        #[arg(long, value_parser = parse_rows)]
        rows: Option<[u16; 2]>,
        #[arg(long)]
        json: bool,
    },
    /// Send input. Keys are named: enter, tab, esc, up, ctrl+c, alt+x, f5, ...
    Send {
        session: String,
        /// Type this text as-is (a carriage return is Enter). Text or key names, not both: to type and then
        /// press a key, run send twice
        #[arg(long)]
        text: Option<String>,
        /// Paste this text (bracketed paste when the app asked for it)
        #[arg(long)]
        paste: Option<String>,
        /// Reject if the screen changed since this revision
        #[arg(long)]
        expect_revision: Option<u64>,
        /// Take input control for this command (needed when another client holds it)
        #[arg(long)]
        take: bool,
        /// Key names, sent in order: enter, tab, esc, up, ctrl+c, alt+x, f5, ...
        keys: Vec<String>,
    },
    /// Wait until a condition holds (any of the given ones)
    Wait {
        session: String,
        /// The screen contains this text, within a row or across rows the terminal soft-wrapped
        #[arg(long)]
        text: Vec<String>,
        /// The rows, joined by newlines, match this regex (Rust syntax). `^` and `$` anchor the whole screen
        /// unless the pattern starts with (?m); the screen ends with its empty rows; end of text is \z
        #[arg(long)]
        regex: Vec<String>,
        /// With --regex: match logical lines instead, rows the terminal soft-wrapped joined into one
        #[arg(long, requires = "regex")]
        logical: bool,
        /// Text that must disappear
        #[arg(long)]
        gone: Vec<String>,
        /// No output for this many ms
        #[arg(long)]
        quiet: Option<u64>,
        /// The application exited
        #[arg(long)]
        exit: bool,
        /// Give up after this many milliseconds (the Python SDK's wait takes seconds)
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
    Resize { session: String, cols: u16, rows: u16 },
    #[cfg(feature = "web")]
    /// Start the browser client and print a full-access link (optionally opening one session)
    Web {
        session: Option<String>,
        #[command(flatten)]
        web: WebArgs,
    },
    #[cfg(feature = "web")]
    /// Share ONE session: prints a link and token that grant access to that session only
    Share {
        session: String,
        /// Allow typing and taking control (default: view only)
        #[arg(long)]
        write: bool,
        /// Expire after e.g. 90s, 30m, 2h
        #[arg(long, value_parser = parse_ttl)]
        ttl: Option<u64>,
        #[command(flatten)]
        web: WebArgs,
    },
    #[cfg(feature = "web")]
    /// List active shares
    Shares,
    #[cfg(feature = "web")]
    /// Revoke a share by id, or every share of a session (connected viewers are disconnected)
    Unshare { target: String },
    /// Speak the protocol on stdin/stdout (used by `--remote` over SSH)
    Bridge,
    /// Experimental: kernel hints about the foreground process (not a readiness guarantee)
    Inspect { session: String },
    /// Stop the daemon and all sessions
    Shutdown,
    /// Move the app's own highlight onto a visible item with its navigation keys (never presses Enter)
    Select {
        session: String,
        target: String,
        #[arg(long)]
        nth: Option<usize>,
        /// Only inside the panel (box) whose title contains this text
        #[arg(long)]
        within: Option<String>,
        /// Key that moves forward (default down; right when the item is on the highlight's row)
        #[arg(long)]
        next: Option<String>,
        #[arg(long)]
        prev: Option<String>,
        #[arg(long, default_value_t = 40)]
        max_keys: u32,
    },
    /// Teach an operation by demonstration: start recording a session's input, then --stop to compile it
    Learn {
        session: String,
        #[arg(long)]
        stop: bool,
        #[arg(long)]
        app: Option<String>,
        #[arg(long)]
        op: Option<String>,
        /// A value used in the demonstration that should become a parameter: name=value
        #[arg(long)]
        param: Vec<String>,
        #[arg(long)]
        description: Option<String>,
        /// read | navigate | input | change | submit | destructive | authorize (default change)
        #[arg(long)]
        effect: Option<String>,
    },
    /// What an application can do: its operations, parameters, verification, and which are available now
    Actions {
        app: String,
        /// The session to check availability against (default: the one running the app)
        #[arg(long, short)]
        session: Option<String>,
        #[arg(long)]
        candidate: bool,
        #[arg(long)]
        json: bool,
    },
    /// Application profiles: what Atermon knows about apps and their operations
    #[command(subcommand)]
    Profile(cli_apps::ProfileCmd),
    /// `atermon APP [OP ARGS...]`: list or run an installed application's operations
    #[command(external_subcommand)]
    App(Vec<String>),
}

#[cfg(feature = "web")]
fn parse_ttl(s: &str) -> Result<u64, String> {
    let (num, mul) = match s.chars().last() {
        Some('s') => (&s[..s.len() - 1], 1),
        Some('m') => (&s[..s.len() - 1], 60),
        Some('h') => (&s[..s.len() - 1], 3600),
        Some('d') => (&s[..s.len() - 1], 86400),
        _ => (s, 1),
    };
    num.parse::<u64>().map(|n| n * mul).map_err(|_| format!("bad duration '{s}' (use e.g. 90s, 30m, 2h)"))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let socket = cli.socket.clone().unwrap_or_else(default_socket_path);
    let res = match cli.cmd {
        Cmd::Daemon { web, web_args } => run_daemon(socket, web.then(|| web_args.params())),
        Cmd::Bridge => bridge(&socket),
        Cmd::Profile(p) => cli_apps::profile(p),
        cmd => match connect(&socket, cli.remote.as_deref(), "atermon-cli") {
            Ok(c) => run_client(c, cmd, cli.remote.is_some()),
            Err(e) => Err(e),
        },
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

fn run_daemon(socket: PathBuf, web: Option<p::WebParams>) -> Res {
    // Whether Ctrl+C is ignored is inherited by child processes. `ensure_daemon` starts us in a new process
    // group, which ignores it (some launchers do the same), and every session inherited that: no app could be
    // interrupted. Restore normal handling for the apps we start; each still decides for itself. The detached
    // daemon has no console, so this does not make the daemon itself stop on Ctrl+C.
    #[cfg(windows)]
    // SAFETY: changes only this process's inheritable ignore-Ctrl+C flag.
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0);
    }
    // sessions run on their own actor threads; the async side only shuffles messages
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build()?;
    rt.block_on(async move {
        let daemon = server::Daemon::new();
        #[cfg(not(feature = "web"))]
        if web.is_some() {
            return Err("this build has no browser client (build with --features web)".into());
        }
        #[cfg(feature = "web")]
        if let Some(w) = web {
            let r = web::start(daemon.clone(), w).await.map_err(|e| e.message)?;
            eprintln!("atermon: browser client at {}", r.url);
        }
        let listener = tokio::spawn(server::listen_local(daemon.clone(), socket.clone()));
        #[cfg(unix)]
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        #[cfg(unix)]
        let term = term.recv();
        #[cfg(not(unix))]
        let term = std::future::pending::<Option<()>>();
        tokio::select! {
            r = listener => { r??; }
            _ = daemon.shutdown.notified() => {}
            _ = tokio::signal::ctrl_c() => {}
            _ = term => {}
        }
        daemon.kill_all();
        let _ = std::fs::remove_file(&socket);
        tokio::time::sleep(Duration::from_millis(100)).await; // let the shutdown response flush
        Ok::<_, Box<dyn std::error::Error>>(())
    })?;
    std::process::exit(0); // don't wait for blocked PTY reader threads
}

fn daemon_alive(socket: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::net::UnixStream::connect(socket).map(drop);
    #[cfg(not(unix))]
    Client::connect(socket, "atermon-probe").map(drop).map_err(std::io::Error::other)
}

/// Start the local daemon in the background unless one is listening.
fn ensure_daemon(socket: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if daemon_alive(socket).is_ok() {
        return Ok(());
    }
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("--socket")
        .arg(socket)
        .arg("daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    // keep daemon errors visible somewhere: next to the socket
    if let Some(dir) = socket.parent() {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("daemon.log")) {
            cmd.stderr(f);
        }
    }
    // The daemon must not die with this terminal: its own session (Unix), or detached from the console (Windows).
    #[cfg(unix)]
    // SAFETY: setsid in the child before exec.
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x8;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        // Windows children inherit every inheritable handle, including the pipes our caller gave us: a script
        // reading `atermon ls` output would wait for the daemon to exit. Stop passing ours on.
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        for h in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: only clears a flag on our own standard handle.
            unsafe { SetHandleInformation(GetStdHandle(h), HANDLE_FLAG_INHERIT, 0) };
        }
    }
    cmd.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match daemon_alive(socket) {
            Ok(_) => return Ok(()),
            Err(e) if Instant::now() > deadline => return Err(format!("daemon did not start: {e}").into()),
            Err(_) => std::thread::sleep(Duration::from_millis(30)),
        }
    }
}

/// Connect to the local daemon (starting it if needed) or to a remote one over SSH.
fn parse_rows(s: &str) -> Result<[u16; 2], String> {
    let (a, b) = s.split_once('-').ok_or("expected TOP-BOTTOM")?;
    Ok([a.trim().parse().map_err(|_| "bad TOP")?, b.trim().parse().map_err(|_| "bad BOTTOM")?])
}

fn connect(socket: &Path, remote: Option<&str>, name: &str) -> Result<Client, Box<dyn std::error::Error>> {
    if let Some(r) = remote {
        return Ok(Client::connect_command(&ssh_bridge_argv(r), name)?);
    }
    ensure_daemon(socket)?;
    Ok(Client::connect(socket, name)?)
}

/// stdin/stdout <-> the local daemon socket. SSH authenticated the user, so this is local trust.
#[cfg(unix)]
fn bridge(socket: &Path) -> Res {
    ensure_daemon(socket)?;
    let s = std::os::unix::net::UnixStream::connect(socket)?;
    let mut to_daemon = s.try_clone()?;
    let mut from_daemon = s;
    std::thread::spawn(move || {
        let _ = pump(&mut std::io::stdin(), &mut to_daemon);
        let _ = to_daemon.shutdown(std::net::Shutdown::Write);
    });
    pump(&mut from_daemon, &mut std::io::stdout())?;
    Ok(ExitCode::SUCCESS)
}

/// Plain read/write loop. Not `std::io::copy`: on Linux it switches to splice(), which can block inside a
/// socket read while holding the stdout pipe's lock, wedging the reader on the other end (seen with Python).
/// Windows: the same over the loopback listener. SSH authenticated the peer, so the bridge adds the local token
/// to its `hello`, which makes it the user, as on Unix.
#[cfg(not(unix))]
fn bridge(socket: &Path) -> Res {
    use std::io::{BufRead, Write};
    ensure_daemon(socket)?;
    let (addr, token) = atermon_protocol::client::read_endpoint(socket)?;
    let s = std::net::TcpStream::connect(addr)?;
    let mut to_daemon = s.try_clone()?;
    let mut from_daemon = s;
    std::thread::spawn(move || {
        let mut stdin = std::io::BufReader::new(std::io::stdin());
        let mut first = String::new();
        if stdin.read_line(&mut first).is_ok() {
            let line = match serde_json::from_str::<serde_json::Value>(&first) {
                Ok(mut v) if v["method"] == "hello" => {
                    v["params"]["token"] = token.into();
                    format!("{v}\n")
                }
                _ => first,
            };
            if to_daemon.write_all(line.as_bytes()).is_ok() {
                let _ = pump(&mut stdin, &mut to_daemon);
            }
        }
        let _ = to_daemon.shutdown(std::net::Shutdown::Write);
    });
    pump(&mut from_daemon, &mut std::io::stdout())?;
    Ok(ExitCode::SUCCESS)
}

fn pump(r: &mut impl std::io::Read, w: &mut impl std::io::Write) -> std::io::Result<()> {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        w.write_all(&buf[..n])?;
        w.flush()?;
    }
}

fn run_client(mut c: Client, cmd: Cmd, remote: bool) -> Res {
    match cmd {
        Cmd::Daemon { .. } | Cmd::Bridge | Cmd::Profile(_) => unreachable!(),
        Cmd::App(argv)
            if !cfg!(feature = "web") && ["web", "share", "shares", "unshare"].contains(&argv[0].as_str()) =>
        {
            Err(format!("`atermon {}` needs a build with the web feature (cargo build --features web)", argv[0]).into())
        }
        Cmd::App(argv) => cli_apps::app(&mut c, argv),
        Cmd::Actions { app, session, candidate, json } => {
            let flags = [(candidate, "--candidate"), (json, "--json")];
            let mut argv = vec![app];
            argv.extend(session.into_iter().flat_map(|s| ["--session".to_string(), s]));
            argv.extend(flags.iter().filter(|(on, _)| *on).map(|(_, f)| f.to_string()));
            cli_apps::app(&mut c, argv)
        }
        Cmd::Learn { session, stop, app, op, param, description, effect } => {
            cli_apps::learn(&mut c, session, stop, app, op, param, description, effect)
        }
        Cmd::Select { session, target, nth, within, next, prev, max_keys } => {
            let r: p::SelectResult = c.call_as(
                "select",
                json!({ "session": session, "target": target, "nth": nth, "within": within, "next": next, "prev": prev,
                    "max_keys": max_keys }),
            )?;
            for o in &r.observed {
                eprintln!("observed: {o}");
            }
            match &r.error {
                None => {
                    println!("selected \"{}\" with {} keys ({})", target, r.keys_sent, r.evidence);
                    Ok(ExitCode::SUCCESS)
                }
                Some(e) => {
                    eprintln!("not selected after {} keys: {} ({})", r.keys_sent, e.message, e.code);
                    Ok(ExitCode::from(1))
                }
            }
        }
        Cmd::Run { name, detach, cols, rows, cwd, env, command } => {
            let (tc, tr) = attach::terminal_size().unwrap_or((80, 24));
            let env =
                env.iter().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            // a remote daemon can't use our directory
            let cwd = cwd.or_else(|| {
                if remote { None } else { std::env::current_dir().ok().map(|d| d.to_string_lossy().into_owned()) }
            });
            let info = c.create(p::CreateParams {
                argv: command,
                name,
                cwd,
                env,
                cols: Some(cols.unwrap_or(tc)),
                rows: Some(rows.unwrap_or(tr)),
            })?;
            // scripts and pipes: nothing to attach to, so behave like --detach
            if detach || !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                println!("{}", info.name);
                return Ok(ExitCode::SUCCESS);
            }
            attach::run(c, &info.id, false, false)
        }
        Cmd::Attach { session, read_only, take } => attach::run(c, &session, read_only, take),
        Cmd::Ls { json } => {
            let list = c.list()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else if list.is_empty() {
                println!("no sessions; start one with `atermon run -- <command>`");
            } else {
                println!(
                    "{:<5} {:<16} {:<8} {:>7} {:>5} {:>4} {:<10} COMMAND",
                    "ID", "NAME", "PID", "SIZE", "REV", "CLI", "STATE"
                );
                for s in list {
                    let state = if s.exited {
                        format!("exit {}", s.exit_code.map_or("?".into(), |c| c.to_string()))
                    } else {
                        "running".into()
                    };
                    println!(
                        "{:<5} {:<16} {:<8} {:>7} {:>5} {:>4} {:<10} {}",
                        s.id,
                        s.name,
                        s.pid.map_or("-".into(), |p| p.to_string()),
                        format!("{}x{}", s.cols, s.rows),
                        s.revision,
                        s.clients,
                        state,
                        s.argv.join(" ")
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Observe { session, history, spans, json, detail, rows } => {
            let o = c.observe(p::ObserveParams {
                session,
                history,
                spans,
                render: !json,
                detail,
                rows,
                ..Default::default()
            })?;
            if json {
                println!("{}", serde_json::to_string_pretty(&o)?);
            } else {
                print!("{}", o.view.unwrap_or_default());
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
        Cmd::Send { session, text, paste, expect_revision, take, keys } => {
            if take {
                c.call("control.acquire", json!({ "session": session, "force": true }))?;
            }
            let mut p = p::InputParams { session: session.clone(), expect_revision, ..Default::default() };
            match (text, paste, keys.is_empty()) {
                (Some(t), None, true) => p.text = Some(t),
                (None, Some(t), true) => p.paste = Some(t),
                (None, None, false) => p.keys = Some(keys),
                _ => {
                    return Err(
                        "give exactly one of --text, --paste, or key names (to type text and then press a key, \
                                run send twice)"
                            .into(),
                    );
                }
            }
            let r = c.input(p)?; // control taken with --take is released when this connection closes
            println!("{}", r.revision);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Wait { session, text, regex, logical, gone, quiet, exit, timeout } => {
            let mut any: Vec<p::Condition> = Vec::new();
            any.extend(text.into_iter().map(|t| p::Condition { text: Some(t), ..Default::default() }));
            let logical = logical.then_some(true);
            any.extend(regex.into_iter().map(|t| p::Condition { regex: Some(t), logical, ..Default::default() }));
            any.extend(gone.into_iter().map(|t| p::Condition { gone: Some(t), ..Default::default() }));
            if let Some(q) = quiet {
                any.push(p::Condition { quiet_ms: Some(q), ..Default::default() });
            }
            if exit {
                any.push(p::Condition { exit: Some(true), ..Default::default() });
            }
            if any.is_empty() {
                return Err("give at least one condition: --text, --regex, --gone, --quiet or --exit".into());
            }
            let r = c.wait(&session, any, timeout)?;
            println!("matched {} at revision {} after {} ms", r.matched, r.revision, r.elapsed_ms);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Kill { session, signal } => {
            c.call("session.kill", json!({ "session": session, "signal": signal }))?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Rm { session } => {
            c.call("session.remove", json!({ "session": session }))?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Control { session, action, force } => {
            let m = if action == "take" { "control.acquire" } else { "control.release" };
            let r: p::ControlResult = c.call_as(m, json!({ "session": session, "force": force }))?;
            println!("controller: {}", r.controller.map_or("none".into(), |c| c.to_string()));
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Resize { session, cols, rows } => {
            c.call("session.resize", json!({ "session": session, "cols": cols, "rows": rows }))?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "web")]
        Cmd::Web { session, web } => {
            let r: p::WebResult = c.call_as("web.start", web.params())?;
            match session {
                Some(s) => {
                    let id = c.call_as::<p::SessionInfo>("session.get", json!({ "session": s }))?.id;
                    println!("{}", r.url.replacen("/#", &format!("/?s={id}#"), 1));
                }
                None => println!("{}", r.url),
            }
            eprintln!("This link grants full access to all your sessions. To share one app, use `atermon share`.");
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "web")]
        Cmd::Share { session, write, ttl, web } => {
            c.call("web.start", web.params())?;
            let sh: p::ShareInfo =
                c.call_as("share.create", json!({ "session": session, "write": write, "ttl_s": ttl }))?;
            println!("{}", sh.url.clone().unwrap_or_default());
            eprintln!(
                "share {} · {} · session {}{} · revoke with `atermon unshare {}`",
                sh.id,
                if write { "can type" } else { "view only" },
                sh.session,
                ttl.map_or(String::new(), |t| format!(" · expires in {t}s")),
                sh.id
            );
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "web")]
        Cmd::Shares => {
            let v = c.call("share.list", json!({}))?;
            let shares: Vec<p::ShareInfo> = serde_json::from_value(v["shares"].clone())?;
            if shares.is_empty() {
                println!("no active shares");
            }
            for s in shares {
                println!(
                    "{:<5} {:<5} {:<10} {}",
                    s.id,
                    s.session,
                    if s.write { "write" } else { "view" },
                    s.url.unwrap_or_default()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "web")]
        Cmd::Unshare { target } => {
            let params = if target.starts_with('h') && target[1..].parse::<u64>().is_ok() {
                json!({ "id": target })
            } else {
                json!({ "session": target })
            };
            let v = c.call("share.revoke", params)?;
            println!("revoked {}", v["revoked"]);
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

#[cfg(feature = "web")]
#[test]
fn ttl_parsing() {
    assert_eq!(parse_ttl("90s"), Ok(90));
    assert_eq!(parse_ttl("30m"), Ok(1800));
    assert_eq!(parse_ttl("2h"), Ok(7200));
    assert_eq!(parse_ttl("45"), Ok(45));
    assert!(parse_ttl("soon").is_err());
}
