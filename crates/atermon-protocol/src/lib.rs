//! Atermon protocol v0 (`atermon/0`): message types shared by the host and every client.
//!
//! Wire format (see `spec/protocol.md`): one JSON object per line on a local socket,
//! one JSON object per text frame on a WebSocket. Three kinds of messages:
//! requests `{"id", "method", "params"}`, responses `{"id", "result"}` / `{"id", "error"}`,
//! and events `{"event", "session", ...}`.
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub mod client;

pub const PROTOCOL: &str = "atermon/0";

/// Error codes returned in `error.code`.
pub mod code {
    pub const BAD_REQUEST: &str = "bad_request";
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const NOT_FOUND: &str = "not_found";
    pub const NOT_CONTROLLER: &str = "not_controller";
    pub const CONTROLLED: &str = "controlled";
    pub const STALE: &str = "stale";
    pub const EXITED: &str = "exited";
    pub const TIMEOUT: &str = "timeout";
    pub const UNSUPPORTED: &str = "unsupported";
    pub const INTERNAL: &str = "internal";
    /// A resource limit was reached (sessions, connections, pending waits).
    pub const LIMIT: &str = "limit";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// Any message from host to client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ServerMessage {
    Response {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<ErrorBody>,
    },
    Event(Event),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Raw PTY output (base64) at stream offset `offset` (bytes before this chunk).
    Output {
        session: String,
        offset: u64,
        data: String,
    },
    /// Visible state changed; coalesced, so revisions may be skipped.
    Changed {
        session: String,
        revision: u64,
    },
    /// The subscriber fell behind or attached late: replace your state with this snapshot.
    Resync {
        session: String,
        snapshot: Snapshot,
    },
    Control {
        session: String,
        controller: Option<u64>,
    },
    /// Someone asked for control while `controller` holds it.
    ControlRequested {
        session: String,
        by: u64,
    },
    Resized {
        session: String,
        cols: u16,
        rows: u16,
    },
    Exited {
        session: String,
        exit_code: Option<i32>,
        signal: Option<String>,
    },
}

// ---------- method params / results ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Hello {
    #[serde(default)]
    pub client: Option<String>,
    /// Required on network transports.
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloResult {
    pub protocol: String,
    pub server: String,
    pub client_id: u64,
    pub capabilities: Vec<String>,
    /// What this connection may do. Absent from pre-R2 hosts (treat as full access).
    #[serde(default)]
    pub scope: Option<Scope>,
}

/// Authorization of one connection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Scope {
    /// `None`: every session (and `session.create`). `Some(id)`: only this session.
    pub session: Option<String>,
    /// May send input, mouse, resize and take control.
    pub write: bool,
    /// Local owner: `web.*`, `share.*`, `daemon.shutdown`.
    pub admin: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateParams {
    pub argv: Vec<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub cols: Option<u16>,
    #[serde(default)]
    pub rows: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub argv: Vec<String>,
    pub pid: Option<u32>,
    pub cols: u16,
    pub rows: u16,
    pub revision: u64,
    pub controller: Option<u64>,
    pub clients: usize,
    pub exited: bool,
    pub exit_code: Option<i32>,
    pub created_unix_ms: u64,
}

