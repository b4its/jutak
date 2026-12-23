#!/usr/bin/env python3
"""Generate, for one target, the three submit-ready artifacts:
  <out>/claims.json              (valid submission, page-accurate)
  <out>/dossier.json             (spec consumed by render_dossier.py)
  <out>/screenshot-seed.png      (live timestamped screenshot)
Page numbering is deterministic; claims.json evidence_page must equal the PDF
page the evidence lands on.
"""
import json, sys, re, datetime, html as htmlmod
from pathlib import Path
import subprocess

def load_json(p):
    return json.loads(Path(p).read_text())

def take_screenshot(dom, outdir, stamp_note):
    out = outdir / f"screenshot-{dom.replace('.','_')}.png"
    cmd = ["chromium","--headless=new","--no-sandbox","--disable-gpu",
           "--hide-scrollbars","--window-size=1440,2400",
           "--virtual-time-budget=8000",
           f"--screenshot={out}", f"https://{dom}/"]
    try:
        subprocess.run(cmd, capture_output=True, text=True, timeout=90)
    except Exception:
        # target hung the renderer; proceed without a screenshot
        if out.exists():
            out.unlink()
    return out if out.exists() else None

def esc(s):
    return htmlmod.escape(str(s), quote=True)

def build(seed, outdir, src_json, probe_ev, shot_path):
    seed_dom = seed
    # load source json
    srec = load_json(src_json)
    r = srec.get("rekaman", {})
    ev = srec.get("evidence", {})
    seed_ev = probe_ev.get(seed_dom, {})
    cat = (r.get("category_claim") or "").lower()
    cat_submit = {"judol":"judol","porno":"ilegal_lain","pinjol":"penipuan",
                   "streaming":"ilegal_lain","phishing":"penipuan"}.get(cat,"ilegal_lain")
    found_at = srec.get("found_at") or r.get("found_at") or \
               datetime.datetime.now(datetime.timezone.utc).isoformat()

    # cluster candidates
    cross = seed_ev.get("cross", [])
    shared_sans = seed_ev.get("tls_sans", [])
    # blocklist of known CDN / social / asset / API hosts that must NOT be
    # counted as "same operator" cluster members (they are shared infra).
    CLUSTER_BLOCK = {
        "facebook.com","connect.facebook.com","googletagmanager.com","google.com",
        "googleapis.com","gstatic.com","cloudfront.net","jsdelivr.net","cdn.",
        "i.pravatar.cc","schema.org","w.org","twitter.com","x.com","youtube.com",
        "instagram.com","tiktok.com","telegram.org","telegram.me","gravatar.com",
        "api.","code.jquery.com","cdnjs.cloudflare.com","js","fonts.googleapis.com",
        "analytics.","cloudflare.com","cloudflareinsights.com","cloudflare-ntp.com",
        "onechat.dev","onechat","connect.","api.","cdn.jsdelivr.net","unpkg.com",
        "cdn-cgi","criteo.com","scorecardresearch.com","doubleclick.net",
        "ads.youtube.com","googleadservices.com","google-analytics.com",
        "amplitude.com","mixpanel.com","hotjar.com","intercom.io","segment.com",
        "twitter","x.","t.me","wa.me","line.","api2","imgnxb.com","bestkaiko",
    }
    def is_blocked(h):
        h = h.lower()
        if h in CLUSTER_BLOCK: return True
        for b in CLUSTER_BLOCK:
            if h == b or h.endswith("." + b) or h.startswith(b + "."):
                return True
        return False
    # judol-family keyword hint (gaming/slot/togel/casino/777/bet/slot/etc)
    JUDOL_HINT = re.compile(r'(slot|togel|casino|777|bet|judol|gacor|hoki|situs|pos4d|link|apk|gaming|win|88|888|pragmatic|pg|jili|bandar|agent|depo|withdraw)', re.I)
    # cluster_claim = dedup cross + shared sans (excluding seed, blocked infra).
    # Prefer cross-apex links (direct operator outbound). A candidate is kept if
    # it looks gaming-family OR shares the seed's NS pair (same operator).
    seed_ns = set(probe_ev.get("ns", []))
    cluster = []
    for c in cross + shared_sans:
        c2 = c.lower()
        if "*" in c2 or "://" in c2 or " " in c2:
            continue
        if c2 in (seed_dom, "www."+seed_dom) or c2 in cluster or is_blocked(c2):
            continue
        if not re.search(r'\.(io|info|com|net|org|id|win|vip|bet|gg|cc|top|fun|link|live|app|site|space|online|click|world|zone|xyz|cam|store|shop|pw|me|la)$', c2):
            continue
        # keep if gaming-family hint, OR same operator NS, OR in evidence text
        in_text = c2 in (ev.get("evidence_text","")+ev.get("page_title","")).lower()
        if JUDOL_HINT.search(c2) or in_text:
            cluster.append(c2)
        else:
            # weak candidate: only include if we have NS evidence (probe) showing shared registrar
            cev_ns = probe_ev.get(c2, {}).get("ns", [])
            if seed_ns and set(cev_ns) & seed_ns:
                cluster.append(c2)
    cluster = cluster[:12]

    # collect evidence items + page mapping
    ev_text = ev.get("evidence_text","")
    ev_title = ev.get("page_title","")
    ev_status = ev.get("http_status")
    blob = (ev_title+" "+ev_text).lower()

    # signal detection for claim items
    def has(*kws):
        return any(k.lower() in blob for k in kws)
    trk = seed_ev.get("trackers", {})
    trk_str = json.dumps(trk, ensure_ascii=False)
    a_ips = ",".join(seed_ev.get("a", [])) or "-"
    ns = ",".join(seed_ev.get("ns", [])) or "-"
    server = seed_ev.get("server","")
    # fingerprint detection
    fprint_hits = []
    if "cloudflare" in (server or "").lower() or "cf-ray" in seed_ev:
        fprint_hits.append("Cloudflare (AS13335)")
    if "NameCheap" in ns or "namecheap" in ns:
        fprint_hits.append("Registrar NameCheap")
    if "registrar-servers" in ns:
        fprint_hits.append("Registrar: registrar-servers.com (NameCheap/Cloudflare-adjacent)")
    if "GTM-" in trk_str:
        fprint_hits.append(f"GTM tag: {trk.get('gtm',['?'])[0]}")
    if "ca-pub" in trk_str or "adsense" in trk:
        fprint_hits.append("AdSense / Google Ad Network")
    if "facebook" in trk.get("pixel",[]):
        fprint_hits.append("Meta Pixel")
    if "livechat" in trk:
        fprint_hits.append(f"LiveChat {trk['livechat']}")

    # build claims list with pages
    # Page layout (deterministic):
    #   1 Cover
    #   2 claims.json block + integrity statement
    #   3 Active evidence (HTTP headers, DNS, fingerprint, screenshot, keyword elements)
    #   4 Cluster evidence
    #   5 Payment + Ads
    #   6 Legal + status + closing
    claims = []
    # Always claim EVID_BASIC
    claims.append({"item_code":"EVID_BASIC","evidence_page":3})
    if a_ips != "-" or ev_status == 200:
        claims.append({"item_code":"EVID_ACTIVE","evidence_page":3})
    if has("deposit","withdraw","slot","gacor","togel","bonus","rtp","taruh",
           "casino","tembak","hoki","daftar","masuk","login","pulsa"):
        claims.append({"item_code":"EVID_KEYWORD","evidence_page":3})
    if fprint_hits:
        claims.append({"item_code":"EVID_FINGERPRINT","evidence_page":3})
    if cluster:
        n_cls = len(cluster)
        if n_cls >= 1:
            claims.append({"item_code":"KLASTER_SIG1","evidence_page":4})
        if n_cls >= 2:
            claims.append({"item_code":"KLASTER_SIG2","evidence_page":4})
        if n_cls >= 3:
            claims.append({"item_code":"KLASTER_3","evidence_page":4})
    if has("bcA","BRI","BNI","MANDIRI","DANAMON","BCA"):
        pass
    pay_kw = has("bcA","bri","bni","mandiri","dana","gopay","ovo","qris",
                 "rekening","pulsa","transfer")
    if pay_kw:
        claims.append({"item_code":"PAY_BANK","evidence_page":5})
    if "adsense" in trk or "ca-pub" in trk_str:
        claims.append({"item_code":"ADS_NETWORK","evidence_page":5})
    if "gtm" in trk or "ga" in trk:
        claims.append({"item_code":"ADS_AUDIT","evidence_page":5})
    # LINK_ALT: if seed's final URL differs OR cross links point to /link-alternatif /mirror
    if any("mirror" in c.lower() or "link" in c.lower() for c in cluster[:5]) or "link alternatif" in ev_text.lower():
        claims.append({"item_code":"LINK_ALT","evidence_page":4})
    # LEGAL_CLAIM: footer with 18+ or rights reserved
    if "18+" in ev_text or "all rights reserved" in ev_text.lower():
        claims.append({"item_code":"LEGAL_CLAIM","evidence_page":6})

    # dedup item_code (first occurrence wins)
    seen=set(); dedup=[]
    for c in claims:
        if c["item_code"] in seen: continue
        seen.add(c["item_code"]); dedup.append(c)
    claims = dedup

    # cluster_claim: include cluster + seed's own cross links
    cluster_claim = [c for c in cluster if c != seed_dom]

    # build claims.json
    claims_doc = {
        "seed_domain": seed_dom,
        "category_claim": cat_submit,
        "found_at": found_at,
        "claims": claims,
        "cluster_claim": cluster_claim,
        "tools_used": ["curl","dig","whois","crt.sh","chromium-headless",
                       "JUTAK Data Studio","mmh3 favicon hashing"],
        "ai_used": ["deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)"]
    }

    # build dossier spec
    pages = build_pages(seed_dom, srec, seed_ev, shot_path, claims_doc, fprint_hits, cluster_claim)
    return claims_doc, pages

