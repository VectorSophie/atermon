// SPDX-License-Identifier: AGPL-3.0-only
//! One session = one PTY + one child + one engine, owned by a single actor thread.
//! Everything that reads or changes session state goes through the actor, so a snapshot and the
//! output stream that follows it are always consistent, and revision checks cannot race publishing.
// SPDX-License-Identifier: AGPL-3.0-only

use crate::engine::{self, Engine, MouseSpec};
use crate::keys;
use crate::view;
use atermon_protocol::{self as p, ErrorBody, Event, Format, Snapshot, b64, code};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use regex::Regex;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, oneshot, watch};

pub type Reply<T> = oneshot::Sender<Result<T, ErrorBody>>;

pub fn err(code: &str, msg: impl Into<String>) -> ErrorBody {
    ErrorBody { code: code.into(), message: msg.into(), data: serde_json::Value::Null }
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub revision: u64,
    pub cols: u16,
    pub rows: u16,
    pub controller: Option<u64>,
    pub exited: bool,
    pub exit_code: Option<i32>,
}

pub enum Payload {
    Bytes(Vec<u8>),
    Text(String),
    Keys(Vec<String>),
    Paste(String),
}

/// An action's target, checked by the actor atomically with the write.
pub enum Guard {
    Span { row: u16, col: u16, width: Option<u16>, text: String, bg: Option<String> },
    Text { find: String, nth: Option<usize> },
}

/// An observation plus, per element, the exact cells it covered (what a ref guard checks later).
pub type Observed = (p::Observation, Vec<String>);

pub enum Call {
    Snapshot(Format, Reply<Snapshot>),
    Observe {
        spans: bool,
        history: Option<u32>,
        reply: Reply<Observed>,
    },
    /// Matches of `re`, or every highlight when `re` is None; with their exact cell text.
    Find(Option<Regex>, Reply<(u64, Vec<(p::Element, String)>)>),
    /// Snapshot + a receiver subscribed at exactly that point of the stream.
    Attach(Reply<(Snapshot, broadcast::Receiver<Event>)>),
    Input {
        client: u64,
        payload: Payload,
        expect_revision: Option<u64>,
        target: Option<Guard>,
        reply: Reply<p::InputResult>,
    },
    Mouse {
        client: u64,
        spec: MouseSpec,
        /// Take row/col from the target instead of `spec`.
        at_target: bool,
        expect_revision: Option<u64>,
        target: Option<Guard>,
        reply: Reply<p::InputResult>,
    },
    Resize {
        client: u64,
        cols: u16,
        rows: u16,
        reply: Reply<()>,
    },
    Control {
        client: u64,
        acquire: bool,
        force: bool,
        reply: Reply<p::ControlResult>,
    },
    ClientGone(u64),
    Wait {
        conds: Vec<p::Condition>,
        timeout: Duration,
        reply: Reply<p::WaitResult>,
    },
    Signal(i32, Reply<()>),
    Inspect(Reply<p::Inspect>),
}

enum Msg {
    Output(Vec<u8>),
    Exited(Option<i32>, Option<String>),
    Call(Call),
}

pub struct Session {
    pub id: String,
    pub name: String,
    pub argv: Vec<String>,
    pub pid: Option<u32>,
    pub created_unix_ms: u64,
    pub clients: AtomicUsize,
    pub status: watch::Receiver<Status>,
    tx: mpsc::Sender<Msg>,
    /// Working directory the app was started in (`exec` steps of operations run there).
    pub cwd: Option<std::path::PathBuf>,
    /// Variables set for the app on top of the daemon's environment (identification uses the same).
    pub env: std::collections::BTreeMap<String, String>,
    /// The executed file, resolved with the session's PATH when it started (`None`: not found, or a command
    /// whose launch is not recognised).
    pub exe: Option<crate::apps::Exe>,
    /// `record.start`: every client's input, with the screen it was sent on.
    pub recording: std::sync::Mutex<Option<Vec<crate::apps::DemoEvent>>>,
    /// Rows seen changing with no input when recording started (clocks, counters): a change there is not
    /// attributed to an input.
    pub volatile_rows: std::sync::Mutex<Vec<usize>>,
    /// `app.identify` results per profile name: (variant, first output line). The program does not change.
    pub identity: std::sync::Mutex<std::collections::HashMap<String, (Option<String>, String)>>,
    /// Background of the highlight seen moving with navigation keys (`select`): which highlight is the
    /// app's focus, learned by interaction. Other highlights (labels, headers) are decoration.
    pub focus_bg: std::sync::Mutex<Option<String>>,
}

