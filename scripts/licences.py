#!/usr/bin/env python3
"""Writes the licences of every crate reelsynth is built from: licences.py OUT."""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NAMES = re.compile(r"(licen[cs]e|copying|notice|ofl|ufl)", re.I)


def texts(folder):
    for p in sorted(folder.rglob("*")):
        if p.is_file() and NAMES.search(p.name) and p.suffix.lower() in ("", ".txt", ".md", ".mit"):
            yield p.read_text("utf-8", "replace").strip()


def main(out):
    said = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=ROOT, check=True, capture_output=True,
    ).stdout  # fmt: skip
    crates = [p for p in json.loads(said)["packages"] if p["source"]]
    by_text = {}
    lines = ["reelsynth is GPL-3.0-only. It contains these works under their own licences.", "",
             "androidx.core 1.17.0, in the Android app only: Apache-2.0"]
    for c in sorted(crates, key=lambda c: (c["name"], c["version"])):
        lines.append(f"{c['name']} {c['version']}: {c['license'] or 'see below'}")
        for t in texts(Path(c["manifest_path"]).parent):
            by_text.setdefault(t, []).append(c["name"])
    for text, names in by_text.items():
        lines += ["", "=" * 80, ", ".join(dict.fromkeys(names)), "=" * 80, "", text]
    Path(out).write_text("\n".join(lines) + "\n", "utf-8")


if __name__ == "__main__":
    main(sys.argv[1])
