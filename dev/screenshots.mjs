// SPDX-License-Identifier: Apache-2.0
// Screenshots for the README: one Midnight Commander session in a desktop browser (full link) and on a phone
// (view-only share link). usage: ATERMON_BIN=target/release/atermon node examples/screenshots.mjs OUT_DIR
// Needs Playwright and mc. Runs in a throwaway directory so nothing about the host appears.
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const { chromium, devices } = createRequire(import.meta.url)("playwright");
const BIN = path.resolve(process.env.ATERMON_BIN || "target/release/atermon");
const OUT = path.resolve(process.argv[2] || ".");
const home = fs.mkdtempSync(path.join(os.tmpdir(), "atermon-shots-"));
for (const d of ["project/src", "project/docs", "photos"]) fs.mkdirSync(path.join(home, d), { recursive: true });
for (const f of ["project/README.md", "project/src/main.rs", "project/src/view.rs", "project/docs/guide.md", "notes.txt"])
  fs.writeFileSync(path.join(home, f), "x\n".repeat(40));
const env = { ...process.env, HOME: home, LANG: "C.UTF-8" };
const run = (...a) => execFileSync(BIN, a, { encoding: "utf8", cwd: home, env });
const url = (s) => s.match(/https?:\/\/\S+/)[0];

run("run", "--detach", "--name", "files", "--cols", "100", "--rows", "30", "--", "mc", "-u", home, path.join(home, "project"));
const full = url(run("web", "--addr", "127.0.0.1:0", "files"));
const share = url(run("share", "files"));
const browser = await chromium.launch();
for (const [name, ctx, link] of [
  ["desktop", { viewport: { width: 1100, height: 660 } }, full],
  ["phone", devices["iPhone 13"], share],
]) {
  const p = await (await browser.newContext(ctx)).newPage();
  await p.goto(link);
  await p.waitForTimeout(2500); // ponytail: fixed settle instead of a readiness check
  await p.screenshot({ path: path.join(OUT, `${name}-mc.png`) });
}
await browser.close();
run("rm", "files");
console.log("ok");
