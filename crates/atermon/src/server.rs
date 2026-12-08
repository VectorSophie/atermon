//! The daemon: session registry, credentials, and one transport-independent connection handler used by
//! the local socket, the SSH/stdio bridge and the WebSocket transport.
// SPDX-License-Identifier: AGPL-3.0-only

// simplification: the share/network items are used only by the optional `web` feature; CI lints with it on
#![cfg_attr(not(feature = "web"), allow(dead_code))]

#[path = "ops.rs"]
mod ops;
use ops::{AppSave, app_save};

use crate::engine::{MouseButton, MouseSpec};
use crate::session::{Call, Guard, Payload, Session, err, kill_pid, signal_number};
use atermon_protocol::{self as p, ErrorBody, Event, Request, Scope, ServerMessage, code};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

/// Resource limits. simplification: fixed defaults, overridable by env; a config file when someone needs one.
pub struct Limits {
    pub sessions: usize,
    pub network_connections: usize,
    pub waits_per_connection: usize,
    pub line_bytes: usize,
}

impl Limits {
    fn from_env() -> Self {
        let n = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        Limits {
            sessions: n("ATERMON_MAX_SESSIONS", 64),
            network_connections: n("ATERMON_MAX_NETWORK_CLIENTS", 64),
            waits_per_connection: n("ATERMON_MAX_WAITS", 64),
            line_bytes: n("ATERMON_MAX_MESSAGE", 4 << 20),
        }
    }
}

pub struct Share {
    pub info: p::ShareInfo,
    revoked: watch::Sender<bool>,
}

#[derive(Clone, Default)]
pub struct WebConfig {
    pub base: String,
    pub allow_remote: bool,
    pub allow_hosts: Vec<String>,
}

pub struct Daemon {
    sessions: RwLock<Vec<Arc<Session>>>,
    next_session: AtomicU64,
    next_client: AtomicU64,
    unauthenticated: AtomicUsize,
    next_share: AtomicU64,
    /// Full-access bearer token for network clients. Only ever handed out over the local socket.
    pub token: String,
    /// Windows only: proves "the user themselves" on the loopback listener (see [`listen_local`]). Never sent to
    /// any client; written only to the per-user endpoint file.
    pub local_token: String,
    pub shares: Mutex<Vec<Share>>,
    pub web: Mutex<Option<WebConfig>>,
    pub limits: Limits,
    pub network_clients: AtomicUsize,
    pub shutdown: tokio::sync::Notify,
}

