#!/usr/bin/env python3
"""Build the cross-domain cluster graph from the scraped JSON dataset.

Offline (no network). Reads every *.json under media/c, extracts host
mentions from evidence_text + page_title + final_url, and groups domains that
share: cross-apex external links, a common platform/brand string, shared
trackers, shared registrar/CDN. Emits:
  shared/shared.json        - the signal registry + per-domain evidence index
  shared/seed_clusters.tsv  - seed -> [candidate cluster domains]
"""
import glob, json, os, re, sys
from collections import defaultdict, Counter
from pathlib import Path

BASE = Path("/home/kuroxi/programming/imphnen/media/c")
OUT = Path("/tmp/opencode/shared")
OUT.mkdir(parents=True, exist_ok=True)

HOST_RE = re.compile(r'(?:https?://)?((?:www\.)?[a-z0-9][a-z0-9.-]*\.[a-z]{2,})', re.I)
# strong shared-signal phrases (platform brands / payment gateways / app stores)
SIGNAL_PATTERNS = [
    ("platform", re.compile(r'(Asia\d+|Raja(?:slot|s)l?o?to?\d*|Slot(?:gacor|88|188)|JiliSlots?|Maxbet|Keraton|Lucky|Vegas|Pragmatic|Pgs?Soft|Joker|9x|Bigo|Hokigacor|Slot77|Slotgacor)', re.I)),
    ("gtm",      re.compile(r'GTM-[A-Z0-9]{4,}')),
    ("ga",       re.compile(r'G-[A-Z0-9]{6,}')),
    ("livechat", re.compile(r'(?:LiveChat|__lc\.license|LC_API)\s*=?\s*(\d{5,7})', re.I)),
    ("qris",     re.compile(r'(?:QRIS|NMID|NIM|merchant)', re.I)),
    ("bank",     re.compile(r'\b(BCA|BRI|BNI|Mandiri|Danamon|Maybank|Permata|CIMB|OCN|UOB|Permata)\b')),
    ("ewallet",  re.compile(r'\b(GrabPay|GoPay|OVO|DANA|ShopeePay|LinkAja|Sakuku)\b', re.I)),
]

def load_all():
    files = sorted(glob.glob(str(BASE / "**" / "*.json"), recursive=True))
    records = {}
    for f in files:
        try:
            d = json.load(open(f))
        except Exception:
            continue
        seed = (d.get("rekaman", {}).get("seed_domain") or "").lower()
        if not seed:
            continue
        ev = d.get("evidence", {}) or {}
        rec = {
            "seed": seed,
            "file": os.path.relpath(f, str(BASE)),
            "cat": (d.get("rekaman", {}).get("category_claim") or "").lower(),
            "title": ev.get("page_title") or "",
            "final_url": ev.get("final_url") or "",
            "text": ev.get("evidence_text") or "",
            "http": ev.get("http_status"),
        }
        records[seed] = rec
    return records

def extract_signals(rec):
    s = rec["seed"]
    blob = " ".join([rec["title"], rec["final_url"], rec["text"]])
    hosts = {h.lower() for h in HOST_RE.findall(blob)}
    hosts = {h[4:] if h.startswith("www.") else h for h in hosts}
    others = hosts - {s, "www." + s, "localhost"}
    tags = {"self": s}
    for name, pat in SIGNAL_PATTERNS:
        ms = pat.findall(blob)
        tags[name] = sorted(set((m.upper() if isinstance(m, str) else m) for m in ms))[:12]
    return tags, others

def main():
    recs = load_all()
    print(f"loaded {len(recs)} domain records", file=sys.stderr)
    signal_index = defaultdict(set)   # (kind, value) -> {seed}
    cross = defaultdict(set)          # seed -> {other}
    for rec in recs.values():
        tags, others = extract_signals(rec)
        cross[rec["seed"]] |= others
        for kind, vals in tags.items():
            for v in vals:
                if kind == "self":
                    continue
                signal_index[(kind, str(v).lower())].add(rec["seed"])
    # build seed->cluster candidates: any domain sharing a strong signal
    shared_graph = defaultdict(lambda: Counter())
    for (kind, val), members in signal_index.items():
        if kind in ("platform", "gtm", "ga", "livechat", "qris", "bank", "ewallet") and len(members) >= 2:
            for m in members:
                shared_graph[m][(kind, val)] += 1
    # dump
    shared = {
        "domains": {s: {"file": r["file"], "cat": r["cat"], "title": r["title"][:120],
                        "http": r["http"], "final_url": r["final_url"]}
                    for s, r in recs.items()},
        "cross": {s: sorted(o) for s, o in cross.items()},
        "signal_index": {f"{k[0]}:{k[1]}": sorted(v) for (k, v) in signal_index.items()},
    }
    OUT.joinpath("shared.json").write_text(json.dumps(shared, ensure_ascii=False))
    # tsv: seed -> candidates
    cand = OUT.joinpath("seed_clusters.tsv")
    with open(cand, "w") as fh:
        fh.write("seed\tcandidates\n")
        for s in sorted(recs):
            cands = set()
            for kind_val, _ in shared_graph.get(s, {}).items():
                cands |= signal_index.get(kind_val, set())
            cands.discard(s)
            cands |= cross.get(s, set())
            fh.write(f"{s}\t{';'.join(sorted(cands)[:40])}\n")
    print(f"wrote {OUT}/shared.json ({len(shared['domains'])} domains)", file=sys.stderr)
    print(f"top signal groups:", file=sys.stderr)
    for (kind, val), members in sorted(signal_index.items(), key=lambda kv: -len(kv[1]))[:15]:
        print(f"  [{kind}:{val}] x{len(members)}", file=sys.stderr)

if __name__ == "__main__":
    main()