/// `session` accepts an id or a unique name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRef {
    pub session: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KillParams {
    pub session: String,
    /// TERM (default), KILL, HUP, INT, QUIT.
    #[serde(default)]
    pub signal: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResizeParams {
    pub session: String,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Text,
    Vt,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotParams {
    pub session: String,
    #[serde(default)]
    pub format: Format,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Cursor {
    pub row: u16,
    pub col: u16,
    pub visible: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Modes {
    pub alt_screen: bool,
    pub bracketed_paste: bool,
    pub mouse_tracking: bool,
    pub app_cursor: bool,
}

/// Authoritative screen state at `revision`. `offset` = PTY output bytes consumed so far;
/// `output` events with `offset >= snapshot.offset` follow it without gaps.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub revision: u64,
    pub offset: u64,
    pub cols: u16,
    pub rows: u16,
    pub cursor: Cursor,
    pub modes: Modes,
    pub title: String,
    /// One string per visible row, trailing blanks trimmed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Vec<String>>,
    /// VT sequence that recreates the screen on a blank terminal of the same size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vt: Option<String>,
    pub exited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachParams {
    pub session: String,
    /// Stream raw output (renderers). Default true.
    #[serde(default = "yes")]
    pub output: bool,
    /// Coalesced `changed` events (state observers). Default false.
    #[serde(default)]
    pub changes: bool,
    /// Remove terminal queries (DA, CPR, OSC 10/11 `?`, XTVERSION, DECRQM, ...) from streamed output.
    /// Renderer clients (a local terminal, xterm.js) set this so they don't answer queries the host
    /// already answered. Default false: recorders get the exact bytes.
    #[serde(default)]
    pub strip_queries: bool,
}
fn yes() -> bool {
    true
}

/// One input operation. Exactly one payload field must be set.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InputParams {
    pub session: String,
    /// Literal text, typed as-is (no newline added).
    #[serde(default)]
    pub text: Option<String>,
    /// Named keys, encoded by the host for the app's current keyboard mode:
    /// `enter`, `tab`, `esc`, `up`, `f5`, `ctrl+c`, `alt+x`, `shift+tab`, `a`, ...
    #[serde(default)]
    pub keys: Option<Vec<String>>,
    /// Pasted text: bracketed when the app enabled bracketed paste.
    #[serde(default)]
    pub paste: Option<String>,
    /// Raw bytes, base64 (escape hatch; what renderers forward).
    #[serde(default)]
    pub bytes: Option<String>,
    /// Reject with `stale` unless the screen is still at this revision.
    #[serde(default)]
    pub expect_revision: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InputResult {
    /// Revision the input was accepted at.
    pub revision: u64,
    /// Bytes written to the PTY.
    pub written: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MouseAction {
    Press,
    Release,
    Move,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseParams {
    pub session: String,
    pub action: MouseAction,
    /// left | middle | right | wheel_up | wheel_down | none
    #[serde(default)]
    pub button: Option<String>,
    pub row: u16,
    pub col: u16,
    #[serde(default)]
    pub mods: Vec<String>,
    #[serde(default)]
    pub expect_revision: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlParams {
    pub session: String,
    /// Take control even if another client holds it.
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ControlResult {
    pub controller: Option<u64>,
}

/// A wait condition. Exactly one field set.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Condition {
    /// Visible screen contains this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Visible screen (rows joined by `\n`) matches this regex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    /// Visible screen no longer contains this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
    /// Revision moved past this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_gt: Option<u64>,
    /// No PTY output for this many milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_ms: Option<u64>,
    /// The process exited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaitParams {
    pub session: String,
    /// Fires when any condition holds.
    pub any: Vec<Condition>,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
}
fn default_timeout() -> u64 {
    10_000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WaitResult {
    /// Index into `any` of the condition that fired.
    pub matched: usize,
    pub revision: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WebParams {
    /// Listen address (default 127.0.0.1:7681). Non-loopback requires `allow_remote`.
    #[serde(default)]
    pub addr: Option<String>,
    /// Permit a non-loopback listener (plain HTTP: only on a trusted network such as a tailnet).
    #[serde(default)]
    pub allow_remote: bool,
    /// Extra `Host` names accepted, for a TLS reverse proxy (tailscale serve, caddy) in front of a
    /// loopback listener.
    #[serde(default)]
    pub allow_hosts: Vec<String>,
    /// Base URL to print in links, e.g. `https://box.tailnet.ts.net` (its host is allowed too).
    #[serde(default)]
    pub public_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebResult {
    /// Full-access URL (base + `#token=`).
    pub url: String,
    /// Base URL, without credentials.
    #[serde(default)]
    pub base: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareParams {
    pub session: String,
    /// Allow input and control. Default: view only.
    #[serde(default)]
    pub write: bool,
    /// Expire after this many seconds.
    #[serde(default)]
    pub ttl_s: Option<u64>,
}

/// A session-scoped credential. Revoked explicitly, on expiry, or when its session is removed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShareInfo {
    pub id: String,
    pub session: String,
    pub write: bool,
    pub expires_unix_ms: Option<u64>,
    pub token: String,
    /// Browser link, if the web listener is running.
    pub url: Option<String>,
}

/// `share.revoke`: by share `id`, or every share of `session`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RevokeParams {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
}

/// Experimental (`experimental.inspect`): kernel-level hints. Never certainty; see R0 E3.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Inspect {
    pub foreground_pid: Option<i32>,
    pub foreground_command: Option<String>,
    pub echo: Option<bool>,
    pub canonical: Option<bool>,
    pub quiet_ms: u64,
}

pub fn b64(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

pub fn unb64(s: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_shapes() {
        let ev = Event::Changed { session: "s1".into(), revision: 3 };
        assert_eq!(serde_json::to_string(&ev).unwrap(), r#"{"event":"changed","session":"s1","revision":3}"#);
        let r: ServerMessage = serde_json::from_str(r#"{"id":1,"result":{"x":1}}"#).unwrap();
        assert!(matches!(r, ServerMessage::Response { id: 1, result: Some(_), error: None }));
        let e: ServerMessage =
            serde_json::from_str(r#"{"event":"exited","session":"a","exit_code":0,"signal":null}"#).unwrap();
        assert!(matches!(e, ServerMessage::Event(Event::Exited { .. })));
        let a: AttachParams = serde_json::from_str(r#"{"session":"a"}"#).unwrap();
        assert!(a.output && !a.changes);
        assert_eq!(unb64(&b64(b"\x1b[0m")).unwrap(), b"\x1b[0m");
    }
}
