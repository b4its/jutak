#!/usr/bin/env bash
# End-to-end orchestrator: pick top-N live-verifiable targets, probe them live,
# generate claims.json + dossier spec, render PDF, validate, copy to siapsubmit.
# Usage: run_pipeline.sh <N> [max_per_target_time_s]
set -uo pipefail
JUTAK=/home/kuroxi/programming/imphnen/jutak
MEDIA=/home/kuroxi/programming/imphnen/media/c
SHARED=/tmp/opencode/shared
WORK=/tmp/opencode/work
OUT=$JUTAK/media/siapsubmit
N="${1:-50}"
UA="Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131 Safari/537.36"
mkdir -p "$WORK"

# ---- 1. rank targets by cluster-value (cross-apex candidates count) ----
python3 - "$N" <<'PY'
import json,sys
N=int(sys.argv[1])
sh=json.load(open("/tmp/opencode/shared/shared.json"))
cross=sh['cross']; doms=sh['domains']
# score: prefer judol, more cross candidates, shared platform signals
sig=sh['signal_index']
from collections import Counter
plat=Counter()
for k,v in sig.items():
    if k.startswith('platform:') and len(v)>=2:
        for m in v: plat[m]+=1
score={}
for s,d in doms.items():
    sc=0
    if d['cat']=='judol': sc+=2
    sc+=min(len(cross.get(s,[])),10)*3
    sc+=min(plat.get(s,0),4)
    sc+= (1 if d.get('http')==200 else 0)
    score[s]=sc
ranked=sorted(score.items(), key=lambda kv:-kv[1])
# only targets with cross candidates OR strong platform signal
ranked=[s for s,sc in ranked if sc>=3 and (len(cross.get(s,[]))>=1 or plat.get(s,0)>=1)]
sel=ranked[:N]
open('/tmp/opencode/work/selected.txt','w').write("\n".join(sel)+"\n")
print(f"selected {len(sel)} targets (of {len(ranked)} ranked with signal)",file=sys.stderr)
for s in sel[:8]:
    print(f"  {s}: cross={len(cross.get(s,[]))} plat={plat.get(s,0)}",file=sys.stderr)
PY

SEL=/tmp/opencode/work/selected.txt
echo "=== processing $(wc -l < $SEL) targets ==="

i=0
while IFS= read -r seed; do
  i=$((i+1))
  # find source json
  src=$(find "$MEDIA" -name "${seed}.json" 2>/dev/null | head -1)
  if [ -z "$src" ]; then echo "[$i] SKIP $seed (no source json)"; continue; fi
  out="$OUT/$seed"
  mkdir -p "$out"
  evdir="$out/evidence"
  # gather cluster candidates: cross-apex + shared-platform/tracker partners
  cands=$(python3 - "$seed" <<'PY'
import json,sys
seed=sys.argv[1]
sh=json.load(open("/tmp/opencode/shared/shared.json"))
cross=sh['cross']; sig=sh['signal_index']
# partners: cross-apex links + co-members of any shared strong signal this seed has
part=set(cross.get(seed,[]))
for k,mem in sig.items():
    if k.startswith(('platform:','qris:','ewallet:','bank:','gtm:','livechat:')):
        if seed in mem and len(mem)>=2:
            part.update(mem)
part.discard(seed); part.discard('www.'+seed)
# prefer cross-apex (strongest) then platform co-members, cap 20
crossc=sorted(cross.get(seed,[]))[:8]
rest=sorted(part - set(cross.get(seed,[])))[:14]
print(",".join(crossc+rest))
PY
)
  # live probe seed + candidates (timeout guard)
  timeout 90 python3 "$JUTAK/scripts/live_probe.py" "$seed" "$out" "$cands" >/dev/null 2>&1 || true
  # generate claims + dossier spec + screenshot
  python3 "$JUTAK/scripts/gen_dossier.py" "$seed" "$out" "$src" "$evdir" >/dev/null 2>&1 || { echo "[$i] GEN-FAIL $seed"; continue; }
  # render PDF (page-exact)
  pdf="$out/dossier-$seed.pdf"
  python3 "$JUTAK/panduan/_toolkit/render_dossier.py" "$out/dossier.json" "$pdf" >/dev/null 2>&1 || { echo "[$i] RENDER-FAIL $seed"; continue; }
  # validate claims against actual pdf page count
  pages=$(python3 - "$pdf" <<'PY'
import re,sys
from pathlib import Path
d=Path(sys.argv[1]).read_bytes()
print(len(re.findall(rb'/Type\s*/Page(?![s\w])', d)))
PY
)
  # tidy: remove renderer's temp html + evidence probe json (keep screenshots)
  rm -f "$out"/tmpl*.html "$out"/tmp*.html 2>/dev/null
  python3 "$JUTAK/panduan/_toolkit/validate_claims.py" "$out/claims.json" "$pages" >/dev/null 2>&1 \
    && echo "[$i] OK $seed (pdf=$pages pages, cluster=$(python3 -c "import json;print(len(json.load(open('$out/claims.json')).get('cluster_claim',[])))" 2>/dev/null))" \
    || echo "[$i] VALID-WARN $seed"
done < "$SEL"

echo "=== pipeline complete: $i targets attempted ==="
