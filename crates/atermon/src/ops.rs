// SPDX-License-Identifier: AGPL-3.0-only
//! Running application operations (`app.run`) and feedback-driven navigation (`select`).
//!
//! Every step goes through this connection's own request handler or session calls, so an operation can do
//! nothing its caller's credential could not do step by step: the same scope, control lease and guards
//! apply. Nothing is retried: when input has reached the app and a later step fails, the result says so
//! (`delivered`) and the caller decides.
// SPDX-License-Identifier: AGPL-3.0-only

use super::{Conn, Need, err, parse, to_value};
use crate::apps::{self, Cond, OpDef, Profile, Step};
use crate::session::{Call, Session};
use atermon_protocol::{self as p, ErrorBody, Request, code};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Progress of one `app.run`.
#[derive(Default)]
struct Run {
    res: p::OpResult,
    delivered: bool,
    /// An expected change was seen after the latest input.
    observed: bool,
    state_verified: bool,
    external: bool,
    last_input_rev: u64,
    /// What each check step read before its operation's first step (keyed by the step's address).
    baselines: std::collections::HashMap<usize, Probe>,
}

/// What a check reads: for a file, how often `contains`/`regex` occurs; for a program, its exit and output.
/// A check passes only if it holds and differs from the reading taken before the operation started, so a
/// condition that was already true never counts as this run's effect.
#[derive(Clone, Default)]
struct Probe {
    holds: bool,
    count: usize,
    out: String,
    file: bool,
    why: String,
}

impl Probe {
    fn progressed(&self, before: &Probe) -> bool {
        if self.file { self.count > before.count } else { self.out != before.out }
    }
}

fn fail(code: &str, message: impl Into<String>) -> p::OpError {
    p::OpError { step: None, code: code.into(), message: message.into(), delivered: false, hint: None }
}

impl Conn {
    fn req<'a>(&'a mut self, method: &'a str, params: Value) -> BoxFut<'a, Result<Value, ErrorBody>> {
        Box::pin(async move { self.handle(Request { id: 0, method: method.into(), params }).await })
    }

    async fn screen(&self, s: &Session, history: Option<usize>) -> Result<p::Observation, ErrorBody> {
        Ok(s.call(|reply| Call::Observe { spans: false, history: history.map(|h| h.min(10_000) as u32), reply })
            .await?
            .0)
    }

    async fn wait_any(&self, s: &Session, conds: Vec<p::Condition>, ms: u64) -> bool {
        s.call(|reply| Call::Wait { conds, timeout: Duration::from_millis(ms), reply }).await.is_ok()
    }

    async fn send(&mut self, session: &str, params: Value, run: &mut Run) -> Result<(), p::OpError> {
        let method = if params.get("action").is_some() { "mouse" } else { "input" };
        let mut params = params;
        params["session"] = json!(session);
        match self.req(method, params).await {
            Ok(v) => {
                run.delivered = true;
                run.observed = false;
                run.external = false; // a check before this input does not confirm it
                run.last_input_rev = v["revision"].as_u64().unwrap_or(run.last_input_rev);
                Ok(())
            }
            Err(e) => Err(fail(&e.code, e.message)),
        }
    }

    /// Does the condition hold now? (`change` and `quiet_ms` need time and are left to `wait_cond`.)
    fn holds(prof: &Profile, c: &Cond, rows: &[String], exited: bool, rev: u64, since: u64) -> bool {
        let text = rows.join("\n");
        let st = |n: &String| prof.states.get(n).is_some_and(|d| apps::state_holds(d, rows));
        c.text.as_ref().is_none_or(|t| text.contains(t.as_str()))
            && c.gone.as_ref().is_none_or(|t| !text.contains(t.as_str()))
            && c.regex.as_ref().is_none_or(|r| regex::Regex::new(&format!("(?m){r}")).is_ok_and(|r| r.is_match(&text)))
            && c.state.as_ref().is_none_or(st)
            && !c.not_state.as_ref().is_some_and(st)
            && (!c.change || rev > since)
            && (!c.exit || exited)
    }