impl Session {
    pub fn spawn(id: String, name: String, params: &p::CreateParams) -> Result<Session, ErrorBody> {
        // same bounds as resize: a huge grid is a memory exhaustion lever for anyone allowed to launch
        let (cols, rows) = (params.cols.unwrap_or(80).clamp(2, 1000), params.rows.unwrap_or(24).clamp(2, 1000));
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| err(code::INTERNAL, format!("openpty: {e}")))?;
        let argv = if params.argv.is_empty() { vec![default_shell()] } else { params.argv.clone() };
        let mut cmd = CommandBuilder::new(&argv[0]);
        cmd.args(&argv[1..]);
        cmd.env_remove("ATERMON_SOCKET"); // apps inside should not inherit a test socket override implicitly
        let mut env: std::collections::BTreeMap<String, String> =
            [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into();
        env.insert("ATERMON_SESSION".into(), id.clone());
        env.extend(params.env.clone());
        // set PWD too: shells and file managers (nnn, ranger) trust it over getcwd()
        let cwd = params.cwd.clone().map(std::path::PathBuf::from).or_else(|| std::env::current_dir().ok());
        if let Some(c) = &cwd {
            env.insert("PWD".into(), c.to_string_lossy().into_owned());
            cmd.cwd(c);
        }
        for (k, v) in &env {
            cmd.env(k, v);
        }
        let exe = crate::apps::launch(&argv)
            .and_then(|l| {
                let wrapped = l.env.iter().rev().find(|(k, _)| k == "PATH").map(|(_, v)| v.into());
                let path = wrapped.or_else(|| env.get("PATH").map(Into::into)).or_else(|| std::env::var_os("PATH"));
                crate::apps::resolve(&argv[l.exe], path.as_deref(), cwd.as_deref())
            })
            .and_then(crate::apps::Exe::of);
        let mut child =
            pair.slave.spawn_command(cmd).map_err(|e| err(code::BAD_REQUEST, format!("spawn {}: {e}", argv[0])))?;
        drop(pair.slave); // otherwise the master never sees EOF/EIO when the child exits
        let pid = child.process_id();
        let mut reader = pair.master.try_clone_reader().map_err(|e| err(code::INTERNAL, e.to_string()))?;
        let writer = pair.master.take_writer().map_err(|e| err(code::INTERNAL, e.to_string()))?;

        let (tx, rx) = mpsc::channel();
        let (status_tx, status_rx) = watch::channel(Status { cols, rows, ..Default::default() });
        let (done_tx, done_rx) = mpsc::channel::<()>();

        let out_tx = tx.clone();
        std::thread::Builder::new()
            .name(format!("pty-read-{id}"))
            .spawn(move || {
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break, // EOF / EIO once every slave fd is closed
                        Ok(n) => {
                            if out_tx.send(Msg::Output(buf[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                    }
                }
                let _ = done_tx.send(());
            })
            .expect("reader thread");

        let exit_tx = tx.clone();
        std::thread::Builder::new()
            .name(format!("pty-wait-{id}"))
            .spawn(move || {
                let status = child.wait();
                // let the reader drain what the child wrote before it exited (grandchildren may keep the
                // slave open forever, so this is bounded)
                let _ = done_rx.recv_timeout(Duration::from_millis(500));
                let (code, sig) = match status {
                    Ok(s) => match s.signal() {
                        Some(sig) => (None, Some(sig.to_string())),
                        None => (Some(s.exit_code() as i32), None),
                    },
                    Err(_) => (None, None),
                };
                let _ = exit_tx.send(Msg::Exited(code, sig));
            })
            .expect("wait thread");

        let actor_id = id.clone();
        std::thread::Builder::new()
            .name(format!("session-{id}"))
            .spawn(move || Actor::new(actor_id, cols, rows, pair.master, writer, status_tx, pid).run(rx))
            .expect("actor thread");

        let created_unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Ok(Session {
            id,
            name,
            argv,
            pid,
            created_unix_ms,
            clients: AtomicUsize::new(0),
            status: status_rx,
            tx,
            cwd,
            env,
            exe,
            recording: std::sync::Mutex::new(None),
            volatile_rows: std::sync::Mutex::new(Vec::new()),
            identity: Default::default(),
            focus_bg: std::sync::Mutex::new(None),
        })
    }

    pub fn info(&self) -> p::SessionInfo {
        let s = self.status.borrow().clone();
        p::SessionInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            argv: self.argv.clone(),
            pid: self.pid,
            cols: s.cols,
            rows: s.rows,
            revision: s.revision,
            controller: s.controller,
            clients: self.clients.load(Ordering::Relaxed),
            exited: s.exited,
            exit_code: s.exit_code,
            created_unix_ms: self.created_unix_ms,
        }
    }

    /// Send a call to the actor and await its reply.
    pub async fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Call) -> Result<T, ErrorBody> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(Msg::Call(make(tx))).map_err(|_| err(code::EXITED, "session actor has stopped"))?;
        rx.await.map_err(|_| err(code::INTERNAL, "session actor dropped the request"))?
    }

    pub fn client_gone(&self, client: u64) {
        let _ = self.tx.send(Msg::Call(Call::ClientGone(client)));
    }
}

