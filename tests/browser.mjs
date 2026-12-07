// SPDX-License-Identifier: AGPL-3.0-only
// Browser-client tests in real headless Chromium (Playwright), against a real daemon.
// usage: ATERMON_BIN=target/release/atermon node tests/browser.mjs [screenshot-dir]
import { createRequire } from "node:module";
import { spawn } from "node:child_process";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// CommonJS resolution honours NODE_PATH (the dev image installs Playwright under /opt/pw)
const { chromium, devices } = createRequire(import.meta.url)("playwright");
const BIN = path.resolve(process.env.ATERMON_BIN || "target/release/atermon");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "atermon-browser-"));
const SOCK = path.join(TMP, "run", "a.sock");
const SHOTS = process.argv[2];
process.env.ATERMON_SOCKET = SOCK;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// --- tiny local-socket client (the owner) ---
function local() {
  const s = net.createConnection(SOCK);
  let buf = "", id = 0;
  const pend = new Map(), events = [];
  s.on("data", (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf("\n")) >= 0) {
      const m = JSON.parse(buf.slice(0, i)); buf = buf.slice(i + 1);
      if (m.event) events.push(m); else { pend.get(m.id)(m); pend.delete(m.id); }
    }
  });
  const call = (method, params = {}) => new Promise((res, rej) => {
    pend.set(++id, (m) => (m.error ? rej(Object.assign(new Error(m.error.code + ": " + m.error.message), { code: m.error.code })) : res(m.result)));
    s.write(JSON.stringify({ id, method, params }) + "\n");
  });
  return { call, close: () => s.end(), events };
}

const results = [];
let bashId;
async function check(name, fn) {
  const t = Date.now();
  try { await fn(); results.push([name, "ok"]); console.log(`ok    ${name} (${Date.now() - t} ms)`); }
  catch (e) { results.push([name, "FAIL"]); console.log(`FAIL  ${name}: ${e.stack || e}`); }
  // a failed check must not leave control held for the next one
  if (bashId) await o.call("control.acquire", { session: bashId, force: true }).then(() => o.call("control.release", { session: bashId })).catch(() => {});
}
const assert = (c, m) => { if (!c) throw new Error(m || "assertion failed"); };

const daemon = spawn(BIN, ["daemon"], { stdio: ["ignore", "ignore", "inherit"] });
for (let i = 0; i < 100 && !fs.existsSync(SOCK); i++) await sleep(50);
const o = local();
await o.call("hello", { client: "owner" });
const web = await o.call("web.start", { addr: "127.0.0.1:0" });
const ENV = { PS1: "$ ", HISTFILE: "/dev/null", LANG: "C.UTF-8" };
const sh = async (name, extra = {}) => {
  const s = await o.call("session.create", { argv: ["bash", "--norc", "--noprofile", "-i"], name, env: ENV, cols: 100, rows: 30, ...extra });
  await o.call("wait", { session: s.id, any: [{ regex: "(?m)^\\$ ?$" }], timeout_ms: 10000 });
  return s.id;
};
const waitText = (session, text, ms = 5000) => o.call("wait", { session, any: [{ text }], timeout_ms: ms });
const waitRe = (session, regex, ms = 5000) => o.call("wait", { session, any: [{ regex }], timeout_ms: ms });

const browser = await chromium.launch();
const desktop = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const phone = await browser.newContext({ ...devices["iPhone 13"] });
const open = async (ctx, url) => {
  const p = await ctx.newPage();
  p.on("pageerror", (e) => console.log("  page error:", e.message));
  await p.goto(url);
  return p;
};
const screenRows = (p) => p.evaluate(() => {
  const b = term.buffer.active, out = [];
  for (let i = 0; i < term.rows; i++) out.push(b.getLine(b.viewportY + i).translateToString(true));
  return out;
});
const waitDom = async (p, text, ms = 5000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { if ((await screenRows(p)).join("\n").includes(text)) return; await sleep(50); }
  const rows = (await screenRows(p)).filter((r) => r.trim());
  throw new Error(`browser never showed ${JSON.stringify(text)}; status: ${await p.textContent("#status")}; rows: ${JSON.stringify(rows.slice(-6))}`);
};
const shot = (p, name) => SHOTS && p.screenshot({ path: path.join(SHOTS, name + ".png") });

