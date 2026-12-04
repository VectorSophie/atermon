// Diagnose an xterm.js serialize round-trip failure at the first checkpoint whose label matches argv[4].
const fs = require('fs'); const { Terminal } = require('@xterm/headless'); const { SerializeAddon } = require('@xterm/addon-serialize');
const [trace, cols, rows, mark] = process.argv.slice(2).map((x, i) => (i && i < 3 ? +x : x));
const b = fs.readFileSync(trace); const mk = () => { const t = new Terminal({ cols, rows, allowProposedApi: true }); const s = new SerializeAddon(); t.loadAddon(s); return [t, s]; };
const w = (t, d) => new Promise(r => t.write(d, r));
const shot = t => { const a = t.buffer.active; return { rows: [...Array(rows)].map((_, y) => a.getLine(a.baseY + y).translateToString(true).trimEnd()), cur: [a.cursorY, a.cursorX], alt: a.type }; };
(async () => {
  const [t, s] = mk();
  for (let i = 0; i + 5 <= b.length;) { const n = b.readUInt32LE(i + 1), d = b.subarray(i + 5, i + 5 + n); i += 5 + n;
    if (b[i - 5 - n] === 111) { await w(t, d); continue; }
    if (d.toString() !== mark) continue;
    const a = shot(t), ser = s.serialize({ scrollback: 0 }); const [t2] = mk(); await w(t2, ser); const c = shot(t2);
    console.log('orig cursor', a.cur, a.alt, '| restored cursor', c.cur, c.alt);
    a.rows.forEach((r, k) => { if (r !== c.rows[k]) console.log(k, JSON.stringify(r.slice(0, 70)), '=>', JSON.stringify(c.rows[k].slice(0, 70))); });
    return; }
})();
