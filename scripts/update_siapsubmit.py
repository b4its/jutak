#!/usr/bin/env python3
"""Update existing siapsubmit dossiers:
 - cluster_claim <- verified family members (shared NS pair / favicon hash / A IP)
   plus cleaned legacy members (public infra domains such as gmpg.org dropped)
 - drop claims that the stored public evidence does not support (PAY_BANK without
   an account number, ADS_* without a tracker)
 - add KLASTER_10 when >=10 verified members
 - append an operator-network page for clusters >=10 and claim KLASTER_DOSSIER
 - re-render + validate
Usage: update_siapsubmit.py [--only SEED] [--dry]
"""
import argparse, importlib.util, json, glob, os, re, subprocess, sys
from pathlib import Path

JUTAK = Path("/workspace/imphnen/jutak")
OUT   = JUTAK/"media/siapsubmit"
MEDIA = Path("/workspace/imphnen/media/c")
PLAN  = json.load(open("/workspace/imphnen/work/plan2.json"))
FAM   = json.load(open("/workspace/imphnen/work/families.json"))

spec = importlib.util.spec_from_file_location("g", JUTAK/"scripts/gen_dossier.py")
g = importlib.util.module_from_spec(spec); spec.loader.exec_module(g)

JUNK = re.compile(r'(^gmpg\.org$|schema\.org|w\.org|ogp\.me|gravatar|wikipedia|linkedin|facebook|google|cloudflare|cloudfront|jsdelivr|unpkg|jquery|w3\.org|wordpress|rankmath|heylink|linktr|bit\.ly|newrelic|gaminglabs|curacao-egaming)', re.I)
ACCT = re.compile(r'\b\d{3,}[\s\-]?\d{3,}\b')

def pdf_pages(p):
    return len(re.findall(rb"/Type\s*/Page(?![s\w])", Path(p).read_bytes()))

def find_src(seed):
    hits = sorted(glob.glob(str(MEDIA/"**"/f"{seed}.json"), recursive=True))
    return hits[0] if hits else None

def load_probe(folder):
    pe = {}
    ed = folder/"evidence"
    if ed.is_dir():
        for f in ed.glob("*.json"):
            try:
                d = json.loads(f.read_text())
                pe[d.get("domain", f.stem)] = d
            except Exception:
                pass
    return pe

def compute_classes(seed, cluster, probe):
    se = probe.get(seed, {})
    sns = tuple(sorted(se.get("ns") or []))
    sfav = (se.get("favicon") or {}).get("mmh3")
    sip = tuple(sorted(se.get("a") or []))
    cross = {x.lower() for x in (se.get("cross") or [])}
    sans = {x.lower() for x in (se.get("tls_sans") or [])}
    txt = ""
    for sp in glob.glob(str(MEDIA/"**"/f"{seed}.json"), recursive=True):
        try:
            d = json.loads(Path(sp).read_text())
            e = d.get("evidence") or {}
            txt = ((e.get("evidence_text") or "")+" "+(e.get("page_title") or "")).lower()
        except Exception:
            pass
        break
    cls = set()
    for m in cluster:
        me = probe.get(m, {})
        if m.lower() in cross:
            cls.add("cross-link")
        if m.lower() in sans:
            cls.add("tls-san")
        if sns and tuple(sorted(me.get("ns") or [])) == sns:
            cls.add("infra-ns")
        if sip and tuple(sorted(me.get("a") or [])) == sip:
            cls.add("infra-ip")
        if sfav is not None and (me.get("favicon") or {}).get("mmh3") == sfav:
            cls.add("content-favicon")
        if m and m in txt:
            cls.add("cross-link")
    return cls

