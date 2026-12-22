#!/usr/bin/env python3
"""Prints the licences of all that is in mato's program besides mato itself:
third-party.py TARGET, for the libraries linked for that target. A library
without a licence text is an error."""
import collections
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMES = ("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")


def linked(target):
    """the packages of the program, without those only its build needs"""
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout
    data = json.loads(out)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    root = data["resolve"]["root"]
    seen, todo = set(), [root]
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((packages[i] for i in seen - {root}), key=lambda p: (p["name"], p["version"]))


def main():
    texts, missing = collections.OrderedDict(), []
    for p in linked(sys.argv[1]):
        files = sorted(f for f in pathlib.Path(p["manifest_path"]).parent.iterdir() if f.is_file() and f.name.upper().startswith(NAMES))
        if not files:
            missing.append(f'{p["name"]} {p["version"]}')
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip("\n")
            texts.setdefault(text, []).append(f'{p["name"]} {p["version"]} ({p["license"]})')
    if missing:
        sys.exit("no licence text: " + ", ".join(missing))
    # the notices stand at the head of each file of patterns
    for f in sorted((ROOT / "data/hyphen").glob("hyphen*")):
        head = []
        for line in f.read_text(encoding="latin-1").splitlines():
            if line.strip() and not line.startswith("%"):
                break
            head.append(line)
        texts.setdefault("\n".join(head).strip("\n"), []).append(f"hyphenation patterns {f.name}")
    texts.setdefault((ROOT / "data/icc/LICENSE").read_text().strip("\n"), []).append("the color profile sRGB-v2-micro.icc")

    print("mato is under the MIT licence, see LICENSE. Its program contains the libraries\n"
          "and data below, each under its own licence. Where a library offers a choice of\n"
          "licences, all of them are here.\n\n"
          "It also contains the Rust standard library, Copyright (c) The Rust Project\n"
          "Contributors, under the MIT licence or the Apache License 2.0, and on Linux musl,\n"
          "Copyright (c) 2005-2020 Rich Felker, et al., under the MIT licence; the texts of\n"
          "both licences are below.")
    for text, users in texts.items():
        print("\n" + "=" * 78 + "\n" + "\n".join(dict.fromkeys(users)) + "\n" + "-" * 78 + "\n\n" + text)


main()
