//! CLI for application operations: `atermon <app> [op] [args]`, `atermon profile ...`, `atermon learn`.
// SPDX-License-Identifier: AGPL-3.0-only

use crate::apps;
use atermon_protocol::client::Client;
use clap::Subcommand;
use serde_json::{Value, json};
use std::process::ExitCode;

type Res = Result<ExitCode, Box<dyn std::error::Error>>;

#[derive(Subcommand)]
pub enum ProfileCmd {
    /// Installed and candidate profiles
    List,
    /// Print a profile (TOML)
    Show {
        name: String,
        #[arg(long)]
        candidate: bool,
    },
    /// Add a profile file as an untrusted candidate (review it, then `trust` it)
    Install { file: std::path::PathBuf },
    /// Validate a profile file and show what it can do, without installing it
    Check { file: std::path::PathBuf },
    /// Promote a candidate to installed, after showing what it can do
    Trust {
        name: String,
        /// Confirm (otherwise only the summary is shown)
        #[arg(long)]
        yes: bool,
    },
    /// Delete a profile (and, with --demos, its recorded demonstrations)
    Remove {
        name: String,
        #[arg(long)]
        candidate: bool,
        #[arg(long)]
        demos: bool,
    },
    /// Where profiles live
    Dir,
}

pub fn profile(cmd: ProfileCmd) -> Res {
    match cmd {
        ProfileCmd::List => {
            let all = apps::list();
            if all.is_empty() {
                println!("no profiles in {}", apps::dir().display());
            }
            for (n, cand) in all {
                match apps::load(&n, cand) {
                    Ok(p) => println!(
                        "{n:<14} {:<10} {:>2} ops  {}",
                        if cand { "candidate" } else { "installed" },
                        p.ops.len(),
                        p.app.description
                    ),
                    Err(e) => println!("{n:<14} invalid    {e}"),
                }
            }
        }
        ProfileCmd::Show { name, candidate } => {
            let p = apps::load(&name, candidate)?;
            print!("{}", toml::to_string_pretty(&p)?);
        }
        ProfileCmd::Install { file } => {
            let p = apps::parse(&std::fs::read_to_string(&file)?).map_err(|e| format!("{}: {e}", file.display()))?;
            let path = apps::save(&p, true)?;
            summary(&p);
            println!(
                "\nsaved as a candidate: {}\ntrust it with `atermon profile trust {} --yes`",
                path.display(),
                p.app.name
            );
        }
        ProfileCmd::Check { file } => {
            let p = apps::parse(&std::fs::read_to_string(&file)?).map_err(|e| format!("{}: {e}", file.display()))?;
            summary(&p);
            println!(
                "
valid; not installed"
            );
        }
        ProfileCmd::Trust { name, yes } => {
            let p = apps::load(&name, true)?;
            summary(&p);
            if !yes {
                println!("\nnot trusted yet: re-run with --yes to install it");
                return Ok(ExitCode::from(1));
            }
            std::fs::rename(apps::path(&name, true), apps::path(&name, false))?;
            println!("\ninstalled {}", apps::path(&name, false).display());
        }
        ProfileCmd::Remove { name, candidate, demos } => {
            if !apps::valid_name(&name) {
                return Err("invalid name".into());
            }
            let f = apps::path(&name, candidate);
            if f.exists() {
                std::fs::remove_file(&f)?;
                println!("removed {}", f.display());
            }
            let d = apps::dir().join("demos").join(&name);
            if demos && d.exists() {
                std::fs::remove_dir_all(&d)?;
                println!("removed {}", d.display());
            }
        }
        ProfileCmd::Dir => println!("{}", apps::dir().display()),
    }
    Ok(ExitCode::SUCCESS)
}

/// What a profile can do, for the person deciding whether to trust it.
fn summary(p: &apps::Profile) {
    println!("{}: {}", p.app.name, p.app.description);
    if !p.app.command.is_empty() {
        println!("  starts:   {}", p.app.command.join(" "));
    }
    if !p.app.tools.is_empty() {
        println!("  may run:  {}  (exec/check steps, no shell)", p.app.tools.join(", "));
    }
    for l in &p.app.provenance {
        println!("  source:   {l}");
    }
    for (n, op) in &p.ops {
        let cmds: Vec<String> = op
            .steps
            .iter()
            .filter_map(|s| s.exec.as_ref().or(s.check.as_ref().map(|c| &c.exec)))
            .filter(|a| !a.is_empty()) // file checks run nothing
            .map(|a| a.join(" "))
            .collect();
        println!(
            "  {n:<12} {:<11} {} steps, verifies: {}{}  {}",
            op.effect.name(),
            op.steps.len(),
            apps::verifies(p, op),
            if cmds.is_empty() { String::new() } else { format!(", runs: {}", cmds.join("; ")) },
            op.description
        );
    }
}

