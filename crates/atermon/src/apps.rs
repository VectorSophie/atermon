// SPDX-License-Identifier: AGPL-3.0-only
//! Application profiles: what Atermon knows about one application, as an inspectable TOML file.
//!
//! A profile names the app's interface **states** (recognised from the screen) and its **operations**:
//! a closed list of steps (keys, text, waits, reads, navigation, ...) with typed parameters. Nothing in a
//! profile is code: templates substitute parameter values, never expressions. Profiles come from files the
//! user installed; terminal output never becomes a profile, an operation or a parameter.
//!
//! Trust: `<dir>/NAME.toml` is installed (trusted by the user); `<dir>/candidates/NAME.toml` holds taught or
//! imported profiles that only the local user can run until `atermon profile trust` promotes them.
// SPDX-License-Identifier: AGPL-3.0-only

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub const MAX_STEPS: usize = 64;
pub const MAX_REPEAT: u64 = 100;
pub const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub app: AppInfo,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, StateDef>,
    #[serde(default)]
    pub ops: BTreeMap<String, OpDef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppInfo {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// How `atermon NAME start` launches the app (argv, no shell).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    /// Program names (argv[0] file name) that identify a session as this app. Default: `command[0]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<String>,
    /// Programs that `exec` and `check` steps may run (no shell). Shown when the profile is trusted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// Versions and setups the profile was tested with (free text, e.g. "claude 2.1.336, 120x40").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tested_with: Vec<String>,
    /// Where the knowledge came from: "authored", "taught from 2 demonstrations by ...", ...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provenance: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
    /// How to tell this app, and its variants, from look-alikes (vim and nvim look the same on screen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identify: Option<Identify>,
}

/// The session's own program is run again with `args` (no shell, 3 s, owner only) and its output matched
/// against each variant's regex. No match: the profile's operations refuse to run (`incompatible`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Identify {
    #[serde(default = "version_args")]
    pub args: Vec<String>,
    pub variants: BTreeMap<String, String>,
}

fn version_args() -> Vec<String> {
    vec!["--version".into()]
}

/// A literal substring, or `{ regex = "..." }`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Pat {
    Text(String),
    Re { regex: String },
}

/// A state holds when all of `all`, at least one of `any` (if given) and none of `none` match the screen
/// (or the rows `rows`, negative counting from the bottom).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateDef {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub all: Vec<Pat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any: Vec<Pat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub none: Vec<Pat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<[i32; 2]>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Reads the screen only.
    Read,
    /// Moves around the interface; changes nothing the app keeps.
    Navigate,
    /// Enters data without committing it.
    Input,
    /// Changes the app's state (a setting, a buffer).
    Change,
    /// Sends something outside the app (a prompt to a model, a message, a push).
    Submit,
    /// Deletes or overwrites data. Needs `confirm` on every call.
    Destructive,
    /// Grants a permission or approves a request. Needs `confirm` on every call.
    Authorize,
}

impl Effect {
    pub fn needs_confirm(self) -> bool {
        matches!(self, Effect::Destructive | Effect::Authorize)
    }
    pub fn name(self) -> &'static str {
        match self {
            Effect::Read => "read",
            Effect::Navigate => "navigate",
            Effect::Input => "input",
            Effect::Change => "change",
            Effect::Submit => "submit",
            Effect::Destructive => "destructive",
            Effect::Authorize => "authorize",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpDef {
    pub description: String,
    pub effect: Effect,
    /// Typed parameters, in the order positional CLI arguments fill them.
    #[serde(default, with = "ordered", skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<(String, ParamDef)>,
    /// States that must hold before anything is sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// States that must not hold (e.g. an open dialog).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbids: Vec<String>,
    pub steps: Vec<Step>,
    /// Checked after the last step: the operation's declared end state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<Cond>,
    /// candidate | tested | verified (with `evidence`). Informational: trust is the file's location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
    /// `keys` (the interface) or `command` (the app's own CLI). Default: inferred from the steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// Variants of `app.identify` this operation was checked with; others refuse it (`incompatible`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    #[default]
    String,
    Integer,
    Boolean,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamDef {
    #[serde(rename = "type", default)]
    pub kind: ParamType,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// Allowed values (an enum).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_len: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    /// Regex the whole value must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Allow newlines (only where the value is pasted, never typed as keys).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiline: bool,
}

/// A wait or check. Every given field must hold.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cond {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_state: Option<String>,
    /// The screen changed since the previous input of this operation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub change: bool,
    /// Then no output for this many ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exit: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReadSpec {
    /// Rows TOP..=BOTTOM of the screen (negative: from the bottom).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<[i32; 2]>,
    /// Start after the last line matching this regex (exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Stop before the first following line matching this regex (exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Include up to N scrollback lines above the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<usize>,
    /// Include the line that matched `after`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inclusive: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// A program from `app.tools` (exit status 0, and `regex` on its output if given).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exec: Vec<String>,
    /// Or a file, relative to the session's working directory and inside it, read (not executed): it must
    /// exist and match `contains` / `regex`. Up to 1 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Literal text the file must contain (parameter values allowed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
    /// Regex the command's standard output (or the file) must match. Parameter values inside are literal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
}

/// Exactly one action (`keys`, `text`, `paste`, `click`, `select`, `wait`, `expect`, `read`, `exec`,
/// `check`, `op`) plus its modifiers.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste: Option<String>,
    /// Click the visible text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click: Option<String>,
    /// Move the app's highlight onto the visible text with navigation keys (no Enter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Cond>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<Cond>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<ReadSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    /// `keys`: repeat N times, e.g. "{amount}" (at most 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    /// `op`: arguments (templates).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    /// `read`, `exec`: return the text under this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    /// Run the step only if this holds now (no waiting).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Cond>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// `click`, `select`: which match (0-based) when the text occurs more than once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nth: Option<usize>,
    /// `select` only: look only inside the box (panel) whose title contains this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// `select`: navigation keys (default down/up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev: Option<String>,
}

impl Step {
    pub fn action(&self) -> &'static str {
        let s = self;
        [
            (s.keys.is_some(), "keys"),
            (s.text.is_some(), "text"),
            (s.paste.is_some(), "paste"),
            (s.click.is_some(), "click"),
            (s.select.is_some(), "select"),
            (s.wait.is_some(), "wait"),
            (s.expect.is_some(), "expect"),
            (s.read.is_some(), "read"),
            (s.exec.is_some(), "exec"),
            (s.check.is_some(), "check"),
            (s.op.is_some(), "op"),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| n)
        .next()
        .unwrap_or("none")
    }
    fn action_count(&self) -> usize {
        let s = self;
        [
            s.keys.is_some(),
            s.text.is_some(),
            s.paste.is_some(),
            s.click.is_some(),
            s.select.is_some(),
            s.wait.is_some(),
            s.expect.is_some(),
            s.read.is_some(),
            s.exec.is_some(),
            s.check.is_some(),
            s.op.is_some(),
        ]
        .into_iter()
        .filter(|b| *b)
        .count()
    }
    /// Every template string in the step.
    fn templates(&self) -> Vec<&str> {
        let mut t: Vec<&str> = Vec::new();
        t.extend(self.keys.iter().flatten().map(String::as_str));
        t.extend(
            [&self.text, &self.paste, &self.click, &self.select, &self.within, &self.repeat]
                .into_iter()
                .flatten()
                .map(String::as_str),
        );
        t.extend(self.exec.iter().flatten().map(String::as_str));
        t.extend(
            self.check
                .iter()
                .flat_map(|c| c.exec.iter().chain(&c.regex).chain(&c.file).chain(&c.contains))
                .map(String::as_str),
        );
        t.extend(self.args.values().map(String::as_str));
        for c in [&self.wait, &self.expect, &self.when].into_iter().flatten() {
            t.extend([&c.text, &c.gone].into_iter().flatten().map(String::as_str));
        }
        t
    }
    pub fn sends_input(&self) -> bool {
        self.keys.is_some()
            || self.text.is_some()
            || self.paste.is_some()
            || self.click.is_some()
            || self.select.is_some()
    }
}

