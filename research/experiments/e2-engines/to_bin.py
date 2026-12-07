#!/usr/bin/env python3
"""Convert record.py traces (jsonl) to a flat binary stream all engine adapters read:
records of [kind:u8 'o'|'m'][len:u32 LE][payload]. 'o' = PTY output bytes, 'm' = checkpoint label.
Usage: to_bin.py TRACE_DIR OUT_DIR  (also writes OUT_DIR/index.json with cols/rows per trace)"""
import base64, glob, json, os, struct, sys
src, dst = sys.argv[1], sys.argv[2]
os.makedirs(dst, exist_ok=True)
index = {}
for t in sorted(glob.glob(os.path.join(src, "*.trace.jsonl"))):
    name = os.path.basename(t)[: -len(".trace.jsonl")]
    census = json.load(open(os.path.join(src, name + ".census.json")))
    with open(os.path.join(dst, name + ".bin"), "wb") as f:
        n = 0
        for line in open(t):
            ev = json.loads(line)
            if "o" in ev:
                d = base64.b64decode(ev["o"]); f.write(b"o" + struct.pack("<I", len(d)) + d); n += len(d)
            elif "m" in ev:
                d = ev["m"].encode(); f.write(b"m" + struct.pack("<I", len(d)) + d)
        f.write(b"m" + struct.pack("<I", 5) + b"final")
    index[name] = {"cols": census["cols"], "rows": census["rows"], "output_bytes": n}
json.dump(index, open(os.path.join(dst, "index.json"), "w"), indent=1)
print(len(index), "traces")