    async fn wait_cond(&self, prof: &Profile, s: &Session, c: &Cond, ms: u64, since: u64) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_millis(ms);
        loop {
            let o = self.screen(s, None).await.map_err(|e| e.message)?;
            let rows = o.text.unwrap_or_default();
            if Self::holds(prof, c, &rows, o.exited, o.revision, since) {
                if let Some(q) = c.quiet_ms {
                    let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u64;
                    let quiet = p::Condition { quiet_ms: Some(q), ..Default::default() };
                    if !self.wait_any(s, vec![quiet], left.max(q + 50)).await {
                        return Err(format!("output did not go quiet for {q} ms"));
                    }
                }
                return Ok(());
            }
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u64;
            if left == 0 {
                return Err("timed out".into());
            }
            let moved = p::Condition { revision_gt: Some(o.revision), ..Default::default() };
            let exit = p::Condition { exit: Some(true), ..Default::default() };
            if !self.wait_any(s, vec![moved, exit], left).await && Instant::now() >= deadline {
                return Err("timed out".into());
            }
        }
    }

    pub(super) async fn app_run(&mut self, params: Value) -> Result<Value, ErrorBody> {
        let r: p::AppRunParams = parse(params)?;
        if r.candidate {
            self.admin("running a candidate (untrusted) profile")?;
        }
        let prof = apps::load(&r.app, r.candidate).map_err(|e| err(code::NOT_FOUND, e))?;
        let op = prof.ops.get(&r.op).cloned().ok_or_else(|| {
            err(
                code::NOT_FOUND,
                format!(
                    "{} has no operation '{}' (have: {})",
                    r.app,
                    r.op,
                    prof.ops.keys().cloned().collect::<Vec<_>>().join(", ")
                ),
            )
        })?;
        if op.effect.needs_confirm() && !r.confirm {
            return Err(err(
                code::UNAUTHORIZED,
                format!("'{}' is {}: the caller must confirm this call explicitly", r.op, op.effect.name()),
            ));
        }
        let vals = apps::bind(&op, &r.args).map_err(|e| err(code::BAD_REQUEST, e))?;
        let need = match r.require.as_deref() {
            None => 0,
            Some(l) => apps::LEVELS
                .iter()
                .position(|x| *x == l)
                .ok_or_else(|| err(code::BAD_REQUEST, format!("require: one of {}", apps::LEVELS[1..].join(", "))))?,
        };
        let writes = op.steps.iter().any(Step::sends_input);
        let s = self.session(&r.session, if writes { Need::Write } else { Need::Read })?;
        let mut run = Run::default();
        run.res.app = r.app.clone();
        run.res.op = r.op.clone();
        let o = self.screen(&s, None).await?;
        run.last_input_rev = o.revision;
        let rows = o.text.unwrap_or_default();
        let now = prof.states_on(&rows);
        let missing: Vec<_> = op.requires.iter().filter(|x| !now.contains(x)).cloned().collect();
        let present: Vec<_> = op.forbids.iter().filter(|x| now.contains(x)).cloned().collect();
        let compat = self.compatibility(&prof, &r.op, &op, &s, r.assume_compatible).await;
        run.res.compatibility = compat.as_ref().unwrap_or_else(|e| e).clone();
        let outcome = if let Err(e) = compat {
            Err(fail("incompatible", format!("{e}; nothing was sent")))
        } else if !missing.is_empty() || !present.is_empty() {
            let mut why = Vec::new();
            if !missing.is_empty() {
                why.push(format!("needs {}", missing.join(", ")));
            }
            if !present.is_empty() {
                why.push(format!("not while {}", present.join(", ")));
            }
            let now = if now.is_empty() { "no known state".to_string() } else { now.join(", ") };
            Err(fail("precondition", format!("{} (now: {now}); nothing was sent", why.join("; "))))
        } else {
            self.run_steps(&prof, &op, &vals, &s, &mut run, 0).await
        };
        if outcome.is_ok()
            && let Some(v) = &op.verify
        {
            // templates fill text and gone only: a value never becomes part of a regex
            let mut v = v.clone();
            v.text = v.text.map(|t| apps::fill(&t, &vals));
            v.gone = v.gone.map(|t| apps::fill(&t, &vals));
            match self.wait_cond(&prof, &s, &v, 5000, run.last_input_rev).await {
                Ok(()) => run.state_verified = true,
                Err(e) => {
                    run.res.error = Some(p::OpError {
                        step: None,
                        code: "verify".into(),
                        message: format!("the end state was not reached: {e}"),
                        delivered: run.delivered,
                        hint: None,
                    })
                }
            }
        }
        if let Err(mut e) = outcome {
            e.delivered = run.delivered;
            run.res.error = Some(e);
        }
        let o = self.screen(&s, None).await?;
        run.res.states = prof.states_on(&o.text.unwrap_or_default());
        run.res.revision = o.revision;
        run.res.ok = run.res.error.is_none();
        run.res.verification = if !run.res.ok {
            if run.delivered { "delivered" } else { "none" }
        } else if run.external {
            "external"
        } else if run.state_verified {
            "state"
        } else if run.observed {
            "observed"
        } else if run.delivered {
            "delivered"
        } else {
            "none"
        }
        .into();
        if let Some(e) = run.res.error.as_mut() {
            e.hint = Some(hint(&e.code, e.delivered).into());
        }
        let got = apps::LEVELS.iter().position(|x| *x == run.res.verification).unwrap_or(0);
        if run.res.ok && got < need {
            run.res.ok = false;
            run.res.error = Some(p::OpError {
                step: None,
                code: "unverified".into(),
                message: format!(
                    "reached '{}', required '{}' (this operation can reach '{}' at most)",
                    run.res.verification,
                    apps::LEVELS[need],
                    apps::verifies(&prof, &op)
                ),
                delivered: run.delivered,
                hint: None,
            });
        }
        to_value(run.res)
    }

    /// Is this session running the app the profile describes? Program name first; then, if the profile
    /// declares `identify`, the program's own report of what it is (cached per session).
    async fn compatibility(
        &self,
        prof: &Profile,
        name: &str,
        op: &OpDef,
        s: &Session,
        assume: bool,
    ) -> Result<String, String> {
        if assume {
            return Ok("assumed by the caller (not checked)".into());
        }
        let programs = prof.programs();
        let Some(l) = apps::launch(&s.argv) else {
            return Err(format!(
                "this session's command (`{}`) is not a recognised way of starting an application: the program \
                 itself, `env NAME=value ... program`, or a script run by an interpreter; pass assume_compatible \
                 to run it anyway",
                s.argv.join(" ")
            ));
        };
        let at = l.app;
        if !programs.contains(&apps::prog_name(&s.argv[at])) {
            return Err(format!(
                "this session runs `{}`, not {} (profile '{}'); pass assume_compatible to run it anyway",
                apps::prog_name(&s.argv[at]),
                programs.join(" or "),
                prof.app.name
            ));
        }
        let Some(id) = &prof.app.identify else {
            return Ok(format!("program name `{}` (version not identified)", apps::prog_name(&s.argv[at])));
        };
        // keyed by the rules too: a reinstalled profile with other variants asks again
        let key = format!("{}:{:?}:{:?}", prof.app.name, id.args, id.variants);
        let cached = s.identity.lock().unwrap().get(&key).cloned();
        let (variant, line) = match cached {
            Some(v) => v,
            None => {
                if !self.scope.admin {
                    return Err("only the owner can identify the program (app.identify runs it)".into());
                }
                let v = identify(s, &l, id).await;
                s.identity.lock().unwrap().insert(key, v.clone());
                v
            }
        };
        let Some(variant) = variant else {
            return Err(format!(
                "`{} {}` matched none of {} ({line})",
                apps::prog_name(&s.argv[at]),
                id.args.join(" "),
                id.variants.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        };
        if !op.variants.is_empty() && !op.variants.contains(&variant) {
            return Err(format!(
                "'{name}' was checked with {} only; this is {variant} ({line})",
                op.variants.join(", ")
            ));
        }
        Ok(format!("{variant} ({line})"))
    }

    fn run_steps<'a>(
        &'a mut self,
        prof: &'a Profile,
        op: &'a OpDef,
        vals: &'a BTreeMap<String, String>,
        s: &'a Arc<Session>,
        run: &'a mut Run,
        depth: usize,
    ) -> BoxFut<'a, Result<(), p::OpError>> {
        Box::pin(async move {
            for st in op.steps.iter().filter(|st| st.check.is_some()) {
                let b = self.probe(st, vals, s).await?;
                run.baselines.insert(st as *const Step as usize, b);
            }
            for st in &op.steps {
                let i = run.res.steps.len();
                let mut rep = p::StepReport { step: i, action: st.action().into(), ..Default::default() };
                if let Some(c) = &st.when {
                    let o = self.screen(s, None).await.map_err(|e| fail(&e.code, e.message))?;
                    if !Self::holds(prof, c, &o.text.unwrap_or_default(), o.exited, o.revision, run.last_input_rev) {
                        rep.skipped = true;
                        rep.ok = true;
                        rep.detail = "condition not met".into();
                        run.res.steps.push(rep);
                        continue;
                    }
                }
                let r = self.step(prof, op, st, vals, s, run, depth, &mut rep).await;
                rep.ok = r.is_ok();
                run.res.steps.push(rep);
                if let Err(mut e) = r {
                    e.step.get_or_insert(i);
                    return Err(e);
                }
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn step(
        &mut self,
        prof: &Profile,
        op: &OpDef,
        st: &Step,
        vals: &BTreeMap<String, String>,
        s: &Arc<Session>,
        run: &mut Run,
        depth: usize,
        rep: &mut p::StepReport,
    ) -> Result<(), p::OpError> {
        let f = |t: &str| apps::fill(t, vals);
        let sid = s.id.clone();
        if let Some(keys) = &st.keys {
            let n: u64 = match &st.repeat {
                Some(r) => {
                    f(r).trim().parse().map_err(|_| fail("bad_args", format!("repeat '{}' is not a number", f(r))))?
                }
                None => 1,
            };
            if n > apps::MAX_REPEAT {
                return Err(fail("bad_args", format!("repeat {n} is more than {}", apps::MAX_REPEAT)));
            }
            let one: Vec<String> = keys.iter().map(|k| f(k)).collect();
            for k in &one {
                crate::keys::parse(k).map_err(|e| fail("bad_args", e))?;
            }
            let all: Vec<String> = (0..n).flat_map(|_| one.clone()).collect();
            rep.detail = if n > 1 { format!("{} ×{n}", one.join(" ")) } else { one.join(" ") };
            if !all.is_empty() {
                self.send(&sid, json!({ "keys": all }), run).await?;
            }
        } else if let Some(t) = &st.text {
            let v = f(t);
            if v.contains(['\n', '\r']) {
                return Err(fail("bad_args", "typed text cannot contain a newline (use a paste step)"));
            }
            rep.detail = format!("{} characters", v.chars().count());
            self.send(&sid, json!({ "text": v }), run).await?;
        } else if let Some(t) = &st.paste {
            let v = f(t);
            rep.detail = format!("{} characters", v.chars().count());
            self.send(&sid, json!({ "paste": v }), run).await?;
        } else if let Some(t) = &st.click {
            let v = f(t);
            rep.detail = format!("\"{v}\"");
            self.send(&sid, json!({ "action": "click", "target": { "find": v, "nth": st.nth } }), run).await?;
        } else if let Some(t) = &st.select {
            let v = f(t);
            let max = 40;
            if run.delivered && !run.observed {
                // input just went out: let the app react before select reads the screen (a quiet check alone can
                // pass before the app has started redrawing)
                let moved = p::Condition { revision_gt: Some(run.last_input_rev), ..Default::default() };
                self.wait_any(s, vec![moved], 500).await;
                self.wait_any(s, vec![p::Condition { quiet_ms: Some(60), ..Default::default() }], 500).await;
            }
            let w = st.within.as_deref().map(f);
            let r = self.select_on(s, &v, st.nth, w.as_deref(), st.next.as_deref(), st.prev.as_deref(), max).await;
            rep.detail = format!("\"{v}\" in {} keys ({})", r.keys_sent, r.evidence);
            if r.keys_sent > 0 {
                run.delivered = true;
                run.last_input_rev = r.revision;
            }
            if let Some(e) = r.error {
                return Err(e);
            }
            run.observed = true;
        } else if let Some(c) = st.wait.as_ref().or(st.expect.as_ref()) {
            let mut c = c.clone();
            c.text = c.text.map(|t| f(&t));
            c.gone = c.gone.map(|t| f(&t));
            let expect = st.expect.is_some();
            let ms = st.timeout_ms.unwrap_or(if expect { 3000 } else { 10_000 }).min(600_000);
            rep.detail = describe_cond(&c);
            self.wait_cond(prof, s, &c, ms, run.last_input_rev)
                .await
                .map_err(|e| fail(if expect { "expectation" } else { "timeout" }, format!("{}: {e}", rep.detail)))?;
            if run.delivered {
                run.observed = true;
            }
        } else if let Some(r) = &st.read {
            let o = self.screen(s, r.history).await.map_err(|e| fail(&e.code, e.message))?;
            let mut rows = o.history.unwrap_or_default();
            rows.extend(o.text.unwrap_or_default());
            let text = read_region(&rows, r).map_err(|e| fail("not_found", e))?;
            rep.detail = format!("{} lines", text.lines().count());
            run.res.returns.insert(st.into.clone().unwrap_or_else(|| "text".into()), json!(text));
        } else if st.check.is_some() {
            // a check only reads, so it may be repeated until the app's own work lands (lazygit runs
            // `git add` in the background); the operation itself is never repeated
            let before = run.baselines.get(&(st as *const Step as usize)).cloned().unwrap_or_default();
            let deadline =
                tokio::time::Instant::now() + Duration::from_millis(st.timeout_ms.unwrap_or(3000).min(120_000));
            loop {
                let now = self.probe(st, vals, s).await?;
                rep.detail = now.why.clone();
                if now.holds && now.progressed(&before) {
                    break;
                }
                if tokio::time::Instant::now() >= deadline {
                    let why = if now.holds && before.holds {
                        format!(
                            "{}: already true before the operation and unchanged, so it does not show this run's effect",
                            now.why
                        )
                    } else {
                        now.why
                    };
                    return Err(fail("check_failed", why));
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            run.external = true;
        } else if let Some(argv) = &st.exec {
            self.admin("running a command").map_err(|e| fail(&e.code, e.message))?;
            let argv = fill_argv(argv, vals)?;
            rep.detail = argv.join(" ");
            {
                let ms = st.timeout_ms.unwrap_or(30_000).min(120_000);
                let (status, out) =
                    run_command(argv, s.cwd.clone(), ms).await.map_err(|e| fail("command_failed", e))?;
                if status != Some(0) {
                    return Err(fail("command_failed", format!("exit status {status:?}: {}", out.trim())));
                }
                if let Some(k) = &st.into {
                    run.res.returns.insert(k.clone(), json!(out));
                }
            }
        } else if let Some(name) = &st.op {
            if depth >= apps::MAX_DEPTH {
                return Err(fail("refused", "operations nest too deeply"));
            }
            let sub = prof.ops.get(name).ok_or_else(|| fail("not_found", format!("no op {name}")))?;
            if sub.effect > op.effect {
                return Err(fail(
                    "refused",
                    format!("'{name}' is {}, more than this op's {}", sub.effect.name(), op.effect.name()),
                ));
            }
            let args = st.args.iter().map(|(k, v)| (k.clone(), json!(f(v)))).collect();
            let sv = apps::bind(sub, &args).map_err(|e| fail("bad_args", e))?;
            rep.detail = name.clone();
            self.run_steps(prof, sub, &sv, s, run, depth + 1).await?;
        }
        Ok(())
    }

    /// `select`: reach a visible item with the app's navigation keys, watching which highlight moves.
    pub(super) async fn select(&mut self, params: Value) -> Result<Value, ErrorBody> {
        let sp: p::SelectParams = parse(params)?;
        let s = self.session(&sp.session, Need::Write)?;
        let r = self
            .select_on(
                &s,
                &sp.target,
                sp.nth,
                sp.within.as_deref(),
                sp.next.as_deref(),
                sp.prev.as_deref(),
                sp.max_keys.unwrap_or(40).min(200),
            )
            .await;
        to_value(r)
    }

    #[allow(clippy::too_many_arguments)] // simplification: the select parameters, a struct if it grows
    pub(super) async fn select_on(
        &mut self,
        s: &Arc<Session>,
        target: &str,
        nth: Option<usize>,
        within: Option<&str>,
        next: Option<&str>,
        prev: Option<&str>,
        max_keys: u32,
    ) -> p::SelectResult {
        let mut out = p::SelectResult { evidence: "none".into(), ..Default::default() };
        let done = |mut out: p::SelectResult, code: &str, msg: String| {
            out.error = Some(p::OpError {
                step: None,
                code: code.into(),
                message: msg,
                delivered: out.keys_sent > 0,
                hint: None,
            });
            out
        };
        let Ok(mut o) = self.screen(s, None).await else { return done(out, "internal", "no screen".into()) };
        if !scope(&mut o, within) {
            return done(out, "not_found", format!("no box titled \"{}\" on screen", within.unwrap_or_default()));
        }
        out.revision = o.revision;
        let mut t = match locate(&o, target, nth) {
            Locate::Ambiguous(n) => {
                return done(out, "ambiguous", format!("\"{target}\" is visible {n} times; give nth"));
            }
            Locate::At(t) => Some(t),
            Locate::None => None,
        };
        let mut learned = s.focus_bg.lock().unwrap().clone();
        if learned.is_none() && highlights(&o, None).len() > 1 && t.is_some_and(|t| on_target(&o, t, None).is_some()) {
            // several highlights, one on the target: which is the focus? Probe one key forward and back.
            let (f, b) = (next.unwrap_or("down"), prev.unwrap_or("up"));
            for k in [f, b] {
                if let Err(e) = self.req("input", json!({ "session": s.id, "keys": [k] })).await {
                    return done(out, &e.code, e.message);
                }
                out.keys_sent += 1;
                let moved = p::Condition { revision_gt: Some(o.revision), ..Default::default() };
                if self.wait_any(s, vec![moved], 1500).await {
                    let quiet = p::Condition { quiet_ms: Some(40), ..Default::default() };
                    self.wait_any(s, vec![quiet], 600).await;
                }
                let Ok(mut o2) = self.screen(s, None).await else { return done(out, "internal", "no screen".into()) };
                scope(&mut o2, within);
                let before = highlights(&o, None);
                let mv: Vec<_> =
                    highlights(&o2, None).into_iter().filter(|h| !before.iter().any(|x| same_hl(x, h))).collect();
                if learned.is_none() && mv.len() == 1 {
                    learned = mv[0].bg.clone();
                    out.observed.push(format!(
                        "{k}: the highlight that moves is the focus (bg {})",
                        learned.as_deref().unwrap_or("?")
                    ));
                }
                o = o2;
            }
            *s.focus_bg.lock().unwrap() = learned.clone();
            out.revision = o.revision;
            t = match locate(&o, target, nth) {
                Locate::At(x) => Some(x),
                _ => t,
            };
        }
        if let Some(h) = t.and_then(|t| on_target(&o, t, learned.as_deref())) {
            out.ok = true;
            out.evidence = if learned.is_some() { "observed".into() } else { h.evidence.clone() };
            out.focus = Some(h);
            return out;
        }
        let hls = highlights(&o, learned.as_deref());
        // direction: towards the target from the nearest highlight; horizontal if they share a row
        let horizontal = t.is_some_and(|t| hls.iter().any(|h| h.row == t.0)) && next.is_none();
        let (fwd, back) = match (next, prev) {
            (Some(n), Some(p)) => (n.to_string(), p.to_string()),
            (Some(n), None) => (n.to_string(), "up".to_string()),
            _ if horizontal => ("right".to_string(), "left".to_string()),
            _ => ("down".to_string(), "up".to_string()),
        };
        let start_back = match t {
            Some(t) if !horizontal => hls.iter().map(|h| h.row).min().is_some_and(|r| r > t.0),
            Some(t) => hls.iter().filter(|h| h.row == t.0).all(|h| h.col > t.1),
            None => false,
        };
        let mut key = if start_back { back.clone() } else { fwd.clone() };
        let (mut reversals, mut best, mut lost, mut stuck) = (0, u32::MAX, 0, 0);
        while out.keys_sent < max_keys {
            if let Err(e) = self.req("input", json!({ "session": s.id, "keys": [key] })).await {
                return done(out, &e.code, e.message);
            }
            out.keys_sent += 1;
            let moved = p::Condition { revision_gt: Some(o.revision), ..Default::default() };
            let changed = self.wait_any(s, vec![moved], 1500).await;
            if changed {
                let quiet = p::Condition { quiet_ms: Some(40), ..Default::default() };
                self.wait_any(s, vec![quiet], 600).await;
            }
            let Ok(mut o2) = self.screen(s, None).await else { return done(out, "internal", "no screen".into()) };
            scope(&mut o2, within);
            out.revision = o2.revision;
            let before = highlights(&o, None);
            let after = highlights(&o2, None);
            let moving: Vec<&p::Element> = after.iter().filter(|h| !before.iter().any(|b| same_hl(b, h))).collect();
            let focus = (moving.len() == 1).then(|| moving[0].clone());
            if let Some(f) = &focus
                && learned.is_none()
            {
                learned = f.bg.clone();
                *s.focus_bg.lock().unwrap() = learned.clone();
            }
            if let (Some(f), Some(b)) = (&focus, before.iter().find(|b| !after.iter().any(|a| same_hl(a, b)))) {
                let dir = match (f.row.cmp(&b.row), f.col.cmp(&b.col)) {
                    (std::cmp::Ordering::Greater, _) => "down",
                    (std::cmp::Ordering::Less, _) => "up",
                    (_, std::cmp::Ordering::Greater) => "right",
                    (_, std::cmp::Ordering::Less) => "left",
                    _ => "in place",
                };
                let fact = format!("{key}: focus moves {dir}");
                if !out.observed.contains(&fact) {
                    out.observed.push(fact);
                }
            }
            let t2 = match locate(&o2, target, nth) {
                Locate::At(x) => Some(x),
                // the item's name can show up twice once it is focused (a title bar, a preview): the
                // occurrence under the learned focus is the one we were moving to
                Locate::Ambiguous(n) => match all_hits(&o2, target)
                    .into_iter()
                    .filter(|h| on_target(&o2, *h, learned.as_deref()).is_some())
                    .collect::<Vec<_>>()[..]
                {
                    [h] if learned.is_some() => Some(h),
                    _ => return done(out, "ambiguous", format!("\"{target}\" is now visible {n} times")),
                },
                Locate::None => None,
            };
            if let Some(h) = t2.and_then(|t| on_target(&o2, t, learned.as_deref())) {
                out.ok = true;
                out.evidence = if !out.observed.is_empty() { "observed".into() } else { h.evidence.clone() };
                out.focus = Some(h);
                return out;
            }
            let screen_same = o2.text == o.text && moving.is_empty();
            if screen_same {
                stuck += 1;
                // an end of the list (or a key the app ignores): try the other way once, then give up
                if stuck >= 2 || reversals >= 2 {
                    return done(out, "no_progress", format!("'{key}' changed nothing; \"{target}\" was not reached"));
                }
                reversals += 1;
                key = if key == fwd { back.clone() } else { fwd.clone() };
                best = u32::MAX;
            } else {
                stuck = 0;
            }
            match (t2, &focus) {
                (Some(tt), Some(f)) => {
                    lost = 0;
                    let d = if horizontal { tt.1.abs_diff(f.col) as u32 } else { tt.0.abs_diff(f.row) as u32 };
                    if d > best && !screen_same {
                        // overshoot or wrong way (a wrapping list): reverse, at most twice
                        reversals += 1;
                        if reversals > 2 {
                            return done(
                                out,
                                "no_progress",
                                format!("the highlight does not converge on \"{target}\""),
                            );
                        }
                        key = if key == fwd { back.clone() } else { fwd.clone() };
                    }
                    best = best.min(d);
                }
                (None, _) if t.is_some() => {
                    lost += 1;
                    if lost >= 3 {
                        return done(out, "target_lost", format!("\"{target}\" disappeared while navigating"));
                    }
                }
                _ => {}
            }
            t = t2.or(t);
            o = o2;
        }
        done(out, "no_progress", format!("\"{target}\" not reached within {max_keys} keys"))
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AppSave {
    app: String,
    /// A whole profile in TOML. With `merge`, its states and ops are added to the existing candidate (or a
    /// copy of the installed profile); same-named ones are replaced.
    toml: String,
    #[serde(default)]
    merge: bool,
}

/// Save a taught or imported profile as a candidate. Candidates are never trusted automatically.
pub(super) fn app_save(a: AppSave) -> Result<Value, ErrorBody> {
    let bad = |e: String| err(code::BAD_REQUEST, e);
    let new = apps::parse(&a.toml).map_err(bad)?;
    if new.app.name != a.app {
        return Err(bad(format!("app.name is '{}', expected '{}'", new.app.name, a.app)));
    }
    let prof = if a.merge {
        let mut base = apps::load(&a.app, true).or_else(|_| apps::load(&a.app, false)).unwrap_or_else(|_| new.clone());
        base.states.extend(new.states);
        base.ops.extend(new.ops);
        for (k, v) in [(&mut base.app.tools, new.app.tools), (&mut base.app.provenance, new.app.provenance)] {
            for x in v {
                if !k.contains(&x) {
                    k.push(x);
                }
            }
        }
        base
    } else {
        new
    };
    // say what actually changed: a model re-saved an identical definition 31 times while "fixing" it (operations experiments)
    let old = apps::load(&a.app, true).ok();
    let mut changed: Vec<String> = Vec::new();
    for (k, v) in &prof.ops {
        if old.as_ref().and_then(|o| o.ops.get(k)).map(|x| json!(x)) != Some(json!(v)) {
            changed.push(format!("ops.{k}"));
        }
    }
    for (k, v) in &prof.states {
        if old.as_ref().and_then(|o| o.states.get(k)).map(|x| json!(x)) != Some(json!(v)) {
            changed.push(format!("states.{k}"));
        }
    }
    let path = apps::save(&prof, true).map_err(bad)?;
    let note = if changed.is_empty() {
        "NOTHING CHANGED: identical to the candidate already saved. Testing it again gives the same result."
    } else {
        "saved as a candidate: run it with candidate=true to test; the user trusts it with `atermon profile trust`"
    };
    Ok(json!({ "saved": path.display().to_string(), "trusted": false, "ops": prof.ops.keys().collect::<Vec<_>>(),
        "changed": changed, "note": note, "warnings": apps::warnings(&prof) }))
}

/// Translate raw terminal input (an attached human) into named keys and text.
fn decode(bytes: &[u8]) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let key = |k: &str| Step { keys: Some(vec![k.to_string()]), ..Default::default() };
    let text = String::from_utf8_lossy(bytes);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let k: Option<String> = match c {
            '\r' | '\n' => Some("enter".into()),
            '\t' => Some("tab".into()),
            '\x7f' | '\x08' => Some("backspace".into()),
            '\x1b' => {
                let rest: String = chars.clone().take(3).collect();
                let table = [
                    ("[A", "up"),
                    ("[B", "down"),
                    ("[C", "right"),
                    ("[D", "left"),
                    ("OA", "up"),
                    ("OB", "down"),
                    ("OC", "right"),
                    ("OD", "left"),
                    ("[H", "home"),
                    ("[F", "end"),
                    ("[5~", "pageup"),
                    ("[6~", "pagedown"),
                    ("[3~", "delete"),
                    ("[Z", "shift+tab"),
                ];
                match table.iter().find(|(seq, _)| rest.starts_with(seq)) {
                    Some((seq, name)) => {
                        for _ in 0..seq.len() {
                            chars.next();
                        }
                        Some(name.to_string())
                    }
                    None if chars.peek().is_some_and(|c| c.is_ascii_graphic()) && !rest.starts_with('[') => {
                        Some(format!("alt+{}", chars.next().unwrap()))
                    }
                    None => Some("esc".into()),
                }
            }
            c if (c as u32) < 0x20 => Some(format!("ctrl+{}", ((c as u8) + b'a' - 1) as char)),
            _ => None,
        };
        match (k, out.last_mut()) {
            (Some(k), _) => out.push(key(&k)),
            (None, Some(Step { text: Some(t), .. })) => t.push(c),
            (None, _) => out.push(Step { text: Some(c.to_string()), ..Default::default() }),
        }
    }
    out
}

impl Conn {
    /// Read what a check step looks at, once. Owner only (it reads files or runs a program).
    async fn probe(&self, st: &Step, vals: &BTreeMap<String, String>, s: &Session) -> Result<Probe, p::OpError> {
        let c = st.check.as_ref().expect("a check step");
        self.admin("a check (it reads a file or runs a program)").map_err(|e| fail(&e.code, e.message))?;
        // parameter values are literal text inside the pattern: `.*` must not make a check pass
        let esc = vals.iter().map(|(k, v)| (k.clone(), regex::escape(v))).collect();
        let re = match &c.regex {
            Some(r) => Some(
                regex::Regex::new(&format!("(?m){}", apps::fill(r, &esc)))
                    .map_err(|e| fail("bad_profile", e.to_string()))?,
            ),
            None => None,
        };
        let want = c.contains.as_ref().map(|t| apps::fill(t, vals));
        if let Some(f) = &c.file {
            let rel = apps::fill(f, vals);
            let path = scoped_file(s.cwd.as_deref(), &rel)?;
            let text = match std::fs::metadata(&path) {
                Err(_) => None,
                Ok(m) if m.len() > 1 << 20 => return Err(fail("check_failed", format!("{rel} is larger than 1 MiB"))),
                Ok(_) => Some(String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()).to_string()),
            };
            let Some(text) = text else {
                return Ok(Probe { file: true, why: format!("{rel} does not exist"), ..Default::default() });
            };
            let count = match (&want, &re) {
                (Some(w), _) if !w.is_empty() => text.matches(w.as_str()).count(),
                (_, Some(r)) => r.find_iter(&text).count(),
                _ => 1,
            };
            let what = want.as_ref().map(|w| format!("{w:?}")).or(re.as_ref().map(|r| format!("/{}/", r.as_str())));
            let why = format!("{rel} contains {} {count} time(s)", what.unwrap_or_default());
            return Ok(Probe { holds: count > 0, count, file: true, why, ..Default::default() });
        }
        let argv = fill_argv(&c.exec, vals)?;
        let (status, out) =
            run_command(argv.clone(), s.cwd.clone(), 30_000).await.map_err(|e| fail("command_failed", e))?;
        let holds = status == Some(0) && re.as_ref().is_none_or(|r| r.is_match(&out));
        Ok(Probe { holds, out, why: format!("{} (exit {status:?})", argv.join(" ")), ..Default::default() })
    }
}

/// Run `argv` + `id.args` (no shell, 10 s, in the session's directory) and match its output against the
/// variants. On Linux, when the program is the session's own process, the binary it actually runs
/// (`/proc/PID/exe`) is asked, not whatever the name resolves to now.
/// Runs the session's own executable (as resolved when it started, refused if the file changed since)
/// with the session's environment and directory: `program --version`, or `interpreter script --version`.
async fn identify(s: &Session, l: &apps::Launch, id: &apps::Identify) -> (Option<String>, String) {
    let Some(exe) = &s.exe else {
        return (None, "the session's program file was not found when it started".into());
    };
    if apps::Exe::of(exe.path.clone()).as_ref() != Some(exe) {
        return (None, "the program file changed since the session started (updated?): its version is unknown".into());
    }
    let mut cmd = tokio::process::Command::new(&exe.path);
    #[cfg(unix)]
    cmd.arg0(&s.argv[l.exe]); // multi-call binaries (vi, busybox) look at argv[0]
    cmd.args(&s.argv[l.exe + 1..=l.app]).args(&id.args).env_remove("ATERMON_SOCKET").envs(&s.env);
    cmd.envs(l.env.iter().map(|(k, v)| (k, v))).stdin(std::process::Stdio::null()).kill_on_drop(true);
    if let Some(d) = &s.cwd {
        cmd.current_dir(d);
    }
    let out = match tokio::time::timeout(Duration::from_secs(10), cmd.output()).await {
        Ok(Ok(o)) => [o.stdout, o.stderr].concat(),
        Ok(Err(e)) => return (None, format!("could not run it: {e}")),
        Err(_) => return (None, "no answer within 10 s".into()),
    };
    let text = String::from_utf8_lossy(&out[..out.len().min(8192)]).to_string();
    let line: String =
        text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no output").chars().take(80).collect();
    let v = id.variants.iter().find(|(_, re)| regex::Regex::new(re).is_ok_and(|r| r.is_match(&text)));
    (v.map(|(k, _)| k.clone()), line)
}

/// A profile-named file, relative to the session's working directory and inside it: no absolute paths,
/// no `..`. Checks read it; nothing is executed.
fn scoped_file(cwd: Option<&std::path::Path>, rel: &str) -> Result<std::path::PathBuf, p::OpError> {
    use std::path::Component;
    let p = std::path::Path::new(rel);
    if rel.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(fail("bad_args", format!("check file {rel:?}: a relative path inside the session's directory")));
    }
    let cwd = cwd.ok_or_else(|| fail("check_failed", "the session's working directory is unknown"))?;
    let full = cwd.join(p);
    // a symlink inside the directory must not lead out of it (a missing file is checked as missing)
    if let (Ok(real), Ok(root)) = (full.canonicalize(), cwd.canonicalize())
        && !real.starts_with(&root)
    {
        return Err(fail("bad_args", format!("check file {rel:?} leads outside the session's directory")));
    }
    Ok(full)
}

/// A safe next step for a failed operation. Nothing here is done automatically.
fn hint(code: &str, delivered: bool) -> &'static str {
    match (code, delivered) {
        ("incompatible", _) => {
            "the session runs another program or version: check `atermon ls`; if you have confirmed the profile \
             fits, rerun with --assume-compatible"
        }
        ("precondition", _) => {
            "the app is not in a state this operation starts from: look (`atermon observe SESSION`), bring it \
             there, then run it again"
        }
        ("bad_args", false) => "fix the arguments (`atermon APP` shows each operation's parameters); nothing was sent",
        ("unverified", _) => {
            "it ran, but only weaker evidence was available: check the outcome yourself, or use an operation \
             that verifies more"
        }
        ("ambiguous", false) => "the target appears more than once: pass nth, or a profile with `within`",
        ("check_failed", true) => {
            "input reached the app, but the expected outcome was not found: inspect the app and the files \
             before running it again (it may have done part of the work)"
        }
        (_, true) => {
            "input already reached the app: look at it (`atermon observe SESSION`) before running anything \
             again; repeating may repeat the effect"
        }
        (_, false) => "nothing was sent: look at the app (`atermon observe SESSION`), then run it again",
    }
}

/// Row indices whose text differs (rows present in only one screen count as changed).
fn changed_rows(a: &[String], b: &[String]) -> Vec<usize> {
    (0..a.len().max(b.len())).filter(|&i| a.get(i) != b.get(i)).collect()
}

impl Conn {
    /// While `record.start` is on, keep each input with the screen it was sent on.
    pub(super) async fn record(&self, s: &Session, payload: &crate::session::Payload) {
        use crate::session::Payload;
        if s.recording.lock().unwrap().is_none() {
            return;
        }
        // the screen this input is sent on is the one after the previous input took effect: agents send
        // back to back, so wait for the app to react, then settle (only while recording). Neither "quiet"
        // nor "a new revision" is enough on its own: quiet passes at once if the screen was quiet before the
        // previous input, and a clock moves the revision with no input at all.
        self.settle_previous(s).await;
        let Ok(o) = self.screen(s, None).await else { return };
        let rev = o.revision;
        let learned = s.focus_bg.lock().unwrap().clone();
        let focus: Vec<String> = highlights(&o, learned.as_deref()).into_iter().map(|h| h.text).collect();
        let before = o.text.unwrap_or_default();
        let steps = match payload {
            Payload::Keys(k) => vec![Step { keys: Some(k.clone()), ..Default::default() }],
            Payload::Text(t) => vec![Step { text: Some(t.clone()), ..Default::default() }],
            Payload::Paste(t) => vec![Step { paste: Some(t.clone()), ..Default::default() }],
            Payload::Bytes(b) => decode(b),
        };
        if let Some(r) = s.recording.lock().unwrap().as_mut() {
            for step in steps {
                if r.len() < 1000 {
                    r.push(apps::DemoEvent {
                        step,
                        before: before.clone(),
                        focus: focus.clone(),
                        rev,
                        attributed: None,
                    });
                }
            }
        }
    }

    /// Bounded waits, while recording: until rows that were stable without input (or the highlights) change after the last
    /// input (500 ms at most; an input may have no visible effect), then until the screen is quiet (60 ms,
    /// 500 ms at most). Marks the last event `attributed` accordingly.
    async fn settle_previous(&self, s: &Session) {
        let prev = s
            .recording
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|r| r.last().map(|e| (e.rev, e.before.clone(), e.focus.clone())));
        if let Some((mut seen, before, focus)) = prev {
            let volatile = s.volatile_rows.lock().unwrap().clone();
            let end = Instant::now() + Duration::from_millis(500);
            let mut hit = false;
            while let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
                let moved = p::Condition { revision_gt: Some(seen), ..Default::default() };
                if !self.wait_any(s, vec![moved], left.as_millis().max(1) as u64).await {
                    break;
                }
                // whole frames only: an app that clears and redraws (or ConPTY passing it on in pieces)
                // shows every row changed mid-frame
                self.wait_any(s, vec![p::Condition { quiet_ms: Some(30), ..Default::default() }], 100).await;
                let Ok(o) = self.screen(s, None).await else { break };
                seen = o.revision;
                // a selection move is often colour only (dialog, whiptail): a moved highlight counts too
                let learned = s.focus_bg.lock().unwrap().clone();
                let now: Vec<String> = highlights(&o, learned.as_deref()).into_iter().map(|h| h.text).collect();
                if now != focus
                    || !changed_rows(&before, &o.text.unwrap_or_default()).iter().all(|r| volatile.contains(r))
                {
                    hit = true;
                    break;
                }
            }
            if let Some(e) = s.recording.lock().unwrap().as_mut().and_then(|r| r.last_mut()) {
                e.attributed = Some(hit);
            }
        }
        let quiet = p::Condition { quiet_ms: Some(60), ..Default::default() };
        self.wait_any(s, vec![quiet], 500).await;
    }

    /// `record.start`: watch the screen briefly with no input, to learn which rows change by themselves.
    pub(super) async fn record_start(&self, s: &Session) -> Result<(), ErrorBody> {
        let first = self.screen(s, None).await?;
        let base = first.text.unwrap_or_default();
        let (mut seen, mut rows) = (first.revision, Vec::new());
        let end = Instant::now() + Duration::from_millis(300);
        while let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
            let moved = p::Condition { revision_gt: Some(seen), ..Default::default() };
            if !self.wait_any(s, vec![moved], left.as_millis().max(1) as u64).await {
                break;
            }
            // whole frames only: an app that clears and redraws (or ConPTY passing it on in pieces)
            // shows every row changed mid-frame
            self.wait_any(s, vec![p::Condition { quiet_ms: Some(30), ..Default::default() }], 100).await;
            let o = self.screen(s, None).await?;
            seen = o.revision;
            rows.extend(changed_rows(&base, &o.text.unwrap_or_default()));
        }
        rows.sort_unstable();
        rows.dedup();
        *s.volatile_rows.lock().unwrap() = rows;
        *s.recording.lock().unwrap() = Some(Vec::new());
        Ok(())
    }

    pub(super) async fn record_stop(&mut self, s: &Session, r: p::RecordStopParams) -> Result<Value, ErrorBody> {
        if s.recording.lock().unwrap().is_none() {
            return Err(err(code::BAD_REQUEST, "not recording"));
        }
        self.settle_previous(s).await;
        let events = s.recording.lock().unwrap().take().ok_or_else(|| err(code::BAD_REQUEST, "not recording"))?;
        let inputs: Vec<Value> = events
            .iter()
            .map(|e| {
                let what = serde_json::to_value(&e.step).unwrap_or_default();
                let effect = match e.attributed {
                    Some(true) => "changed stable rows after this input",
                    Some(false) => "no change in stable rows within 500 ms",
                    None => "not observed",
                };
                json!({ "input": what, "effect": effect })
            })
            .collect();
        let unattributed = events.iter().filter(|e| e.attributed == Some(false)).count();
        // let the last input's effect settle before taking the final screen
        let quiet = p::Condition { quiet_ms: Some(300), ..Default::default() };
        self.wait_any(s, vec![quiet], 3000).await;
        let lo = self.screen(s, None).await?;
        let learned = s.focus_bg.lock().unwrap().clone();
        let last_focus: Vec<String> = highlights(&lo, learned.as_deref()).into_iter().map(|h| h.text).collect();
        let last = lo.text.unwrap_or_default();
        let (Some(app), Some(op)) = (r.app.as_deref(), r.op.as_deref()) else {
            let demo = apps::demo_from_events(&events, &last, &last_focus, None, &r.params);
            return Ok(json!({ "steps": demo.steps, "inputs": inputs }));
        };
        let bad = |e: String| err(code::BAD_REQUEST, e);
        if !apps::valid_name(app) || !apps::valid_name(op) {
            return Err(bad("app and op names: lowercase letters, digits, '-' and '_'".into()));
        }
        let effect: apps::Effect = serde_json::from_value(json!(r.effect.as_deref().unwrap_or("change")))
            .map_err(|_| bad("effect: read, navigate, input, change, submit, destructive or authorize".into()))?;
        let mut prof = apps::load(app, true).or_else(|_| apps::load(app, false)).unwrap_or_else(|_| apps::Profile {
            app: apps::AppInfo {
                name: app.into(),
                programs: s.argv.first().map(|a| apps::prog_name(a).to_string()).into_iter().collect(),
                ..Default::default()
            },
            states: Default::default(),
            ops: Default::default(),
        });
        let demo = apps::demo_from_events(&events, &last, &last_focus, Some(&prof), &r.params);
        // keep the demonstration (steps, states, lines that appeared: not whole screens) to generalise later
        let ddir = apps::dir().join("demos").join(app);
        let n = std::fs::read_dir(&ddir).map(|d| d.count()).unwrap_or(0);
        let dpath = ddir.join(format!("{op}-{}.json", n + 1));
        apps::write_private(&dpath, &serde_json::to_string_pretty(&demo).unwrap_or_default()).map_err(bad)?;
        let mut demos: Vec<apps::Demo> = std::fs::read_dir(&ddir)
            .map(|d| {
                d.flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{op}-")) && e.path() != dpath)
                    .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                    .filter_map(|t| serde_json::from_str(&t).ok())
                    .collect()
            })
            .unwrap_or_default();
        demos.retain(|d: &apps::Demo| d.params.keys().eq(demo.params.keys()));
        demos.insert(0, demo);
        demos.truncate(8);
        let (opdef, mut notes) = apps::compile(&demos, r.description.as_deref().unwrap_or(op), effect).map_err(bad)?;
        if unattributed > 0 {
            notes.push(format!(
                "{unattributed} input(s) showed no change in stable rows within 500 ms (see `inputs`): they may do \
                 nothing, or act later; review those steps"
            ));
        }
        prof.ops.insert(op.to_string(), opdef.clone());
        let line = format!("{op}: compiled from {} demonstration(s)", demos.len());
        prof.app.provenance.retain(|l| !l.starts_with(&format!("{op}: ")));
        prof.app.provenance.push(line);
        let path = apps::save(&prof, true).map_err(bad)?;
        let mut one = toml::Table::new();
        one.insert(op.to_string(), toml::Value::try_from(&opdef).map_err(|e| bad(e.to_string()))?);
        let mut wrap = toml::Table::new();
        wrap.insert("ops".into(), toml::Value::Table(one));
        Ok(json!({
            "saved": path.display().to_string(),
            "demonstrations": demos.len(),
            "op_toml": toml::to_string_pretty(&wrap).unwrap_or_default(),
            "notes": notes,
            "inputs": inputs,
        }))
    }

    fn profiles_for(&self, argv0: Option<&str>) -> Vec<(apps::Profile, bool, bool)> {
        apps::list()
            .into_iter()
            .filter_map(|(n, cand)| apps::load(&n, cand).ok().map(|p| (p, cand)))
            .map(|(p, cand)| {
                let m = argv0.is_some_and(|a| p.programs().contains(&apps::prog_name(a)));
                (p, cand, m)
            })
            .collect()
    }

    pub(super) fn app_list(&mut self, r: p::AppListParams) -> Result<Value, ErrorBody> {
        let argv0 = match &r.session {
            Some(k) => self.session(k, Need::Read)?.argv.first().cloned(),
            None => None,
        };
        let apps: Vec<Value> = self
            .profiles_for(argv0.as_deref())
            .into_iter()
            .filter(|(_, cand, _)| !cand || self.scope.admin)
            .map(|(p, cand, m)| {
                json!({ "name": p.app.name, "description": p.app.description, "trusted": !cand,
                        "ops": p.ops.keys().collect::<Vec<_>>(), "matches_session": m })
            })
            .collect();
        Ok(
            json!({ "apps": apps, "dir": if self.scope.admin { Some(apps::dir().display().to_string()) } else { None } }),
        )
    }

    /// For an outline: the trusted profile whose program this session runs, its states now, and which
    /// operations are available. Empty when no profile matches.
    pub(super) async fn outline_ops(&mut self, s: &Session) -> String {
        use std::fmt::Write as _;
        let Some(prof) = apps::list()
            .into_iter()
            .filter(|(_, cand)| !cand)
            .filter_map(|(n, _)| apps::load(&n, false).ok())
            .find(|p| apps::program_index(&s.argv, &p.programs()).is_some())
        else {
            return "operations: no installed profile for this program (`atermon profile list`)\n".into();
        };
        let r = p::AppDescribeParams { app: prof.app.name.clone(), session: Some(s.id.clone()), candidate: false };
        let Ok(d) = self.app_describe(r).await else { return String::new() };
        let mut out = String::new();
        let now: Vec<&str> = d["states_now"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let _ = writeln!(
            out,
            "profile {} · state: {}",
            prof.app.name,
            if now.is_empty() { "none recognised".to_string() } else { now.join(", ") }
        );
        for o in d["ops"].as_array().into_iter().flatten() {
            let args: Vec<&str> = o["positional"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let why: Vec<&str> = o["why"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let _ = writeln!(
                out,
                "  {}({}) {}{}",
                o["name"].as_str().unwrap_or_default(),
                args.join(", "),
                if why.is_empty() { "available".to_string() } else { format!("unavailable: {}", why.join("; ")) },
                if o["confirm"] == true { " · needs confirmation" } else { "" },
            );
        }
        out
    }

    pub(super) async fn app_describe(&mut self, r: p::AppDescribeParams) -> Result<Value, ErrorBody> {
        if r.candidate {
            self.admin("reading a candidate profile")?;
        }
        let prof = apps::load(&r.app, r.candidate).map_err(|e| err(code::NOT_FOUND, e))?;
        let mut compat: BTreeMap<String, String> = BTreeMap::new();
        let now = match &r.session {
            Some(k) => {
                let s = self.session(k, Need::Read)?;
                for (name, op) in &prof.ops {
                    if let Err(e) = self.compatibility(&prof, name, op, &s, false).await {
                        compat.insert(name.clone(), format!("incompatible: {e}"));
                    }
                }
                Some(prof.states_on(&self.screen(&s, None).await?.text.unwrap_or_default()))
            }
            None => None,
        };
        let ops: Vec<Value> =
            prof.ops
                .iter()
                .map(|(name, op)| {
                    let why: Vec<String> =
                        now.iter()
                            .flat_map(|now| {
                                op.requires.iter().filter(|x| !now.contains(x)).map(|x| format!("needs {x}")).chain(
                                    op.forbids.iter().filter(|x| now.contains(x)).map(|x| format!("not while {x}")),
                                )
                            })
                            .chain(compat.get(name).cloned())
                            .collect();
                    json!({
                        "name": name, "description": op.description, "effect": op.effect.name(), "via": apps::via(op),
                        "params": apps::schema(op), "positional": op.params.iter().map(|(k, _)| k).collect::<Vec<_>>(),
                        "requires": op.requires, "forbids": op.forbids,
                        "available": now.as_ref().map(|_| why.is_empty()), "why": why,
                        "confirm": op.effect.needs_confirm(), "status": op.status, "evidence": op.evidence,
                        "verifies": apps::verifies(&prof, op), "variants": op.variants,
                        "commands": apps::commands(&prof, op),
                    })
                })
                .collect();
        Ok(json!({
            "app": prof.app.name, "description": prof.app.description, "trusted": !r.candidate,
            "programs": prof.programs(), "tools": prof.app.tools, "tested_with": prof.app.tested_with,
            "provenance": prof.app.provenance, "limitations": prof.app.limitations,
            "identify": prof.app.identify,
            "states": prof.states.iter().map(|(k, v)| json!({ "name": k, "description": v.description })).collect::<Vec<_>>(),
            "states_now": now, "ops": ops,
        }))
    }
}

pub(super) fn describe_cond(c: &Cond) -> String {
    let mut v = Vec::new();
    if let Some(x) = &c.text {
        v.push(format!("text \"{x}\""));
    }
    if let Some(x) = &c.regex {
        v.push(format!("regex /{x}/"));
    }
    if let Some(x) = &c.gone {
        v.push(format!("gone \"{x}\""));
    }
    if let Some(x) = &c.state {
        v.push(format!("state {x}"));
    }
    if let Some(x) = &c.not_state {
        v.push(format!("not state {x}"));
    }
    if c.change {
        v.push("screen changed".into());
    }
    if let Some(x) = c.quiet_ms {
        v.push(format!("quiet {x} ms"));
    }
    if c.exit {
        v.push("exited".into());
    }
    v.join(", ")
}

enum Locate {
    None,
    At((u16, u16, u16)),
    Ambiguous(usize),
}

/// Crop an observation to the box whose title contains `within` (a panel, like a locator scoped to a
/// container): text outside it is blanked, elements outside it dropped. False when there is no such box.
fn scope(o: &mut p::Observation, within: Option<&str>) -> bool {
    let Some(w) = within else { return true };
    let Some(b) = o.elements.iter().find(|e| e.kind == "box" && e.text.contains(w)).cloned() else {
        *o.text.get_or_insert_with(Vec::new) = Vec::new();
        o.elements.clear();
        return false;
    };
    let (r0, r1, c0, c1) = (b.row, b.row + b.height.unwrap_or(1), b.col, b.col + b.width);
    for (r, line) in o.text.iter_mut().flatten().enumerate() {
        let r = r as u16;
        *line = line
            .chars()
            .enumerate()
            .map(|(c, ch)| if (r0..r1).contains(&r) && (c0..c1).contains(&(c as u16)) { ch } else { ' ' })
            .collect();
    }
    o.elements.retain(|e| (r0..r1).contains(&e.row) && (c0..c1).contains(&e.col));
    true
}

/// (row, start col, end col) of the target text. simplification: columns are character offsets, which equal cell
/// columns for narrow text; a wide character before the target shifts it (use `nth` or refs there).
fn all_hits(o: &p::Observation, target: &str) -> Vec<(u16, u16, u16)> {
    let mut hits = Vec::new();
    for (r, line) in o.text.iter().flatten().enumerate() {
        for (b, _) in line.match_indices(target) {
            let c = line[..b].chars().count() as u16;
            hits.push((r as u16, c, c + target.chars().count() as u16));
        }
    }
    hits
}

fn locate(o: &p::Observation, target: &str, nth: Option<usize>) -> Locate {
    let hits = all_hits(o, target);
    match (nth, hits.len()) {
        (_, 0) => Locate::None,
        (Some(n), _) => hits.get(n).map_or(Locate::None, |h| Locate::At(*h)),
        (None, 1) => Locate::At(hits[0]),
        (None, n) => Locate::Ambiguous(n),
    }
}

/// Focus candidates: highlights, and rows led by a pointer glyph (`❯ Dark mode`), whose style is
/// `marker:<glyph>`. With `bg`, only those in the learned focus style. Which one is the focus is decided by
/// watching what moves, never by appearance alone.
pub(super) fn highlights(o: &p::Observation, bg: Option<&str>) -> Vec<p::Element> {
    let mut v: Vec<p::Element> = o.elements.iter().filter(|e| e.kind == "highlight").cloned().collect();
    for (r, line) in o.text.iter().flatten().enumerate() {
        let body = line.trim_start();
        let lead = line.len() - body.len();
        let Some(m) = body.chars().next().filter(|c| "❯›>▸▶►→➜".contains(*c)) else { continue };
        if lead > 6 || !body[m.len_utf8()..].starts_with(' ') {
            continue;
        }
        let col = line[..lead].chars().count() as u16;
        v.push(p::Element {
            kind: "marker".into(),
            row: r as u16,
            col,
            width: (line.trim_end().chars().count() as u16).saturating_sub(col),
            text: body.trim_end().to_string(),
            evidence: "heuristic".into(),
            bg: Some(format!("marker:{m}")),
            ..Default::default()
        });
    }
    v.retain(|e| bg.is_none_or(|b| e.bg.as_deref() == Some(b)));
    v
}

fn same_hl(a: &p::Element, b: &p::Element) -> bool {
    (a.row, a.col, a.width, &a.text) == (b.row, b.col, b.width, &b.text)
}

fn on_target(o: &p::Observation, (row, c0, c1): (u16, u16, u16), bg: Option<&str>) -> Option<p::Element> {
    highlights(o, bg).into_iter().find(|h| h.row == row && h.col < c1 && c0 < h.col + h.width.max(1))
}

fn read_region(rows: &[String], r: &apps::ReadSpec) -> Result<String, String> {
    let mut v: Vec<&String> = apps::region(rows, r.rows).iter().collect();
    if let Some(a) = &r.after {
        let re = regex::Regex::new(a).map_err(|e| e.to_string())?;
        let i = v.iter().rposition(|l| re.is_match(l)).ok_or_else(|| format!("no line matches /{a}/"))?;
        v.drain(..if r.inclusive { i } else { i + 1 });
    }
    if let Some(b) = &r.before {
        let re = regex::Regex::new(b).map_err(|e| e.to_string())?;
        if let Some(i) = v.iter().position(|l| re.is_match(l)) {
            v.truncate(i);
        }
    }
    let lines: Vec<&str> = v.iter().map(|l| l.trim_end()).collect();
    let start = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(start, |i| i + 1);
    Ok(lines[start..end].join("\n"))
}

/// Fill a command's arguments. A value may not start with '-' where the template didn't: a parameter must
/// never become an option of the program (`--exec=...`).
fn fill_argv(argv: &[String], vals: &BTreeMap<String, String>) -> Result<Vec<String>, p::OpError> {
    argv.iter()
        .map(|a| {
            let v = apps::fill(a, vals);
            if v.starts_with('-') && !a.starts_with('-') {
                Err(fail("bad_args", format!("argument '{v}' would be read as an option")))
            } else {
                Ok(v)
            }
        })
        .collect()
}

/// Run a program directly (no shell), with a time limit and bounded output.
async fn run_command(
    argv: Vec<String>,
    cwd: Option<std::path::PathBuf>,
    ms: u64,
) -> Result<(Option<i32>, String), String> {
    let mut cmd = tokio::process::Command::new(&argv[0]);
    cmd.args(&argv[1..]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let out = tokio::time::timeout(Duration::from_millis(ms), cmd.output())
        .await
        .map_err(|_| format!("{} did not finish within {ms} ms", argv[0]))?
        .map_err(|e| format!("{}: {e}", argv[0]))?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.len() > 256 * 1024 {
        let cut = (0..=256 * 1024).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
        text.truncate(cut);
    }
    Ok((out.status.code(), text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_between_markers() {
        let rows: Vec<String> = ["> q", "⏺ one", "  two", "", "╭──", "│ >"].iter().map(|s| s.to_string()).collect();
        let r = apps::ReadSpec { after: Some("^> ".into()), before: Some("^╭".into()), ..Default::default() };
        assert_eq!(read_region(&rows, &r).unwrap(), "⏺ one\n  two");
        let mut v = BTreeMap::new();
        v.insert("p".to_string(), "--exec=x".to_string());
        assert!(fill_argv(&["git".into(), "add".into(), "{p}".into()], &v).is_err());
        assert!(fill_argv(&["git".into(), "--".into(), "{p}".into()], &v).is_err());
        v.insert("p".to_string(), "README.md".to_string());
        assert_eq!(fill_argv(&["git".into(), "add".into(), "--".into(), "{p}".into()], &v).unwrap()[3], "README.md");
    }
}
