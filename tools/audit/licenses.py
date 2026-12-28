#!/usr/bin/env python3
"""Summarize third-party dependency licenses from `cargo metadata --format-version 1`.

Usage:
  cargo metadata --format-version 1 > /tmp/mdm-metadata.json
  python3 tools/audit/licenses.py /tmp/mdm-metadata.json reports/idm-vip-v2/raw
"""

from __future__ import annotations

import csv
import json
import sys
from collections import Counter
from pathlib import Path


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    meta = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    out_dir = Path(sys.argv[2])
    out_dir.mkdir(parents=True, exist_ok=True)
    workspace = set(meta.get("workspace_members", []))
    rows = []
    for pkg in meta.get("packages", []):
        if pkg["id"] in workspace:
            continue
        lic = pkg.get("license") or ""
        rows.append({
            "name": pkg["name"],
            "version": pkg["version"],
            "license": lic,
            "license_file": pkg.get("license_file") or "",
            "repository": pkg.get("repository") or "",
            "source": (pkg.get("source") or {}).get("repr", "") if isinstance(pkg.get("source"), dict)
            else (pkg.get("source") or ""),
        })
    rows.sort(key=lambda r: (r["name"].lower(), r["version"]))
    counts = Counter(r["license"] or "(none declared)" for r in rows)
    unknown = [r for r in rows if not r["license"] or "UNKNOWN" in r["license"].upper()]
    with open(out_dir / "license_summary.json", "w", encoding="utf-8") as f:
        json.dump({
            "third_party_packages": len(rows),
            "workspace_packages": len(workspace),
            "license_expression_counts": dict(counts.most_common()),
            "missing_or_unknown_license": unknown,
            "packages": rows,
        }, f, indent=2)
    with open(out_dir / "dependency_licenses.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=["name", "version", "license", "license_file", "repository", "source"])
        w.writeheader()
        w.writerows(rows)
    print(f"{len(rows)} third-party packages; {len(counts)} distinct license expressions")
    for lic, n in counts.most_common():
        print(f"  {n:4d}  {lic}")
    if unknown:
        print(f"WARNING: {len(unknown)} packages without a declared license: {unknown}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
