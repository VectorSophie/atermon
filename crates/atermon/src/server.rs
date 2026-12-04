//! The daemon: session registry + one transport-independent connection handler used by both the
//! local Unix socket and the WebSocket transport.
// SPDX-License-Identifier: AGPL-3.0-only

use crate::engine::{MouseButton, MouseSpec};
use crate::session::{Call, Payload, Session, err, signal_number};
use atermon_protocol::{self as p, ErrorBody, Event, Request, ServerMessage, code};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;

pub struct Daemon {
    sessions: RwLock<Vec<Arc<Session>>>,
    next_session: AtomicU64,
    next_client: AtomicU64,
    /// Bearer token for network clients. Only ever handed out over the local socket.
    pub token: String,
    pub allow_remote: bool,
    pub web_url: Mutex<Option<String>>,
    pub shutdown: tokio::sync::Notify,
}

impl Daemon {
    pub fn new(allow_remote: bool) -> Arc<Self> {
        let mut t = [0u8; 24];
        getrandom::fill(&mut t).expect("OS randomness");
        Arc::new(Daemon {
            sessions: RwLock::new(Vec::new()),
            next_session: AtomicU64::new(1),
            next_client: AtomicU64::new(1),
            token: t.iter().map(|b| format!("{b:02x}")).collect(),
            allow_remote,
            web_url: Mutex::new(None),
            shutdown: tokio::sync::Notify::new(),
        })
    }

    pub fn find(&self, key: &str) -> Result<Arc<Session>, ErrorBody> {
        let s = self.sessions.read().unwrap();
        s.iter()
            .find(|s| s.id == key)
            .or_else(|| s.iter().find(|s| s.name == key))
            .cloned()
            .ok_or_else(|| err(code::NOT_FOUND, format!("no session '{key}'")))
    }

    fn create(&self, params: p::CreateParams) -> Result<Arc<Session>, ErrorBody> {
        let id = format!("s{}", self.next_session.fetch_add(1, Ordering::Relaxed));
        let base = params
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| {
                params.argv.first().map(|a| {
                    Path::new(a)
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_else(|| a.clone())
                })
            })
            .unwrap_or_else(|| "shell".into());
        if base.starts_with('s') && base[1..].parse::<u64>().is_ok() {
            return Err(err(
                code::BAD_REQUEST,
                "names of the form s<N> are reserved for session ids",
            ));
        }
        let mut sessions = self.sessions.write().unwrap();
        let mut name = base.clone();
        let mut n = 2;
        while sessions.iter().any(|s| s.name == name) {
            if params.name.is_some() {
                return Err(err(
                    code::BAD_REQUEST,
                    format!("a session named '{base}' already exists"),
                ));
            }
            name = format!("{base}-{n}");
            n += 1;
        }
        let s = Arc::new(Session::spawn(id, name, &params)?);
        sessions.push(s.clone());
        Ok(s)
    }

    fn remove(&self, s: &Arc<Session>) {
        self.sessions.write().unwrap().retain(|x| x.id != s.id);
        if !s.status.borrow().exited
            && let Some(pid) = s.pid
        {
            // SIGHUP like a closed terminal, then SIGKILL if it is still around.
            unsafe { libc::kill(pid as i32, libc::SIGHUP) };
            let s = s.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !s.status.borrow().exited {
                    unsafe { libc::kill(pid as i32, libc::SIGKILL) };
                }
            });
        }
    }

    pub fn kill_all(&self) {
        // bind first: a guard temporary in the `for` head would live through remove()'s write lock
        let all = self.sessions.read().unwrap().clone();
        for s in all {
            self.remove(&s);
        }
    }
}

/// How the transport authenticated the peer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Local socket, peer uid verified: same trust domain as the user.
    Local,
    /// Network: must present the token in `hello` before anything else.
    Network,
}

fn parse<T: DeserializeOwned>(v: Value) -> Result<T, ErrorBody> {
    serde_json::from_value(if v.is_null() { json!({}) } else { v })
        .map_err(|e| err(code::BAD_REQUEST, format!("invalid params: {e}")))
}

fn to_value<T: serde::Serialize>(v: T) -> Result<Value, ErrorBody> {
    serde_json::to_value(v).map_err(|e| err(code::INTERNAL, e.to_string()))
}

fn encode(m: &ServerMessage) -> String {
    serde_json::to_string(m).expect("serializable")
}