/// `params` keeps declaration order (positional CLI arguments fill them in that order).
mod ordered {
    use super::*;
    use serde::de::{MapAccess, Visitor};
    use serde::ser::SerializeMap;

    pub fn serialize<S: Serializer, T: Serialize>(v: &[(String, T)], s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(v.len()))?;
        for (k, x) in v {
            m.serialize_entry(k, x)?;
        }
        m.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<(String, T)>, D::Error> {
        struct V<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
            type Value = Vec<(String, T)>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a table of parameters")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut v = Vec::new();
                while let Some((k, x)) = a.next_entry()? {
                    v.push((k, x));
                }
                Ok(v)
            }
        }
        d.deserialize_map(V(std::marker::PhantomData))
    }
}

// ---------------------------------------------------------------- storage

/// `$ATERMON_APPS`, else `$XDG_CONFIG_HOME/atermon/apps` / `~/.config/atermon/apps` / `%APPDATA%\atermon\apps`.
pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("ATERMON_APPS") {
        return d.into();
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.unwrap_or_else(std::env::temp_dir).join("atermon").join("apps")
}

pub fn path(name: &str, candidate: bool) -> PathBuf {
    let d = dir();
    if candidate { d.join("candidates").join(format!("{name}.toml")) } else { d.join(format!("{name}.toml")) }
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && n.as_bytes()[0].is_ascii_alphanumeric()
}

pub fn parse(text: &str) -> Result<Profile, String> {
    let p: Profile = toml::from_str(text).map_err(|e| e.to_string())?;
    p.validate()?;
    Ok(p)
}

pub fn load(name: &str, candidate: bool) -> Result<Profile, String> {
    if !valid_name(name) {
        return Err(format!("invalid app name '{name}'"));
    }
    let f = path(name, candidate);
    let text = std::fs::read_to_string(&f).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound if candidate => format!("no candidate profile '{name}'"),
        std::io::ErrorKind::NotFound => format!("no installed profile '{name}' (see `atermon profile list`)"),
        _ => format!("{}: {e}", f.display()),
    })?;
    let p = parse(&text).map_err(|e| format!("{}: {e}", f.display()))?;
    if p.app.name != name {
        return Err(format!("{}: app.name is '{}', expected '{name}'", f.display(), p.app.name));
    }
    Ok(p)
}

/// Write a profile (owner-only on Unix).
pub fn save(p: &Profile, candidate: bool) -> Result<PathBuf, String> {
    p.validate()?;
    let f = path(&p.app.name, candidate);
    let text = toml::to_string_pretty(p).map_err(|e| e.to_string())?;
    write_private(&f, &text)?;
    Ok(f)
}

pub fn write_private(f: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = f.with_extension("tmp");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut file = o.open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&tmp, f).map_err(|e| format!("{}: {e}", f.display()))
}

/// (name, candidate) for every profile file.
pub fn list() -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (d, cand) in [(dir(), false), (dir().join("candidates"), true)] {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(n) = n.strip_suffix(".toml")
                && valid_name(n)
            {
                out.push((n.to_string(), cand));
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------- validation

fn template_refs(t: &str) -> Result<Vec<String>, String> {
    let mut refs = Vec::new();
    let mut it = t.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '{' if it.peek().map(|x| x.1) == Some('{') => {
                it.next();
            }
            '{' => {
                let rest = &t[i + 1..];
                let end = rest.find('}').ok_or_else(|| format!("unclosed '{{' in \"{t}\""))?;
                let name = &rest[..end];
                if !valid_name(name) {
                    return Err(format!("bad parameter reference '{{{name}}}' in \"{t}\""));
                }
                refs.push(name.to_string());
                for _ in 0..=end {
                    it.next();
                }
            }
            '}' if it.peek().map(|x| x.1) == Some('}') => {
                it.next();
            }
            '}' => return Err(format!("stray '}}' in \"{t}\" (write '}}}}')")),
            _ => {}
        }
    }
    Ok(refs)
}

fn check_pat(p: &Pat) -> Result<(), String> {
    match p {
        Pat::Text(t) if t.is_empty() => Err("empty text pattern".into()),
        Pat::Re { regex } => Regex::new(regex).map(|_| ()).map_err(|e| format!("regex {regex}: {e}")),
        _ => Ok(()),
    }
}

impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_name(&self.app.name) {
            return Err(format!("app.name '{}': use lowercase letters, digits, '-' and '_'", self.app.name));
        }
        for (n, s) in &self.states {
            if !valid_name(n) {
                return Err(format!("state name '{n}'"));
            }
            if s.all.is_empty() && s.any.is_empty() {
                return Err(format!("state '{n}' needs `all` or `any`"));
            }
            for p in s.all.iter().chain(&s.any).chain(&s.none) {
                check_pat(p).map_err(|e| format!("state '{n}': {e}"))?;
            }
        }
        let allowed: BTreeSet<&str> =
            self.app.tools.iter().chain(self.app.command.first()).map(String::as_str).collect();
        let variants: BTreeSet<&str> =
            self.app.identify.iter().flat_map(|i| i.variants.keys()).map(String::as_str).collect();
        if let Some(i) = &self.app.identify {
            if i.variants.is_empty() {
                return Err("app.identify needs at least one variant".into());
            }
            for (v, re) in &i.variants {
                if !valid_name(v) {
                    return Err(format!("app.identify variant name '{v}'"));
                }
                Regex::new(re).map_err(|e| format!("app.identify.variants.{v}: {e}"))?;
            }
        }
        for (name, op) in &self.ops {
            let ctx = |e: String| format!("op '{name}': {e}");
            if !valid_name(name) {
                return Err(ctx("invalid name".into()));
            }
            if let Some(v) = op.variants.iter().find(|v| !variants.contains(v.as_str())) {
                return Err(ctx(format!("variant '{v}' is not declared in app.identify")));
            }
            if op.steps.is_empty() || op.steps.len() > MAX_STEPS {
                return Err(ctx(format!("needs 1 to {MAX_STEPS} steps")));
            }
            let declared: BTreeSet<&str> = op.params.iter().map(|(k, _)| k.as_str()).collect();
            for (k, d) in &op.params {
                if !valid_name(k) {
                    return Err(ctx(format!("parameter name '{k}'")));
                }
                if let Some(r) = &d.pattern {
                    Regex::new(r).map_err(|e| ctx(format!("parameter {k} pattern: {e}")))?;
                }
            }
            for st in op.requires.iter().chain(&op.forbids) {
                if !self.states.contains_key(st) {
                    return Err(ctx(format!("unknown state '{st}'")));
                }
            }
            let mut used: BTreeSet<String> = BTreeSet::new();
            for t in op.verify.iter().flat_map(|v| [&v.text, &v.gone]).flatten() {
                for r in template_refs(t).map_err(ctx)? {
                    if !declared.contains(r.as_str()) {
                        return Err(ctx(format!("verify: '{{{r}}}' is not a declared parameter")));
                    }
                    used.insert(r);
                }
            }
            // an argument no step uses would be accepted and silently ignored (operations experiments: a demonstration in which the
            // item was already selected compiled to "press Enter", whatever item was asked for)
            for t in op.steps.iter().flat_map(Step::templates) {
                used.extend(template_refs(t).unwrap_or_default());
            }
            for (i, s) in op.steps.iter().enumerate() {
                let ctx = |e: String| format!("op '{name}' step {}: {e}", i + 1);
                if s.action_count() != 1 {
                    return Err(ctx("needs exactly one action (keys, text, paste, click, select, wait, expect, read, exec, check, op)".into()));
                }
                for t in s.templates() {
                    for r in template_refs(t).map_err(ctx)? {
                        if !declared.contains(r.as_str()) {
                            return Err(ctx(format!("'{{{r}}}' is not a declared parameter")));
                        }
                    }
                }
                if s.repeat.is_some() && s.keys.is_none() {
                    return Err(ctx("`repeat` only applies to `keys`".into()));
                }
                if s.into.is_some() && s.read.is_none() && s.exec.is_none() {
                    return Err(ctx("`into` only applies to `read` and `exec`".into()));
                }
                if let Some(k) = &s.keys {
                    for key in k.iter().filter(|k| !k.contains('{')) {
                        crate::keys::parse(key).map_err(ctx)?;
                    }
                }
                if let Some(c) = &s.check {
                    if c.exec.is_empty() == c.file.is_none() {
                        return Err(ctx("check: exactly one of `exec` or `file`".into()));
                    }
                    if c.file.is_none() && c.contains.is_some() {
                        return Err(ctx("check: `contains` applies to `file`".into()));
                    }
                }
                for argv in s.exec.iter().chain(s.check.iter().map(|c| &c.exec).filter(|e| !e.is_empty())) {
                    let prog = argv.first().ok_or_else(|| ctx("empty command".into()))?;
                    if prog.contains('{') || !allowed.contains(prog.as_str()) {
                        return Err(ctx(format!("'{prog}' is not in app.tools (programs exec steps may run)")));
                    }
                }
                for c in [&s.wait, &s.expect, &s.when].into_iter().flatten().chain(op.verify.as_ref()) {
                    if let Some(r) = &c.regex {
                        Regex::new(r).map_err(|e| ctx(format!("regex: {e}")))?;
                    }
                    for st in c.state.iter().chain(&c.not_state) {
                        if !self.states.contains_key(st) {
                            return Err(ctx(format!("unknown state '{st}'")));
                        }
                    }
                }
                if let Some(r) = &s.read {
                    for x in r.after.iter().chain(&r.before) {
                        Regex::new(x).map_err(|e| ctx(format!("regex: {e}")))?;
                    }
                }
                if let Some(o) = &s.op
                    && (o == name || !self.ops.contains_key(o))
                {
                    return Err(ctx(format!("op '{o}' does not exist (or is this op)")));
                }
            }
            if let Some(k) = declared.iter().find(|k| !used.contains(**k)) {
                return Err(ctx(format!("parameter '{k}' is not used by any step: the operation would ignore it")));
            }
        }
        Ok(())
    }

    pub fn programs(&self) -> Vec<&str> {
        if self.app.programs.is_empty() {
            self.app.command.first().map(|c| prog_name(c)).into_iter().collect()
        } else {
            self.app.programs.iter().map(String::as_str).collect()
        }
    }

    /// Names of the states that hold on this screen.
    pub fn states_on(&self, rows: &[String]) -> Vec<String> {
        self.states.iter().filter(|(_, s)| state_holds(s, rows)).map(|(n, _)| n.clone()).collect()
    }
}

/// How a session's command starts its application. Recognised, and nothing else: the program itself
/// (`nano notes.txt`); `env NAME=value ... program`; a script run by a known interpreter (`python3 app.py`;
/// an interpreter followed by an option, or by nothing, is the interpreter itself). `exe` is the argv entry
/// that is executed, `app` the one a profile's `programs` must name, `env` the wrapper's assignments.
/// `None`: not recognised (`env` with options), so the application is not identified.
#[derive(Debug, PartialEq)]
pub struct Launch {
    pub exe: usize,
    pub app: usize,
    pub env: Vec<(String, String)>,
}

/// Interpreters whose first argument is the application (any `python*` too).
pub const INTERPRETERS: &[&str] = &["py", "node", "nodejs", "ruby", "perl", "bash", "sh"];

