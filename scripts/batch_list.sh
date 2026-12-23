#!/usr/bin/env bash
# Process a list of seed domains (one per line, $1) end-to-end into siapsubmit.
# Each target: live probe + claims.json + dossier PDF + validation.
# Uses the shared-graph for cluster candidates.
set -uo pipefail
JUTAK=/home/kuroxi/programming/imphnen/jutak
MEDIA=/home/kuroxi/programming/imphnen/media/c
OUT=$JUTAK/media/siapsubmit
LIST="$1"
ok=0; fail=0
while IFS= read -r seed; do
  [ -z "$seed" ] && continue
  src=$(find "$MEDIA" -name "${seed}.json" 2>/dev/null | head -1)
  if [ -z "$src" ]; then echo "SKIP $seed (no json)"; fail=$((fail+1)); continue; fi
  out="$OUT/$seed"; mkdir -p "$out"
  evdir="$out/evidence"
  cands=$(python3 - "$seed" <<'PY' 2>/dev/null
import json,sys
seed=sys.argv[1]
sh=json.load(open("/tmp/opencode/shared/shared.json"))
cross=sh['cross']; sig=sh['signal_index']
part=set(cross.get(seed,[]))
for k,mem in sig.items():
    if k.startswith(('platform:','qris:','ewallet:','bank:','gtm:','livechat:')):
        if seed in mem and len(mem)>=2:
            part.update(mem)
part.discard(seed); part.discard('www.'+seed)
crossc=sorted(cross.get(seed,[]))[:8]
rest=sorted(part-set(cross.get(seed,[])))[:14]
print(",".join(crossc+rest))
PY
)
  timeout 90 python3 "$JUTAK/scripts/live_probe.py" "$seed" "$out" "$cands" >/dev/null 2>&1 || true
  if python3 "$JUTAK/scripts/gen_dossier.py" "$seed" "$out" "$src" "$evdir" >/dev/null 2>&1; then
    pdf="$out/dossier-$seed.pdf"
    if python3 "$JUTAK/panduan/_toolkit/render_dossier.py" "$out/dossier.json" "$pdf" >/dev/null 2>&1; then
      pages=$(python3 - "$pdf" <<'PY' 2>/dev/null
import re,sys
from pathlib import Path
print(len(re.findall(rb'/Type\s*/Page(?![s\w])', Path(sys.argv[1]).read_bytes())))
PY
)
      if python3 "$JUTAK/panduan/_toolkit/validate_claims.py" "$out/claims.json" "$pages" >/dev/null 2>&1; then
        cl=$(python3 -c "import json;print(len(json.load(open('$out/claims.json')).get('cluster_claim',[])))" 2>/dev/null)
        echo "OK $seed pages=$pages cluster=$cl"; ok=$((ok+1))
      else
        echo "VALID-WARN $seed"; ok=$((ok+1))
      fi
    else
      echo "RENDER-FAIL $seed"; fail=$((fail+1))
    fi
  else
    echo "GEN-FAIL $seed"; fail=$((fail+1))
  fi
  rm -f "$out"/tmpl*.html "$out"/tmp*.html 2>/dev/null
done < "$LIST"
echo "DONE ok=$ok fail=$fail"
