// SPDX-License-Identifier: Apache-2.0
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
    /// A text target matched more than once; `data.matches` lists them.
    pub const AMBIGUOUS: &str = "ambiguous";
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
    /// What this connection may do. Absent from hosts older than 0.1 (treat as full access).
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
    /// Reject with `stale` unless this span still shows what it showed (region guard: the rest of the
    /// screen may change).
    #[serde(default)]
    pub target: Option<Target>,
}

/// What an action is aimed at, checked atomically with the write.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Target {
    /// A ref from this connection's last `observe` / `find` of the session, e.g. `"@3"`. Checked against
    /// the text (and, for highlights, the background) it had then.
    Ref(String),
    /// An explicit span: `text` must start at `row`,`col`. `bg`: also require this background
    /// (`Element::bg`).
    Span {
        row: u16,
        col: u16,
        text: String,
        /// With `width`: the cells [col, col+width) must read exactly `text`.
        #[serde(default)]
        width: Option<u16>,
        #[serde(default)]
        bg: Option<String>,
    },
    /// Live locator: resolved at action time. Exactly one occurrence must be visible, or `nth` picks one
    /// (0-based, reading order); otherwise `not_found` / `ambiguous`.
    Text {
        find: String,
        #[serde(default)]
        nth: Option<usize>,
    },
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
    /// Press and release in one write.
    Click,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseParams {
    pub session: String,
    pub action: MouseAction,
    /// left | middle | right | wheel_up | wheel_down | none
    #[serde(default)]
    pub button: Option<String>,
    /// Required unless `target` is set (then the target's first cell is used).
    #[serde(default)]
    pub row: Option<u16>,
    #[serde(default)]
    pub col: Option<u16>,
    #[serde(default)]
    pub mods: Vec<String>,
    #[serde(default)]
    pub expect_revision: Option<u64>,
    #[serde(default)]
    pub target: Option<Target>,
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
    /// With `regex` only: match logical lines instead, rows the terminal soft-wrapped joined without `\n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical: Option<bool>,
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

// ---------- observation ----------

fn is_false(b: &bool) -> bool {
    !*b
}

/// Cell style. Colours: palette index as a decimal string (`"4"`), or `"#rrggbb"`; absent = default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Style {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dim: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// single | double | curly | dotted | dashed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline_color: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub overline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub inverse: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub invisible: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub blink: bool,
    /// OSC 8 hyperlink URI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Physical styled text: `styles[0]` is the default style; each row is a list of
/// `[col, style index, text]` runs covering the row up to its last non-blank cell.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Spans {
    pub styles: Vec<Style>,
    pub rows: Vec<Vec<(u16, usize, String)>>,
}

/// Something located on the screen. `evidence` says how much to trust `kind`:
/// `physical` (cells as they are), `derived` (deterministic from cells: same-background blocks, box
/// glyph geometry), `heuristic` (a text pattern that usually means this), `app` (the application said
/// so: OSC 133, OSC 8). A `highlight` means "background differs from its surroundings", never
/// "selected item" as a fact.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Element {
    /// `@N`, valid for this connection and session until it no longer matches the screen.
    #[serde(rename = "ref")]
    pub id: String,
    /// highlight | region | bar | box | key | checkbox | radio | prompt | link | match
    pub kind: String,
    pub row: u16,
    pub col: u16,
    /// In cells.
    pub width: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    /// Visible text (box: its title; key: its label).
    pub text: String,
    pub evidence: String,
    /// Effective background (inverse resolved), for highlights; also usable in a `Target::Span`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ObserveParams {
    pub session: String,
    /// Only rows that changed since this connection's previous `observe` of the session.
    #[serde(default)]
    pub since_last: bool,
    /// Include physical styled runs.
    #[serde(default)]
    pub spans: bool,
    /// Include up to this many scrollback lines above the screen.
    #[serde(default)]
    pub history: Option<u32>,
    /// Also return the observation as compact text (`view`), the form meant for language models.
    #[serde(default)]
    pub render: bool,
    /// How much `view` shows: `brief` (rows only), `normal` (rows and elements) or `full` (also every
    /// styled run). Default: `brief` for a plain command line with no elements, else `normal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Limit `view` to rows `[top, bottom]` (inclusive) and the elements that touch them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<[u16; 2]>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RowChange {
    pub row: u16,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Observation {
    pub session: String,
    pub revision: u64,
    pub cols: u16,
    pub rows: u16,
    pub cursor: Cursor,
    /// block | bar | underline | block_hollow, when the engine reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_style: Option<String>,
    pub modes: Modes,
    pub title: String,
    pub exited: bool,
    pub engine: String,
    /// Kernel: the PTY has echo off in canonical mode (typical of a password prompt). Absent: unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden_input: Option<bool>,
    /// The non-blank run of cells under a visible cursor, for apps whose selection is the cursor (w3m,
    /// less, editors). Physical: the cells, not a claim about what they mean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_word: Option<String>,
    /// Every row (absent in a `since_last` reply that has a base).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Vec<String>>,
    /// `since_last`: the revision compared against, and the rows that differ from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<RowChange>>,
    pub elements: Vec<Element>,
    /// Refs from the previous observation of this session that no longer match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans: Option<Spans>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
}