pub fn launch(argv: &[String]) -> Option<Launch> {
    let (mut exe, mut env) = (0, Vec::new());
    if prog_name(argv.first()?) == "env" {
        exe = 1;
        while let Some((k, v)) =
            argv.get(exe).and_then(|a| a.split_once('=')).filter(|(k, _)| !k.is_empty() && !k.starts_with('-'))
        {
            env.push((k.to_string(), v.to_string()));
            exe += 1;
        }
        if argv.get(exe).is_none_or(|a| a.starts_with('-')) {
            return None; // env's own options, or no program
        }
    }
    let name = prog_name(&argv[exe]);
    let interp = name.starts_with("python") || INTERPRETERS.contains(&name);
    let app = match argv.get(exe + 1) {
        Some(a) if interp && !a.starts_with('-') => exe + 1,
        _ => exe,
    };
    Some(Launch { exe, app, env })
}

/// Index of the argv entry naming the application, if it is one of `programs` (see [`launch`]).
pub fn program_index(argv: &[String], programs: &[&str]) -> Option<usize> {
    launch(argv).map(|l| l.app).filter(|&i| programs.contains(&prog_name(&argv[i])))
}

/// The file a command name runs, looked up as a spawn does: a path relative to `cwd`; a bare name in
/// `path` (with Windows' executable extensions).
pub fn resolve(
    name: &str,
    path: Option<&std::ffi::OsStr>,
    cwd: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(name);
    if p.components().count() > 1 {
        return Some(cwd.map_or_else(|| p.to_path_buf(), |c| c.join(p))).filter(|f| f.is_file());
    }
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".com", ".cmd", ".bat", ""] } else { &[""] };
    std::env::split_paths(path?)
        .flat_map(|d| exts.iter().map(move |e| d.join(format!("{name}{e}"))))
        .find(|f| f.is_file())
}

/// A session's executable as it was when the session started: identification runs this file, and refuses
/// when it has changed since (an update installed while the app runs).
#[derive(Clone, Debug, PartialEq)]
pub struct Exe {
    pub path: std::path::PathBuf,
    len: u64,
    modified: Option<std::time::SystemTime>,
}

impl Exe {
    pub fn of(path: std::path::PathBuf) -> Option<Exe> {
        let m = std::fs::metadata(&path).ok()?;
        Some(Exe { len: m.len(), modified: m.modified().ok(), path })
    }
}

/// The strongest verification an operation can reach (`none`, `delivered`, `observed`, `state`,
/// `external`), worked out the way a run computes it: input clears what was seen before it; a `select`
/// watches its own keys; a wait or expect after input observes it; a check after the last input confirms it
/// externally; `verify` confirms the end state. Nested operations are followed. Conditional steps are
/// assumed to run, so this is a ceiling, not a promise.
pub fn verifies(prof: &Profile, op: &OpDef) -> &'static str {
    #[derive(Default)]
    struct F {
        delivered: bool,
        observed: bool,
        external: bool,
    }
    fn walk(prof: &Profile, op: &OpDef, f: &mut F, depth: usize) {
        for st in &op.steps {
            if st.sends_input() {
                (f.delivered, f.observed, f.external) = (true, st.select.is_some(), false);
            } else if st.wait.is_some() || st.expect.is_some() {
                f.observed |= f.delivered;
            } else if st.check.is_some() {
                f.external = true;
            } else if let Some(sub) = st.op.as_ref().and_then(|n| prof.ops.get(n)).filter(|_| depth < MAX_DEPTH) {
                walk(prof, sub, f, depth + 1);
            }
        }
    }
    let mut f = F::default();
    walk(prof, op, &mut f, 0);
    match (f.external, op.verify.is_some(), f.observed, f.delivered) {
        (true, ..) => "external",
        (_, true, ..) => "state",
        (_, _, true, _) => "observed",
        (_, _, _, true) => "delivered",
        _ => "none",
    }
}

/// Every program an operation can run (`exec` and program checks), nested operations included: clients
/// that gate programs (the MCP adapter's `--allow-launch`) must see the ones a nested op would run.
pub fn commands(prof: &Profile, op: &OpDef) -> Vec<Vec<String>> {
    fn walk(prof: &Profile, op: &OpDef, out: &mut Vec<Vec<String>>, depth: usize) {
        for st in &op.steps {
            if let Some(a) = st.exec.as_ref().or(st.check.as_ref().map(|c| &c.exec)).filter(|a| !a.is_empty()) {
                out.push(a.clone());
            } else if let Some(sub) = st.op.as_ref().and_then(|n| prof.ops.get(n)).filter(|_| depth < MAX_DEPTH) {
                walk(prof, sub, out, depth + 1);
            }
        }
    }
    let mut out = Vec::new();
    walk(prof, op, &mut out, 0);
    out
}

/// What a reviewer should know that validation does not refuse: state-changing operations that start from
/// any screen, operations whose effect nothing confirms, and what each check proves and does not.
pub fn warnings(prof: &Profile) -> Vec<String> {
    let mut w = Vec::new();
    for (n, op) in &prof.ops {
        // only operations that type into the app: programs and nested operations carry their own conditions
        let changes = op.effect >= Effect::Change && op.steps.iter().any(Step::sends_input);
        if changes && op.requires.is_empty() && op.forbids.is_empty() {
            w.push(format!(
                "{n}: {} with no `requires` or `forbids`: it runs from any screen, and its input goes wherever \
                 the app is (a prompt or menu left open)",
                op.effect.name()
            ));
        }
        let v = verifies(prof, op);
        if changes && matches!(v, "none" | "delivered") {
            w.push(format!("{n}: nothing confirms its effect (verifies: {v}); add a wait, a `verify` or a check"));
        }
        for c in op.steps.iter().filter_map(|s| s.check.as_ref()) {
            let what = match (&c.file, &c.contains, &c.regex) {
                (Some(f), Some(t), _) => format!(
                    "{f} contains {t:?} more often than before the operation: not where, and not that nothing \
                     else changed"
                ),
                (Some(f), None, Some(r)) => {
                    format!("/{r}/ matches {f} more often than before the operation: nothing else about the file")
                }
                (Some(f), None, None) => format!("{f} exists: nothing about its content"),
                (None, _, r) => format!(
                    "`{}` succeeds and its output{} differs from before the operation: not what the difference is",
                    c.exec.join(" "),
                    r.as_ref().map(|r| format!(" (matching /{r}/)")).unwrap_or_default()
                ),
            };
            w.push(format!("{n}: its check proves only that {what}"));
        }
    }
    w
}

pub const LEVELS: [&str; 5] = ["none", "delivered", "observed", "state", "external"];

pub fn prog_name(p: &str) -> &str {
    let base = p.rsplit(['/', '\\']).next().unwrap_or(p);
    base.strip_suffix(".exe").unwrap_or(base)
}

