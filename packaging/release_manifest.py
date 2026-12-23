#!/usr/bin/env python3
"""Writes the checksums and the release list of one release (ADR-0228).

    python3 packaging/release_manifest.py <version> <folder with the packages> [--previous releases.json]

Writes `SHA256SUMS` and `releases.json` into the folder. The list holds this release before those
of the previous list, whose tools and add-ons it keeps; the notes are the version's section of
CHANGELOG.md.
"""

import argparse
import datetime
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# System and architecture of a package, by its name (packaging/*/build.sh, seized-schematic.iss).
PACKAGES = [
    (r"-windows-x86_64-setup\.exe$", "windows", "x86_64"),
    (r"-macos-aarch64\.dmg$", "macos", "aarch64"),
    (r"_amd64\.deb$", "linux", "x86_64"),
    (r"\.x86_64\.rpm$", "linux", "x86_64"),
    (r"-linux-x86_64\.tar\.gz$", "linux", "x86_64"),
]


def notes(version: str, changelog: str) -> str:
    """The version's section of the changelog; a pre-release has its release's."""
    core = version.split("-")[0]
    section = re.search(rf"^## {re.escape(core)}\b[^\n]*\n(.*?)(?=^## |\Z)", changelog, re.M | re.S)
    if not section:
        sys.exit(f"CHANGELOG.md has no section for {core}")
    # One line per point: the file wraps its lines, the windows showing them wrap by themselves.
    return re.sub(r"\n +", " ", section[1].strip())


def package(path: Path) -> dict:
    for pattern, system, arch in PACKAGES:
        if re.search(pattern, path.name):
            data = path.read_bytes()
            return {
                "system": system,
                "arch": arch,
                "name": path.name,
                "url": path.name,
                "size": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
            }
    sys.exit(f"{path.name}: not a package this script knows")


def main() -> None:
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("version")
    args.add_argument("folder", type=Path)
    args.add_argument("--previous", type=Path)
    a = args.parse_args()
    outputs = {"SHA256SUMS", "releases.json"}
    files = [package(p) for p in sorted(a.folder.iterdir()) if p.name not in outputs]
    missing = {system for _, system, _ in PACKAGES} - {f["system"] for f in files}
    if missing:
        sys.exit(f"no package for {', '.join(sorted(missing))}")
    listing = {"product": "seized-schematic", "releases": [], "tools": [], "addons": []}
    if a.previous:
        listing |= json.loads(a.previous.read_text("utf-8"))
    release = {
        "version": a.version,
        "date": datetime.date.today().isoformat(),
        "notes": notes(a.version, (ROOT / "CHANGELOG.md").read_text("utf-8")),
        "files": files,
    }
    others = [r for r in listing["releases"] if r["version"] != a.version]
    listing["releases"] = [release, *others]
    sums = "".join(f"{f['sha256']}  {f['name']}\n" for f in files)
    (a.folder / "SHA256SUMS").write_text(sums, "utf-8", newline="\n")
    text = json.dumps(listing, indent=2, ensure_ascii=False) + "\n"
    (a.folder / "releases.json").write_text(text, "utf-8", newline="\n")


if __name__ == "__main__":
    main()
