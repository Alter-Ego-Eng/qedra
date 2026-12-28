#!/usr/bin/env python3
"""The notices of what a package for Python or Node.js holds compiled: the
Rust crates it is linked with, the parts of Lean inside the gate (not
`--without-gate`), and the word table. Printed as one text, which the package carries.

    scripts/notices.py path/to/Cargo.toml [--without-gate] > THIRD-PARTY-NOTICES.txt

Needs cargo with the sources of the crates, and lean (lean/lean-toolchain).
Fails on a crate that says no licence.
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
RULE = "=" * 78


def run(*command, cwd=None):
    return subprocess.run(command, cwd=cwd, check=True, capture_output=True, encoding="utf-8").stdout


def linked(manifest):
    """The crates that are linked, not those that only build or test."""
    data = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--manifest-path", manifest))
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    seen, left = set(), [data["resolve"]["root"]]
    while left:
        one = left.pop()
        if one in seen:
            continue
        seen.add(one)
        for d in nodes[one]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                left.append(d["pkg"])
    return sorted((packages[i] for i in seen if packages[i]["source"]), key=lambda p: (p["name"], p["version"]))


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    names = re.compile(r"(licen[cs]e|copying|notice|unlicense)", re.IGNORECASE)
    return [f for f in sorted(folder.iterdir()) if f.is_file() and names.match(f.name) and f.suffix != ".rs"]


def lean():
    """What the gate is linked with."""
    prefix = pathlib.Path(run("lean", "--print-prefix", cwd=ROOT / "lean").strip())
    out = ["", RULE, "Lean 4, linked into the gate (qed-check), with what it is linked with", ""]
    return out + [(prefix / name).read_text(encoding="utf-8").strip() + "\n" for name in ("LICENSE", "LICENSES")]


def main(args):
    gate = "--without-gate" not in args
    args = [a for a in args if a != "--without-gate"]
    if len(args) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    out = [
        "This package is qed (https://github.com/Alter-Ego-Eng/qedra), under the Apache",
        "License 2.0 (LICENSE). It holds, compiled, the works below, each under its own",
        "licence. What it was built from, and how, is in the repository.",
    ]
    for p in linked(args[0]):
        if not (p["license"] or p["license_file"]):
            print(f"{p['name']} {p['version']}: no licence", file=sys.stderr)
            return 1
        out += ["", RULE, f"{p['name']} {p['version']} ({p['license'] or 'see below'})", p["repository"] or "", ""]
        out += [f.read_text(encoding="utf-8", errors="replace").strip() + "\n" for f in texts(p)]
    if gate:
        out += lean()
    out += ["", RULE, "The word table", ""]
    for line in (ROOT / "crates/model/data/verbs.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        if not line.startswith("#"):
            break
        out.append(line[1:].strip())
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print("\n".join(out))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
