#!/usr/bin/env python3
"""Render a page-exact A4 dossier PDF from a JSON spec using headless Chromium.

Every object in spec["pages"] becomes exactly one PDF page (fixed size +
page-break). The script verifies the produced page count equals the spec,
which makes claims.json evidence_page mapping deterministic.
"""
import argparse
import html
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

CSS = """
@page { size: A4; margin: 0; }
* { box-sizing: border-box; }
body { margin: 0; font-family: "DejaVu Sans", Arial, sans-serif;
       font-size: 10.5pt; color: #111; }
.page { width: 210mm; height: 297mm; padding: 16mm 15mm 14mm 15mm;
        position: relative; page-break-after: always; overflow: hidden;
        background: #fff; }
.page:last-child { page-break-after: auto; }
.pnum { position: absolute; right: 15mm; bottom: 7mm; font-size: 8pt;
        color: #666; }
.foot { position: absolute; left: 15mm; bottom: 7mm; font-size: 8pt;
        color: #666; }
h1 { font-size: 17pt; margin: 0 0 6px; color: #0b2e59; }
h2 { font-size: 13pt; margin: 14px 0 5px; color: #0b2e59;
     border-bottom: 1px solid #cfd8e3; padding-bottom: 2px; }
h3 { font-size: 11pt; margin: 10px 0 4px; color: #223; }
p { margin: 0 0 6px; line-height: 1.35; }
small { color: #555; }
table { width: 100%; border-collapse: collapse; margin: 4px 0 8px;
        font-size: 8.8pt; }
th, td { border: 1px solid #b9c4d0; padding: 3px 5px; text-align: left;
         vertical-align: top; word-break: break-word; }
th { background: #eef2f7; }
code, pre { font-family: "DejaVu Sans Mono", monospace; font-size: 8pt; }
pre { background: #f5f7fa; border: 1px solid #dde3ea; padding: 6px;
      white-space: pre-wrap; word-break: break-all; margin: 4px 0 8px; }
.kv { display: grid; grid-template-columns: 34% 66%; gap: 0;
      border: 1px solid #b9c4d0; margin: 4px 0 8px; }
.kv > div { padding: 3px 6px; border-bottom: 1px solid #dde3ea;
            font-size: 9pt; }
.kv > div:nth-child(odd) { background: #f2f5f9; font-weight: bold; }
img.shot { max-width: 100%; max-height: 118mm; border: 1px solid #888;
           display: block; margin: 4px auto; object-fit: contain; }
.cap { font-size: 8pt; color: #555; text-align: center; margin: 2px 0 8px; }
.badge { display: inline-block; background: #0b2e59; color: #fff;
         padding: 2px 8px; border-radius: 3px; font-size: 9pt; }
.cover-title { margin-top: 30mm; }
.warn { border-left: 4px solid #b00; background: #fdf1f1; padding: 6px 8px;
        font-size: 9pt; }
ul, ol { margin: 2px 0 6px 18px; padding: 0; }
li { margin-bottom: 2px; }
"""


def esc(value):
    return html.escape(str(value), quote=True)