struct Waiter {
    conds: Vec<(p::Condition, Option<Regex>)>,
    start: Instant,
    deadline: Instant,
    reply: Reply<p::WaitResult>,
}

struct Actor {
    id: String,
    engine: Box<dyn Engine>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    status: watch::Sender<Status>,
    events: broadcast::Sender<Event>,
    offset: u64,
    last_output: Instant,
    waiters: Vec<Waiter>,
    pid: Option<u32>,
}

impl Actor {
    fn new(
        id: String,
        cols: u16,
        rows: u16,
        master: Box<dyn MasterPty + Send>,
        writer: Box<dyn Write + Send>,
        status: watch::Sender<Status>,
        pid: Option<u32>,
    ) -> Self {
        // simplification: 4096 output chunks of history per session; a subscriber that falls further behind gets a resync snapshot.
        let (events, _) = broadcast::channel(4096);
        Actor {
            id,
            engine: engine::new(cols, rows),
            master,
            writer,
            status,
            events,
            offset: 0,
            last_output: Instant::now(),
            waiters: Vec::new(),
            pid,
        }
    }

    fn run(mut self, rx: mpsc::Receiver<Msg>) {
        loop {
            let mut timeout = self.next_wakeup().saturating_duration_since(Instant::now());
            // Once the app has exited we end when the last handle to the session is dropped (`rm`), and nothing
            // wakes us for that. An idle session slept on, holding the PTY: on Windows its console host and the
            // reader thread, which waits for the console to close.
            // ponytail: a 200 ms poll after exit; a message from Session's Drop if that ever matters.
            if self.status.borrow().exited {
                timeout = timeout.min(Duration::from_millis(200));
            }
            let msg = match rx.recv_timeout(timeout) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
            let mut changed = false;
            let mut pending = msg;
            // coalesce bursts: handle everything already queued before publishing a revision
            for _ in 0..256 {
                match pending.take() {
                    Some(Msg::Output(data)) => {
                        changed |= self.output(&data);
                    }
                    Some(Msg::Exited(code, sig)) => {
                        changed = true;
                        self.status.send_modify(|s| {
                            s.exited = true;
                            s.exit_code = code;
                        });
                        let _ =
                            self.events.send(Event::Exited { session: self.id.clone(), exit_code: code, signal: sig });
                    }
                    Some(Msg::Call(c)) => {
                        // calls observe the latest state: publish pending output first
                        if changed {
                            self.publish();
                            changed = false;
                        }
                        self.handle(c);
                    }
                    None => {}
                }
                match rx.try_recv() {
                    Ok(m) => pending = Some(m),
                    Err(_) => break,
                }
            }
            if changed {
                self.publish();
            }
            self.check_waiters();
            if self.status.borrow().exited && self.status.is_closed() {
                return;
            }
        }
    }

    fn output(&mut self, data: &[u8]) -> bool {
        self.engine.feed(data);
        let replies = self.engine.take_replies();
        if !replies.is_empty() {
            let _ = self.writer.write_all(&replies);
            let _ = self.writer.flush();
        }
        let _ = self.events.send(Event::Output { session: self.id.clone(), offset: self.offset, data: b64(data) });
        self.offset += data.len() as u64;
        self.last_output = Instant::now();
        true
    }

    /// Bump the revision if anything visible changed.
    fn publish(&mut self) {
        if self.engine.take_dirty() {
            self.status.send_modify(|s| s.revision += 1);
        }
    }