struct Conn {
    daemon: Arc<Daemon>,
    out: mpsc::Sender<String>,
    client: Option<u64>,
    trust: Trust,
    attached: HashMap<String, (Arc<Session>, JoinHandle<()>)>,
    touched: HashMap<String, Arc<Session>>,
    /// Released after the attach response is sent: events never overtake their attach response.
    release_after_response: Option<tokio::sync::oneshot::Sender<()>>,
}

/// Serve one client. `inbound` yields one JSON request per item; `out` receives one JSON message per item.
pub async fn serve(
    daemon: Arc<Daemon>,
    trust: Trust,
    mut inbound: mpsc::Receiver<String>,
    out: mpsc::Sender<String>,
) {
    let mut c = Conn {
        daemon,
        out,
        client: None,
        trust,
        attached: HashMap::new(),
        touched: HashMap::new(),
        release_after_response: None,
    };
    while let Some(line) = inbound.recv().await {
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = c
                    .out
                    .send(encode(&ServerMessage::Response {
                        id: 0,
                        result: None,
                        error: Some(err(code::BAD_REQUEST, e.to_string())),
                    }))
                    .await;
                continue;
            }
        };
        let id = req.id;
        if req.method == "wait" && c.client.is_some() {
            // waits can take long: run them concurrently so they don't block this client's other requests
            let (daemon, out) = (c.daemon.clone(), c.out.clone());
            tokio::spawn(async move {
                let res = wait(&daemon, req.params).await;
                let _ = out.send(encode(&respond(id, res))).await;
            });
            continue;
        }
        let res = c.handle(req).await;
        if c.out.send(encode(&respond(id, res))).await.is_err() {
            break;
        }
        if let Some(go) = c.release_after_response.take() {
            let _ = go.send(());
        }
    }
    for (_, (s, task)) in c.attached.drain() {
        task.abort();
        s.clients.fetch_sub(1, Ordering::Relaxed);
    }
    if let Some(client) = c.client {
        for s in c.touched.values() {
            s.client_gone(client);
        }
    }
}

fn respond(id: u64, res: Result<Value, ErrorBody>) -> ServerMessage {
    match res {
        Ok(v) => ServerMessage::Response {
            id,
            result: Some(v),
            error: None,
        },
        Err(e) => ServerMessage::Response {
            id,
            result: None,
            error: Some(e),
        },
    }
}

async fn wait(daemon: &Daemon, params: Value) -> Result<Value, ErrorBody> {
    let w: p::WaitParams = parse(params)?;
    let s = daemon.find(&w.session)?;
    let timeout = Duration::from_millis(w.timeout_ms.min(3_600_000));
    to_value(
        s.call(|reply| Call::Wait {
            conds: w.any,
            timeout,
            reply,
        })
        .await?,
    )
}

impl Conn {
    fn session(&mut self, key: &str) -> Result<Arc<Session>, ErrorBody> {
        let s = self.daemon.find(key)?;
        self.touched.insert(s.id.clone(), s.clone());
        Ok(s)
    }