def render_block(block, base_dir):
    kind = block.get("type", "p")
    if kind == "h1":
        return f"<h1>{esc(block['text'])}</h1>"
    if kind == "h2":
        return f"<h2>{esc(block['text'])}</h2>"
    if kind == "h3":
        return f"<h3>{esc(block['text'])}</h3>"
    if kind == "p":
        return f"<p>{block.get('html') or esc(block.get('text',''))}</p>"
    if kind == "warn":
        return f"<div class='warn'>{block.get('html') or esc(block.get('text',''))}</div>"
    if kind == "code":
        return f"<pre>{esc(block.get('text',''))}</pre>"
    if kind == "table":
        head = block.get("head") or []
        rows = block.get("rows") or []
        out = ["<table>"]
        if head:
            out.append("<thead><tr>" + "".join(f"<th>{esc(c)}</th>" for c in head) + "</tr></thead>")
        out.append("<tbody>")
        for row in rows:
            out.append("<tr>" + "".join(f"<td>{esc(c)}</td>" for c in row) + "</tr>")
        out.append("</tbody></table>")
        return "".join(out)
    if kind == "kv":
        out = ["<div class='kv'>"]
        for key, val in (block.get("items") or []):
            out.append(f"<div>{esc(key)}</div><div>{esc(val)}</div>")
        out.append("</div>")
        return "".join(out)
    if kind == "ul":
        return "<ul>" + "".join(f"<li>{esc(i)}</li>" for i in block.get("items", [])) + "</ul>"
    if kind == "ol":
        return "<ol>" + "".join(f"<li>{esc(i)}</li>" for i in block.get("items", [])) + "</ol>"
    if kind == "img":
        src = block.get("src", "")
        path = (Path(base_dir) / src).resolve()
        uri = path.as_uri() if path.exists() else src
        cap = f"<div class='cap'>{esc(block['caption'])}</div>" if block.get("caption") else ""
        return f"<img class='shot' src='{esc(uri)}'>{cap}"
    if kind == "raw":
        return block.get("html", "")
    raise ValueError(f"unknown block type: {kind}")


def render_page(page, idx, total, footer, base_dir):
    blocks = page.get("blocks", [])
    body = "".join(render_block(b, base_dir) for b in blocks)
    title = page.get("title")
    head = f"<h1>{esc(title)}</h1>" if title else ""
    return (f"<div class='page'>{head}{body}"
            f"<div class='foot'>{esc(footer)}</div>"
            f"<div class='pnum'>Halaman {idx} / {total}</div></div>")


def count_pdf_pages(pdf_path):
    data = Path(pdf_path).read_bytes()
    return len(re.findall(rb"/Type\s*/Page(?![s\w])", data))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("spec")
    ap.add_argument("output")
    args = ap.parse_args()

    spec = json.loads(Path(args.spec).read_text(encoding="utf-8"))
    pages = spec.get("pages", [])
    if not pages:
        sys.exit("spec has no pages")
    footer = spec.get("footer", spec.get("meta", {}).get("seed_domain", ""))
    base_dir = Path(args.spec).parent

    rendered = "".join(
        render_page(p, i + 1, len(pages), footer, base_dir)
        for i, p in enumerate(pages)
    )
    doc = ("<!doctype html><html lang='id'><head><meta charset='utf-8'>"
           f"<style>{CSS}</style></head><body>{rendered}</body></html>")

    workdir = Path(args.output).resolve().parent
    workdir.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", suffix=".html", delete=False,
                                     encoding="utf-8", dir=workdir) as fh:
        fh.write(doc)
        html_path = fh.name

    out = Path(args.output).resolve()
    cmd = ["chromium", "--headless=new", "--no-sandbox", "--disable-gpu",
           "--no-pdf-header-footer", "--run-all-compositor-stages-before-draw",
           "--virtual-time-budget=8000",
           f"--print-to-pdf={out}", Path(html_path).as_uri()]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=180)
    broken = [ln for ln in (proc.stdout + proc.stderr).splitlines()
              if "ERROR:" in ln and "dbus" not in ln and "bus.cc" not in ln]
    if not out.exists():
        sys.exit("chromium failed:\n" + "\n".join(broken[-12:]))

    actual = count_pdf_pages(out)
    size = out.stat().st_size
    print(json.dumps({"output": str(out), "pages_expected": len(pages),
                      "pages_actual": actual, "bytes": size,
                      "page_mismatch": actual != len(pages),
                      "chromium_warnings": broken[-4:]}, indent=2))
    for p in broken[-6:]:
        print(p, file=sys.stderr)
    if actual != len(pages):
        sys.exit(2)
    if size > 25 * 1024 * 1024:
        sys.exit("PDF exceeds 25 MB")


if __name__ == "__main__":
    main()