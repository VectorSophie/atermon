// SPDX-License-Identifier: AGPL-3.0-only
// Browser client: same protocol as every other client, over a WebSocket.
"use strict";
const $ = (id) => document.getElementById(id);
const tok = new URLSearchParams(location.hash.slice(1)).get("token") || sessionStorage.getItem("atermon-token");
if (tok) { sessionStorage.setItem("atermon-token", tok); history.replaceState(null, "", location.pathname + location.search); }

const BASE_FONT = 14;
const term = new Terminal({ cursorBlink: true, scrollback: 5000, fontSize: BASE_FONT,
  fontFamily: "ui-monospace, Menlo, Consolas, 'DejaVu Sans Mono', monospace" });
term.open($("term"));
const enc = new TextEncoder();
const b64 = (bytes) => { let s = ""; for (const b of bytes) s += String.fromCharCode(b); return btoa(s); };
const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

let ws, me, scope = null, current = null, controller = null, nextId = 1, fatal = false;
const pending = new Map();
const setStatus = (t) => { $("status").textContent = t; };
const call = (method, params = {}) => new Promise((resolve, reject) => {
  const id = nextId++;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params }));
});
const canWrite = () => !scope || scope.write;
const mayType = () => current && canWrite() && (controller == null || controller === me);

function render() {
  const mine = controller === me;
  $("control").textContent = mine ? "Release control" : "Take control";
  $("control").disabled = !current || !canWrite();
  $("fit").disabled = !mayType();
  $("pick").hidden = !!(scope && scope.session);
  $("new").hidden = !!(scope && scope.session);
  const mode = $("mode");
  mode.hidden = !current;
  mode.className = "badge" + (!canWrite() ? " view" : mine ? " you" : "");
  mode.textContent = !canWrite() ? "view only" : mine ? "you have control" : controller == null ? "shared input" : "watching";
  if (current) {
    const who = controller == null ? "nobody" : mine ? "you" : `client ${controller}`;
    setStatus(`${current.name} · ${current.cols}×${current.rows} · control: ${who}`);
    document.title = `${current.name} · atermon`;
  }
}

// Scale the font so the application's full width fits this window (phones, small windows).
function fitFont() {
  const avail = $("term").clientWidth - 8;
  term.options.fontSize = BASE_FONT;
  const cell = term.element.querySelector(".xterm-screen").clientWidth / term.cols;
  if (cell > 0 && term.cols * cell > avail) term.options.fontSize = Math.max(6, Math.floor(BASE_FONT * avail / (term.cols * cell)));
}
window.addEventListener("resize", fitFont);

function paint(snap) {
  term.reset();
  term.resize(snap.cols, snap.rows);
  term.write(snap.vt || "");
  fitFont();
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
  if (want && sessions.some((s) => s.id === want || s.name === want)) {
    sel.value = want;
    if (!current || current.id !== want) await attach(want);
  } else if (!sessions.length) {
    current = null;
    setStatus(scope && scope.session ? "this application has ended" : "no sessions yet: launch one above");
  }
}

async function attach(id) {
  if (current) await call("session.detach", { session: current.id }).catch(() => {});
  const info = await call("session.get", { session: id });
  const snap = await call("session.attach", { session: info.id, output: true, strip_queries: true });
  current = info; controller = info.controller;
  paint(snap);
  render();
  term.focus();
}

function onEvent(ev) {
  if (!current || ev.session !== current.id) return;
  switch (ev.event) {
    case "output": term.write(unb64(ev.data)); break;
    case "resync": paint(ev.snapshot); break;
    case "resized": current.cols = ev.cols; current.rows = ev.rows; term.resize(ev.cols, ev.rows); fitFont(); render(); break;
    case "control": controller = ev.controller; render(); break;
    case "control_requested": if (controller === me) setStatus(`client ${ev.by} asks for control`); break;
    case "exited": setStatus(`${current.name} exited${ev.exit_code != null ? " with code " + ev.exit_code : ""}`); break;
  }
}