bashId = await sh("bash");
const pageUrl = (s) => web.url.replace("/#", `/?s=${s}#`);

await check("full link renders the session and typing reaches the app", async () => {
  const p = await open(desktop, pageUrl(bashId));
  await waitDom(p, "$");
  assert(!(await p.url()).includes("token="), "token must be removed from the address bar");
  await p.click("#term");
  await p.keyboard.type("echo typed-in-browser");
  await p.keyboard.press("Enter");
  await waitRe(bashId, "(?m)^typed-in-browser$");
  await waitDom(p, "typed-in-browser\n");
  await shot(p, "desktop-bash");
  await p.close();
});

await check("browser screen equals the daemon's snapshot (vim, alt screen, Unicode)", async () => {
  const f = path.join(TMP, "u.txt");
  fs.writeFileSync(f, "한글 wide ✓ café é 😀 tab\tend\n");
  const v = await o.call("session.create", { argv: ["vim.basic", "-u", "NONE", "-N", f], env: { LANG: "C.UTF-8" }, cols: 100, rows: 30 });
  await waitText(v.id, "u.txt");
  const p = await open(desktop, pageUrl(v.id));
  await waitDom(p, "한글");
  const snap = await o.call("screen.get", { session: v.id });
  const rows = await screenRows(p);
  const norm = (r) => r.map((x) => x.replace(/\s+$/, ""));
  const diff = norm(snap.text).map((r, i) => [i, r, norm(rows)[i]]).filter(([, a, b]) => a !== b);
  assert(diff.length === 0, "rows differ: " + JSON.stringify(diff.slice(0, 3)));
  await shot(p, "vim-unicode");
  await o.call("input", { session: v.id, text: ":q!\r" });
  await p.close();
});

await check("two clients: control moves between desktop and phone", async () => {
  const a = await open(desktop, pageUrl(bashId));
  const b = await open(phone, pageUrl(bashId));
  await waitDom(a, "$"); await waitDom(b, "$");
  await a.click("#control");
  await a.waitForFunction(() => document.querySelector("#mode").textContent === "you have control");
  await b.waitForFunction(() => document.querySelector("#mode").textContent === "watching");
  const info1 = await o.call("session.get", { session: bashId });
  assert(info1.controller != null, "desktop holds control");
  // the phone types while watching: nothing reaches the app
  await b.click("#term");
  await b.keyboard.type("echo phone-blocked");
  await b.keyboard.press("Enter");
  await sleep(300);
  assert(!(await o.call("screen.get", { session: bashId })).text.join("\n").includes("phone-blocked"), "watcher input leaked");
  // phone takes control (full-access link may take over)
  await b.click("#control");
  await b.waitForFunction(() => document.querySelector("#mode").textContent === "you have control");
  await a.waitForFunction(() => document.querySelector("#mode").textContent === "watching");
  await b.click("#term");
  await b.keyboard.type("echo phone-has-it");
  await b.keyboard.press("Enter");
  await waitRe(bashId, "(?m)^phone-has-it$");
  await waitDom(a, "phone-has-it\n");
  await shot(b, "phone-control");
  await b.click("#control"); // release
  await a.close(); await b.close();
});

await check("phone key bar: Ctrl then c interrupts, arrows recall history", async () => {
  const p = await open(phone, pageUrl(bashId));
  await waitDom(p, "$");
  await p.click("#term");
  await p.keyboard.type("sleep 100");
  await p.keyboard.press("Enter");
  await sleep(200);
  await p.click("#ctrl");
  await p.click("#term");
  await p.keyboard.type("c");
  await waitRe(bashId, "\\^C");
  await p.click("[data-k=up]");
  await waitRe(bashId, "(?m)^\\$ sleep 100$");
  await p.click("[data-k='ctrl+c']");
  await sleep(200);
  const fs1 = await p.evaluate(() => term.options.fontSize);
  const fits = await p.evaluate(() => document.querySelector(".xterm-screen").getBoundingClientRect().width <= window.innerWidth);
  assert(fs1 < 14 && fits, `100 columns fit a phone screen (font ${fs1}, fits=${fits})`);
  await shot(p, "phone-keybar");
  await p.close();
});

