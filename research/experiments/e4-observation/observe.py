#!/usr/bin/env python3
"""E4 observation cost + E6 resync strategies. Run in the lab container from research/experiments/.
Usage: observe.py BIN_DIR OUT_DIR

E4a (live observer, every PTY chunk is a frame) compares bytes on the wire for:
  raw PTY stream | full text snapshot per frame | changed-row diff per frame, each also with a shared
  deflate context per connection (like WebSocket permessage-deflate with context takeover).
  NOTE: text-only encodings drop colors/attributes; raw keeps them. They serve different clients.
E4b (agent observes only at checkpoints, i.e. after each action) compares what the agent ingests:
  full text screen | text diff vs previous observation | raw bytes since previous observation | ANSI-stripped raw.
  Tokens: tiktoken o200k_base when available, else bytes/4 (flagged).
E6 (reconnect/resync): replay only the last K bytes of the stream into a fresh engine, compare with truth.
"""
import difflib, glob, json, os, re, struct, subprocess, sys, zlib

B, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
GHOSTTY = "e2-engines/c/ghostty-bin"
idx = json.load(open(os.path.join(B, "index.json")))
try:
    import tiktoken
    enc = tiktoken.get_encoding("o200k_base")
    tok, TOK = (lambda s: len(enc.encode(s, disallowed_special=()))), "o200k_base"