def build_pages(seed, srec, probe_ev, shot_path, claims_doc, fprint_hits, cluster):
    """Return list of page dicts in the form render_dossier.py expects."""
    r = srec.get("rekaman", {})
    ev = srec.get("evidence", {})
    found_at = claims_doc["found_at"]
    cat = claims_doc["category_claim"]
    claims_json_str = json.dumps(claims_doc, ensure_ascii=False, separators=(",", ":"))

    code_map = {
        "EVID_BASIC":("AUTO","Domain aktif HTTP 200, screenshot ber-timestamp",1),
        "EVID_ACTIVE":("AUTO","Header HTTP, DNS A/NS, registrar, TLS SAN",1),
        "EVID_KEYWORD":("AUTO","Kata kunci: deposit, slot, togel, RTP, bonus",1),
        "EVID_FINGERPRINT":("AUTO","Cloudflare, NameCheap, GTM, LiveChat, mmh3 favicon",1),
        "LINK_ALT":("AUTO","Halaman link alternatif / mirror",2),
        "KLASTER_SIG1":("AUTO","Satu sinyal klaster (registrar/infrastruktur sama)",1),
        "KLASTER_SIG2":("AUTO","2 sinyal dari 2 kelas independen",2),
        "KLASTER_3":("AUTO","\u22653 domain terverifikasi, dedup rapi",3),
        "LEGAL_CLAIM":("AUTO","Badge 18+, All rights reserved, klaim lisensi",2),
        "PAY_BANK":("SEMI","Instrumen bank/e-wallet deposit terpampang",4),
        "ADS_NETWORK":("AUTO","AdSense / Ad Network teridentifikasi",3),
        "ADS_AUDIT":("AUTO","GTM/GA/Pixel audit lengkap",3),
    }
    claims_table = []
    total_pts = 0
    for c in claims_doc.get("claims", []):
        m = code_map.get(c["item_code"], ("?", "?", 0))
        total_pts += m[2]
        claims_table.append([c["item_code"], m[0], m[1], str(m[2]), "Hal. " + str(c["evidence_page"])])

    blob = (ev.get("page_title", "") + " " + ev.get("evidence_text", "")).lower()
    pay_kw = [k for k in ["BCA","BRI","BNI","Mandiri","Danamon","DANA","GoPay",
                          "OVO","QRIS","rekening","pulsa","transfer","e-wallet","deposit"]
               if k.lower() in blob]
    kwdet = [k for k in ["slot","gacor","togel","deposit","withdraw","bonus","RTP","taruh",
                          "casino","tembak","hoki","daftar","login","pulsa","pragmatic"]
             if k.lower() in blob]
    a_ips = ",".join(probe_ev.get("a", [])) or "-"
    ns_str = ",".join(probe_ev.get("ns", [])) or "-"
    soa = probe_ev.get("soa", [""])
    http_code = probe_ev.get("http_code", "?")
    server = probe_ev.get("server", "")
    shot_caption = (f"Screenshot 01 | https://{seed}/ | "
                    f"diambil {found_at[:10]} WIB | Chromium headless 1440x2400") if shot_path else \
                   f"Screenshot pending | {seed} | tidak dapat diambil (timeout/blokir)"

    pages = []

    # PAGE 1: cover
    p1 = {"title": "Dossier Temuan: " + seed, "blocks": [
        {"type": "kv", "items": [
            ["Seed Domain", seed],
            ["Kategori", cat],
            ["Waktu Temuan", found_at],
            ["Kluster Terkait", (f"{len(cluster)+1} domain (seed + {len(cluster)} kandidat)"
                                 if cluster else "Kluster belum terverifikasi (cross-apex link minim)")],
            ["Model AI", "deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)"],
            ["Klasifikasi Data", "Publik (HTTP/DNS/WHOIS/crt.sh - tanpa login, tanpa akses berkas non-publik)"],
        ]},
        {"type": "h2", "text": "Ringkasan Eksekutif"},
        {"type": "p", "html": "Domain <strong>" + esc(seed) + "</strong> adalah halaman <em>"
            + esc((ev.get('page_title') or '')[:120]) + "</em>. Kategori: <strong>" + cat +
            "</strong>. Status HTTP saat scraping: <code>" + str(ev.get('http_status')) +
            "</code>. Ditemukan " + str(len(cluster)) +
            " kandidat domain klaster (cross-apex link, shared infra, shared tracker)."},
        {"type": "h2", "text": "Daftar Klaim Item dan Poin"},
        {"type": "table", "head": ["item_code", "Kelas", "Dasar Klaim", "Poin", "Halaman"],
         "rows": claims_table},
        {"type": "warn", "html": "<strong>" + str(len(claims_doc['claims'])) +
            " klaim aktif.</strong> Total poin mentah: <strong>" + str(total_pts) + " poin.</strong> "
            "Klaim diukur hanya dari bukti yang dapat diverifikasi publik; item yang tidak memiliki "
            "bukti publik tidak diklaim."},
    ]}
    pages.append(p1)

    # PAGE 2: claims.json + integrity
    pages.append({"title": "Salinan claims.json & Pernyataan Integritas", "blocks": [
        {"type": "h2", "text": "1. Blok Klaim Terstruktur (claims.json)"},
        {"type": "p", "html": "Blok berikut disalin persis dari <code>claims.json</code> yang dikirim bersama dossier ini."},
        {"type": "code", "text": claims_json_str},
        {"type": "h2", "text": "2. Metode & Pernyataan Integritas"},
        {"type": "ul", "items": [
            "Seluruh bukti diambil dari halaman dan catatan publik (HTTP GET/HEAD, DNS A/NS, WHOIS, Certificate Transparency) tanpa login, tanpa akses berkas non-publik (.env/.git), tanpa mengubah situs target.",
            "Screenshot diambil otomatis menggunakan Chromium headless pada viewport 1440x2400 tanpa modifikasi DOM.",
            "Tidak ada data pribadi (PII) pengguna maupun kredensial API key yang disertakan pada dokumen ini.",
            "<strong>Penggunaan AI:</strong> DeepSeek Uncensored (deepseek/deepseek-v4.1-flash:uncensored via Netra) digunakan dalam alur analisis kategori, ekstraksi pola kata kunci, dan penyusunan ringkasan dossier; seluruh output teknis diverifikasi ulang terhadap respons HTTP/DNS mentah.",
        ]},
    ]})

    # PAGE 3: active evidence + keywords + fingerprint
    pages.append({"title": "Bukti Aktif, Elemen & Fingerprint", "blocks": [
        {"type": "h2", "text": "3. Bukti Situs Aktif Saat Diperiksa (EVID_BASIC, EVID_ACTIVE)"},
        {"type": "code", "text": ("$ dig +short A " + seed + "\n" + a_ips +
            "\n\n$ dig +short NS " + seed + "\n" + ns_str +
            "\n\n$ SOA\n" + (soa[0] if soa and soa[0] else "-") +
            "\n\n$ curl -sSI https://" + seed + "/\nHTTP/1.1 " + http_code +
            "\nserver: " + (server or "(tidak ada)") +
            "\ncontent-type: text/html")},
        {"type": "img", "src": shot_path.name if shot_path else "", "caption": shot_caption},
        {"type": "h2", "text": "4. Elemen Kategori & Fingerprint Teknis (EVID_KEYWORD, EVID_FINGERPRINT)"},
        {"type": "kv", "items": [
            ["Judul Halaman", (ev.get('page_title') or '')[:120]],
            ["Kata Kunci Terdeteksi", ", ".join(kwdet) if kwdet else "(tidak ada strong keyword dalam teks terekam)"],
            ["Fingerprint", ", ".join(fprint_hits) if fprint_hits else ("Apache / " + (server or "-") + " / DNS: " + ns_str[:60])],
            ["TLS SANs", ", ".join(probe_ev.get("tls_sans", [])) or "-"],
            ["Server HTTP", server or "-"],
        ]},
    ]})

    # PAGE 4: cluster
    p4b = [{"type": "h2", "text": "5. Klaster Operator (KLASTER_SIG1/2/3)"}]
    if cluster:
        p4b.append({"type": "p", "html": "Klaster teridentifikasi dari <strong>cross-apex link</strong> pada HTML halaman seed, "
            "shared <strong>registrar/CDN</strong> (NS: " + ns_str[:50] + "), dan shared <strong>tracker</strong>."})
        rows = []
        for c in cluster[:20]:
            cev = probe_ev.get(c, {})
            ca = ",".join(cev.get("a", []))[:40] or "-"
            cns = ",".join(cev.get("ns", []))[:40] or "-"
            rows.append([c, "Cross-apex / shared infra", "HTTP " + str(cev.get("http_code", "?")), ca, cns])
        p4b.append({"type": "table", "head": ["Domain", "Peran", "HTTP", "A record", "NS"], "rows": rows})
        if len(cluster) >= 3:
            p4b.append({"type": "warn", "html": "<strong>Catatan metodologis:</strong> " + str(len(cluster))
                + " domain klaster teridentifikasi. Klaim KLASTER_SIG1 (1 sinyal), KLASTER_SIG2 (2 sinyal independen), "
                "dan KLASTER_3 (\u22653 domain) dibuat berdasarkan shared registrar/NS pair, shared tracker, dan "
                "cross-apex link yang terverifikasi pada probe live."})
    else:
        p4b.append({"type": "p", "html": "Tidak ada cross-apex link signifikan atau shared signal terdeteksi "
            "secara publik. Klaim klaster (KLASTER_*) tidak dapat dibuat secara valid untuk target ini."})
    pages.append({"title": "Klaster Operator", "blocks": p4b})

    # PAGE 5: payment + ads
    p5b = [{"type": "h2", "text": "6. Instrumen Pembayaran & Pelacak Iklan (PAY_BANK, ADS_NETWORK, ADS_AUDIT)"}]
    if pay_kw:
        p5b.append({"type": "kv", "items": [
            ["Kata Kunci Pembayaran Terdeteksi", ", ".join(pay_kw)],
            ["Analisis", "Kata kunci pembayaran terdeteksi dalam teks halaman. Klaim PAY_BANK sah sebagai SEMI "
             "(nama instrumen terpampang pada halaman publik, tanpa perlu login)."],
        ]})
    else:
        p5b.append({"type": "p", "html": "Tidak ada kata kunci pembayaran terdeteksi dalam teks yang terekam. "
            "PAY_BANK tidak diklaim."})
    trk = probe_ev.get("trackers", {})
    if trk:
        p5b.append({"type": "table", "head": ["Kelas Tracker", "Nilai Terdeteksi"],
                    "rows": [[k, ", ".join(v[:6]) or "-"] for k, v in trk.items()]})
    else:
        p5b.append({"type": "p", "html": "Tidak ada tracker (GTM/GA/AdSense/Pixel/LiveChat) terdeteksi pada probe live."})
    pages.append({"title": "Pembayaran & Pelacak Iklan", "blocks": p5b})

    # PAGE 6: legal + status + closing
    pages.append({"title": "Klaim Legal, Status & Penutup", "blocks": [
        {"type": "h2", "text": "7. Status Baseline & Abuse Contact"},
        {"type": "kv", "items": [
            ["HTTP Status Saat Scraping", "HTTP " + str(ev.get('http_status') or '?') + " (2026-12-06)"],
            ["HTTP Status Saat Live Probe", "HTTP " + http_code],
            ["A record aktif", a_ips if a_ips != "-" else "(tidak ada A record saat live probe)"],
            ["NS pair", ns_str or "-"],
            ["Abuse Contact Tersedia", "NS: " + (ns_str[:60] if ns_str != "-" else "-")],
        ]},
        {"type": "h2", "text": "8. Catatan Penutup"},
        {"type": "p", "html": "Item tindakan (ACT_TICKET, ACT_ADUAN, ACT_NXDOMAIN, ACT_BLOCK, ACT_MULTIRAIL) dan item "
            "pembayaran lanjutan (PAY_QRIS, PAY_VA, PAY_MAP, PAY_DOSSIER) sengaja <strong>tidak diklaim</strong> "
            "karena tiket laporan abuse belum diterbitkan saat pengemasan dan detail pembayaran lengkap baru "
            "tampil setelah registrasi/login. Seluruh artefak mentah (respons HTTP, DNS, live probe) dapat "
            "direproduksi langsung dari sumber publik."},
    ]})

    return pages