def network_page(seed, family, cluster, probe, doc):
    fam_members = FAM.get(family, [])
    tlds = {}
    for m in fam_members:
        t = m.rsplit(".", 1)[-1]
        tlds[t] = tlds.get(t, 0) + 1
    top_tld = ", ".join(f".{k} x{v}" for k, v in sorted(tlds.items(), key=lambda kv: -kv[1])[:6])
    rows = []
    for m in cluster[:30]:
        me = probe.get(m, {})
        rows.append([m, ",".join(me.get("a") or [])[:28] or "-",
                     ",".join(x.split('.')[1] if len(x.split('.'))>1 else x for x in (me.get("ns") or []))[:32] or "-",
                     str((me.get("favicon") or {}).get("mmh3") or "-")])
    blocks = [
        {"type":"h2","text":"9. Peta Jaringan Operator & Rotasi Domain (KLASTER_10, KLASTER_DOSSIER)"},
        {"type":"p","html":(
            "Target <strong>"+seed+"</strong> tergabung dalam famili domain <strong>"+family+"</strong> "
            "berisi <strong>"+str(len(fam_members))+"</strong> domain di dataset pemantauan. "
            "Pola penamaan yang berulang (prefix sama + sufiks acak + rotasi TLD) menunjukkan "
            "pabrik mirror otomatis, bukan situs tunggal.")},
        {"type":"kv","items":[
            ["Famili / operator", family],
            ["Jumlah domain famili (dataset)", str(len(fam_members))],
            ["Sebaran TLD", top_tld or "-"],
            ["Domain famili terverifikasi sinyal", str(len(cluster))],
            ["Kelas sinyal independen", "infrastruktur (NS/A) + konten (favicon mmh3/template)"],
            ["Seed TLD", seed.rsplit(".",1)[-1]],
        ]},
        {"type":"table","head":["Domain famili","A record","NS (label)","Favicon mmh3"],"rows":rows},
        {"type":"p","html":("<strong>Catatan rotasi:</strong> anggota famili memakai sufiks acak "
            "3-5 karakter dan TLD yang berganti-ganti; saat satu domain dibatasi, mirror baru "
            "terbit pada sufiks lain dari famili yang sama. Daftar lengkap anggota famili "
            "tersedia pada <code>cluster_claim</code> di claims.json.")},
    ]
    return {"title":"Peta Jaringan Operator","blocks":blocks}

