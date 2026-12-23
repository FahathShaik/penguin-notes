"""Prints the licences of everything built into the program, for the packages."""

import json
import subprocess
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
host = subprocess.run(["rustc", "--print", "host-tuple"], check=True, capture_output=True, text=True).stdout.strip()
command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host]
packages = json.loads(subprocess.run(command, check=True, capture_output=True, encoding="utf-8").stdout)["packages"]
owners = {}
for package in packages:
    if not package["source"]:
        continue
    folder = Path(package["manifest_path"]).parent
    # A crate of a larger repository, such as Rune's, has its licence at the top.
    top = next((f for f in folder.parents if (f / ".git").exists()), folder)
    names = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "THIRD_PARTY")
    files = [f for place in {folder, top} for f in place.iterdir() if f.is_file() and f.name.upper().startswith(names)]
    files += [f for f in (folder / "assets").rglob("*") if f.name.endswith(("LICENSE.txt", "OFL.txt"))]
    label = f"{package['name']} {package['version']} ({package['license']})"
    for text in {f.read_text(encoding="utf-8", errors="replace").strip() for f in files} or {"No licence file in the crate."}:
        owners.setdefault(text, set()).add(label)
for text, labels in sorted(owners.items(), key=lambda item: sorted(item[1])):
    print(f"\n{'=' * 72}\n" + "\n".join(sorted(labels)) + f"\n\n{text}")
