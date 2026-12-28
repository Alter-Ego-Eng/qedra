#!/usr/bin/env bash
# Build the wheel of `qedra-ifc` for this platform into dist, with the notices of what it
# holds compiled. Needs maturin; extra arguments go to `maturin build`.
set -euo pipefail
cd "$(dirname "$0")"
root=../../..
cp "$root/LICENSE" .
python3 "$root/scripts/notices.py" Cargo.toml --without-gate >THIRD-PARTY-NOTICES.txt
rm -rf dist
maturin build --release --out dist "$@"