    fn revision(&self) -> u64 {
        self.status.borrow().revision
    }

    fn snapshot(&mut self, format: Format) -> Snapshot {
        let (cols, rows) = self.engine.size();
        let st = self.status.borrow().clone();
        Snapshot {
            revision: st.revision,
            offset: self.offset,
            cols,
            rows,
            cursor: self.engine.cursor(),
            modes: self.engine.modes(),
            title: self.engine.title(),
            text: matches!(format, Format::Text | Format::Both).then(|| self.engine.text()),
            vt: matches!(format, Format::Vt | Format::Both).then(|| self.engine.vt()),
            exited: st.exited,
        }
    }

    fn grid(&mut self) -> view::Grid {
        let mut g = self.engine.grid();
        let c = self.engine.cursor();
        g.cursor = c.visible.then_some((c.row, c.col));
        g
    }

    fn observe(&mut self, spans: bool, history: Option<u32>) -> Observed {
        let g = self.grid();
        let elements = view::elements(&g);
        let raws = elements.iter().map(|e| g.rows[e.row as usize].span(e.col, e.width)).collect();
        let st = self.status.borrow().clone();
        let ins = self.inspect();
        let obs = p::Observation {
            session: self.id.clone(),
            revision: st.revision,
            cols: g.cols,
            rows: g.rows.len() as u16,
            cursor: self.engine.cursor(),
            cursor_style: g.cursor_style.map(String::from),
            modes: self.engine.modes(),
            title: self.engine.title(),
            exited: st.exited,
            engine: self.engine.name().into(),
            hidden_input: ins.echo.zip(ins.canonical).map(|(echo, canon)| !echo && canon),
            cursor_word: g.cursor.and_then(|(r, c)| view::word_at(&g, r, c)),
            text: Some(g.rows.iter().map(view::Row::text).collect()),
            elements,
            spans: spans.then(|| view::spans(&g)),
            history: history.map(|n| self.engine.history(n.min(10_000) as usize)),
            ..Default::default()
        };
        (obs, raws)
    }

    /// Check a target against the current screen; its position on success. Never retargets: a moved or
    /// changed target is `stale`, with where its text is now.
    fn resolve(&mut self, t: &Guard) -> Result<(u16, u16), ErrorBody> {
        let g = self.grid();
        let at = |text: &str| -> Vec<serde_json::Value> {
            let re = Regex::new(&regex::escape(text.trim())).expect("escaped");
            view::find(&g, &re).iter().take(20).map(|e| serde_json::json!({"row": e.row, "col": e.col})).collect()
        };
        match t {
            Guard::Span { row, col, width, text, bg } => {
                if view::check_span(&g, *row, *col, *width, text, bg.as_deref()) {
                    return Ok((*row, *col));
                }
                let w = width.unwrap_or(text.chars().count() as u16);
                let found = g.rows.get(*row as usize).map(|r| r.span(*col, w)).unwrap_or_default();
                let message = if view::check_span(&g, *row, *col, *width, text, None) {
                    format!("target style changed: {text:?} at row {row} col {col} no longer has background {bg:?}")
                } else {
                    format!("target changed: expected {text:?} at row {row} col {col}, found {found:?}")
                };
                Err(ErrorBody {
                    code: code::STALE.into(),
                    message,
                    data: serde_json::json!({ "revision": self.revision(), "found": found, "text_now_at": at(text) }),
                })
            }
            Guard::Text { find, nth } => {
                let m = view::find(&g, &Regex::new(&regex::escape(find)).expect("escaped"));
                match (m.len(), nth) {
                    (0, _) => Err(err(code::NOT_FOUND, format!("{find:?} is not on the screen"))),
                    (_, Some(n)) => m
                        .get(*n)
                        .map(|e| (e.row, e.col))
                        .ok_or_else(|| err(code::NOT_FOUND, format!("{find:?} appears only {} times", m.len()))),
                    (1, None) => Ok((m[0].row, m[0].col)),
                    (n, None) => Err(ErrorBody {
                        code: code::AMBIGUOUS.into(),
                        message: format!("{find:?} appears {n} times; pass nth or a ref"),
                        data: serde_json::json!({ "matches": at(find) }),
                    }),
                }
            }
        }
    }

