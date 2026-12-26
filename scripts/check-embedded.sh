#!/usr/bin/env bash
# Embedded: every embedded model generates
# - C11 that compiles without a warning under strict flags, passes the
#   hand-written behaviour tests, also under the address and undefined
#   behaviour sanitizers, and for which gcc's static analyzer reports nothing
#   and the MISRA C:2012 checker of cppcheck nothing beyond the accepted
#   findings (scripts/accepted-findings.tsv);
# - a no_std Rust crate that is rustfmt- and clippy::pedantic-clean, cannot
#   panic by the strict lints (lib-tools.sh), passes the
#   hand-written behaviour tests, and builds for a bare-metal Cortex-M target
#   (thumbv7em-none-eabihf, when installed).
# See docs/guide/embedded.md.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=target/debug/qed
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
flags=(-std=c11 -Wall -Wextra -Wpedantic -Wconversion -Wsign-conversion -Wshadow -Wcast-qual
       -Wstrict-prototypes -Wmissing-prototypes -Wundef -Werror)
deviations=()
for rule in $(accepted cppcheck c-embedded); do deviations+=("--suppress=$rule"); done
mapfile -t strict < <(strict_lints rust-no-std)
[ ${#strict[@]} -gt 0 ] || exit 1
# QED_MISRA_ADDON: the path of misra.py when cppcheck does not find it by name.
status=0
for model in model/domain/pump.tuml model/domain/sampler.tuml model/domain/probe.tuml \
             model/fixtures/rounds.tuml model/fixtures/basket.tuml \
             model/fixtures/pool.tuml model/fixtures/badge.tuml; do
  name=$(basename "$model" .tuml)
  out=$work/$name
  "$qed" gen embedded --model "$model" --out "$out" >/dev/null
  src=$out/c-embedded
  test=crates/cartridges/c-embedded/tests/c/${name}_test.c
  for opt in -O0 -O2; do
    gcc "${flags[@]}" $opt -I "$src" "$src/$name.c" "$test" -o "$work/$name-test"
    "$work/$name-test"
  done
  gcc "${flags[@]}" -O2 -fanalyzer -I "$src" -c "$src/$name.c" -o /dev/null
  gcc "${flags[@]}" -O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
    -I "$src" "$src/$name.c" "$test" -o "$work/$name-sanitized"
  "$work/$name-sanitized" >/dev/null
  echo "gcc -fanalyzer, address and undefined behaviour sanitizers: $model"
  if has cppcheck "MISRA C of $model"; then
    if cppcheck --addon="${QED_MISRA_ADDON:-misra}" --std=c11 --enable=style,warning,portability --quiet \
         --error-exitcode=1 "${deviations[@]}" "$src/$name.c"; then
      echo "MISRA C:2012 (cppcheck): no findings beyond the deviations: $model"
    else
      echo "FAIL: MISRA C:2012 findings: $model"; status=1
    fi
  fi
  crate=$out/rust-no-std
  mkdir -p "$crate/tests"
  cp "crates/cartridges/rust-no-std/tests/rust/$name.rs" "$crate/tests/"
  export CARGO_TARGET_DIR=$work/target
  rustfmt --edition 2024 --check "$crate/src/lib.rs"
  (cd "$crate" && cargo clippy -q --lib -- -D warnings -W clippy::pedantic "${strict[@]}" \
     && cargo clippy -q --all-targets -- -D warnings && cargo test -q >/dev/null)
  echo "no_std Rust (rustfmt, clippy pedantic and strict, behaviour tests): $model"
  if rustup target list --installed 2>/dev/null | grep -qx thumbv7em-none-eabihf; then
    (cd "$crate" && cargo build -q --release --target thumbv7em-none-eabihf)
    echo "no_std Rust builds for thumbv7em-none-eabihf: $model"
  else
    missing "thumbv7em-none-eabihf is not installed (bare-metal build of $model)"
  fi
done
exit $status
