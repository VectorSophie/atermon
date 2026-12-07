// SPDX-License-Identifier: Apache-2.0
//! Minimal blocking client. Transports: the local Unix socket, or any child process speaking the protocol
//! on stdio, typically `ssh host atermon bridge` (remote access with SSH's authentication).
//! Events that arrive while waiting for a response are queued for [`Client::next_event`].
// SPDX-License-Identifier: Apache-2.0

use crate::*;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

#[derive(Debug)]
pub enum ClientError {
    Io(std::io::Error),
    Protocol(String),
    Server(ErrorBody),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::Io(e) => write!(f, "{e}"),
            ClientError::Protocol(e) => write!(f, "protocol error: {e}"),
            ClientError::Server(e) => write!(f, "{}: {}", e.code, e.message),
        }
    }
}
impl std::error::Error for ClientError {}
impl From<std::io::Error> for ClientError {
    fn from(e: std::io::Error) -> Self {
        ClientError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, ClientError>;

/// `$ATERMON_SOCKET`, else `$XDG_RUNTIME_DIR/atermon/atermon.sock`, else `<tmp>/atermon-$UID/atermon.sock`.
/// On Windows: `%LOCALAPPDATA%/atermon/endpoint`, a file holding the daemon's loopback address and local token
/// (see [`read_endpoint`]).
pub fn default_socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ATERMON_SOCKET") {
        return PathBuf::from(p);
    }
    #[cfg(windows)]
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(d).join("atermon").join("endpoint");
    }
    let dir = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d).join("atermon"),
        _ => std::env::temp_dir().join(format!("atermon-{}", uid())),
    };
    dir.join("atermon.sock")
}

#[cfg(unix)]
fn uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}
#[cfg(not(unix))]
fn uid() -> String {
    std::env::var("USERNAME").unwrap_or_else(|_| "user".into())
}

/// Windows endpoint file: `127.0.0.1:PORT` on the first line, the local token on the second. Only the user (and
/// administrators) can read it, because it lives in the user's profile; the token is what grants access.
pub fn read_endpoint(path: &std::path::Path) -> std::io::Result<(String, String)> {
    let s = std::fs::read_to_string(path)?;
    let mut l = s.lines();
    match (l.next(), l.next()) {
        (Some(a), Some(t)) if a.starts_with("127.0.0.1:") && !t.is_empty() => Ok((a.into(), t.into())),
        _ => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("bad endpoint file {}", path.display()))),
    }
}

/// `ssh://[user@]host[:port]` (or `ssh:host`, or plain `host`) to an ssh command line running
/// `atermon bridge` remotely. `$ATERMON_REMOTE_COMMAND` overrides the remote command.
pub fn ssh_bridge_argv(remote: &str) -> Vec<String> {
    let r = remote.strip_prefix("ssh://").or_else(|| remote.strip_prefix("ssh:")).unwrap_or(remote);
    let r = r.trim_end_matches('/');
    let mut argv = vec!["ssh".to_string(), "-T".into(), "-o".into(), "BatchMode=yes".into()];
    let host = match r.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            argv.extend(["-p".to_string(), port.to_string()]);
            h
        }
        _ => r,
    };
    argv.push(host.to_string());
    let cmd = std::env::var("ATERMON_REMOTE_COMMAND").unwrap_or_else(|_| "atermon bridge".into());
    argv.extend(cmd.split_whitespace().map(String::from));
    argv
}

/// Write half: cloneable, usable from several threads (each line is written atomically).
#[derive(Clone)]
pub struct Sender {
    w: Arc<Mutex<Box<dyn Write + Send>>>,
    next_id: Arc<AtomicU64>,
}

impl Sender {
    /// Send a request without waiting; returns its id.
    pub fn send(&self, method: &str, params: impl Serialize) -> Result<u64> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = Request {
            id,
            method: method.into(),
            params: serde_json::to_value(params).map_err(|e| ClientError::Protocol(e.to_string()))?,
        };
        let mut line = serde_json::to_vec(&req).map_err(|e| ClientError::Protocol(e.to_string()))?;
        line.push(b'\n');
        let mut w = self.w.lock().unwrap();
        w.write_all(&line)?;
        w.flush()?;
        Ok(id)
    }
}