pub fn region(rows: &[String], r: Option<[i32; 2]>) -> &[String] {
    let Some([a, b]) = r else { return rows };
    let n = rows.len() as i32;
    let fix = |x: i32| if x < 0 { (n + x).max(0) } else { x.min(n - 1).max(0) };
    let (a, b) = (fix(a) as usize, fix(b) as usize);
    if a > b || rows.is_empty() { &[] } else { &rows[a..=b] }
}

fn pat_matches(p: &Pat, text: &str) -> bool {
    match p {
        Pat::Text(t) => text.contains(t.as_str()),
        Pat::Re { regex } => Regex::new(&format!("(?m){regex}")).is_ok_and(|r| r.is_match(text)),
    }
}

pub fn state_holds(s: &StateDef, rows: &[String]) -> bool {
    let text = region(rows, s.rows).join("\n");
    s.all.iter().all(|p| pat_matches(p, &text))
        && (s.any.is_empty() || s.any.iter().any(|p| pat_matches(p, &text)))
        && !s.none.iter().any(|p| pat_matches(p, &text))
}

// ---------------------------------------------------------------- parameters

/// Check arguments against the declaration; returns every parameter's value as text.
pub fn bind(op: &OpDef, args: &serde_json::Map<String, Value>) -> Result<BTreeMap<String, String>, String> {
    if let Some(k) = args.keys().find(|k| !op.params.iter().any(|(n, _)| n == *k)) {
        return Err(format!("unknown argument '{k}'"));
    }
    let mut out = BTreeMap::new();
    for (name, d) in &op.params {
        let v = args.get(name).or(d.default.as_ref()).ok_or_else(|| format!("missing argument '{name}'"))?;
        let text = match (&d.kind, v) {
            (ParamType::String, Value::String(s)) => s.clone(),
            (ParamType::Integer, Value::Number(n)) if n.is_i64() => n.to_string(),
            (ParamType::Integer, Value::String(s)) if s.trim().parse::<i64>().is_ok() => s.trim().to_string(),
            (ParamType::Boolean, Value::Bool(b)) => b.to_string(),
            (ParamType::Boolean, Value::String(s)) if s == "true" || s == "false" => s.clone(),
            (k, v) => return Err(format!("argument '{name}': expected {k:?}, got {v}").to_lowercase()),
        };
        if d.kind == ParamType::Integer {
            let n: i64 = text.parse().unwrap_or_default();
            if d.min.is_some_and(|m| n < m) || d.max.is_some_and(|m| n > m) {
                return Err(format!("argument '{name}': {n} is out of range"));
            }
        }
        if !d.values.is_empty() && !d.values.contains(&text) {
            return Err(format!("argument '{name}': must be one of {}", d.values.join(", ")));
        }
        if text.chars().count() > d.max_len.unwrap_or(4096) {
            return Err(format!("argument '{name}': longer than {} characters", d.max_len.unwrap_or(4096)));
        }
        // a value is data: control characters would turn it into keystrokes (escape sequences, Enter)
        if text.chars().any(|c| c.is_control() && !(d.multiline && (c == '\n' || c == '\t'))) {
            return Err(format!("argument '{name}': control characters are not allowed"));
        }
        if let Some(p) = &d.pattern
            && !Regex::new(&format!("^(?:{p})$")).is_ok_and(|r| r.is_match(&text))
        {
            return Err(format!("argument '{name}': does not match {p}"));
        }
        out.insert(name.clone(), text);
    }
    Ok(out)
}

/// Substitute `{name}`; `{{` and `}}` are literal braces.
pub fn fill(t: &str, vals: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let r = &rest[i..];
        if r.starts_with("{{") || r.starts_with("}}") {
            out.push(r.as_bytes()[0] as char);
            rest = &r[2..];
        } else if let Some(end) = r.find('}').filter(|_| r.starts_with('{')) {
            out.push_str(vals.get(&r[1..end]).map(String::as_str).unwrap_or(""));
            rest = &r[end + 1..];
        } else {
            out.push_str(&r[..1]);
            rest = &r[1..];
        }
    }
    out.push_str(rest);
    out
}

/// JSON Schema of an operation's arguments (for SDKs, MCP and validation by callers).
pub fn schema(op: &OpDef) -> Value {
    let mut props = serde_json::Map::new();
    let mut required = Vec::new();
    for (n, d) in &op.params {
        let mut s = json!({ "type": match d.kind { ParamType::String => "string", ParamType::Integer => "integer", ParamType::Boolean => "boolean" } });
        if !d.description.is_empty() {
            s["description"] = json!(d.description);
        }
        if !d.values.is_empty() {
            s["enum"] = json!(d.values);
        }
        if let Some(x) = d.max_len {
            s["maxLength"] = json!(x);
        }
        if let Some(x) = d.min {
            s["minimum"] = json!(x);
        }
        if let Some(x) = d.max {
            s["maximum"] = json!(x);
        }
        if let Some(x) = &d.pattern {
            s["pattern"] = json!(format!("^(?:{x})$"));
        }
        match &d.default {
            Some(v) => s["default"] = v.clone(),
            None => required.push(n.clone()),
        }
        props.insert(n.clone(), s);
    }
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

pub fn via(op: &OpDef) -> &str {
    op.via.as_deref().unwrap_or_else(|| {
        if op.steps.iter().any(Step::sends_input) {
            "keys"
        } else if op.steps.iter().any(|s| s.exec.is_some()) {
            "command"
        } else {
            "screen"
        }
    })
}

// ---------------------------------------------------------------- demonstrations

/// One input seen while recording, with the screen it was sent on.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoEvent {
    /// A one-action step: `keys`, `text`, `paste` or `click`.
    pub step: Step,
    pub before: Vec<String>,
    /// Text of the focus candidates (highlights, pointer rows) on that screen.
    #[serde(default)]
    pub focus: Vec<String>,
    /// Screen revision when it was sent (recording only: the next input waits for the app to react to it).
    #[serde(skip)]
    pub rev: u64,
    /// Whether rows that were stable without input changed after this input, within the bound. Timing
    /// evidence, not proof of cause. None until the next input (or record.stop) looks.
    #[serde(skip)]
    pub attributed: Option<bool>,
}

/// A recording kept for later generalisation: the steps, the states around each, and the lines that
/// appeared after each step (not whole screens).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Demo {
    pub params: BTreeMap<String, String>,
    pub steps: Vec<Step>,
    pub appeared: Vec<Vec<String>>,
    pub states_before: Vec<Vec<String>>,
    pub states_after: Vec<Vec<String>>,
}

