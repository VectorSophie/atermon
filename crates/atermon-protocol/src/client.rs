//! Minimal blocking client over the local Unix socket. Events that arrive while waiting
//! for a response are queued and returned by [`Client::next_event`].
// SPDX-License-Identifier: Apache-2.0

use crate::*;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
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

/// `$ATERMON_SOCKET`, else `$XDG_RUNTIME_DIR/atermon/atermon.sock`, else `/tmp/atermon-$UID/atermon.sock`.
pub fn default_socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ATERMON_SOCKET") {
        return PathBuf::from(p);
    }
    let dir = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d).join("atermon"),
        _ => PathBuf::from(format!("/tmp/atermon-{}", unsafe_getuid())),
    };
    dir.join("atermon.sock")
}

fn unsafe_getuid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    next_id: u64,
    events: VecDeque<Event>,
    pub client_id: u64,
}

impl Client {
    pub fn connect(path: impl AsRef<Path>, name: &str) -> Result<Self> {
        let s = UnixStream::connect(path)?;
        let mut c = Client {
            reader: BufReader::new(s.try_clone()?),
            writer: s,
            next_id: 1,
            events: VecDeque::new(),
            client_id: 0,
        };
        let hello: HelloResult = c.call_as(
            "hello",
            Hello {
                client: Some(name.into()),
                token: None,
            },
        )?;
        c.client_id = hello.client_id;
        Ok(c)
    }

    pub fn call(&mut self, method: &str, params: impl Serialize) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let req = Request {
            id,
            method: method.into(),
            params: serde_json::to_value(params)
                .map_err(|e| ClientError::Protocol(e.to_string()))?,
        };
        let mut line =
            serde_json::to_vec(&req).map_err(|e| ClientError::Protocol(e.to_string()))?;
        line.push(b'\n');
        self.writer.write_all(&line)?;
        loop {
            match self.read_message(None)? {
                ServerMessage::Response {
                    id: rid,
                    result,
                    error,
                } if rid == id => {
                    return match error {
                        Some(e) => Err(ClientError::Server(e)),
                        None => Ok(result.unwrap_or(Value::Null)),
                    };
                }
                ServerMessage::Response { .. } => {} // response to an abandoned request
                ServerMessage::Event(e) => self.events.push_back(e),
            }
        }
    }

    pub fn call_as<T: serde::de::DeserializeOwned>(
        &mut self,
        method: &str,
        params: impl Serialize,
    ) -> Result<T> {
        let v = self.call(method, params)?;
        serde_json::from_value(v).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// Next queued or incoming event; `None` on timeout.
    pub fn next_event(&mut self, timeout: Option<Duration>) -> Result<Option<Event>> {
        if let Some(e) = self.events.pop_front() {
            return Ok(Some(e));
        }
        loop {
            match self.read_message(timeout) {
                Ok(ServerMessage::Event(e)) => return Ok(Some(e)),
                Ok(_) => {}
                Err(ClientError::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn read_message(&mut self, timeout: Option<Duration>) -> Result<ServerMessage> {
        self.reader.get_ref().set_read_timeout(timeout)?;
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(ClientError::Io(std::io::ErrorKind::UnexpectedEof.into()));
        }
        serde_json::from_str(&line).map_err(|e| ClientError::Protocol(format!("{e}: {line}")))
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
        Ok(self
            .call_as::<List>("session.list", serde_json::json!({}))?
            .sessions)
    }
    pub fn snapshot(&mut self, session: &str, format: Format) -> Result<Snapshot> {
        self.call_as(
            "screen.get",
            SnapshotParams {
                session: session.into(),
                format,
            },
        )
    }
    pub fn input(&mut self, p: InputParams) -> Result<InputResult> {
        self.call_as("input", p)
    }
    pub fn text(&mut self, session: &str, text: &str) -> Result<InputResult> {
        self.input(InputParams {
            session: session.into(),
            text: Some(text.into()),
            ..Default::default()
        })
    }
    pub fn keys(&mut self, session: &str, keys: &[&str]) -> Result<InputResult> {
        self.input(InputParams {
            session: session.into(),
            keys: Some(keys.iter().map(|s| s.to_string()).collect()),
            ..Default::default()
        })
    }
    pub fn wait(
        &mut self,
        session: &str,
        any: Vec<Condition>,
        timeout_ms: u64,
    ) -> Result<WaitResult> {
        self.call_as(
            "wait",
            WaitParams {
                session: session.into(),
                any,
                timeout_ms,
            },
        )
    }
    pub fn wait_text(&mut self, session: &str, text: &str, timeout_ms: u64) -> Result<WaitResult> {
        self.wait(
            session,
            vec![Condition {
                text: Some(text.into()),
                ..Default::default()
            }],
            timeout_ms,
        )
    }
}
