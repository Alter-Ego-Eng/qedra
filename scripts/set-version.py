#!/usr/bin/env python3
"""The version of qed, everywhere it is written: the workspace and the
versions its crates ask of each other, the gate, and the packages for Python
and Node.js with their lock files.

    scripts/set-version.py X.Y.Z      write it
    scripts/set-version.py --check    one version everywhere (exit 1 if not)
    scripts/set-version.py --check X.Y.Z    and it is this one
"""

import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
NUMBER = r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?"

# (file, pattern with the version as its second group)
PLACES = [
    ("Cargo.toml", rf'(?m)(^version = ")({NUMBER})(")'),
    ("Cargo.toml", rf'(path = "crates/[^"]+", version = ")({NUMBER})(")'),
    ("bindings/python/Cargo.toml", rf'(?m)(^version = ")({NUMBER})(")'),
    ("bindings/node/native/Cargo.toml", rf'(?m)(^version = ")({NUMBER})(")'),
    ("components/ifc/python/Cargo.toml", rf'(?m)(^version = ")({NUMBER})(")'),
    ("docs/install.md", rf"(qedra-)({NUMBER})(-x86_64)"),
    ("bindings/node/package.json", rf'(?m)(^  "version": ")({NUMBER})(")'),
    ("bindings/node/package-lock.json", rf'(\A\{{\n  "name": "[^"]+",\n  "version": ")({NUMBER})(")'),
    ("bindings/node/package-lock.json", rf'(\n    "": \{{\n      "name": "[^"]+",\n      "version": ")({NUMBER})(")'),
    ("lean/Main.lean", rf'(def version : String := ")({NUMBER})(")'),
]
# The packages of the repository in a lock file: those with no source.
LOCKS = [
    "Cargo.lock",
    "bindings/python/Cargo.lock",
    "bindings/node/native/Cargo.lock",
    "components/ifc/python/Cargo.lock",
]
LOCKED = rf'(\[\[package\]\]\nname = "(?:qedra|tuml)[^"]*"\nversion = ")({NUMBER})("\n(?!source))'


def main(args):
    check = args[:1] == ["--check"]
    wanted = args[1:] if check else args
    if len(wanted) > 1 or (not check and not wanted) or not all(re.fullmatch(NUMBER, w) for w in wanted):
        print(__doc__, file=sys.stderr)
        return 2
    seen = {}
    for name, pattern in PLACES + [(lock, LOCKED) for lock in LOCKS]:
        path = ROOT / name
        text = path.read_text(encoding="utf-8")
        found = [m.group(2) for m in re.finditer(pattern, text)]
        if not found:
            print(f"{name}: no version where one is expected: {pattern}", file=sys.stderr)
            return 1
        if check:
            for version in found:
                seen.setdefault(version, set()).add(name)
        else:
            path.write_text(re.sub(pattern, rf"\g<1>{wanted[0]}\g<3>", text), encoding="utf-8")
    if check and (len(seen) > 1 or (wanted and set(seen) != set(wanted))):
        print(json.dumps({v: sorted(files) for v, files in sorted(seen.items())}, indent=2), file=sys.stderr)
        print(f"versions differ{' from ' + wanted[0] if wanted else ''}: scripts/set-version.py X.Y.Z", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
