#!/usr/bin/env bash
# Host-side evidence collector for Hackathon 303.
# Run this on YOUR machine (the one that has the domains + internet), e.g.:
#   bash collect_evidence.sh -f domains.txt
#   bash collect_evidence.sh site1.xyz site2.com
# Output defaults to .../jutak/panduan/_input/<domain>/ which the agent can read.
#
# Read-only public requests only: GET homepage, robots.txt, cert, DNS, whois.
set -uo pipefail

OUT="${OUT:-$HOME/programming/imphnen/jutak/panduan/_input}"
UA="Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0 Safari/537.36"
DOMAINS=()

while [ $# -gt 0 ]; do
  case "$1" in
    -o) OUT="$2"; shift 2 ;;
    -f) mapfile -t TMP < "$2"; DOMAINS+=("${TMP[@]}"); shift 2 ;;
    -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
    *) DOMAINS+=("$1"); shift ;;
  esac
done

if [ "${#DOMAINS[@]}" -eq 0 ]; then
  echo "usage: $0 [-o OUTDIR] [-f domains.txt] domain [domain...]" >&2
  exit 1
fi
mkdir -p "$OUT"

BROWSER="$(command -v chromium || command -v chromium-browser || command -v google-chrome-stable || command -v google-chrome || true)"
echo "[*] output: $OUT"
echo "[*] browser: ${BROWSER:-none}"

for raw in "${DOMAINS[@]}"; do
  d="$(printf '%s' "$raw" | tr 'A-Z' 'a-z' | sed -E 's#^https?://##; s#/.*$##; s#:.*$##; s#[^a-z0-9.-]##g')"
  [ -z "$d" ] && continue
  D="$OUT/$d"
  mkdir -p "$D"
  echo "[*] $d"

  {
    echo "domain: $d"
    echo "collected_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "host: $(hostname)"
    echo "collector: collect_evidence.sh v1"
  } > "$D/meta.txt"

  # DNS
  for rr in A AAAA CNAME NS MX TXT SOA; do
    dig +short "$rr" "$d" > "$D/dns-$rr.txt" 2>&1
  done
  dig "$d" ANY +noall +answer > "$D/dns-any.txt" 2>&1

  # WHOIS + ASN
  timeout 30 whois "$d" > "$D/whois.txt" 2>&1 || true
  IP="$(dig +short A "$d" | grep -E '^[0-9.]+$' | head -1)"
  echo "$IP" > "$D/ip.txt"
  if [ -n "$IP" ]; then
    timeout 20 whois -h whois.cymru.com " -v $IP" > "$D/asn.txt" 2>&1 || true
  fi

  # TLS certificate
  timeout 30 openssl s_client -connect "$d:443" -servername "$d" -showcerts \
    </dev/null > "$D/tls.txt" 2>&1 || true
  timeout 30 openssl s_client -connect "$d:443" -servername "$d" </dev/null 2>/dev/null \
    | openssl x509 -noout -text > "$D/tls-cert.txt" 2>&1 || true

  # HTTP(S) -- read-only GETs
  curl -sS -L --max-time 45 --max-redirs 8 -A "$UA" \
       -D "$D/headers-https.txt" -o "$D/home.html" "https://$d/" 2> "$D/http-https.err"
  echo "$?" > "$D/http-https.rc"
  curl -sS -L --max-time 45 --max-redirs 8 -A "$UA" \
       -D "$D/headers-http.txt" -o "$D/home-http.html" "http://$d/" 2> "$D/http-http.err"
  echo "$?" > "$D/http-http.rc"
  curl -sS -L --max-time 30 -A "$UA" -o "$D/robots.txt" "https://$d/robots.txt" 2>/dev/null || true
  curl -sS -L --max-time 45 -A "$UA" -o /dev/null \
       -w 'url_effective\t%{url_effective}\nhttp_code\t%{http_code}\nredirects\t%{num_redirects}\ntime_total\t%{time_total}\nremote_ip\t%{remote_ip}\n' \
       "https://$d/" > "$D/redirect.txt" 2>&1 || true

  # Certificate transparency
  curl -sS --max-time 60 "https://crt.sh/?q=%25.$d&output=json" \
       -o "$D/crt.json" 2>/dev/null || true

  # Favicon (href from HTML, fallback /favicon.ico)
  FAV="$(grep -oiE '<link[^>]+rel=["'"'"']?[^"'"'"'>]*icon[^>]*>' "$D/home.html" 2>/dev/null \
        | grep -oiE 'href=["'"'"'][^"'"'"']+' | head -1 | sed -E 's/^href=["'"'"']//I')"
  if [ -n "${FAV:-}" ]; then
    case "$FAV" in
      http*) curl -sS -L --max-time 20 -A "$UA" -o "$D/favicon" "$FAV" 2>/dev/null || true ;;
      //*)   curl -sS -L --max-time 20 -A "$UA" -o "$D/favicon" "https:$FAV" 2>/dev/null || true ;;
      /*)    curl -sS -L --max-time 20 -A "$UA" -o "$D/favicon" "https://$d$FAV" 2>/dev/null || true ;;
    esac
  fi
  [ -s "$D/favicon" ] || curl -sS -L --max-time 20 -A "$UA" -o "$D/favicon" "https://$d/favicon.ico" 2>/dev/null || true

  # Screenshot
  if [ -n "$BROWSER" ]; then
    timeout 90 "$BROWSER" --headless=new --no-sandbox --disable-gpu --hide-scrollbars \
      --window-size=1440,2400 --virtual-time-budget=15000 \
      --screenshot="$D/screenshot.png" "https://$d/" >"$D/browser.log" 2>&1 || true
  fi

  # Compact manifest row for clustering
  printf '%s\t%s\t%s\t%s\t%s\n' \
    "$d" "${IP:-}" \
    "$(grep -iE '^netname|^origin' "$D/asn.txt" 2>/dev/null | head -1 | tr -s ' ')" \
    "$(grep -iE '^registrar:|^Registrar:' "$D/whois.txt" 2>/dev/null | head -1 | cut -d: -f2- | xargs)" \
    "$(dig +short NS "$d" | paste -sd, -)" >> "$OUT/manifest.tsv"
done

echo "[*] done. files per domain under: $OUT"
echo "[*] now tell the agent: data is in _input"