/// `atermon learn SESSION` starts recording; `--stop --app A --op O` compiles it into a candidate op.
#[allow(clippy::too_many_arguments)]
pub fn learn(
    c: &mut Client,
    session: String,
    stop: bool,
    app: Option<String>,
    op: Option<String>,
    param: Vec<String>,
    description: Option<String>,
    effect: Option<String>,
) -> Res {
    if !stop {
        c.call("record.start", json!({ "session": session }))?;
        eprintln!("recording input to {session} (from every client). Do the task once, then:");
        eprintln!("  atermon learn {session} --stop --app NAME --op NAME [--param name=value-you-used]");
        return Ok(ExitCode::SUCCESS);
    }
    let params: serde_json::Map<String, Value> =
        param.iter().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), json!(v))).collect();
    let r = c.call(
        "record.stop",
        json!({ "session": session, "app": app, "op": op, "params": params, "description": description, "effect": effect }),
    )?;
    match r.get("op_toml").and_then(Value::as_str) {
        Some(t) => {
            print!("{t}");
            for n in r["notes"].as_array().into_iter().flatten() {
                eprintln!("note: {}", n.as_str().unwrap_or_default());
            }
            eprintln!(
                "saved to {} (candidate; test with `atermon {} {} --candidate ...`)",
                r["saved"].as_str().unwrap_or_default(),
                app.unwrap_or_default(),
                op.unwrap_or_default()
            );
        }
        None => println!("{}", serde_json::to_string_pretty(&r["steps"])?),
    }
    Ok(ExitCode::SUCCESS)
}

const APP_USAGE: &str = "usage: atermon APP [OP [ARGS...]] [--session S] [--name=value ...] [--yes] [--require LEVEL]      [--assume-compatible] [--candidate] [--json]";