pub fn random_token() -> String {
    let mut t = [0u8; 24];
    getrandom::fill(&mut t).expect("OS randomness");
    t.iter().map(|b| format!("{b:02x}")).collect()
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Daemon {
    pub fn new() -> Arc<Self> {
        Arc::new(Daemon {
            sessions: RwLock::new(Vec::new()),
            next_session: AtomicU64::new(1),
            next_client: AtomicU64::new(1),
            unauthenticated: AtomicUsize::new(0),
            next_share: AtomicU64::new(1),
            token: random_token(),
            local_token: random_token(),
            shares: Mutex::new(Vec::new()),
            web: Mutex::new(None),
            limits: Limits::from_env(),
            network_clients: AtomicUsize::new(0),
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
        let base = params
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| {
                params.argv.first().map(|a| {
                    Path::new(a).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| a.clone())
                })
            })
            .unwrap_or_else(|| "shell".into());
        if base.starts_with('s') && base[1..].parse::<u64>().is_ok() {
            return Err(err(code::BAD_REQUEST, "names of the form s<N> are reserved for session ids"));
        }
        let mut sessions = self.sessions.write().unwrap();
        if sessions.len() >= self.limits.sessions {
            return Err(err(
                code::LIMIT,
                format!("session limit reached ({}); remove one first", self.limits.sessions),
            ));
        }
        let mut name = base.clone();
        let mut n = 2;
        while sessions.iter().any(|s| s.name == name) {
            if params.name.is_some() {
                return Err(err(code::BAD_REQUEST, format!("a session named '{base}' already exists")));
            }
            name = format!("{base}-{n}");
            n += 1;
        }
        let id = format!("s{}", self.next_session.fetch_add(1, Ordering::Relaxed));
        let s = Arc::new(Session::spawn(id, name, &params)?);
        sessions.push(s.clone());
        Ok(s)
    }

    fn remove(&self, s: &Arc<Session>) {
        self.sessions.write().unwrap().retain(|x| x.id != s.id);
        self.revoke(|sh| sh.session == s.id);
        if !s.status.borrow().exited
            && let Some(pid) = s.pid
        {
            // SIGHUP like a closed terminal, then SIGKILL if it is still around. (Windows: terminate at once.)
            let _ = kill_pid(pid, signal_number(Some("HUP")).unwrap_or(0));
            let s = s.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !s.status.borrow().exited {
                    let _ = kill_pid(pid, signal_number(Some("KILL")).unwrap_or(0));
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

    #[cfg_attr(not(feature = "web"), allow(dead_code))]
    pub fn share_url(&self, session: &str, token: &str) -> Option<String> {
        self.web.lock().unwrap().as_ref().map(|w| format!("{}/?s={session}#token={token}", w.base))
    }

    #[cfg_attr(not(feature = "web"), allow(dead_code))]
    fn share(self: &Arc<Self>, s: &Session, write: bool, ttl: Option<Duration>) -> p::ShareInfo {
        let id = format!("h{}", self.next_share.fetch_add(1, Ordering::Relaxed));
        let token = random_token();
        let info = p::ShareInfo {
            id: id.clone(),
            session: s.id.clone(),
            write,
            expires_unix_ms: ttl.map(|t| now_ms() + t.as_millis() as u64),
            url: self.share_url(&s.id, &token),
            token,
        };
        let (revoked, _) = watch::channel(false);
        self.shares.lock().unwrap().push(Share { info: info.clone(), revoked });
        if let Some(ttl) = ttl {
            let d = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(ttl).await;
                d.revoke(|sh| sh.id == id);
            });
        }
        info
    }

    /// Remove matching shares and disconnect everyone using them. Returns how many were revoked.
    #[cfg_attr(not(feature = "web"), allow(dead_code))]
    pub fn revoke(&self, pred: impl Fn(&p::ShareInfo) -> bool) -> usize {
        let mut shares = self.shares.lock().unwrap();
        let before = shares.len();
        shares.retain(|sh| {
            let hit = pred(&sh.info);
            if hit {
                let _ = sh.revoked.send(true);
            }
            !hit
        });
        before - shares.len()
    }

    /// Resolve a network token to a scope (+ revocation signal for share tokens).
    fn authenticate(&self, token: &str) -> Option<(Scope, Option<watch::Receiver<bool>>)> {
        if constant_time_eq(token.as_bytes(), self.token.as_bytes()) {
            return Some((Scope { session: None, write: true, admin: false }, None));
        }
        let shares = self.shares.lock().unwrap();
        shares.iter().find(|sh| constant_time_eq(token.as_bytes(), sh.info.token.as_bytes())).map(|sh| {
            (
                Scope { session: Some(sh.info.session.clone()), write: sh.info.write, admin: false },
                Some(sh.revoked.subscribe()),
            )
        })
    }
}

/// How the transport authenticated the peer before `hello`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Local socket (peer uid verified) or the SSH bridge: the user themselves.
    #[cfg_attr(not(unix), allow(dead_code))]
    Local,
    /// Network: must present a token in `hello`.
    Network,
    /// Windows loopback listener: must present the daemon's local token in `hello`, then it is the user.
    #[cfg_attr(unix, allow(dead_code))]
    LocalToken,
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

fn respond(id: u64, res: Result<Value, ErrorBody>) -> ServerMessage {
    match res {
        Ok(v) => ServerMessage::Response { id, result: Some(v), error: None },
        Err(e) => ServerMessage::Response { id, result: None, error: Some(e) },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    Read,
    Write,
    /// Session lifecycle (kill, remove): not for session-scoped credentials.
    Owner,
}

struct Conn {
    daemon: Arc<Daemon>,
    out: mpsc::Sender<String>,
    client: Option<u64>,
    trust: Trust,
    scope: Scope,
    attached: HashMap<String, (Arc<Session>, JoinHandle<()>)>,
    /// Sessions this connection used, to release its input control when it closes. Weak: a removed session
    /// must not stay alive (its PTY, threads and, on Windows, the processes in its console) while an idle
    /// client is still connected.
    touched: HashMap<String, Weak<Session>>,
    waits: Arc<AtomicUsize>,
    revoked: Option<watch::Receiver<bool>>,
    /// Released after the attach response is sent: events never overtake their attach response.
    release_after_response: Option<tokio::sync::oneshot::Sender<()>>,
    /// Session id -> this connection's refs and last observation of it.
    refs: HashMap<String, Refs>,
}

/// Refs are scoped to one connection and session: another client, or a reconnect, observes again.
#[derive(Default)]
struct Refs {
    next: u32,
    /// ref -> (element, the exact cells it covered when last seen)
    by_ref: HashMap<String, (p::Element, String)>,
    /// revision, cols, rows' text of the last `observe`, the base of `since_last`
    last: Option<(u64, u16, Vec<String>)>,
}

impl Refs {
    /// Give each element a ref, keeping last time's ref when kind, bounds and text are unchanged.
    /// `replace`: the elements are the whole screen (observe) rather than additions (find). Returns refs
    /// that disappeared.
    fn assign(&mut self, els: &mut [p::Element], raws: Vec<String>, replace: bool) -> Vec<String> {
        let ident = |e: &p::Element| (e.kind.clone(), e.row, e.col, e.width, e.text.clone());
        let prev: HashMap<_, String> = self.by_ref.iter().map(|(r, (e, _))| (ident(e), r.clone())).collect();
        // find refs ("match") survive an observe; they are checked against the screen when used anyway
        let mut table: HashMap<String, (p::Element, String)> = if replace {
            self.by_ref.iter().filter(|(_, (e, _))| e.kind == "match").map(|(r, v)| (r.clone(), v.clone())).collect()
        } else {
            std::mem::take(&mut self.by_ref)
        };
        for (e, raw) in els.iter_mut().zip(raws) {
            e.id = prev.get(&ident(e)).cloned().unwrap_or_else(|| {
                self.next += 1;
                format!("@{}", self.next)
            });
            table.insert(e.id.clone(), (e.clone(), raw));
        }
        let mut removed: Vec<String> = if replace {
            self.by_ref.keys().filter(|r| !table.contains_key(*r)).cloned().collect()
        } else {
            Vec::new()
        };
        removed.sort_by_key(|r| r[1..].parse::<u32>().unwrap_or(0));
        self.by_ref = table;
        removed
    }
}

/// Serve one client. `inbound` yields one JSON request per item; `out` receives one JSON message per item.
/// Local-token connections (Windows) that have not authenticated yet: at most this many at a time, each for at
/// most AUTH_TIMEOUT.
const MAX_UNAUTHENTICATED: usize = 64;
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);

pub async fn serve(daemon: Arc<Daemon>, trust: Trust, mut inbound: mpsc::Receiver<String>, out: mpsc::Sender<String>) {
    let mut c = Conn {
        daemon,
        out,
        client: None,
        trust,
        scope: Scope { session: None, write: false, admin: false },
        attached: HashMap::new(),
        touched: HashMap::new(),
        waits: Arc::new(AtomicUsize::new(0)),
        revoked: None,
        release_after_response: None,
        refs: HashMap::new(),
    };
    // The Windows loopback port is open to every local user: connections without the token are bounded, must
    // authenticate within AUTH_TIMEOUT, and are closed after a failed hello.
    let mut pending = matches!(c.trust, Trust::LocalToken);
    if pending && c.daemon.unauthenticated.fetch_add(1, Ordering::Relaxed) >= MAX_UNAUTHENTICATED {
        c.daemon.unauthenticated.fetch_sub(1, Ordering::Relaxed);
        return;
    }
    let deadline = tokio::time::sleep(AUTH_TIMEOUT);
    tokio::pin!(deadline);
    loop {
        let line = tokio::select! {
            l = inbound.recv() => match l { Some(l) => l, None => break },
            _ = revoked(&mut c.revoked) => break, // share revoked or expired: drop the connection
            _ = &mut deadline, if pending => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = c.out.send(encode(&respond(0, Err(err(code::BAD_REQUEST, e.to_string()))))).await;
                continue;
            }
        };
        let id = req.id;
        if req.method == "wait" && c.client.is_some() {
            // waits can take long: run them concurrently so they don't block this client's other requests
            match c.start_wait(req.params) {
                Ok((s, w)) => {
                    let (out, waits) = (c.out.clone(), c.waits.clone());
                    waits.fetch_add(1, Ordering::Relaxed);
                    tokio::spawn(async move {
                        let timeout = Duration::from_millis(w.timeout_ms.min(3_600_000));
                        let res = s.call(|reply| Call::Wait { conds: w.any, timeout, reply }).await.and_then(to_value);
                        waits.fetch_sub(1, Ordering::Relaxed);
                        let _ = out.send(encode(&respond(id, res))).await;
                    });
                }
                Err(e) => {
                    let _ = c.out.send(encode(&respond(id, Err(e)))).await;
                }
            }
            continue;
        }
        let hello = req.method == "hello";
        let res = c.handle(req).await;
        if c.out.send(encode(&respond(id, res))).await.is_err() {
            break;
        }
        if pending && c.client.is_some() {
            pending = false;
            c.daemon.unauthenticated.fetch_sub(1, Ordering::Relaxed);
        } else if pending && hello {
            break; // wrong token: the reply went out, the connection closes
        }
        if let Some(go) = c.release_after_response.take() {
            let _ = go.send(());
        }
    }
    if pending {
        c.daemon.unauthenticated.fetch_sub(1, Ordering::Relaxed);
    }
    for (_, (s, task)) in c.attached.drain() {
        task.abort();
        s.clients.fetch_sub(1, Ordering::Relaxed);
    }
    if let Some(client) = c.client {
        for s in c.touched.values().filter_map(Weak::upgrade) {
            s.client_gone(client);
        }
    }
}

async fn revoked(r: &mut Option<watch::Receiver<bool>>) {
    match r {
        Some(r) => {
            let _ = r.wait_for(|v| *v).await; // also resolves if the share (sender) is dropped
        }
        None => std::future::pending().await,
    }
}

impl Conn {
    /// Resolve a session the connection may use. Out-of-scope sessions look nonexistent.
    fn session(&mut self, key: &str, need: Need) -> Result<Arc<Session>, ErrorBody> {
        let s = self.daemon.find(key)?;
        if self.scope.session.as_ref().is_some_and(|only| *only != s.id) {
            return Err(err(code::NOT_FOUND, format!("no session '{key}'")));
        }
        match need {
            Need::Write if !self.scope.write => return Err(err(code::UNAUTHORIZED, "this credential is view-only")),
            Need::Owner if self.scope.session.is_some() => {
                return Err(err(code::UNAUTHORIZED, "a shared credential cannot kill or remove the session"));
            }
            _ => {}
        }
        self.touched.insert(s.id.clone(), Arc::downgrade(&s));
        Ok(s)
    }

    fn admin(&self, what: &str) -> Result<(), ErrorBody> {
        if self.scope.admin {
            Ok(())
        } else {
            Err(err(code::UNAUTHORIZED, format!("{what} is only available to the local user")))
        }
    }

    fn start_wait(&mut self, params: Value) -> Result<(Arc<Session>, p::WaitParams), ErrorBody> {
        let w: p::WaitParams = parse(params)?;
        if self.waits.load(Ordering::Relaxed) >= self.daemon.limits.waits_per_connection {
            return Err(err(code::LIMIT, "too many pending waits on this connection"));
        }
        Ok((self.session(&w.session, Need::Read)?, w))
    }

    fn hello(&mut self, params: Value) -> Result<Value, ErrorBody> {
        let h: p::Hello = parse(params)?;
        match self.trust {
            Trust::Local => self.scope = Scope { session: None, write: true, admin: true },
            Trust::LocalToken => {
                let ok = h
                    .token
                    .as_deref()
                    .is_some_and(|t| constant_time_eq(t.as_bytes(), self.daemon.local_token.as_bytes()));
                if !ok {
                    return Err(err(code::UNAUTHORIZED, "invalid or missing local token"));
                }
                self.scope = Scope { session: None, write: true, admin: true };
            }
            Trust::Network => {
                let (scope, revoked) = h
                    .token
                    .as_deref()
                    .and_then(|t| self.daemon.authenticate(t))
                    .ok_or_else(|| err(code::UNAUTHORIZED, "invalid, expired or missing token"))?;
                self.scope = scope;
                self.revoked = revoked;
            }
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
            "observe",
            "find",
            "input.target",
            "mouse.click",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        if cfg!(feature = "web") {
            caps.push("share".into());
        }
        caps.extend(crate::engine::available().into_iter().map(|e| format!("engine.{e}")));
        to_value(p::HelloResult {
            protocol: p::PROTOCOL.into(),
            server: format!("atermon {}", env!("CARGO_PKG_VERSION")),
            client_id: id,
            capabilities: caps,
            scope: Some(self.scope.clone()),
        })
    }

    /// Turn a protocol target into a guard the session checks atomically with the write.
    fn target(&self, session: &str, t: Option<p::Target>) -> Result<Option<Guard>, ErrorBody> {
        Ok(match t {
            None => None,
            Some(p::Target::Ref(r)) => {
                let (e, raw) = self.refs.get(session).and_then(|x| x.by_ref.get(&r)).ok_or_else(|| {
                    err(code::NOT_FOUND, format!("unknown ref {r} on this connection; observe or find again"))
                })?;
                Some(Guard::Span { row: e.row, col: e.col, width: Some(e.width), text: raw.clone(), bg: e.bg.clone() })
            }
            Some(p::Target::Span { row, col, text, width, bg }) => Some(Guard::Span { row, col, width, text, bg }),
            Some(p::Target::Text { find, nth }) => Some(Guard::Text { find, nth }),
        })
    }

    fn detach(&mut self, s: &Session) {
        if let Some((s, task)) = self.attached.remove(&s.id) {
            task.abort();
            s.clients.fetch_sub(1, Ordering::Relaxed);
        }
    }

    async fn handle(&mut self, req: Request) -> Result<Value, ErrorBody> {
        let Some(client) = self.client else {
            if req.method != "hello" {
                return Err(err(code::UNAUTHORIZED, "send hello first"));
            }
            return self.hello(req.params);
        };
        let params = req.params;
        match req.method.as_str() {
            "hello" => Err(err(code::BAD_REQUEST, "already said hello")),
            "session.create" => {
                if self.scope.session.is_some() {
                    return Err(err(code::UNAUTHORIZED, "a shared credential cannot launch applications"));
                }
                let s = self.daemon.create(parse(params)?)?;
                to_value(s.info())
            }
            "session.list" => {
                let all = self.daemon.sessions.read().unwrap().clone();
                let only = self.scope.session.clone();
                let list: Vec<_> =
                    all.iter().filter(|s| only.as_ref().is_none_or(|o| *o == s.id)).map(|s| s.info()).collect();
                to_value(json!({ "sessions": list }))
            }
            "session.get" => {
                let r: p::SessionRef = parse(params)?;
                to_value(self.session(&r.session, Need::Read)?.info())
            }
            "session.kill" => {
                let k: p::KillParams = parse(params)?;
                let sig = signal_number(k.signal.as_deref())?;
                self.session(&k.session, Need::Owner)?.call(|r| Call::Signal(sig, r)).await?;
                Ok(json!({}))
            }
            "session.remove" => {
                let r: p::SessionRef = parse(params)?;
                let s = self.session(&r.session, Need::Owner)?;
                self.detach(&s);
                self.refs.remove(&s.id);
                self.daemon.remove(&s);
                Ok(json!({}))
            }
            "session.resize" => {
                let r: p::ResizeParams = parse(params)?;
                self.session(&r.session, Need::Write)?
                    .call(|reply| Call::Resize { client, cols: r.cols, rows: r.rows, reply })
                    .await?;
                Ok(json!({}))
            }
            "screen.get" => {
                let r: p::SnapshotParams = parse(params)?;
                to_value(self.session(&r.session, Need::Read)?.call(|reply| Call::Snapshot(r.format, reply)).await?)
            }
            "session.attach" => {
                let a: p::AttachParams = parse(params)?;
                let s = self.session(&a.session, Need::Read)?;
                self.detach(&s);
                let (snap, rx) = s.call(Call::Attach).await?;
                s.clients.fetch_add(1, Ordering::Relaxed);
                let (go_tx, go) = tokio::sync::oneshot::channel();
                self.release_after_response = Some(go_tx);
                let task =
                    tokio::spawn(forward(s.clone(), rx, go, self.out.clone(), a.output, a.changes, a.strip_queries));
                self.attached.insert(s.id.clone(), (s, task));
                to_value(snap)
            }
            "session.detach" => {
                let r: p::SessionRef = parse(params)?;
                let s = self.session(&r.session, Need::Read)?;
                self.detach(&s);
                Ok(json!({}))
            }
            "input" => {
                let i: p::InputParams = parse(params)?;
                let payload = match (i.text, i.keys, i.paste, i.bytes) {
                    (Some(t), None, None, None) => Payload::Text(t),
                    (None, Some(k), None, None) => Payload::Keys(k),
                    (None, None, Some(t), None) => Payload::Paste(t),
                    (None, None, None, Some(b)) => Payload::Bytes(p::unb64(&b).map_err(|e| err(code::BAD_REQUEST, e))?),
                    _ => return Err(err(code::BAD_REQUEST, "set exactly one of text, keys, paste, bytes")),
                };
                let expect_revision = i.expect_revision;
                let s = self.session(&i.session, Need::Write)?;
                let target = self.target(&s.id, i.target)?;
                self.record(&s, &payload).await;
                to_value(s.call(|reply| Call::Input { client, payload, expect_revision, target, reply }).await?)
            }
            "observe" => {
                let o: p::ObserveParams = parse(params)?;
                if !matches!(o.detail.as_deref(), None | Some("brief" | "normal" | "full" | "outline")) {
                    return Err(err(code::BAD_REQUEST, "detail must be brief, normal, full or outline"));
                }
                let full = o.detail.as_deref() == Some("full");
                let s = self.session(&o.session, Need::Read)?;
                let (mut obs, raws) =
                    s.call(|reply| Call::Observe { spans: o.spans || full, history: o.history, reply }).await?;
                let refs = self.refs.entry(s.id.clone()).or_default();
                let before: std::collections::HashSet<String> = refs.by_ref.keys().cloned().collect();
                obs.removed = refs.assign(&mut obs.elements, raws, true);
                let text = obs.text.clone().unwrap_or_default();
                if o.since_last
                    && let Some((rev, cols, prev)) = &refs.last
                    && (*cols, prev.len()) == (obs.cols, text.len())
                {
                    obs.base_revision = Some(*rev);
                    obs.changes = Some(
                        text.iter()
                            .zip(prev)
                            .enumerate()
                            .filter(|(_, (a, b))| a != b)
                            .map(|(i, (a, _))| p::RowChange { row: i as u16, text: a.clone() })
                            .collect(),
                    );
                    obs.text = None;
                    obs.elements.retain(|e| !before.contains(&e.id));
                }
                refs.last = Some((obs.revision, obs.cols, text));
                if o.render && o.detail.as_deref() == Some("outline") {
                    let focus = s.focus_bg.lock().unwrap().clone();
                    let mut v = crate::view::outline(&obs, &ops::highlights(&obs, None), focus.as_deref());
                    v.push_str(&self.outline_ops(&s).await);
                    obs.view = Some(v);
                } else if o.render {
                    obs.view = Some(crate::view::render(&obs, o.detail.as_deref(), o.rows));
                }
                if !o.spans {
                    obs.spans = None;
                }
                to_value(obs)
            }
            "find" => {
                let f: p::FindParams = parse(params)?;
                let s = self.session(&f.session, Need::Read)?;
                let re = match (f.text, f.regex, f.highlighted) {
                    (Some(t), None, false) => Some(regex::Regex::new(&regex::escape(&t))),
                    (None, Some(r), false) => Some(regex::Regex::new(&r)),
                    (None, None, true) => None,
                    _ => return Err(err(code::BAD_REQUEST, "set exactly one of text, regex, highlighted")),
                }
                .transpose()
                .map_err(|e| err(code::BAD_REQUEST, format!("regex: {e}")))?;
                let (revision, found) = s.call(|reply| Call::Find(re, reply)).await?;
                let (mut matches, raws): (Vec<_>, Vec<_>) = found.into_iter().unzip();
                self.refs.entry(s.id.clone()).or_default().assign(&mut matches, raws, false);
                to_value(p::FindResult { revision, ambiguous: matches.len() > 1, matches })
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
                let at_target = match (m.row, m.col, &m.target) {
                    (Some(_), Some(_), _) => false,
                    (None, None, Some(_)) => true,
                    _ => return Err(err(code::BAD_REQUEST, "give row and col, or a target")),
                };
                let spec =
                    MouseSpec { action: m.action, button, row: m.row.unwrap_or(0), col: m.col.unwrap_or(0), mods };
                let s = self.session(&m.session, Need::Write)?;
                let target = self.target(&s.id, m.target)?;
                let expect_revision = m.expect_revision;
                to_value(s.call(|reply| Call::Mouse { client, spec, at_target, expect_revision, target, reply }).await?)
            }
            "control.acquire" | "control.release" => {
                let cp: p::ControlParams = parse(params)?;
                let acquire = req.method == "control.acquire";
                // a shared credential may take free control or hand back its own, never seize it
                let force = cp.force && self.scope.session.is_none();
                to_value(
                    self.session(&cp.session, Need::Write)?
                        .call(|reply| Call::Control { client, acquire, force, reply })
                        .await?,
                )
            }
            "inspect" => {
                let r: p::SessionRef = parse(params)?;
                to_value(self.session(&r.session, Need::Read)?.call(Call::Inspect).await?)
            }
            #[cfg(feature = "web")]
            "share.create" => {
                self.admin("share.create")?;
                let sp: p::ShareParams = parse(params)?;
                let s = self.session(&sp.session, Need::Owner)?;
                to_value(self.daemon.share(&s, sp.write, sp.ttl_s.map(Duration::from_secs)))
            }
            #[cfg(feature = "web")]
            "share.list" => {
                self.admin("share.list")?;
                let shares: Vec<_> = self.daemon.shares.lock().unwrap().iter().map(|s| s.info.clone()).collect();
                to_value(json!({ "shares": shares }))
            }
            #[cfg(feature = "web")]
            "share.revoke" => {
                self.admin("share.revoke")?;
                let r: p::RevokeParams = parse(params)?;
                let session = match &r.session {
                    Some(k) => Some(self.daemon.find(k)?.id.clone()),
                    None => None,
                };
                if r.id.is_none() && session.is_none() {
                    return Err(err(code::BAD_REQUEST, "give id or session"));
                }
                let n = self.daemon.revoke(|sh| r.id.as_ref() == Some(&sh.id) || session.as_ref() == Some(&sh.session));
                Ok(json!({ "revoked": n }))
            }
            #[cfg(feature = "web")]
            "web.start" => {
                self.admin("web.start")?;
                let w: p::WebParams = parse(params)?;
                to_value(crate::web::start(self.daemon.clone(), w).await?)
            }
            "app.list" => self.app_list(parse(params)?),
            "app.describe" => self.app_describe(parse(params)?).await,
            "app.run" => self.app_run(params).await,
            "app.save" => {
                self.admin("app.save")?;
                let a: AppSave = parse(params)?;
                app_save(a)
            }
            "select" => self.select(params).await,
            "record.start" => {
                self.admin("record.start")?;
                let r: p::SessionRef = parse(params)?;
                let s = self.session(&r.session, Need::Read)?;
                self.record_start(&s).await?;
                let volatile = s.volatile_rows.lock().unwrap().clone();
                Ok(json!({ "recording": s.id, "volatile_rows": volatile }))
            }
            "record.stop" => {
                self.admin("record.stop")?;
                let r: p::RecordStopParams = parse(params)?;
                let s = self.session(&r.session, Need::Read)?;
                self.record_stop(&s, r).await
            }
            "daemon.shutdown" => {
                self.admin("daemon.shutdown")?;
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

/// Read `\n`-terminated messages, refusing any longer than `max` bytes (the connection is dropped).
pub async fn read_lines<R: tokio::io::AsyncRead + Unpin>(r: R, max: usize, tx: mpsc::Sender<String>) {
    let mut r = BufReader::new(r);
    let mut line = Vec::new();
    loop {
        let Ok(buf) = r.fill_buf().await else { return };
        if buf.is_empty() {
            return;
        }
        let (take, done) = match buf.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (buf.len(), false),
        };
        line.extend_from_slice(&buf[..take]);
        r.consume(take);
        if line.len() > max {
            return;
        }
        if done {
            let s = String::from_utf8_lossy(&line).into_owned();
            line.clear();
            if tx.send(s).await.is_err() {
                return;
            }
        }
    }
}

/// Serve one JSON-lines stream (the local socket, or stdio for `atermon bridge`).
pub async fn serve_lines<R, W>(daemon: Arc<Daemon>, trust: Trust, r: R, mut w: W)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
    W: tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (in_tx, in_rx) = mpsc::channel(64);
    let (out_tx, mut out_rx) = mpsc::channel::<String>(1024);
    tokio::spawn(read_lines(r, daemon.limits.line_bytes, in_tx));
    let writer = tokio::spawn(async move {
        while let Some(mut m) = out_rx.recv().await {
            m.push('\n');
            if w.write_all(m.as_bytes()).await.is_err() || w.flush().await.is_err() {
                break;
            }
        }
    });
    serve(daemon, trust, in_rx, out_tx).await;
    let _ = writer.await;
}

/// One daemon per socket. Clients that find none each start one, so several can start at once: each would bind,
/// the last to write the endpoint (Windows) or to replace a stale socket (Unix) would win, and the others would run
/// on, unreachable, with any sessions created on them meanwhile. Only the daemon holding this lock listens; the OS
/// releases it when the process exits, however it exits.
fn single_daemon(path: &Path) -> std::io::Result<std::fs::File> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_extension("lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!("a daemon is already starting or listening on {}", path.display()),
        )),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Bind the local socket: per-user 0700 directory, 0600 socket, peer uid checked on every connection.
#[cfg(unix)]
pub async fn listen_local(daemon: Arc<Daemon>, path: PathBuf) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let _lock = single_daemon(&path)?;
    if path.exists() {
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                format!("a daemon is already listening on {}", path.display()),
            ));
        }
        std::fs::remove_file(&path)?;
    }
    let listener = tokio::net::UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    // SAFETY: getuid cannot fail.
    let me = unsafe { libc::getuid() };
    loop {
        let (stream, _) = listener.accept().await?;
        if stream.peer_cred().map(|c| c.uid()).ok() != Some(me) {
            continue; // other users never get a session
        }
        let (r, w) = stream.into_split();
        tokio::spawn(serve_lines(daemon.clone(), Trust::Local, r, w));
    }
}

/// Windows: no Unix socket with peer credentials, so listen on loopback TCP and require the local token, which is
/// written to `path` (in the user's profile, readable only by the user and administrators). The first line is the
/// address, the second the token.
#[cfg(not(unix))]
pub async fn listen_local(daemon: Arc<Daemon>, path: PathBuf) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let _lock = single_daemon(&path)?;
    if atermon_protocol::client::Client::connect(&path, "atermon-probe").is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!("a daemon is already listening (see {})", path.display()),
        ));
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    // simplification: the file inherits the profile directory's ACL; an explicit owner-only DACL if ATERMON_SOCKET
    // ever needs to point at a shared directory.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, format!("{}\n{}\n", listener.local_addr()?, daemon.local_token))?;
    std::fs::rename(&tmp, &path)?;
    loop {
        let (stream, _) = listener.accept().await?;
        let _ = stream.set_nodelay(true);
        let (r, w) = stream.into_split();
        tokio::spawn(serve_lines(daemon.clone(), Trust::LocalToken, r, w));
    }
}