// One-shot modifiers from the key bar apply to the next key typed on the (soft) keyboard.
const mods = { ctrl: false, alt: false };
function toggle(m) { mods[m] = !mods[m]; $(m).setAttribute("aria-pressed", String(mods[m])); term.focus(); }
$("ctrl").onclick = () => toggle("ctrl");
$("alt").onclick = () => toggle("alt");
function applyMods(d) {
  if (!mods.ctrl && !mods.alt) return enc.encode(d);
  let bytes = enc.encode(d);
  if (mods.ctrl && d.length === 1) {
    const c = d.toLowerCase().charCodeAt(0);
    if (c >= 97 && c <= 122) bytes = Uint8Array.of(c - 96);
    else if ("@[\\]^_".includes(d)) bytes = Uint8Array.of(d.charCodeAt(0) - 64);
  }
  if (mods.alt) bytes = Uint8Array.of(0x1b, ...bytes);
  if (mods.ctrl) toggle("ctrl");
  if (mods.alt) toggle("alt");
  return bytes;
}

function send(params) {
  if (!mayType()) { if (current && !canWrite()) setStatus("view only: input is disabled"); return; }
  call("input", { session: current.id, ...params }).catch((e) => setStatus(e.message));
}
term.onData((d) => send({ bytes: b64(applyMods(d)) }));
term.onBinary((d) => send({ bytes: b64(Uint8Array.from(d, (c) => c.charCodeAt(0) & 255)) }));
for (const b of document.querySelectorAll("#keys [data-k]")) {
  b.onclick = () => {
    let k = b.dataset.k;
    if (mods.ctrl && !k.includes("+")) k = "ctrl+" + k;
    if (mods.alt && !k.includes("+")) k = "alt+" + k;
    if (mods.ctrl) toggle("ctrl");
    if (mods.alt) toggle("alt");
    send({ keys: [k] });
    term.focus();
  };
}

$("sessions").onchange = (e) => attach(e.target.value).catch((e) => setStatus(e.message));
$("refresh").onclick = () => refresh().catch((e) => setStatus(e.message));
$("control").onclick = () => {
  if (!current) return;
  const m = controller === me ? "control.release" : "control.acquire";
  call(m, { session: current.id, force: m === "control.acquire" && !(scope && scope.session) })
    .catch((e) => setStatus(e.message));
};
$("fit").onclick = () => {
  if (!current) return;
  term.options.fontSize = BASE_FONT;
  const screen = term.element.querySelector(".xterm-screen");
  const w = screen.clientWidth / term.cols, h = screen.clientHeight / term.rows;
  const box = $("term");
  const cols = Math.max(20, Math.floor((box.clientWidth - 8) / w));
  const rows = Math.max(5, Math.floor((box.clientHeight - 8) / h));
  call("session.resize", { session: current.id, cols, rows }).catch((e) => setStatus(e.message));
};
$("new").onsubmit = (e) => {
  e.preventDefault();
  const argv = $("cmd").value.trim().split(/\s+/).filter(Boolean);
  if (!argv.length) return;
  call("session.create", { argv, cols: term.cols, rows: term.rows })
    .then((s) => { $("cmd").value = ""; return refresh(s.id); })
    .catch((e) => setStatus(e.message));
};

function connect() {
  ws = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`);
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.event) return onEvent(msg);
    const p = pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    msg.error ? p.reject(Object.assign(new Error(`${msg.error.code}: ${msg.error.message}`), { code: msg.error.code })) : p.resolve(msg.result);
  };
  ws.onopen = async () => {
    try {
      const h = await call("hello", { client: "atermon-web", token: tok });
      me = h.client_id;
      scope = h.scope || null;
      current = null;
      const only = scope && scope.session;
      await refresh(only || new URLSearchParams(location.search).get("s"));
    } catch (e) {
      if (e.code === "unauthorized") { fatal = true; setStatus("this link is invalid, expired or was revoked"); ws.close(); }
      else setStatus(e.message);
    }
  };
  ws.onclose = () => {
    for (const p of pending.values()) p.reject(new Error("disconnected"));
    pending.clear();
    if (fatal) return;
    if (current) setStatus("disconnected; reconnecting…");
    // a revoked share closes the socket: the retry's hello reports it
    setTimeout(connect, 1000);
  };
}
if (!tok) setStatus("missing token: open the link printed by `atermon web` or `atermon share`");
else connect();