/// `find`: exactly one of `text` (substring), `regex`, `highlighted` (every highlight element).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FindParams {
    pub session: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub regex: Option<String>,
    #[serde(default)]
    pub highlighted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FindResult {
    pub revision: u64,
    /// Matches in reading order, each with a ref usable as a `target`.
    pub matches: Vec<Element>,
    /// More than one match.
    pub ambiguous: bool,
}

/// Experimental (`experimental.inspect`): kernel-level hints. Never certainty (research/experiments/e3-input-wait).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Inspect {
    pub foreground_pid: Option<i32>,
    pub foreground_command: Option<String>,
    pub echo: Option<bool>,
    pub canonical: Option<bool>,
    pub quiet_ms: u64,
}

// ---- application operations (`app.*`), navigation (`select`), demonstrations (`record.*`) ----

/// `app.list`. With `session`, `matches` says which profiles identify that session's program.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppListParams {
    #[serde(default)]
    pub session: Option<String>,
}

/// `app.describe`: a profile's operations, with availability in the session's current state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppDescribeParams {
    pub app: String,
    #[serde(default)]
    pub session: Option<String>,
    /// Use the untrusted candidate profile (taught or imported, not yet trusted by the user).
    #[serde(default)]
    pub candidate: bool,
}

/// `app.run`: execute one operation of a profile against a session.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppRunParams {
    pub session: String,
    pub app: String,
    pub op: String,
    #[serde(default)]
    pub args: serde_json::Map<String, Value>,
    /// Required for operations whose effect is `destructive` or `authorize`: the caller's explicit approval of
    /// this one call. Never inferred.
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub candidate: bool,
    /// Run even though the session's program is not one the profile names, or could not be identified. The
    /// result's `compatibility` then says so.
    #[serde(default)]
    pub assume_compatible: bool,
    /// Minimum verification (`delivered`, `observed`, `state`, `external`): a run that ends with weaker
    /// evidence is reported as failed (`unverified`), with what it did reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require: Option<String>,
}

/// What happened, step by step. A failed operation is a result with `ok: false`, not a protocol error, so
/// the caller always learns how far it got.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct OpResult {
    pub app: String,
    pub op: String,
    pub ok: bool,
    /// Strongest evidence obtained: `none` (nothing sent), `delivered` (input reached the app), `observed` (an
    /// expected change followed the input), `state` (the declared end state was checked), `external` (an
    /// independent check outside the terminal passed).
    pub verification: String,
    pub steps: Vec<StepReport>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub returns: serde_json::Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<OpError>,
    /// Profile states that hold at the end.
    pub states: Vec<String>,
    /// How the session was matched to the profile: an identified variant, the program name only, or
    /// assumed by the caller.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub compatibility: String,
    pub revision: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StepReport {
    pub step: usize,
    pub action: String,
    pub detail: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct OpError {
    /// Index into `steps` of the failing step; absent for a precondition failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    /// precondition | bad_args | timeout | expectation | not_found | ambiguous | no_progress | refused | ...
    pub code: String,
    pub message: String,
    /// Input already reached the application before the failure: the outcome is uncertain, and repeating the
    /// operation may repeat its effect. Atermon never retries on its own.
    pub delivered: bool,
    /// What a caller can safely do next (`app.run` failures). Advice only; never done automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// `select`: move the application's own highlight onto a visible item with its navigation keys, observing
/// each step. Never confirms (no Enter).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SelectParams {
    pub session: String,
    /// Text of the item to reach.
    pub target: String,
    #[serde(default)]
    pub nth: Option<usize>,
    /// Only inside the box (panel) whose title contains this text.
    #[serde(default)]
    pub within: Option<String>,
    /// Keys that move forward and back (default `down`/`up`; `right`/`left` when the target is on the
    /// highlight's row).
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub prev: Option<String>,
    /// Upper bound on keys sent (default 40, at most 200).
    #[serde(default)]
    pub max_keys: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SelectResult {
    pub ok: bool,
    pub keys_sent: u32,
    /// The highlight on the target, when reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Element>,
    /// `observed` when the highlight was seen moving in response to the keys sent; otherwise the
    /// highlight's own evidence level.
    pub evidence: String,
    /// What was learned about the keys: e.g. `down: highlight moves down`.
    pub observed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<OpError>,
    pub revision: u64,
}

/// `record.start`: record every client's input to a session (with the screens it was sent on) until
/// `record.stop`. Local user only. Recordings live in the daemon's memory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RecordStopParams {
    pub session: String,
    /// Compile the demonstration into this candidate operation (with earlier demonstrations of it).
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub op: Option<String>,
    /// Parameter values used in this demonstration, e.g. `{"text": "hello"}`: where they occur in typed
    /// text they become `{text}`.
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub effect: Option<String>,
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