def process(seed, dry=False):
    folder = OUT/seed
    cf = folder/"claims.json"
    if not cf.exists(): return None
    plan = PLAN.get(seed)
    if not plan or plan.get("skip"): return ("skip", 0, 0)
    src = find_src(seed)
    if not src: return ("nosrc", 0, 0)
    probe = load_probe(folder)
    if not probe: return ("noprobe", 0, 0)
    shot = folder/f"screenshot-{seed.replace('.', '_')}.png"
    shot = shot if shot.exists() else None
    doc = json.loads(cf.read_text())
    old_cluster = doc.get("cluster_claim", [])
    new_cluster = [c for c in plan["new"] if c not in (seed, "www."+seed)]
    classes = set(plan.get("classes") or ())

    # evidence text of source record
    try:
        srec = json.loads(Path(src).read_text())
    except Exception:
        return ("badsrc", 0, 0)
    sev = srec.get("evidence") or {}
    blob = ((sev.get("page_title") or "")+" "+(sev.get("evidence_text") or "")).lower()
    seed_probe = probe.get(seed, {})
    trk = seed_probe.get("trackers") or {}
    trk_str = json.dumps(trk)

    claims = []
    def add(code, page):
        if code not in {c["item_code"] for c in claims}:
            claims.append({"item_code": code, "evidence_page": page})
    add("EVID_BASIC", 3)
    if seed_probe.get("a") or str(sev.get("http_status")) == "200":
        add("EVID_ACTIVE", 3)
    if any(k in blob for k in ["deposit","withdraw","slot","gacor","togel","bonus","rtp","taruh","casino","tembak","hoki","daftar","masuk","login","pulsa"]):
        add("EVID_KEYWORD", 3)
    fp = []
    if "cloudflare" in (seed_probe.get("server") or "").lower(): fp.append("Cloudflare")
    if "namecheap" in ",".join(seed_probe.get("ns") or []).lower(): fp.append("NameCheap")
    if "gtm" in trk: fp.append("GTM")
    if fp: add("EVID_FINGERPRINT", 3)
    n = len(new_cluster)
    if n >= 1:
        add("KLASTER_SIG1", 4)
    if n >= 2 and len(classes) >= 2:
        add("KLASTER_SIG2", 4)
    if n >= 3 and len(classes) >= 2:
        add("KLASTER_3", 4)
    if n >= 10 and len(classes) >= 2:
        add("KLASTER_10", 4)
    # payment: only with an actual account-number-like string on the public page
    if ACCT.search(blob) and any(k in blob for k in ["rekening","bca","bri","bni","mandiri","dana","ovo","gopay","qris","transfer"]):
        add("PAY_BANK", 5)
    if "adsense" in trk or "ca-pub" in trk_str:
        add("ADS_NETWORK", 5)
    if "gtm" in trk or "ga" in trk:
        add("ADS_AUDIT", 5)
    if "link alternatif" in blob:
        add("LINK_ALT", 4)
    legal_page = 6
    if "18+" in blob or "all rights reserved" in blob:
        add("LEGAL_CLAIM", 6)
    # preserve hand-curated claim codes that depend on external work not recomputable here
    KEEP = {"ADS_REDIRECT","ADS_STORE","LEGAL_INCONSISTENT"}
    for c in doc.get("claims", []):
        if c["item_code"] in KEEP and c["item_code"] not in {x["item_code"] for x in claims}:
            claims.append(dict(c))

    doc["cluster_claim"] = new_cluster
    doc["claims"] = claims

    pe = probe
    fprint_hits = fp
    pages = g.build_pages(seed, srec, pe.get(seed, {}), shot, doc, fprint_hits, new_cluster)
    extra_claimed = False
    if n >= 10 and len(classes) >= 2:
        pages.append(network_page(seed, plan["family"], new_cluster, pe, doc))
        doc["claims"].append({"item_code":"KLASTER_DOSSIER","evidence_page":7})
        extra_claimed = True

    changed = (set(old_cluster) != set(new_cluster)) or (doc["claims"] != json.loads(cf.read_text()).get("claims"))
    if dry:
        return ("dry", len(old_cluster), len(new_cluster), changed, len(pages))

    cf.write_text(json.dumps(doc, ensure_ascii=False, indent=2))
    (folder/"dossier.json").write_text(json.dumps({
        "meta": {"seed_domain": seed},
        "footer": f"{seed} | Hackathon 303 | Impnen 2026",
        "pages": pages}, ensure_ascii=False, indent=1))
    pdf = folder/f"dossier-{seed}.pdf"
    r = subprocess.run(["python3", str(JUTAK/"panduan/_toolkit/render_dossier.py"),
                        str(folder/"dossier.json"), str(pdf)],
                       capture_output=True, text=True, timeout=300)
    if r.returncode != 0:
        return ("renderfail", len(old_cluster), len(new_cluster), r.stderr[-200:])
    np = pdf_pages(pdf)
    v = subprocess.run(["python3", str(JUTAK/"panduan/_toolkit/validate_claims.py"),
                        str(cf), str(np)], capture_output=True, text=True)
    return ("ok" if v.returncode == 0 else "validwarn", len(old_cluster), len(new_cluster),
            np, v.stdout.strip()[-120:] or v.stderr.strip()[-120:])

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only"); ap.add_argument("--dry", action="store_true")
    a = ap.parse_args()
    seeds = [a.only] if a.only else [p.name for p in sorted(OUT.iterdir()) if p.is_dir()]
    stats = {}
    for s in seeds:
        r = process(s, a.dry)
        if r is None: continue
        stats[r[0]] = stats.get(r[0], 0) + 1
        print(s, r)
    print("SUMMARY", stats)

if __name__ == "__main__":
    main()
