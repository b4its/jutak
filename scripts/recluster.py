#!/usr/bin/env python3
"""Regenerate cluster_claim for all siapsubmit dossiers using the tightened
gaming-family + shared-NS rule. Rewrites claims.json + dossier.json + re-renders
the PDF only when the cluster changed. No re-probe (reuses existing evidence/)."""
import json, glob, re, importlib.util, sys, subprocess
from pathlib import Path

JUTAK = Path("/home/kuroxi/programming/imphnen/jutak")
OUT = JUTAK / "media/siapsubmit"
MEDIA = Path("/home/kuroxi/programming/imphnen/media/c")

spec = importlib.util.spec_from_file_location("g", JUTAK / "scripts/gen_dossier.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

def find_src(seed):
    hits = sorted(glob.glob(str(MEDIA / "**" / f"{seed}.json"), recursive=True))
    return hits[0] if hits else None

def pdf_pages(p):
    import re as _re
    return len(_re.findall(rb"/Type\s*/Page(?![s\w])", p.read_bytes()))

changed = 0
for folder in sorted(OUT.iterdir()):
    if not folder.is_dir():
        continue
    seed = folder.name
    src = find_src(seed)
    if not src:
        continue
    old_cf = folder / "claims.json"
    if not old_cf.exists():
        continue
    old = json.loads(old_cf.read_text())
    old_cluster = old.get("cluster_claim", [])
    # rebuild with same probe_ev
    probe_ev = {}
    evd = folder / "evidence"
    if evd.exists():
        for f in evd.glob("*.json"):
            try:
                d = json.loads(f.read_text())
                probe_ev[d.get("domain", f.stem)] = d
            except Exception:
                pass
    shot = folder / f"screenshot-{seed.replace('.', '_')}.png"
    shot = shot if shot.exists() else None
    try:
        new_doc, pages = m.build(seed, folder, src, probe_ev, shot)
    except Exception as e:
        print(f"SKIP {seed}: {e}")
        continue
    new_cluster = new_doc.get("cluster_claim", [])
    if sorted(old_cluster) != sorted(new_cluster):
        # rewrite claims.json (keep old page mapping but refresh cluster + re-derive claims)
        old_cf.write_text(json.dumps(new_doc, ensure_ascii=False, indent=2))
        # rewrite dossier spec + re-render only if cluster or claims changed page refs
        spec_doc = {
            "meta": {"seed_domain": seed},
            "footer": f"{seed} | Hackathon 303 | Impnen 2026",
            "pages": pages,
        }
        (folder / "dossier.json").write_text(json.dumps(spec_doc, ensure_ascii=False, indent=1))
        pdf = folder / f"dossier-{seed}.pdf"
        cmd = ["python3", str(JUTAK / "panduan/_toolkit/render_dossier.py"),
               str(folder / "dossier.json"), str(pdf)]
        subprocess.run(cmd, capture_output=True, text=True, timeout=180)
        changed += 1
        print(f"{seed}: cluster {len(old_cluster)} -> {len(new_cluster)}")

print(f"\nre-clustered {changed} dossiers")