except Exception:
    tok, TOK = (lambda s: (len(s.encode()) + 3) // 4), "bytes/4 (tiktoken unavailable)"
ANSI = re.compile(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|P[^\x1b]*\x1b\\|_[^\x1b]*\x1b\\|[()][0-9A-Za-z]|[=>78DEHMNOZc])")


def frames(binpath, cols, rows):
    out = subprocess.run([GHOSTTY, binpath, str(cols), str(rows)], env=dict(os.environ, FRAMES="1"), capture_output=True, text=True).stdout
    return [json.loads(l) for l in out.splitlines()]


def read_bin(p):
    b, i, ev = open(p, "rb").read(), 0, []
    while i + 5 <= len(b):
        n = struct.unpack("<I", b[i + 1:i + 5])[0]
        ev.append((b[i:i + 1], b[i + 5:i + 5 + n]))
        i += 5 + n
    return ev


def deflater():
    c = zlib.compressobj(6, zlib.DEFLATED, -15)
    return lambda data: len(c.compress(data) + c.flush(zlib.Z_SYNC_FLUSH))


live, agent, resync = {}, {}, {}
traces = sorted(t for t in idx if not t.startswith("fx-") and os.path.exists(os.path.join(B, t + ".bin")))
for t in traces:
    cols, rows = idx[t]["cols"], idx[t]["rows"]
    evs = read_bin(os.path.join(B, t + ".bin"))
    fr = frames(os.path.join(B, t + ".bin"), cols, rows)
    # E4a
    raw = full = diff = 0
    zr, zf, zd = deflater(), deflater(), deflater()
    raw_z = full_z = diff_z = 0
    prev = [""] * rows
    chunks = [d for k, d in evs if k == b"o"]
    fo = [f for f in fr if "o" in f]
    for d, f in zip(chunks, fo):
        raw += len(d); raw_z += zr(d)
        txt = "\n".join(f["rows"]).encode(); full += len(txt); full_z += zf(txt)
        ch = [(i, r) for i, r in enumerate(f["rows"]) if r != prev[i]]
        dm = json.dumps({"c": f["cursor"], "r": ch}, ensure_ascii=False, separators=(",", ":")).encode()
        diff += len(dm); diff_z += zd(dm)
        prev = f["rows"]
    live[t] = {"frames": len(fo), "raw": raw, "raw_deflate": raw_z, "full_text": full, "full_text_deflate": full_z, "row_diff": diff, "row_diff_deflate": diff_z}
    # E4b: observations at marks
    obs, since, prev_txt = [], b"", None
    cur = None
    for f, (k, d) in zip(fr, evs):
        if "o" in f:
            since += d; cur = f
        else:
            screen = "\n".join(cur["rows"]).rstrip("\n") if cur else ""
            rawtxt = since.decode("utf-8", "replace")
            dtxt = screen if prev_txt is None else "\n".join(l for l in difflib.unified_diff(prev_txt.split("\n"), screen.split("\n"), lineterm="", n=0))
            obs.append({"mark": f["m"], "screen_bytes": len(screen.encode()), "screen_tok": tok(screen), "diff_tok": tok(dtxt),
                        "raw_tok": tok(rawtxt), "raw_bytes": len(since), "stripped_tok": tok(ANSI.sub("", rawtxt))})
            prev_txt, since = screen, b""
    agent[t] = obs
    # E6: tail replay at the final checkpoint
    stream = b"".join(chunks)
    truth = [f for f in fr if "o" in f][-1] if fo else None
    res = {}
    for K in (1024, 4096, 16384, 65536, 262144):
        if K >= len(stream):
            res[K] = "n/a (stream shorter)"
            continue
        tail = stream[-K:]
        p = os.path.join(OUT, "tmp.bin")
        open(p, "wb").write(b"o" + struct.pack("<I", len(tail)) + tail)
        got = [f for f in frames(p, cols, rows) if "o" in f][-1]
        res[K] = "match" if got["rows"] == truth["rows"] and got["cursor"] == truth["cursor"] else f"DIVERGED ({sum(a != b for a, b in zip(got['rows'], truth['rows']))} rows)"
    resync[t] = {"stream_bytes": len(stream), **{str(k): v for k, v in res.items()}}

os.remove(os.path.join(OUT, "tmp.bin"))
json.dump({"tokenizer": TOK, "live": live, "agent": agent, "resync": resync}, open(os.path.join(OUT, "e4-e6.json"), "w"), indent=1)
# Markdown summary
L = [f"Tokenizer: {TOK}\n", "## E4a live observer: total bytes over each trace\n",
     "| trace | frames | raw | raw+deflate | full text | full text+deflate | row diff | row diff+deflate |", "|---|---|---|---|---|---|---|---|"]
tot = dict.fromkeys(["frames", "raw", "raw_deflate", "full_text", "full_text_deflate", "row_diff", "row_diff_deflate"], 0)
for t, v in live.items():
    L.append(f"| {t} | " + " | ".join(str(v[k]) for k in tot) + " |")
    for k in tot:
        tot[k] += v[k]
L.append("| **total** | " + " | ".join(f"**{tot[k]}**" for k in tot) + " |")
L += ["\n## E4b agent observations at checkpoints (tokens)\n", "| trace/mark | screen | diff vs prev obs | raw since prev obs | ANSI-stripped raw |", "|---|---|---|---|---|"]
s = dict.fromkeys(["screen_tok", "diff_tok", "raw_tok", "stripped_tok"], 0)
for t, obs in agent.items():
    for o in obs:
        L.append(f"| {t}/{o['mark']} | {o['screen_tok']} | {o['diff_tok']} | {o['raw_tok']} | {o['stripped_tok']} |")
        for k in s:
            s[k] += o[k]
L.append("| **total** | " + " | ".join(f"**{s[k]}**" for k in s) + " |")
L += ["\n## E6 resync by replaying only the last K bytes (final checkpoint, ghostty)\n", "| trace | stream bytes | 1K | 4K | 16K | 64K | 256K |", "|---|---|---|---|---|---|---|"]
for t, v in resync.items():
    L.append(f"| {t} | {v['stream_bytes']} | " + " | ".join(v[k] for k in ("1024", "4096", "16384", "65536", "262144")) + " |")
open(os.path.join(OUT, "e4-e6.md"), "w").write("\n".join(L) + "\n")
print("\n".join(L[:3] + L[-40:]))