fn norm(l: &str) -> String {
    l.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Merge raw events (an attached human types one character per write) into steps, and note what
/// changed after each.
pub fn demo_from_events(
    events: &[DemoEvent],
    last: &[String],
    last_focus: &[String],
    profile: Option<&Profile>,
    params: &BTreeMap<String, String>,
) -> Demo {
    let mut merged: Vec<(Step, Vec<String>, Vec<String>)> = Vec::new(); // step, before, after
    let mut focus_after: Vec<Vec<String>> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let after = events.get(i + 1).map(|n| n.before.clone()).unwrap_or_else(|| last.to_vec());
        let fa = events.get(i + 1).map(|n| n.focus.clone()).unwrap_or_else(|| last_focus.to_vec());
        if let Some((prev, _, prev_after)) = merged.last_mut() {
            let same_screen = prev_after == &e.before;
            match (&mut prev.text, &e.step.text, &mut prev.keys, &e.step.keys) {
                (Some(a), Some(b), _, _) => {
                    a.push_str(b);
                    *prev_after = after;
                    *focus_after.last_mut().unwrap() = fa;
                    continue;
                }
                (_, _, Some(a), Some(b))
                    if same_screen && a.len() + b.len() <= 40 && a.iter().chain(b).all(|k| k == &b[0]) =>
                {
                    a.extend(b.iter().cloned());
                    *prev_after = after;
                    *focus_after.last_mut().unwrap() = fa;
                    continue;
                }
                _ => {}
            }
        }
        merged.push((e.step.clone(), e.before.clone(), after));
        focus_after.push(fa);
    }
    let mut d = Demo { params: params.clone(), ..Default::default() };
    for ((mut step, before, after), fa) in merged.into_iter().zip(focus_after) {
        // navigation keys that ended on a named value are a locator, not a position: `select = "{param}"`
        let nav = ["up", "down", "left", "right", "j", "k", "h", "l", "tab", "shift+tab", "pageup", "pagedown"];
        if step.keys.as_ref().is_some_and(|k| k.iter().all(|k| nav.contains(&k.as_str())))
            && let Some((k, _)) =
                params.iter().find(|(_, v)| !v.is_empty() && fa.iter().any(|f| f.contains(v.as_str())))
        {
            step = Step { select: Some(format!("{{{k}}}")), ..Default::default() };
        }
        for t in [&mut step.text, &mut step.paste].into_iter().flatten() {
            for (k, v) in params {
                if !v.is_empty() {
                    *t = t.replace(v.as_str(), &format!("{{{k}}}"));
                }
            }
        }
        let old: BTreeSet<String> = before.iter().map(|l| norm(l)).collect();
        let appeared = after
            .iter()
            .map(|l| norm(l))
            .filter(|l| {
                !l.is_empty() && !old.contains(l) && !params.values().any(|v| !v.is_empty() && l.contains(v.as_str()))
            })
            .collect();
        let st = |rows: &[String]| profile.map(|p| p.states_on(rows)).unwrap_or_default();
        d.states_before.push(st(&before));
        d.states_after.push(st(&after));
        d.appeared.push(appeared);
        d.steps.push(step);
    }
    d
}

/// A cursor position, line count or clock in a status line ("1:12", "3,7", "6/6", "12:30"): it changes with
/// the values typed and the time, so a line holding one is not a wait. simplification: a stable line that
/// happens to hold "N:N" or "N/N" is skipped too; the wait then falls back to "changed, then quiet".
static POSITION: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| Regex::new(r"\b\d+\s*[:,/]\s*\d+\b").expect("valid"));

