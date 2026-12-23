#!/usr/bin/env python3
"""Live public recon for one seed domain + cluster candidates.

Non-intrusive only: DNS (A/NS/SOA), HTTP headers, TLS SANs, cross-apex link
discovery, tracker fingerprints (GTM/GA/AdSense/Pixel/LiveChat), favicon
mmh3. Writes evidence/*.json files consumed by the dossier builder.
Each fetch is read-only GET/HEAD; nothing is written to the target.
"""
import json, os, re, socket, ssl, subprocess, sys, tempfile, hashlib, shutil
from pathlib import Path
from urllib import request, error as ure
from concurrent.futures import ThreadPoolExecutor, as_completed

UA = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131 Safari/537.36"
TMO = 20

def sh(cmd, t=TMO):
    try:
        r = subprocess.run(cmd, shell=True, capture_output=True, text=True, timeout=t)
        return (r.stdout or "").strip(), (r.stderr or "").strip()
    except Exception as e:
        return "", str(e)

def dig(rr, dom):
    out, _ = sh(f'dig +short {rr} {dom}')
    return [l for l in out.splitlines() if l.strip()]

def tls_sans(dom):
    try:
        ctx = ssl.create_default_context()
        with socket.create_connection((dom, 443), timeout=TMO) as s:
            with ctx.wrap_socket(s, server_hostname=dom) as ts:
                return ts.getpeercert().get("subjectAltName", ())
    except Exception:
        return []

def http_probe(dom, path="/"):
    url = f"https://{dom}{path}"
    out = tempfile.NamedTemporaryFile(suffix=".html", delete=False)
    code, size, fin, headers = "000", 0, url, {}
    try:
        req = request.Request(url, headers={"User-Agent": UA})
        with request.urlopen(req, timeout=TMO) as r:
            body = r.read(400_000)
            code = str(r.getcode())
            size = len(body)
            fin = r.url
            headers = dict(r.headers)
            out.write(body)
    except ure.HTTPError as e:
        code = str(e.getcode()); fin = url
    except Exception as e:
        code = "ERR"; _ = e
    out.close()
    html = ""
    try:
        html = Path(out.name).read_text("utf-8", "ignore")
    except Exception:
        pass
    return {"code": code, "size": size, "final": fin, "headers": headers,
            "html_file": out.name, "html_len": len(html)}

TRACKERS = {
    "gtm": re.compile(r'GTM-[A-Z0-9]{4,}'),
    "ga": re.compile(r'G-[A-Z0-9]{6,}'),
    "adsense": re.compile(r'(ca-pub-\d{15,}|googleadservices\.com|adsbygoogle)'),
    "pixel": re.compile(r'(fbq\(|facebook\.com/tr|connect\.facebook)'),
    "livechat": re.compile(r'(LiveChat|__lc\.license|LC_API)\s*=?\s*(\d{5,7})', re.I),
    "affiliate": re.compile(r'(rcode=|rid=|clickid=|subid=|aff\w*=|sponsored)', re.I),
    "tlserv": re.compile(r'(dnserv\.\w+|\.tlserv\.|tracking\.js)'),
}
def find_trackers(html):
    out = {}
    for name, pat in TRACKERS.items():
        m = pat.findall(html)
        if name == "livechat":
            vals = set((g1 if g1 else g0) for g0, g1 in m)
        elif name == "affiliate":
            vals = set(m[:8])
        else:
            vals = set(m)
        if vals:
            out[name] = sorted(vals)[:20]
    return out

def favicon_mmh3(dom):
    try:
        out = tempfile.NamedTemporaryFile(suffix=".bin", delete=False)
        req = request.Request(f"https://{dom}/favicon.ico",
                             headers={"User-Agent": UA})
        with request.urlopen(req, timeout=15) as r:
            data = r.read(120_000)
        out.write(data); out.close()
        import mmh3
        return {"mmh3": mmh3.hash(data), "sha": hashlib.sha256(data).hexdigest(),
                "bytes": len(data)}
    except Exception:
        return {}

def cross_links(html, self_dom):
    hosts = set(re.findall(r'https?://(?:www\.)?([a-z0-9.-]+\.[a-z]{2,})', html, re.I))
    hosts = {h.lower() for h in hosts}
    out = []
    for h in hosts:
        if h in (self_dom, "www." + self_dom) or h.startswith("localhost"):
            continue
        # keep plausible site hosts, drop common CDNs / social / assets
        skip = ("google", "gstatic", "cloudfront", "jsdelivr", "cloudflare",
                "facebook", "twitter", "youtube", "w3.org", "gravatar",
                "instagram", "tiktok", "telegram", "api.", "cdn.", "fonts.",
                "analytics", "googleapis")
        if any(h == s or h.endswith("." + s) for s in skip):
            continue
        out.append(h)
    return sorted(out)[:40]

def probe(dom, self_dom, ev_dir):
    a = dig("A", dom)
    ns = dig("NS", dom)
    soa = dig("SOA", dom)[:1]
    probe = http_probe(dom)
    html = ""
    if probe["html_file"] and os.path.exists(probe["html_file"]):
        html = open(probe["html_file"], encoding="utf-8", errors="ignore").read()
    rec = {
        "domain": dom,
        "a": a, "ns": ns, "soa": soa,
        "http_code": probe["code"], "final": probe["final"],
        "server": probe["headers"].get("Server", ""),
        "cf_ray": probe["headers"].get("cf-ray", ""),
        "size": probe["size"],
        "trackers": find_trackers(html),
        "cross": cross_links(html, self_dom),
        "favicon": favicon_mmh3(dom),
        "tls_sans": [s for p, s in tls_sans(dom)],
    }
    ev_dir.mkdir(parents=True, exist_ok=True)
    with open(ev_dir / f"{dom}.json", "w") as f:
        json.dump(rec, f, ensure_ascii=False, indent=1)
    try:
        os.unlink(probe["html_file"])
    except Exception:
        pass
    return rec

def main():
    seed = sys.argv[1]
    out_dir = Path(sys.argv[2])
    candidates = [l.strip() for l in sys.argv[3].split(",") if l.strip()]
    ev_dir = out_dir / "evidence"
    doms = [seed] + [c for c in candidates if c != seed]
    doms = doms[:40]
    print(f"probing {len(doms)} domains: {seed} + {len(doms)-1} candidates",
          file=sys.stderr)
    with ThreadPoolExecutor(max_workers=6) as ex:
        futs = {ex.submit(probe, d, seed, ev_dir): d for d in doms}
        for f in as_completed(futs):
            try:
                r = f.result()
                print(f"  {r['domain']:<34} http={r['http_code']:<4} "
                      f"a={','.join(r['a'])[:30]:<30} "
                      f"xlinks={len(r['cross']):<3} trk={list(r['trackers'])}",
                      file=sys.stderr)
            except Exception as e:
                print(f"  {futs[f]} ERR {e}", file=sys.stderr)

if __name__ == "__main__":
    main()