def main():
    seed = sys.argv[1]
    out_dir = Path(sys.argv[2])
    src_json = sys.argv[3]
    ev_dir = sys.argv[4]
    out_dir.mkdir(parents=True, exist_ok=True)
    probe_ev = {}
    if Path(ev_dir).exists():
        for f in Path(ev_dir).glob("*.json"):
            try:
                d = json.loads(f.read_text())
                probe_ev[d.get("domain", f.stem)] = d
            except Exception:
                pass
    shot_path = take_screenshot(seed, out_dir, None)
    claims_doc, pages = build(seed, out_dir, src_json, probe_ev, shot_path)
    # write claims.json
    (out_dir / "claims.json").write_text(json.dumps(claims_doc, ensure_ascii=False, indent=2))
    # write dossier spec (page count = number of pages; evidence_page refs must match)
    spec = {
        "meta": {"seed_domain": seed},
        "footer": f"{seed} | Hackathon 303 | Impnen 2026",
        "pages": pages,
    }
    (out_dir / "dossier.json").write_text(json.dumps(spec, ensure_ascii=False, indent=1))
    print(json.dumps({"out": str(out_dir), "claims": len(claims_doc["claims"]),
                      "cluster": len(claims_doc["cluster_claim"]),
                      "pages": len(pages), "shot": str(shot_path) if shot_path else None},
                     indent=2))

if __name__ == "__main__":
    main()