    async fn handle(&mut self, req: Request) -> Result<Value, ErrorBody> {
        let Some(client) = self.client else {
            if req.method != "hello" {
                return Err(err(code::UNAUTHORIZED, "send hello first"));
            }
            let h: p::Hello = parse(req.params)?;
            if self.trust == Trust::Network
                && !h
                    .token
                    .as_deref()
                    .is_some_and(|t| constant_time_eq(t.as_bytes(), self.daemon.token.as_bytes()))
            {
                return Err(err(code::UNAUTHORIZED, "invalid or missing token"));
            }
            let id = self.daemon.next_client.fetch_add(1, Ordering::Relaxed);
            self.client = Some(id);
            let mut caps: Vec<String> = [
                "sessions",
                "snapshot.text",
                "snapshot.vt",
                "input.keys",
                "input.paste",
                "input.mouse",
                "input.guard",
                "control",
                "wait",
                "attach",
                "experimental.inspect",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            caps.extend(
                crate::engine::available()
                    .into_iter()
                    .map(|e| format!("engine.{e}")),
            );
            return to_value(p::HelloResult {
                protocol: p::PROTOCOL.into(),
                server: format!("atermon {}", env!("CARGO_PKG_VERSION")),
                client_id: id,
                capabilities: caps,
            });
        };
        let params = req.params;
        match req.method.as_str() {
            "hello" => Err(err(code::BAD_REQUEST, "already said hello")),
            "session.create" => {
                let s = self.daemon.create(parse(params)?)?;
                to_value(s.info())
            }
            "session.list" => to_value(
                json!({ "sessions": self.daemon.sessions.read().unwrap().iter().map(|s| s.info()).collect::<Vec<_>>() }),
            ),
            "session.get" => {
                let r: p::SessionRef = parse(params)?;
                to_value(self.session(&r.session)?.info())
            }
            "session.kill" => {
                let k: p::KillParams = parse(params)?;
                let sig = signal_number(k.signal.as_deref())?;
                self.session(&k.session)?
                    .call(|r| Call::Signal(sig, r))
                    .await?;
                Ok(json!({}))
            }
            "session.remove" => {
                let r: p::SessionRef = parse(params)?;
                let s = self.session(&r.session)?;
                if let Some((s, task)) = self.attached.remove(&s.id) {
                    task.abort();
                    s.clients.fetch_sub(1, Ordering::Relaxed);
                }
                self.daemon.remove(&s);
                Ok(json!({}))
            }
            "session.resize" => {
                let r: p::ResizeParams = parse(params)?;
                self.session(&r.session)?
                    .call(|reply| Call::Resize {
                        client,
                        cols: r.cols,
                        rows: r.rows,
                        reply,
                    })
                    .await?;
                Ok(json!({}))
            }
            "screen.get" => {
                let r: p::SnapshotParams = parse(params)?;
                to_value(
                    self.session(&r.session)?
                        .call(|reply| Call::Snapshot(r.format, reply))
                        .await?,
                )
            }
            "session.attach" => {
                let a: p::AttachParams = parse(params)?;
                let s = self.session(&a.session)?;
                if let Some((old, task)) = self.attached.remove(&s.id) {
                    task.abort();
                    old.clients.fetch_sub(1, Ordering::Relaxed);
                }
                let (snap, rx) = s.call(Call::Attach).await?;
                s.clients.fetch_add(1, Ordering::Relaxed);
                let (go_tx, go) = tokio::sync::oneshot::channel();
                self.release_after_response = Some(go_tx);
                let task = tokio::spawn(forward(
                    s.clone(),
                    rx,
                    go,
                    self.out.clone(),
                    a.output,
                    a.changes,
                    a.strip_queries,
                ));
                self.attached.insert(s.id.clone(), (s, task));
                to_value(snap)
            }
            "session.detach" => {
                let r: p::SessionRef = parse(params)?;
                let s = self.session(&r.session)?;
                if let Some((s, task)) = self.attached.remove(&s.id) {
                    task.abort();
                    s.clients.fetch_sub(1, Ordering::Relaxed);
                }
                Ok(json!({}))
            }
            "input" => {
                let i: p::InputParams = parse(params)?;
                let payload = match (i.text, i.keys, i.paste, i.bytes) {
                    (Some(t), None, None, None) => Payload::Text(t),
                    (None, Some(k), None, None) => Payload::Keys(k),
                    (None, None, Some(t), None) => Payload::Paste(t),
                    (None, None, None, Some(b)) => {
                        Payload::Bytes(p::unb64(&b).map_err(|e| err(code::BAD_REQUEST, e))?)
                    }
                    _ => {
                        return Err(err(
                            code::BAD_REQUEST,
                            "set exactly one of text, keys, paste, bytes",
                        ));
                    }
                };
                let expect_revision = i.expect_revision;
                to_value(
                    self.session(&i.session)?
                        .call(|reply| Call::Input {
                            client,
                            payload,
                            expect_revision,
                            reply,
                        })
                        .await?,
                )
            }
            "mouse" => {
                let m: p::MouseParams = parse(params)?;
                let button = match m.button.as_deref().unwrap_or("left") {
                    "left" => Some(MouseButton::Left),
                    "middle" => Some(MouseButton::Middle),
                    "right" => Some(MouseButton::Right),
                    "wheel_up" => Some(MouseButton::WheelUp),
                    "wheel_down" => Some(MouseButton::WheelDown),
                    "none" => None,
                    b => return Err(err(code::BAD_REQUEST, format!("unknown button {b}"))),
                };
                let mut mods = crate::keys::Mods::default();
                for md in &m.mods {
                    match md.as_str() {
                        "ctrl" => mods.ctrl = true,
                        "alt" => mods.alt = true,
                        "shift" => mods.shift = true,
                        x => return Err(err(code::BAD_REQUEST, format!("unknown modifier {x}"))),
                    }
                }
                let spec = MouseSpec {
                    action: m.action,
                    button,
                    row: m.row,
                    col: m.col,
                    mods,
                };
                to_value(
                    self.session(&m.session)?
                        .call(|reply| Call::Mouse {
                            client,
                            spec,
                            expect_revision: m.expect_revision,
                            reply,
                        })
                        .await?,
                )
            }
            "control.acquire" | "control.release" => {
                let cp: p::ControlParams = parse(params)?;
                let acquire = req.method == "control.acquire";
                to_value(
                    self.session(&cp.session)?
                        .call(|reply| Call::Control {
                            client,
                            acquire,
                            force: cp.force,
                            reply,
                        })
                        .await?,
                )
            }
            "inspect" => {
                let r: p::SessionRef = parse(params)?;
                to_value(self.session(&r.session)?.call(Call::Inspect).await?)
            }
            "web.start" => {
                if self.trust != Trust::Local {
                    return Err(err(
                        code::UNAUTHORIZED,
                        "web.start is only available on the local socket",
                    ));
                }
                let w: p::WebParams = parse(params)?;
                let url = crate::web::start(
                    self.daemon.clone(),
                    w.addr.unwrap_or_else(|| "127.0.0.1:7681".into()),
                )
                .await?;
                to_value(p::WebResult { url })
            }
            "daemon.shutdown" => {
                if self.trust != Trust::Local {
                    return Err(err(code::UNAUTHORIZED, "local socket only"));
                }
                self.daemon.kill_all();
                self.daemon.shutdown.notify_one();
                Ok(json!({}))
            }
            m => Err(err(code::BAD_REQUEST, format!("unknown method '{m}'"))),
        }
    }
}

/// Forward one session's events to one client. A client that falls behind the broadcast buffer gets a
/// `resync` snapshot instead of a gap; a slow client never slows the session or other clients.
async fn forward(
    s: Arc<Session>,
    mut rx: broadcast::Receiver<Event>,
    go: tokio::sync::oneshot::Receiver<()>,
    out: mpsc::Sender<String>,
    output: bool,
    changes: bool,
    strip: bool,
) {
    if go.await.is_err() {
        return;
    }
    let mut status = s.status.clone();
    status.mark_unchanged();
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(Event::Output { .. }) if !output => {}
                Ok(Event::Output { session, offset, data }) if strip => {
                    let raw = p::unb64(&data).unwrap_or_default();
                    let ev = Event::Output { session, offset, data: p::b64(&crate::queries::strip(&raw)) };
                    if out.send(encode(&ServerMessage::Event(ev))).await.is_err() { return; }
                }
                Ok(ev) => {
                    if out.send(encode(&ServerMessage::Event(ev))).await.is_err() { return; }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let Ok((snapshot, new_rx)) = s.call(Call::Attach).await else { return };
                    rx = new_rx;
                    let ev = Event::Resync { session: s.id.clone(), snapshot };
                    if out.send(encode(&ServerMessage::Event(ev))).await.is_err() { return; }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
            ch = status.changed(), if changes => {
                if ch.is_err() { return; }
                let revision = status.borrow_and_update().revision;
                let ev = Event::Changed { session: s.id.clone(), revision };
                if out.send(encode(&ServerMessage::Event(ev))).await.is_err() { return; }
            }
        }
    }
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Bind the local socket: per-user 0700 directory, 0600 socket, peer uid checked on every connection.
pub async fn listen_unix(daemon: Arc<Daemon>, path: PathBuf) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    if path.exists() {
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                format!("a daemon is already listening on {}", path.display()),
            ));
        }
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    // SAFETY: getuid cannot fail.
    let me = unsafe { libc::getuid() };
    loop {
        let (stream, _) = listener.accept().await?;
        if stream.peer_cred().map(|c| c.uid()).ok() != Some(me) {
            continue; // other users never get a session
        }
        let daemon = daemon.clone();
        tokio::spawn(async move {
            let (r, mut w) = stream.into_split();
            let (in_tx, in_rx) = mpsc::channel(64);
            let (out_tx, mut out_rx) = mpsc::channel::<String>(1024);
            tokio::spawn(async move {
                let mut lines = BufReader::new(r).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    if in_tx.send(l).await.is_err() {
                        break;
                    }
                }
            });
            let writer = tokio::spawn(async move {
                while let Some(mut m) = out_rx.recv().await {
                    m.push('\n');
                    if w.write_all(m.as_bytes()).await.is_err() {
                        break;
                    }
                }
            });
            serve(daemon, Trust::Local, in_rx, out_tx).await;
            let _ = writer.await;
        });
    }
}