/// Compile demonstrations of one operation into a candidate. With one demonstration, values and constants
/// cannot be told apart, so waits fall back to "the screen changed, then went quiet"; text that appeared
/// after the same step in every demonstration becomes the wait instead. Returns the op and notes for the
/// teacher.
pub fn compile(demos: &[Demo], description: &str, effect: Effect) -> Result<(OpDef, Vec<String>), String> {
    let first = demos.first().ok_or("no demonstrations")?;
    let mut notes = Vec::new();
    let usable: Vec<&Demo> = demos
        .iter()
        .filter(|d| {
            let same = d.steps.len() == first.steps.len()
                && d.steps
                    .iter()
                    .zip(&first.steps)
                    .all(|(a, b)| a.action() == b.action() && (a.keys.is_none() || a.keys == b.keys));
            if !same {
                notes.push("a demonstration with different steps was left out (the most recent shape is used)".into());
            }
            same
        })
        .collect();
    // Demonstrations that typed the same values cannot show which text depends on them (a cursor column, a
    // length, a file name), so they count once: text common to them is not evidence of a stable result.
    let distinct = usable
        .iter()
        .map(|d| (&d.params, d.steps.iter().map(|s| s.text.as_ref().or(s.paste.as_ref())).collect::<Vec<_>>()))
        .collect::<BTreeSet<_>>()
        .len();
    if usable.len() > 1 && distinct < 2 {
        notes.push(
            "the demonstrations typed the same values, so they count as one: teach it again with other values".into(),
        );
    }
    let mut params: Vec<(String, ParamDef)> =
        first.params.keys().map(|k| (k.clone(), ParamDef { max_len: Some(4096), ..Default::default() })).collect();
    let mut steps = Vec::new();
    for (i, s0) in first.steps.iter().enumerate() {
        let mut s = s0.clone();
        // text that differs between demonstrations at the same step is a value: make it a parameter
        let texts: BTreeSet<&String> =
            usable.iter().filter_map(|d| d.steps[i].text.as_ref().or(d.steps[i].paste.as_ref())).collect();
        if texts.len() > 1 && !texts.iter().any(|t| t.contains('{')) {
            let name = format!("value{}", params.len() + 1);
            notes.push(format!(
                "step {}: typed text differed between demonstrations; it is now parameter '{name}'",
                steps.len() + 1
            ));
            params.push((name.clone(), ParamDef { max_len: Some(4096), ..Default::default() }));
            for t in [&mut s.text, &mut s.paste].into_iter().flatten() {
                *t = format!("{{{name}}}");
            }
        } else if let Some(t) = s.text.as_ref().or(s.paste.as_ref()).filter(|t| !t.contains('{') && t.len() > 2) {
            notes.push(format!(
                "step {}: \"{t}\" is typed literally; if it is a value, pass it as a parameter",
                steps.len() + 1
            ));
        }
        steps.push(s);
        let changed = usable.iter().any(|d| !d.appeared[i].is_empty() || d.states_before[i] != d.states_after[i]);
        // `select` checks its own outcome (the focus is on the target)
        if !changed || steps.last().is_some_and(|x: &Step| x.select.is_some()) {
            continue;
        }
        let new_state = first.states_after[i]
            .iter()
            .find(|st| !first.states_before[i].contains(st) && usable.iter().all(|d| d.states_after[i].contains(st)));
        let common: Option<String> = if distinct > 1 {
            first.appeared[i]
                .iter()
                .filter(|l| l.chars().filter(|c| c.is_alphabetic()).count() >= 4 && l.len() <= 60)
                .filter(|l| !POSITION.is_match(l))
                .filter(|l| usable.iter().all(|d| d.appeared[i].contains(l)))
                .min_by_key(|l| l.len())
                .cloned()
        } else {
            None
        };
        let wait = match (new_state, common) {
            (Some(st), _) => Cond { state: Some(st.clone()), ..Default::default() },
            (None, Some(t)) => Cond { text: Some(t), ..Default::default() },
            (None, None) => Cond { change: true, quiet_ms: Some(300), ..Default::default() },
        };
        steps.push(Step { wait: Some(wait), ..Default::default() });
    }
    let requires: Vec<String> = first
        .states_before
        .first()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|st| usable.iter().all(|d| d.states_before.first().is_some_and(|b| b.contains(st))))
        .collect();
    if distinct < 2 {
        notes.push("one demonstration: waits are 'screen changed, then quiet'. Teach it again with other values to find stable text, or edit the waits".into());
    }
    let op = OpDef {
        description: description.to_string(),
        effect,
        params,
        requires,
        forbids: vec![],
        steps,
        verify: None,
        status: Some("candidate".into()),
        evidence: vec![format!("compiled from {} demonstration(s)", usable.len())],
        via: None,
        variants: vec![],
    };
    Ok((op, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = r#"
[app]
name = "demo"
command = ["demo-app"]
tools = ["git"]

[states.list]
all = ["Select environment"]
[states.dialog]
any = [{ regex = "^Are you sure" }]

[ops.pick]
description = "Choose an environment"
effect = "change"
params.env = { values = ["Development", "Testing", "Production"] }
params.note = { default = "" }
requires = ["list"]
forbids = ["dialog"]
steps = [
  { select = "{env}" },
  { text = "{note}" },
  { keys = ["enter"] },
  { wait = { gone = "Select environment" } },
  { exec = ["git", "status", "--short"], into = "status" },
]
"#;

    #[test]
    fn parse_validate_bind() {
        let p = parse(P).unwrap();
        let op = &p.ops["pick"];
        assert_eq!(op.params.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["env", "note"]);
        let mut a = serde_json::Map::new();
        a.insert("env".into(), json!("Testing"));
        let v = bind(op, &a).unwrap();
        assert_eq!(fill("go {env} {{x}}", &v), "go Testing {x}");
        a.insert("env".into(), json!("Staging"));
        assert!(bind(op, &a).unwrap_err().contains("one of"));
        a.insert("env".into(), json!("Testing\r"));
        assert!(bind(op, &a).is_err());
        a.insert("bogus".into(), json!(1));
        assert!(bind(op, &a).unwrap_err().contains("unknown"));
        assert_eq!(schema(op)["required"], json!(["env"]));
        let rows = vec!["Select environment".to_string(), "Are you sure?".to_string()];
        assert_eq!(p.states_on(&rows), ["dialog", "list"]);
        // round trip keeps parameter order
        let again = parse(&toml::to_string_pretty(&p).unwrap()).unwrap();
        assert_eq!(again.ops["pick"].params[0].0, "env");
    }

    #[test]
    fn rejects_unsafe_profiles() {
        let bad = P.replace(r#"exec = ["git""#, r#"exec = ["sh""#);
        assert!(parse(&bad).unwrap_err().contains("app.tools"));
        let bad = P.replace("{ select = \"{env}\" }", "{ select = \"{nope}\" }");
        assert!(parse(&bad).unwrap_err().contains("not a declared parameter"));
        let bad = P.replace("{ keys = [\"enter\"] }", "{ keys = [\"enter\"], text = \"x\" }");
        assert!(parse(&bad).unwrap_err().contains("exactly one action"));
        let bad = P.replace("  { text = \"{note}\" },\n", "");
        assert!(parse(&bad).unwrap_err().contains("not used by any step"), "{:?}", parse(&bad).err());
        let bad = P.replace("forbids = [\"dialog\"]", "forbids = [\"missing\"]");
        assert!(parse(&bad).is_err());
        assert!(parse(&P.replace("[app]", "[app]\nshell = true")).is_err());
    }

    #[test]
    fn compile_generalises_from_two_demos() {
        let ev = |t: &str| {
            vec![
                DemoEvent {
                    step: Step { text: Some(t.into()), ..Default::default() },
                    before: vec!["> ".into()],
                    focus: vec![],
                    rev: 0,
                    attributed: None,
                },
                DemoEvent {
                    step: Step { keys: Some(vec!["enter".into()]), ..Default::default() },
                    before: vec![format!("> {t}")],
                    focus: vec![],
                    rev: 0,
                    attributed: None,
                },
            ]
        };
        let a = demo_from_events(&ev("hello"), &["Saved.".into(), "took 3s".into()], &[], None, &BTreeMap::new());
        let b = demo_from_events(&ev("bye"), &["Saved.".into(), "took 5s".into()], &[], None, &BTreeMap::new());
        let (op, notes) = compile(&[a.clone(), b], "save", Effect::Change).unwrap();
        assert_eq!(op.params[0].0, "value1", "{notes:?}");
        assert_eq!(op.steps[0].text.as_deref(), Some("{value1}"));
        let w: Vec<_> = op.steps.iter().filter_map(|s| s.wait.as_ref()).collect();
        assert_eq!(w.last().unwrap().text.as_deref(), Some("Saved."), "{op:?}");
        let (one, _) = compile(&[a], "save", Effect::Change).unwrap();
        assert!(one.steps.iter().filter_map(|s| s.wait.as_ref()).all(|w| w.change));
        // a named value becomes a parameter even from one demonstration
        let p: BTreeMap<_, _> = [("msg".to_string(), "hello".to_string())].into();
        let d = demo_from_events(&ev("hello"), &["Saved.".into()], &[], None, &p);
        assert_eq!(compile(&[d], "save", Effect::Change).unwrap().0.steps[0].text.as_deref(), Some("{msg}"));
    }

    #[test]
    fn compile_ignores_incidental_status_text() {
        // an editor: typing then saving; the status line holds the cursor column and the file name
        let ev = |t: &str| {
            vec![
                DemoEvent {
                    step: Step { text: Some(t.into()), ..Default::default() },
                    before: vec!["".into(), "[UTF-8] 1:1 [demo.txt]".into()],
                    focus: vec![],
                    rev: 0,
                    attributed: None,
                },
                DemoEvent {
                    step: Step { keys: Some(vec!["ctrl+s".into()]), ..Default::default() },
                    before: vec![t.into(), format!("[UTF-8] 1:{} * [demo.txt]", t.len() + 1)],
                    focus: vec![],
                    rev: 0,
                    attributed: None,
                },
            ]
        };
        let end = |t: &str, extra: &[&str]| {
            let mut v = vec![t.to_string(), format!("[UTF-8] 1:{} [demo.txt]", t.len() + 1)];
            v.extend(extra.iter().map(|s| s.to_string()));
            v
        };
        let waits = |op: &OpDef| op.steps.iter().filter_map(|s| s.wait.clone()).collect::<Vec<_>>();
        // the same value twice: two demonstrations count as one, so no status text becomes a wait
        let a = demo_from_events(&ev("first value"), &end("first value", &[]), &[], None, &BTreeMap::new());
        let (op, notes) = compile(&[a.clone(), a], "write", Effect::Change).unwrap();
        assert!(waits(&op).iter().all(|w| w.change && w.text.is_none()), "{op:?}");
        assert!(notes.iter().any(|n| n.contains("same values")), "{notes:?}");
        // other values of the same length: the status line still matches in both, but it is a cursor position
        let a = demo_from_events(&ev("abcd"), &end("abcd", &[]), &[], None, &BTreeMap::new());
        let b = demo_from_events(&ev("wxyz"), &end("wxyz", &[]), &[], None, &BTreeMap::new());
        let (op, _) = compile(&[a, b], "write", Effect::Change).unwrap();
        assert!(waits(&op).iter().all(|w| w.text.is_none()), "{op:?}");
        // a message the app shows every time is still used: verification is not weakened
        let a = demo_from_events(&ev("abcd"), &end("abcd", &["Saved demo file"]), &[], None, &BTreeMap::new());
        let b = demo_from_events(&ev("wxyz"), &end("wxyz", &["Saved demo file"]), &[], None, &BTreeMap::new());
        let (op, _) = compile(&[a, b], "write", Effect::Change).unwrap();
        assert_eq!(waits(&op).last().unwrap().text.as_deref(), Some("Saved demo file"), "{op:?}");
    }

    #[test]
    fn navigation_that_lands_on_a_value_becomes_select() {
        let key = |k: &str, f: &str| DemoEvent {
            step: Step { keys: Some(vec![k.into()]), ..Default::default() },
            before: vec!["list".into()],
            focus: vec![f.into()],
            rev: 0,
            attributed: None,
        };
        let ev = [key("down", "alpha"), key("down", "bravo"), key("enter", "charlie")];
        let p: BTreeMap<_, _> = [("item".to_string(), "charlie".to_string())].into();
        let d = demo_from_events(&ev, &["chose charlie".into()], &["charlie".into()], None, &p);
        assert_eq!(d.steps[0].select.as_deref(), Some("{item}"), "{:?}", d.steps);
        assert_eq!(d.steps[1].keys.as_deref(), Some(&["enter".to_string()][..]));
        // without the value named, it stays positional
        let d = demo_from_events(&ev, &["chose charlie".into()], &["charlie".into()], None, &BTreeMap::new());
        assert_eq!(d.steps[0].keys.as_ref().map(Vec::len), Some(2));
    }

    #[test]
    fn verifies_follows_the_last_input() {
        let p = parse(
            r#"
[app]
name = "v"
tools = ["git"]
[ops.pick]
description = "select, then Enter: Enter is not watched"
effect = "change"
steps = [{ select = "x" }, { keys = ["enter"] }]
[ops.go]
description = "select alone watches its keys"
effect = "navigate"
steps = [{ select = "x" }]
[ops.late]
description = "input after the check is not confirmed by it"
effect = "change"
steps = [{ keys = ["a"] }, { check = { exec = ["git", "status"] } }, { keys = ["b"] }]
[ops.wrap]
description = "a nested op that waits"
effect = "change"
steps = [{ op = "typed" }]
[ops.typed]
description = "keys, then a wait"
effect = "change"
steps = [{ keys = ["a"] }, { wait = { text = "a" } }]
"#,
        )
        .unwrap();
        let v = |n: &str| verifies(&p, &p.ops[n]);
        assert_eq!((v("pick"), v("go"), v("late"), v("wrap")), ("delivered", "observed", "delivered", "observed"));
    }

    #[test]
    fn launch_recognises_only_known_patterns() {
        let l = |a: &[&str]| {
            launch(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>()).map(|l| (l.exe, l.app, l.env.len()))
        };
        assert_eq!(l(&["nano", "f"]), Some((0, 0, 0)));
        assert_eq!(l(&["/usr/bin/python3", "menu_app.py"]), Some((0, 1, 0)));
        assert_eq!(l(&["C:\\Python\\python.exe", "menu_app.py"]), Some((0, 1, 0)));
        assert_eq!(l(&["python3", "-u", "menu_app.py"]), Some((0, 0, 0))); // the interpreter itself
        assert_eq!(l(&["env", "A=b", "C=d", "nano"]), Some((3, 3, 2)));
        assert_eq!(l(&["env", "A=b", "python3", "x.py"]), Some((2, 3, 1)));
        assert_eq!(l(&["foo", "nano"]), Some((0, 0, 0))); // an unknown launcher is the program: not nano
        assert_eq!(l(&["env", "-i", "nano"]), None);
        assert_eq!(l(&["env", "A=b"]), None);
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(program_index(&v(&["foo", "nano"]), &["nano"]), None);
        assert_eq!(program_index(&v(&["sudo", "nano"]), &["nano"]), None);
        assert_eq!(program_index(&v(&["env", "TERM=x", "nano", "f"]), &["nano"]), Some(2));
    }

    #[test]
    fn warnings_name_missing_preconditions_and_what_checks_prove() {
        let p = parse(
            r#"
[app]
name = "w"
[states.edit]
all = ["Write Out"]
[ops.loose]
description = "types from any screen"
effect = "change"
steps = [{ keys = ["a"] }, { check = { file = "f", contains = "a" } }]
[ops.guarded]
description = "starts from the editing screen"
effect = "change"
requires = ["edit"]
steps = [{ keys = ["a"] }, { wait = { text = "a" } }]
"#,
        )
        .unwrap();
        let w = warnings(&p).join("\n");
        assert!(w.contains("loose: change with no `requires`"), "{w}");
        assert!(w.contains("loose: its check proves only that f contains \"a\" more often"), "{w}");
        assert!(!w.contains("guarded"), "{w}");
    }
}
