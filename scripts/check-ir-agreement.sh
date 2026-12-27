#!/usr/bin/env bash
# Rust and Lean must decode and re-encode every IR fixture to identical bytes:
# domain models (*.ir.json), platform models (*.psm.json) and target models
# (*.target.json, and every model/targets/*.tuml parsed to JSON), bounded
# views (*.view.json) and the words of the language (`qed language`).
set -euo pipefail
cd "$(dirname "$0")/.."
qed=target/debug/qed
check=lean/.lake/build/bin/qed-check
status=0
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for t in model/targets/*.tuml; do
  "$qed" parse "$t" >"$work/$(basename "$t" .tuml).target.json"
done
for target in c rust systemverilog; do
  "$qed" view model/domain/pump.tuml --target "$target" >"$work/pump.$target.view.json"
done
"$qed" language >"$work/tuml.language.json"
for f in model/fixtures/*.ir.json model/fixtures/gate/*.ir.json \
         model/fixtures/*.psm.json model/fixtures/platform/*.psm.json \
         model/fixtures/targets/*.target.json "$work"/*.target.json "$work"/*.view.json \
         model/fixtures/language/*.language.json \
         "$work"/*.language.json; do
  case $f in
    *.view.json) mode=--view-roundtrip ;;
    *.language.json) mode=--language-roundtrip ;;
    *.psm.json) mode=--platform-roundtrip ;;
    *.target.json) mode=--target-roundtrip ;;
    *) mode=--roundtrip ;;
  esac
  if diff <("$qed" ir compact "$f") <("$check" $mode "$f") >/dev/null; then
    echo "agree: $f"
  else
    echo "DISAGREE: $f"; status=1
  fi
done
# The gate expands derived values and calls itself: it must read the model
# the generators read (`qed ir expand`). Broken fixtures are refused before
# expansion (out of order derived values or calls), so they are left out.
for f in model/fixtures/*.ir.json model/fixtures/gate/*.ir.json; do
  case $f in */broken-*) continue ;; esac
  if diff <("$qed" ir expand "$f") <("$check" --expand "$f") >/dev/null; then
    echo "expansions agree: $f"
  else
    echo "EXPANSIONS DISAGREE: $f"; status=1
  fi
done
# And nested machines, which each makes flat by itself (step 42a): the
# gate's flat machine, which its proof is about, is the generators'.
for f in model/pssm/*.tuml; do
  "$qed" parse "$f" >"$work/nested.ir.json"
  if diff <("$qed" ir expand "$work/nested.ir.json") <("$check" --expand "$work/nested.ir.json") >/dev/null; then
    echo "expansions agree: $f"
  else
    echo "EXPANSIONS DISAGREE: $f"; status=1
  fi
done
exit $status
