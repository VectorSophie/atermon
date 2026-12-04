// @xterm/headless adapter. XTERM_UNICODE=11 loads the Unicode 11 width addon (default xterm.js is Unicode 6).
const fs = require('fs');
const { Terminal } = require('@xterm/headless');
const { SerializeAddon } = require('@xterm/addon-serialize');
const { Unicode11Addon } = require('@xterm/addon-unicode11');
const [trace, cols, rows, repeat = 1] = process.argv.slice(2).map((x, i) => (i ? +x : x));
const u11 = process.env.XTERM_UNICODE === '11';
const b = fs.readFileSync(trace), evs = [];
for (let i = 0; i + 5 <= b.length;) { const n = b.readUInt32LE(i + 1); evs.push([b[i], b.subarray(i + 5, i + 5 + n)]); i += 5 + n; }
function mk() {
  const t = new Terminal({ cols, rows, allowProposedApi: true, scrollback: 1000 });
  const s = new SerializeAddon(); t.loadAddon(s);
  if (u11) { t.loadAddon(new Unicode11Addon()); t.unicode.activeVersion = '11'; }
  return [t, s];
}
const write = (t, d) => new Promise(r => t.write(d, r));
function shot(t) {
  const buf = t.buffer.active, out = [];
  for (let y = 0; y < rows; y++) out.push((buf.getLine(buf.baseY + y)?.translateToString(true) ?? '').replace(/ +$/, ''));
  return { rows: out, cursor: [buf.cursorY, buf.cursorX], alt: buf.type === 'alternate' };
}
(async () => {
  const t0 = process.hrtime.bigint();
  for (let r = 0; r < repeat; r++) { const [t] = mk(); for (const [k, d] of evs) if (k === 111) await write(t, d); t.dispose(); } // awaiting each write = flow control; xterm.js throws "write data discarded" past ~50MB queued
  const feed_ns = Number(process.hrtime.bigint() - t0) / repeat;
  const [t, s] = mk(), cps = [];
  for (const [k, d] of evs) {
    if (k === 111) { await write(t, d); continue; }
    const sh = shot(t), ser = s.serialize({ scrollback: 0 });
    const [t2] = mk(); await write(t2, ser); const sh2 = shot(t2); t2.dispose();
    cps.push({ mark: d.toString(), ...sh, ser_len: Buffer.byteLength(ser), rt_ok: JSON.stringify(sh2.rows) === JSON.stringify(sh.rows) && sh2.cursor.join() === sh.cursor.join() });
  }
  console.log(JSON.stringify({ engine: `xterm.js-headless-6.0.0${u11 ? '+unicode11' : ''}`, feed_ns: Math.round(feed_ns), checkpoints: cps }));
})();
