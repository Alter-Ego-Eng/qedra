#!/usr/bin/env bash
# WebAssembly components: every wasm model generates a component that is
# rustfmt- and clippy::pedantic-clean, builds for wasm32-wasip2, imports
# nothing (not even WASI), and behaves as modelled when a wasmtime host
# drives it through the generated WIT interface. With wasm-tools installed,
# the component is also validated, its world must import nothing, and the
# interface it exports must be exactly the generated one.
# Heavy (it compiles wasmtime): run in CI or on aec. QED_SKIP_WASM_HOST=1
# skips the wasmtime host (a light local run).
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=target/debug/qed
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export CARGO_TARGET_DIR=$(realpath -m "${QED_WASM_TARGET_DIR:-$work/target}")
for model in model/domain/pump.tuml model/domain/sampler.tuml; do
  name=$(basename "$model" .tuml)
  "$qed" gen wasm --model "$model" --out "$work/$name" >/dev/null
  crate=$work/$name/wasm-component
  rustfmt --edition 2024 --check "$crate/src/lib.rs"
  (cd "$crate" && cargo clippy -q --target wasm32-wasip2 -- -D warnings -W clippy::pedantic \
     && cargo build -q --release --target wasm32-wasip2)
  wasm=$CARGO_TARGET_DIR/wasm32-wasip2/release/${name}_component.wasm
  echo "component (rustfmt, clippy pedantic, wasm32-wasip2): $model: $(wc -c <"$wasm") bytes"
  if has wasm-tools "interface of $model"; then
    wasm-tools validate "$wasm"
    wasm-tools component wit "$wasm" >"$work/built.wit"
    if grep -qE '^\s*import ' "$work/built.wit"; then
      echo "FAIL: the component imports something:"; grep -E '^\s*import ' "$work/built.wit"; exit 1
    fi
    wasm-tools component wit "$crate/wit" >"$work/generated.wit"
    diff <(python3 -I scripts/wit-interface.py model <"$work/built.wit") \
         <(python3 -I scripts/wit-interface.py model <"$work/generated.wit")
    echo "wasm-tools: valid, imports nothing, exports exactly the generated interface: $model"
  fi
  # The host runs the scenario of each model (the sampler's uses its query).
  if [ "${QED_SKIP_WASM_HOST:-0}" != 1 ]; then
    (cd crates/cartridges/wasm-component/tests/host && cargo run -q --release -- "$wasm")
  fi
done
