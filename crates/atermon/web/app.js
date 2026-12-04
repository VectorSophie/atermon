// SPDX-License-Identifier: AGPL-3.0-only
// Minimal browser client: same protocol as every other client, over a WebSocket.
"use strict";
const $ = (id) => document.getElementById(id);
const tok = new URLSearchParams(location.hash.slice(1)).get("token") || sessionStorage.getItem("atermon-token");
if (tok) { sessionStorage.setItem("atermon-token", tok); history.replaceState(null, "", location.pathname + location.search); }

const term = new Terminal({ cursorBlink: true, scrollback: 5000, fontFamily: "ui-monospace, Menlo, Consolas, monospace" });
term.open($("term"));
const enc = new TextEncoder();
const b64 = (bytes) => { let s = ""; for (const b of bytes) s += String.fromCharCode(b); return btoa(s); };
const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

let ws, me, current = null, controller = null, nextId = 1;
const pending = new Map();
const status = (t) => { $("status").textContent = t; };
const call = (method, params = {}) => new Promise((resolve, reject) => {
  const id = nextId++;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params }));
});

function updateControl() {
  const mine = controller === me;
  $("control").textContent = mine ? "Release control" : "Take control";
  $("control").disabled = !current;
  const who = controller == null ? "nobody (anyone may type)" : mine ? "you" : `client ${controller}`;
  status(current ? `${current.name} · control: ${who}` : "no session");
}

async function refresh(select) {
  const { sessions } = await call("session.list");
  const sel = $("sessions");
  sel.innerHTML = "";
  for (const s of sessions) {
    const o = document.createElement("option");
    o.value = s.id;
    o.textContent = `${s.name} (${s.id})${s.exited ? " [exited]" : ""}`;
    sel.appendChild(o);
  }
  const want = select || (current && current.id) || (sessions[0] && sessions[0].id);
  if (want) { sel.value = want; if (!current || current.id !== want) await attach(want); }
}

async function attach(id) {
  if (current) await call("session.detach", { session: current.id }).catch(() => {});
  const info = await call("session.get", { session: id });
  const snap = await call("session.attach", { session: id, output: true, strip_queries: true });
  current = info; controller = info.controller;
  term.reset();
  term.resize(snap.cols, snap.rows);
  term.write(snap.vt || "");
  updateControl();
  term.focus();
}

function onEvent(ev) {
  if (!current || ev.session !== current.id) return;
  switch (ev.event) {
    case "output": term.write(unb64(ev.data)); break;
    case "resync": term.reset(); term.resize(ev.snapshot.cols, ev.snapshot.rows); term.write(ev.snapshot.vt || ""); break;
    case "resized": term.resize(ev.cols, ev.rows); break;
    case "control": controller = ev.controller; updateControl(); break;
    case "control_requested": if (controller === me) status(`client ${ev.by} asks for control`); break;
    case "exited": status(`${current.name} exited${ev.exit_code != null ? " with code " + ev.exit_code : ""}`); break;
  }
}

function send(bytes) {
  if (!current || (controller != null && controller !== me)) return;
  call("input", { session: current.id, bytes: b64(bytes) }).catch((e) => status(e.message));
}
term.onData((d) => send(enc.encode(d)));
term.onBinary((d) => send(Uint8Array.from(d, (c) => c.charCodeAt(0) & 255)));

$("sessions").onchange = (e) => attach(e.target.value).catch((e) => status(e.message));
$("refresh").onclick = () => refresh().catch((e) => status(e.message));
$("control").onclick = () => {
  if (!current) return;
  const m = controller === me ? "control.release" : "control.acquire";
  call(m, { session: current.id, force: m === "control.acquire" }).catch((e) => status(e.message));
};
$("fit").onclick = () => {
  if (!current) return;
  // ponytail: estimate the cell size from the rendered terminal instead of pulling in the fit addon
  const el = term.element, w = el.clientWidth / term.cols, h = el.clientHeight / term.rows;
  const cols = Math.max(20, Math.floor((window.innerWidth - 16) / w));
  const rows = Math.max(5, Math.floor((window.innerHeight - $("term").offsetTop - 16) / h));
  call("session.resize", { session: current.id, cols, rows }).catch((e) => status(e.message));
};
$("new").onsubmit = (e) => {
  e.preventDefault();
  const argv = $("cmd").value.trim().split(/\s+/).filter(Boolean);
  if (!argv.length) return;
  call("session.create", { argv, cols: term.cols, rows: term.rows })
    .then((s) => { $("cmd").value = ""; return refresh(s.id); })
    .catch((e) => status(e.message));
};

function connect() {
  ws = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`);
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.event) return onEvent(msg);
    const p = pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    msg.error ? p.reject(new Error(`${msg.error.code}: ${msg.error.message}`)) : p.resolve(msg.result);
  };
  ws.onopen = async () => {
    try {
      const h = await call("hello", { client: "atermon-web", token: tok });
      me = h.client_id;
      current = null;
      await refresh(new URLSearchParams(location.search).get("s"));
      if (!current) status("no sessions yet: launch one above");
    } catch (e) { status(e.message); }
  };
  ws.onclose = () => { status("disconnected; retrying…"); setTimeout(connect, 1000); };
}
connect();