/// `atermon <app> [op] [args...]`
pub fn app(c: &mut Client, argv: Vec<String>) -> Res {
    let mut it = argv.into_iter();
    let app = it.next().ok_or(APP_USAGE)?;
    let (mut session, mut json_out, mut yes, mut candidate) = (None, false, false, false);
    let (mut require, mut assume) = (None, false);
    let mut named = serde_json::Map::new();
    let mut pos = Vec::new();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--session" | "-s" => session = Some(it.next().ok_or(APP_USAGE)?),
            "--json" => json_out = true,
            "--yes" | "-y" => yes = true,
            "--candidate" => candidate = true,
            "--require" => require = Some(it.next().ok_or(APP_USAGE)?),
            "--assume-compatible" => assume = true,
            "--help" | "-h" => {
                println!("{APP_USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            x if x.starts_with("--") && x.contains('=') => {
                let (k, v) = x[2..].split_once('=').unwrap();
                named.insert(k.to_string(), json!(v));
            }
            _ => pos.push(a),
        }
    }
    let desc = c.call("app.describe", json!({ "app": app, "candidate": candidate }))?;
    let programs: Vec<String> = serde_json::from_value(desc["programs"].clone()).unwrap_or_default();
    let session = match session {
        Some(s) => Some(s),
        None => find_session(c, &app, &programs)?,
    };
    let op = if pos.is_empty() { None } else { Some(pos.remove(0)) };
    let Some(op) = op else {
        let d = match &session {
            Some(s) => c.call("app.describe", json!({ "app": app, "candidate": candidate, "session": s }))?,
            None => desc,
        };
        if json_out {
            println!("{}", serde_json::to_string_pretty(&d)?);
        } else {
            print_ops(&d, session.as_deref());
        }
        return Ok(ExitCode::SUCCESS);
    };
    let ops = desc["ops"].as_array().cloned().unwrap_or_default();
    let Some(def) = ops.iter().find(|o| o["name"] == op.as_str()) else {
        if op == "start" {
            return Err(format!("{app} has no start command; launch it with `atermon run -n {app} -- ...`").into());
        }
        return Err(format!("{app} has no operation '{op}'; `atermon {app}` lists them").into());
    };
    let order: Vec<String> = serde_json::from_value(def["positional"].clone()).unwrap_or_default();
    if pos.len() > order.len() {
        return Err(format!("{op} takes {} argument(s): {}", order.len(), order.join(", ")).into());
    }
    for (k, v) in order.iter().zip(pos) {
        named.entry(k.clone()).or_insert(json!(v));
    }
    let session =
        session.ok_or_else(|| format!("no running session for {app}; start one with `atermon run -n {app} -- ...`"))?;
    let r = c.call(
        "app.run",
        json!({ "session": session, "app": app, "op": op, "args": named, "confirm": yes, "candidate": candidate,
            "require": require, "assume_compatible": assume }),
    )?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&r)?);
    } else {
        let returns = r["returns"].as_object().cloned().unwrap_or_default();
        if returns.len() == 1 {
            println!("{}", returns.values().next().and_then(Value::as_str).unwrap_or_default());
        } else {
            for (k, v) in &returns {
                println!("{k}: {}", v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()));
            }
        }
        let n = r["steps"].as_array().map_or(0, Vec::len);
        if r["ok"] == true {
            eprintln!("ok · {} · {n} steps · verification: {}", op, r["verification"].as_str().unwrap_or("?"));
            if let Some(c) = r["compatibility"].as_str() {
                eprintln!("  matched: {c}");
            }
        } else {
            let e = &r["error"];
            eprintln!(
                "failed · {op} · {}: {}",
                e["code"].as_str().unwrap_or("?"),
                e["message"].as_str().unwrap_or("?")
            );
            if e["delivered"] == true {
                eprintln!("input already reached {app}: the outcome is uncertain, and nothing was retried");
            }
            if let Some(h) = e["hint"].as_str() {
                eprintln!("next: {h}");
            }
        }
    }
    Ok(if r["ok"] == true { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// The session named like the app, else the only session running one of its programs.
fn find_session(c: &mut Client, app: &str, programs: &[String]) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let list = c.list()?;
    if let Some(s) = list.iter().find(|s| s.name == app && !s.exited) {
        return Ok(Some(s.id.clone()));
    }
    let m: Vec<_> = list
        .iter()
        .filter(|s| !s.exited && s.argv.first().is_some_and(|a| programs.iter().any(|p| p == apps::prog_name(a))))
        .collect();
    match m.len() {
        0 => Ok(None),
        1 => Ok(Some(m[0].id.clone())),
        _ => Err(format!(
            "several sessions run {app} ({}); choose one with --session",
            m.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
        )
        .into()),
    }
}

fn print_ops(d: &Value, session: Option<&str>) {
    println!("{}  {}", d["app"].as_str().unwrap_or_default(), d["description"].as_str().unwrap_or_default());
    if d["trusted"] == false {
        println!("(candidate profile: not trusted by you yet)");
    }
    match (session, d["states_now"].as_array()) {
        (Some(s), Some(st)) => println!(
            "session {s} · state: {}",
            if st.is_empty() {
                "unknown".into()
            } else {
                st.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
            }
        ),
        _ => println!("no running session (availability unknown)"),
    }
    println!("\noperations:");
    for o in d["ops"].as_array().into_iter().flatten() {
        let args: Vec<&str> = o["positional"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let avail = match o["available"].as_bool() {
            Some(true) => "available".to_string(),
            Some(false) => format!(
                "unavailable: {}",
                o["why"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
            ),
            None => String::new(),
        };
        println!(
            "  {}({})  [{}, verifies: {}{}{}]  {}",
            o["name"].as_str().unwrap_or_default(),
            args.join(", "),
            o["effect"].as_str().unwrap_or_default(),
            o["verifies"].as_str().unwrap_or("?"),
            if o["via"] == "command" { ", via command" } else { "" },
            if o["confirm"] == true { ", needs --yes" } else { "" },
            o["description"].as_str().unwrap_or_default(),
        );
        if !avail.is_empty() {
            println!("      {avail}");
        }
    }
    for l in d["provenance"].as_array().into_iter().flatten() {
        println!("\nsource: {}", l.as_str().unwrap_or_default());
    }
}
