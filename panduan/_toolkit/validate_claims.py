#!/usr/bin/env python3
"""Validate a claims.json against the Hackathon 303 submission rules."""
import json
import sys
from datetime import datetime, timezone
from pathlib import Path

VALID_CODES = {
    "EVID_BASIC": 1, "EVID_ACTIVE": 1, "EVID_KEYWORD": 1, "EVID_FINGERPRINT": 1,
    "LINK_ALT": 2, "KLASTER_SIG1": 1, "KLASTER_SIG2": 2, "KLASTER_3": 3,
    "KLASTER_10": 3, "KLASTER_DOSSIER": 3, "LEGAL_CLAIM": 2, "LEGAL_INCONSISTENT": 3,
    "ADS_NETWORK": 3, "ADS_REDIRECT": 3, "ADS_AUDIT": 3, "ADS_STORE": 3,
    "PAY_BANK": 8, "PAY_EWALLET": 8, "PAY_QRIS": 8, "PAY_VA": 4, "PAY_MAP": 4,
    "PAY_DOSSIER": 4, "ACT_TICKET": 3, "ACT_ADUAN": 3, "ACT_ACK": 4, "ACT_AD": 5,
    "ACT_NXDOMAIN": 5, "ACT_BLOCK": 5, "ACT_MULTIRAIL": 5, "ACT_FULL": 5,
}
CATEGORIES = {"judol", "penipuan", "ilegal_lain", "tidak_yakin"}
REF_CODES = {"ACT_TICKET", "ACT_ADUAN", "ACT_ACK"}


def main():
    path = Path(sys.argv[1])
    pdf_pages = int(sys.argv[2]) if len(sys.argv) > 2 else None
    errors, warnings = [], []
    raw = path.read_bytes()
    if len(raw) > 64 * 1024:
        errors.append(f"file is {len(raw)} bytes (>64 KB)")
    try:
        doc = json.loads(raw.decode("utf-8"))
    except Exception as exc:
        sys.exit(f"invalid JSON: {exc}")

    seed = doc.get("seed_domain", "")
    if not seed or seed != seed.lower() or any(c in seed for c in "/: "):
        errors.append("seed_domain must be a bare lowercase domain (no www/path/port)")
    if doc.get("category_claim") not in CATEGORIES:
        errors.append("category_claim missing or not in allowed set")
    found_at = doc.get("found_at", "")
    try:
        ts = datetime.fromisoformat(found_at.replace("Z", "+00:00"))
        if ts.tzinfo is None:
            warnings.append("found_at has no timezone offset")
        else:
            age = (datetime.now(timezone.utc) - ts.astimezone(timezone.utc))
            hours = age.total_seconds() / 3600
            if hours > 24 or hours < -1:
                warnings.append(f"found_at is {hours:.1f}h from now (rule: max 24h before submit)")
    except Exception:
        errors.append("found_at is not valid ISO 8601")

    claims = doc.get("claims")
    if not isinstance(claims, list) or not 1 <= len(claims) <= 40:
        errors.append("claims must be an array of 1-40 items")
        claims = claims if isinstance(claims, list) else []
    seen = set()
    total = 0
    for i, claim in enumerate(claims, 1):
        code = claim.get("item_code")
        page = claim.get("evidence_page")
        if code in seen:
            errors.append(f"claims[{i}] duplicate item_code {code}")
        seen.add(code)
        if code not in VALID_CODES:
            errors.append(f"claims[{i}] unknown item_code {code!r} (ignored by scorer)")
            continue
        total += VALID_CODES[code]
        if not isinstance(page, int) or page < 1:
            errors.append(f"claims[{i}] evidence_page must be a positive integer")
        elif pdf_pages and page > pdf_pages:
            errors.append(f"claims[{i}] evidence_page {page} > PDF pages {pdf_pages}")
        if code in REF_CODES and not str(claim.get("ref_id", "")).strip():
            errors.append(f"claims[{i}] {code} requires ref_id")

    cluster = doc.get("cluster_claim", [])
    if not isinstance(cluster, list):
        errors.append("cluster_claim must be an array")
    elif len(cluster) > 200:
        errors.append("cluster_claim exceeds 200 entries")

    ai = doc.get("ai_used")
    if not ai:
        warnings.append("ai_used is empty (required by the rules)")

    print(f"seed={seed} claims={len(claims)} nominal_points={total}")
    for w in warnings:
        print(f"WARN  {w}")
    for e in errors:
        print(f"ERROR {e}")
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()