pub struct Client {
    sender: Sender,
    rx: mpsc::Receiver<std::io::Result<ServerMessage>>,
    events: VecDeque<Event>,
    child: Option<Child>,
    pub client_id: u64,
    pub scope: Option<Scope>,
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Client {
    /// Local daemon over its Unix socket.
    #[cfg(unix)]
    pub fn connect(path: impl AsRef<std::path::Path>, name: &str) -> Result<Self> {
        let s = std::os::unix::net::UnixStream::connect(path)?;
        Self::over(s.try_clone()?, s, None, name, None)
    }

    /// Local daemon on Windows: its loopback address and local token, read from the endpoint file.
    #[cfg(not(unix))]
    pub fn connect(path: impl AsRef<std::path::Path>, name: &str) -> Result<Self> {
        let (addr, token) = read_endpoint(path.as_ref())?;
        let s = std::net::TcpStream::connect(addr)?;
        s.set_nodelay(true)?;
        Self::over(s.try_clone()?, s, None, name, Some(token))
    }

    /// A daemon reached through a command speaking the protocol on stdio (e.g. [`ssh_bridge_argv`]).
    pub fn connect_command(argv: &[String], name: &str) -> Result<Self> {
        let (prog, args) = argv.split_first().ok_or_else(|| ClientError::Protocol("empty command".into()))?;
        let mut child = Command::new(prog).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (w, r) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        Self::over(r, w, Some(child), name, None).map_err(|e| match e {
            ClientError::Io(io) if io.kind() == std::io::ErrorKind::UnexpectedEof => {
                ClientError::Protocol(format!("`{}` exited before the daemon answered", argv.join(" ")))
            }
            e => e,
        })
    }

    /// Any byte stream pair. `token` is required by network transports.
    pub fn over(
        r: impl Read + Send + 'static,
        w: impl Write + Send + 'static,
        child: Option<Child>,
        name: &str,
        token: Option<String>,
    ) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(r);
            let mut line = String::new();
            loop {
                line.clear();
                let msg = match r.read_line(&mut line) {
                    Ok(0) => Err(std::io::ErrorKind::UnexpectedEof.into()),
                    Ok(_) => serde_json::from_str(&line).map_err(|e| std::io::Error::other(format!("{e}: {line}"))),
                    Err(e) => Err(e),
                };
                let stop = msg.is_err();
                if tx.send(msg).is_err() || stop {
                    return;
                }
            }
        });
        let sender = Sender { w: Arc::new(Mutex::new(Box::new(w))), next_id: Arc::new(AtomicU64::new(1)) };
        let mut c = Client { sender, rx, events: VecDeque::new(), child, client_id: 0, scope: None };
        let hello: HelloResult = c.call_as("hello", Hello { client: Some(name.into()), token })?;
        c.client_id = hello.client_id;
        c.scope = hello.scope;
        Ok(c)
    }

    pub fn sender(&self) -> Sender {
        self.sender.clone()
    }

    pub fn call(&mut self, method: &str, params: impl Serialize) -> Result<Value> {
        let id = self.sender.send(method, params)?;
        loop {
            match self.read_message(None)? {
                Some(ServerMessage::Response { id: rid, result, error }) if rid == id => {
                    return match error {
                        Some(e) => Err(ClientError::Server(e)),
                        None => Ok(result.unwrap_or(Value::Null)),
                    };
                }
                Some(ServerMessage::Event(e)) => self.events.push_back(e),
                _ => {} // response to a fire-and-forget request
            }
        }
    }

    pub fn call_as<T: serde::de::DeserializeOwned>(&mut self, method: &str, params: impl Serialize) -> Result<T> {
        let v = self.call(method, params)?;
        serde_json::from_value(v).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// Next queued or incoming event; `None` on timeout.
    pub fn next_event(&mut self, timeout: Option<Duration>) -> Result<Option<Event>> {
        if let Some(e) = self.events.pop_front() {
            return Ok(Some(e));
        }
        loop {
            match self.read_message(timeout)? {
                Some(ServerMessage::Event(e)) => return Ok(Some(e)),
                Some(_) => {}
                None => return Ok(None),
            }
        }
    }

    /// Next message from the daemon, events and responses alike; `None` on timeout.
    pub fn read_message(&mut self, timeout: Option<Duration>) -> Result<Option<ServerMessage>> {
        let m = match timeout {
            None => self.rx.recv().map_err(|_| std::io::Error::from(std::io::ErrorKind::UnexpectedEof))?,
            Some(t) => match self.rx.recv_timeout(t) {
                Ok(m) => m,
                Err(mpsc::RecvTimeoutError::Timeout) => return Ok(None),
                Err(_) => return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into()),
            },
        };
        Ok(Some(m?))
    }

    // ---- typed helpers ----
    pub fn create(&mut self, p: CreateParams) -> Result<SessionInfo> {
        self.call_as("session.create", p)
    }
    pub fn list(&mut self) -> Result<Vec<SessionInfo>> {
        #[derive(serde::Deserialize)]
        struct List {
            sessions: Vec<SessionInfo>,
        }
        Ok(self.call_as::<List>("session.list", serde_json::json!({}))?.sessions)
    }
    pub fn snapshot(&mut self, session: &str, format: Format) -> Result<Snapshot> {
        self.call_as("screen.get", SnapshotParams { session: session.into(), format })
    }
    pub fn observe(&mut self, p: ObserveParams) -> Result<Observation> {
        self.call_as("observe", p)
    }
    pub fn find(&mut self, p: FindParams) -> Result<FindResult> {
        self.call_as("find", p)
    }
    pub fn input(&mut self, p: InputParams) -> Result<InputResult> {
        self.call_as("input", p)
    }
    pub fn text(&mut self, session: &str, text: &str) -> Result<InputResult> {
        self.input(InputParams { session: session.into(), text: Some(text.into()), ..Default::default() })
    }
    pub fn keys(&mut self, session: &str, keys: &[&str]) -> Result<InputResult> {
        self.input(InputParams {
            session: session.into(),
            keys: Some(keys.iter().map(|s| s.to_string()).collect()),
            ..Default::default()
        })
    }
    pub fn wait(&mut self, session: &str, any: Vec<Condition>, timeout_ms: u64) -> Result<WaitResult> {
        self.call_as("wait", WaitParams { session: session.into(), any, timeout_ms })
    }
    pub fn wait_text(&mut self, session: &str, text: &str, timeout_ms: u64) -> Result<WaitResult> {
        self.wait(session, vec![Condition { text: Some(text.into()), ..Default::default() }], timeout_ms)
    }
}

#[test]
fn ssh_argv() {
    // SAFETY-free: only reads env; tests run without ATERMON_REMOTE_COMMAND set.
    let a = ssh_bridge_argv("ssh://me@box:2222");
    assert_eq!(&a[a.len() - 5..], ["-p", "2222", "me@box", "atermon", "bridge"]);
    let b = ssh_bridge_argv("box");
    assert_eq!(&b[b.len() - 3..], ["box", "atermon", "bridge"]);
}