await check("view-only share: streams output, ignores input, cannot pick other sessions", async () => {
  const other = await sh("private");
  const share = await o.call("share.create", { session: bashId, write: false });
  const p = await open(phone, share.url);
  await waitDom(p, "$");
  assert((await p.textContent("#mode")) === "view only", "badge");
  assert(await p.isHidden("#pick"), "session picker hidden for a share");
  assert(await p.isDisabled("#control"), "control disabled");
  await p.click("#term");
  await p.keyboard.type("echo viewer-typed");
  await p.keyboard.press("Enter");
  await o.call("input", { session: bashId, text: "echo owner-typed\r" });
  await waitDom(p, "owner-typed\n");
  assert(!(await o.call("screen.get", { session: bashId })).text.join("\n").includes("viewer-typed"), "viewer input leaked");
  const ids = await p.evaluate(async () => (await call("session.list")).sessions.map((s) => s.id));
  assert(ids.length === 1 && ids[0] === bashId && !ids.includes(other), "share lists only its session");
  await shot(p, "share-view-only");
  // revoking disconnects the viewer and the page says so
  await o.call("share.revoke", { id: share.id });
  await p.waitForFunction(() => /revoked/.test(document.querySelector("#status").textContent), null, { timeout: 5000 });
  await shot(p, "share-revoked");
  await p.close();
  await o.call("session.remove", { session: other });
});

await check("write share can type; real mouse click in mc reaches the app", async () => {
  const mc = await o.call("session.create", { argv: ["mc", "-u"], env: { LANG: "C.UTF-8", HOME: TMP }, cols: 100, rows: 30 });
  await waitText(mc.id, "Quit", 15000);
  const share = await o.call("share.create", { session: mc.id, write: true });
  const p = await open(desktop, share.url);
  await waitDom(p, "Quit");
  // locate the bottom-bar "Quit" label (F10) and click its cell with the real mouse
  const rows = await screenRows(p);
  const r = rows.length - 1, c = rows[r].indexOf("Quit");
  assert(c >= 0, "Quit label on the last row");
  const box = await p.locator(".xterm-screen").boundingBox();
  const cw = box.width / 100, ch = box.height / 30;
  await p.mouse.click(box.x + (c + 1.5) * cw, box.y + (r + 0.5) * ch);
  await o.call("wait", { session: mc.id, any: [{ exit: true }], timeout_ms: 5000 });
  await p.close();
  await o.call("session.remove", { session: mc.id });
});

await check("Fit resizes the application to the browser window", async () => {
  const p = await open(desktop, pageUrl(bashId));
  await waitDom(p, "$");
  await p.click("#control");
  await p.waitForFunction(() => document.querySelector("#mode").textContent === "you have control");
  await p.click("#fit");
  await p.waitForFunction(() => term.cols !== 100);
  const info = await o.call("session.get", { session: bashId });
  assert(info.cols > 100 && info.cols === (await p.evaluate(() => term.cols)), `session ${info.cols} cols`);
  await o.call("input", { session: bashId, text: "stty size\r" }).catch(() => {});
  await p.click("#term");
  await p.keyboard.type("stty size");
  await p.keyboard.press("Enter");
  await waitText(bashId, `${info.rows} ${info.cols}`);
  await p.close();
});

await check("bad links: missing token and wrong token say so", async () => {
  const p = await open(desktop, web.base + "/");
  assert(/missing token/.test(await p.textContent("#status")));
  await p.close();
  const q = await open(desktop, web.base + "/#token=00"); // fragment-only navigation would not reload
  await q.waitForFunction(() => /invalid, expired/.test(document.querySelector("#status").textContent));
  await q.close();
});

await browser.close();
await o.call("daemon.shutdown").catch(() => {});
daemon.kill();
const failed = results.filter((r) => r[1] !== "ok").length;
console.log(`\n${results.length - failed}/${results.length} passed`);
process.exit(failed ? 1 : 0);
