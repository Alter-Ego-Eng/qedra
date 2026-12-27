#!/usr/bin/env bash
# Build the wheel of `qedra` into bindings/python/dist: the generated modules
# (generated/self/python) and the Lean gate go into the package, then maturin
# compiles the binding. Needs the gate (cd lean && lake build qed-check, or
# QED_CHECK) and maturin. Extra arguments go to `maturin build`.
set -euo pipefail
cd "$(dirname "$0")"
root=../..
gate=${QED_CHECK:-$root/lean/.lake/build/bin/qed-check}
[ -x "$gate" ] || { echo "build.sh: no gate at $gate: build it first (cd lean && lake build qed-check)" >&2; exit 2; }
package=python/qedra
generated=$root/generated/self/python
cp "$generated/_errors.py" "$generated/_core.pyi" "$package/"
rm -rf "$package/library_types" "$package/qed_types"
cp -r "$generated/library_types" "$generated/qed_types" "$package/"
find "$package" -name __pycache__ -prune -exec rm -rf {} +
mkdir -p "$package/bin"
case "$gate" in *.exe) name=qed-check.exe ;; *) name=qed-check ;; esac
cp "$gate" "$package/bin/$name"
chmod 755 "$package/bin/$name"
# Symbols of the gate, which only a debugger reads.
if command -v strip >/dev/null; then strip "$package/bin/$name"; fi
cp "$root/LICENSE" .
python3 "$root/scripts/notices.py" Cargo.toml > THIRD-PARTY-NOTICES.txt
rm -rf dist
maturin build --release --out dist "$@"
