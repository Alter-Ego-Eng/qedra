#!/usr/bin/env bash
# The proofs of the Lean gate are those the catalogue of rules claims
# (`model/self/diagnostics.tuml`, `Proof: …`): each rule has its theorem, of
# the form claimed, about nothing opaque; every theorem rests on Lean's three
# standard axioms (no `sorry`, no `native_decide`).
#
# Then the theorem of every rule and those about the gate as a whole are
# exported with all they rest on, Lean's core library included, and checked
# from nothing by two kernels: Lean's own (`leanchecker`) and nanoda, a
# checker written apart in Rust. All three tools come with the Lean toolchain.
set -euo pipefail
cd "$(dirname "$0")/../lean"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

PROVED=$work/names lake env lean ../scripts/gate-proofs.lean

tools=$(lake env printenv LEAN_SYSROOT)/bin
# shellcheck disable=SC2046
lake env "$tools/leanexport" Qed -- $(cat "$work/names") >"$work/export"
lake env "$tools/leanchecker" --from-export "$work/export"
cat >"$work/nanoda.json" <<JSON
{"export_file_path": "$work/export", "num_threads": 4, "nat_extension": true,
 "string_extension": true, "unpermitted_axiom_hard_error": true,
 "permitted_axioms": ["propext", "Classical.choice", "Quot.sound"]}
JSON
"$tools/nanoda_bin" "$work/nanoda.json"
echo "nanoda accepts the $(wc -l <"$work/names") theorems too"
