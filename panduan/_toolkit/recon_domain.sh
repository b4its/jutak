#!/usr/bin/env bash
# Collect public, non-intrusive evidence for one domain into $OUT.
# Read-only GET requests only; no login, no writes to the target.
set -uo pipefail
DOMAIN="${1:?usage: recon_domain.sh <domain> <outdir>}"
OUT="${2:-./recon-$DOMAIN}"
mkdir -p "$OUT"
D="$(echo "$DOMAIN" | tr 'A-Z' 'a-z')"

ts() { date -u +%Y-%m-%dT%H:%M:%SZ; }
log() { printf '[%s] %s\n' "$(ts)" "$*" | tee -a "$OUT/timeline.log"; }

log "start $D"
{ echo "date: $(ts)"; echo "domain: $D"; } > "$OUT/00-meta.txt"

# DNS
for rr in A AAAA CNAME NS MX TXT SOA; do
  dig +short "$rr" "$D" > "$OUT/dns-$rr.txt" 2>&1
done
dig "$D" ANY +noall +answer > "$OUT/dns-any.txt" 2>&1
log "dns done"

# whois
timeout 30 whois "$D" > "$OUT/whois.txt" 2>&1
log "whois done"

# HTTP headers over https then http
curl -sS -k -D "$OUT/http-https-headers.txt" -o "$OUT/home-https.html" \
     --max-time 45 -A "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/120 Safari/537.36" \
     "https://$D/" 2>"$OUT/http-https.err" || true
curl -sS -D "$OUT/http-http-headers.txt" -o "$OUT/home-http.html" \
     --max-time 45 -A "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/120 Safari/537.36" \
     "http://$D/" 2>"$OUT/http-http.err" || true

# TLS certificate
if command -v openssl >/dev/null; then
  timeout 25 openssl s_client -connect "$D:443" -servername "$D" -showcerts \
    </dev/null > "$OUT/tls.txt" 2>&1 || true
  openssl s_client -connect "$D:443" -servername "$D" </dev/null 2>/dev/null \
    | openssl x509 -noout -text > "$OUT/tls-cert.txt" 2>&1 || true
fi
log "http+tls done"

# Certificate transparency (needs egress)
curl -sS --max-time 40 "https://crt.sh/?q=%25.$D&output=json" \
     -o "$OUT/crt.json" 2>"$OUT/crt.err" || true

# Screenshot with a visible timestamp
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
timeout 90 chromium --headless=new --no-sandbox --disable-gpu \
  --hide-scrollbars --window-size=1440,2400 \
  --virtual-time-budget=12000 \
  --screenshot="$OUT/screenshot-$STAMP.png" "https://$D/" \
  >"$OUT/chromium.log" 2>&1 || true

log "done -> $OUT"
ls -la "$OUT"