#!/bin/bash
# Record every scenario inside the lab container. Usage (host): docker run --rm -v "$PWD/research":/work/research atermon-lab:r0 bash research/experiments/e1-traces/run.sh
set -u
cd "$(dirname "$0")"
OUT=${OUT:-../../results/e1-traces}
mkdir -p "$OUT"
for b in vim.basic hx yazi lazygit gum btm vim nvim fzf htop btop python3 node sqlite3 emacs mc ranger less gdb; do printf '%s: ' $b; ($b --version 2>&1 || true) | head -1; done > "$OUT/app-versions.txt"
python3 - <<'PY' | while read -r n; do
import json; [print(s["name"]) for s in json.load(open("scenarios.json"))]
PY
  python3 -c "import json,sys; s=[x for x in json.load(open('scenarios.json')) if x['name']=='$n'][0]; json.dump(s,open('/tmp/sc.json','w'))"
  timeout 60 python3 record.py /tmp/sc.json "$OUT" || echo "$n: recorder exit $?"
done
# nethack needs its setgid score files; with --user <host uid> it hangs/segfaults. Record it as root:
#   docker run --rm --user 0 -e HOME=/tmp/h -e HOST_UID=$(id -u) -v "$PWD":/work/research atermon-lab:r0 \
#     bash -c 'mkdir -p /tmp/h; cd research/experiments/e1-traces; python3 -c "import json;json.dump([x for x in json.load(open(\"scenarios.json\")) if x[\"name\"]==\"nethack\"][0],open(\"/tmp/sc.json\",\"w\"))"; python3 record.py /tmp/sc.json ../../results/e1-traces; chown $HOST_UID ../../results/e1-traces/nethack*'