    fn may_write(&self, client: u64) -> Result<(), ErrorBody> {
        let st = self.status.borrow();
        if st.exited {
            return Err(err(code::EXITED, "the application has exited"));
        }
        match st.controller {
            Some(c) if c != client => Err(ErrorBody {
                code: code::NOT_CONTROLLER.into(),
                message: format!("client {c} holds input control"),
                data: serde_json::json!({ "controller": c }),
            }),
            _ => Ok(()),
        }
    }

    fn guard(&self, client: u64, expect_revision: Option<u64>) -> Result<(), ErrorBody> {
        self.may_write(client)?;
        let rev = self.revision();
        match expect_revision {
            Some(r) if r != rev => Err(ErrorBody {
                code: code::STALE.into(),
                message: format!("screen changed: expected revision {r}, now {rev}"),
                data: serde_json::json!({ "revision": rev }),
            }),
            _ => Ok(()),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<p::InputResult, ErrorBody> {
        // simplification: blocking write from the actor; a child that never reads stalls this session only once the
        // kernel buffer (~4 KiB+) fills. Move to a writer thread with a byte budget if that bites.
        self.writer
            .write_all(bytes)
            .and_then(|_| self.writer.flush())
            .map_err(|e| err(code::EXITED, format!("write: {e}")))?;
        Ok(p::InputResult { revision: self.revision(), written: bytes.len() })
    }

    fn encode(&mut self, payload: Payload) -> Result<Vec<u8>, ErrorBody> {
        Ok(match payload {
            Payload::Bytes(b) => b,
            Payload::Text(t) => t.into_bytes(),
            Payload::Paste(t) => keys::paste(&t, self.engine.modes().bracketed_paste),
            Payload::Keys(ks) => {
                let mut out = Vec::new();
                for k in ks {
                    let spec = keys::parse(&k).map_err(|e| err(code::BAD_REQUEST, e))?;
                    out.extend(self.engine.encode_key(&spec));
                }
                out
            }
        })
    }

    fn handle(&mut self, call: Call) {
        match call {
            Call::Snapshot(f, r) => {
                let _ = r.send(Ok(self.snapshot(f)));
            }
            Call::Attach(r) => {
                let snap = self.snapshot(Format::Both);
                let _ = r.send(Ok((snap, self.events.subscribe())));
            }
            Call::Observe { spans, history, reply } => {
                let _ = reply.send(Ok(self.observe(spans, history)));
            }
            Call::Find(re, reply) => {
                let g = self.grid();
                let found = match re {
                    Some(re) => view::find(&g, &re),
                    None => view::elements(&g).into_iter().filter(|e| e.kind == "highlight").collect(),
                };
                let found =
                    found.into_iter().map(|e| (g.rows[e.row as usize].span(e.col, e.width), e)).map(|(r, e)| (e, r));
                let _ = reply.send(Ok((self.revision(), found.collect())));
            }
            Call::Input { client, payload, expect_revision, target, reply } => {
                let res = self
                    .guard(client, expect_revision)
                    .and_then(|_| target.map(|t| self.resolve(&t)).transpose())
                    .and_then(|_| self.encode(payload))
                    .and_then(|b| self.write(&b));
                let _ = reply.send(res);
            }
            Call::Mouse { client, mut spec, at_target, expect_revision, target, reply } => {
                let res = self
                    .guard(client, expect_revision)
                    .and_then(|_| target.map(|t| self.resolve(&t)).transpose())
                    .and_then(|pos| {
                        if let (true, Some((row, col))) = (at_target, pos) {
                            (spec.row, spec.col) = (row, col);
                        }
                        if spec.action != p::MouseAction::Click {
                            return self.engine.encode_mouse(&spec).map_err(|e| err(code::UNSUPPORTED, e));
                        }
                        spec.action = p::MouseAction::Press;
                        let mut b = self.engine.encode_mouse(&spec).map_err(|e| err(code::UNSUPPORTED, e))?;
                        spec.action = p::MouseAction::Release;
                        b.extend(self.engine.encode_mouse(&spec).map_err(|e| err(code::UNSUPPORTED, e))?);
                        Ok(b)
                    })
                    .and_then(|b| self.write(&b));
                let _ = reply.send(res);
            }
            Call::Resize { client, cols, rows, reply } => {
                let res = self.may_write(client).and_then(|_| {
                    let (cols, rows) = (cols.clamp(2, 1000), rows.clamp(2, 1000));
                    self.master
                        .resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
                        .map_err(|e| err(code::INTERNAL, e.to_string()))?;
                    self.engine.resize(cols, rows);
                    self.status.send_modify(|s| {
                        s.cols = cols;
                        s.rows = rows;
                    });
                    let _ = self.events.send(Event::Resized { session: self.id.clone(), cols, rows });
                    self.publish();
                    Ok(())
                });
                let _ = reply.send(res);
            }
            Call::Control { client, acquire, force, reply } => {
                let cur = self.status.borrow().controller;
                let res = if acquire {
                    match cur {
                        Some(c) if c != client && !force => {
                            let _ = self.events.send(Event::ControlRequested { session: self.id.clone(), by: client });
                            Err(ErrorBody {
                                code: code::CONTROLLED.into(),
                                message: format!("client {c} holds input control; ask them to release it"),
                                data: serde_json::json!({ "controller": c }),
                            })
                        }
                        _ => Ok(Some(client)),
                    }
                } else if cur == Some(client) || force {
                    Ok(None)
                } else {
                    Ok(cur)
                };
                if let Ok(new) = res
                    && new != cur
                {
                    self.set_controller(new);
                }
                let _ = reply.send(res.map(|controller| p::ControlResult { controller }));
            }
            Call::ClientGone(client) => {
                if self.status.borrow().controller == Some(client) {
                    self.set_controller(None);
                }
            }
            Call::Wait { conds, timeout, reply } => {
                let mut compiled = Vec::new();
                for c in conds {
                    if c.logical == Some(true) && c.regex.is_none() {
                        let _ = reply.send(Err(err(code::BAD_REQUEST, "logical applies to regex only")));
                        return;
                    }
                    let re = match &c.regex {
                        Some(r) => match Regex::new(r) {
                            Ok(re) => Some(re),
                            Err(e) => {
                                let _ = reply.send(Err(err(code::BAD_REQUEST, format!("regex: {e}"))));
                                return;
                            }
                        },
                        None => None,
                    };
                    compiled.push((c, re));
                }
                if compiled.is_empty() {
                    let _ = reply.send(Err(err(code::BAD_REQUEST, "wait needs at least one condition")));
                    return;
                }
                let now = Instant::now();
                self.waiters.push(Waiter { conds: compiled, start: now, deadline: now + timeout, reply });
                self.check_waiters();
            }
            Call::Signal(sig, reply) => {
                let res = match self.pid {
                    Some(pid) if !self.status.borrow().exited => {
                        kill_pid(pid, sig).map_err(|e| err(code::INTERNAL, e.to_string()))
                    }
                    _ => Err(err(code::EXITED, "the application has exited")),
                };
                let _ = reply.send(res);
            }
            Call::Inspect(reply) => {
                let _ = reply.send(Ok(self.inspect()));
            }
        }
    }

    fn set_controller(&mut self, c: Option<u64>) {
        self.status.send_modify(|s| s.controller = c);
        let _ = self.events.send(Event::Control { session: self.id.clone(), controller: c });
    }

    fn next_wakeup(&self) -> Instant {
        let mut t = Instant::now() + Duration::from_secs(3600);
        for w in &self.waiters {
            t = t.min(w.deadline);
            for (c, _) in &w.conds {
                if let Some(q) = c.quiet_ms {
                    t = t.min(self.last_output + Duration::from_millis(q));
                }
            }
        }
        t
    }

    fn check_waiters(&mut self) {
        if self.waiters.is_empty() {
            return;
        }
        let needs_text = self
            .waiters
            .iter()
            .any(|w| w.conds.iter().any(|(c, _)| c.text.is_some() || c.regex.is_some() || c.gone.is_some()));
        let (screen, lines) = if needs_text {
            let rows = self.engine.text();
            // text/gone also match a logical line the terminal soft-wrapped over several rows. simplification: a
            // wrapped row's trailing spaces are trimmed, so text spanning "word |wrap" loses that space.
            let mut lines = String::new();
            for (r, w) in rows.iter().zip(self.engine.wrapped()) {
                lines.push_str(r);
                if !w {
                    lines.push('\n');
                }
            }
            (rows.join("\n"), lines)
        } else {
            Default::default()
        };
        let (rev, exited) = {
            let s = self.status.borrow();
            (s.revision, s.exited)
        };
        let now = Instant::now();
        let quiet = now.duration_since(self.last_output);
        let waiters = std::mem::take(&mut self.waiters);
        for w in waiters {
            let hit = w.conds.iter().position(|(c, re)| {
                c.text.as_ref().is_some_and(|t| screen.contains(t.as_str()) || lines.contains(t.as_str()))
                    || re.as_ref().is_some_and(|re| re.is_match(if c.logical == Some(true) { &lines } else { &screen }))
                    || c.gone.as_ref().is_some_and(|t| !screen.contains(t.as_str()) && !lines.contains(t.as_str()))
                    || c.revision_gt.is_some_and(|r| rev > r)
                    || c.quiet_ms.is_some_and(|q| quiet >= Duration::from_millis(q))
                    || (c.exit == Some(true) && exited)
            });
            let elapsed_ms = now.duration_since(w.start).as_millis() as u64;
            if let Some(matched) = hit {
                let _ = w.reply.send(Ok(p::WaitResult { matched, revision: rev, elapsed_ms }));
            } else if now >= w.deadline {
                let _ = w.reply.send(Err(ErrorBody {
                    code: code::TIMEOUT.into(),
                    message: format!("no condition held after {elapsed_ms} ms"),
                    data: serde_json::json!({ "revision": rev, "quiet_ms": quiet.as_millis() as u64, "exited": exited }),
                }));
            } else if exited && !w.conds.iter().any(|(c, _)| c.exit == Some(true)) {
                let _ = w.reply.send(Err(err(code::EXITED, "the application exited before any condition held")));
            } else {
                self.waiters.push(w);
            }
        }
    }

    /// Experimental: kernel hints only (research/experiments/e3-input-wait). Never treat as certainty.
    fn inspect(&self) -> p::Inspect {
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut out = p::Inspect { quiet_ms: self.last_output.elapsed().as_millis() as u64, ..Default::default() };
        #[cfg(unix)]
        if let Some(fd) = self.master.as_raw_fd() {
            // SAFETY: fd is our live PTY master; tcgetpgrp/tcgetattr only read.
            let pgrp = unsafe { libc::tcgetpgrp(fd) };
            if pgrp > 0 {
                out.foreground_pid = Some(pgrp);
                out.foreground_command =
                    std::fs::read_to_string(format!("/proc/{pgrp}/comm")).ok().map(|s| s.trim().to_string());
            }
            let mut t: libc::termios = unsafe { std::mem::zeroed() };
            if unsafe { libc::tcgetattr(fd, &mut t) } == 0 {
                out.echo = Some(t.c_lflag & libc::ECHO != 0);
                out.canonical = Some(t.c_lflag & libc::ICANON != 0);
            }
        }
        out
    }
}

/// Send `sig` to the child we spawned.
#[cfg(unix)]
pub fn kill_pid(pid: u32, sig: i32) -> std::io::Result<()> {
    // SAFETY: plain kill(2).
    match unsafe { libc::kill(pid as i32, sig) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Windows has no signals: every accepted signal terminates the process.
#[cfg(windows)]
pub fn kill_pid(pid: u32, _sig: i32) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: the handle is checked, used once and closed.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let ok = TerminateProcess(h, 1);
        CloseHandle(h);
        if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
    }
}

/// Windows: only TERM and KILL, both meaning "terminate".
#[cfg(windows)]
pub fn signal_number(name: Option<&str>) -> Result<i32, ErrorBody> {
    match name.unwrap_or("TERM").trim_start_matches("SIG").to_ascii_uppercase().as_str() {
        "TERM" | "KILL" | "HUP" => Ok(15),
        other => Err(err(code::UNSUPPORTED, format!("signal {other} does not exist on Windows; use TERM or KILL"))),
    }
}

#[cfg(unix)]
pub fn signal_number(name: Option<&str>) -> Result<i32, ErrorBody> {
    Ok(match name.unwrap_or("TERM").trim_start_matches("SIG").to_ascii_uppercase().as_str() {
        "TERM" => libc::SIGTERM,
        "KILL" => libc::SIGKILL,
        "HUP" => libc::SIGHUP,
        "INT" => libc::SIGINT,
        "QUIT" => libc::SIGQUIT,
        "TSTP" => libc::SIGTSTP,
        "CONT" => libc::SIGCONT,
        "USR1" => libc::SIGUSR1,
        "USR2" => libc::SIGUSR2,
        "WINCH" => libc::SIGWINCH,
        other => return Err(err(code::BAD_REQUEST, format!("unknown signal {other}"))),
    })
}

fn default_shell() -> String {
    #[cfg(windows)]
    return std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
    #[cfg(not(windows))]
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
}
