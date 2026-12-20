#!/usr/bin/env bash
# Install the tools that qed's checks use, as in CI (.github/workflows/ci.yml),
# on a Debian or Ubuntu machine such as the shared `aec` VM:
#   - Rust (rustup, stable) with rustfmt, clippy, and the bare-metal and
#     WebAssembly targets; wasm-tools;
#   - Lean through elan (the toolchain of lean/lean-toolchain is fetched by lake);
#   - cppcheck (MISRA C), Verilator, Yosys, z3 (4.13 or later, from the
#     release builds when the system's is older), the Arm GNU compiler;
#   - the Frama-C image for scripts/check-frama-c.sh (with Docker), or
#     nothing when frama-c is already on PATH.
# Rust and Lean go into the user's home; system packages need sudo.
# Idempotent: run it again to update.
set -euo pipefail

if command -v sudo >/dev/null && sudo -n true 2>/dev/null; then
  sudo apt-get update -q
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential pkg-config curl git ca-certificates python3 python3-pip \
    cppcheck verilator yosys z3 gcc-arm-none-eabi libnewlib-arm-none-eabi
else
  echo "no sudo: system packages (cppcheck, verilator, yosys, z3, gcc-arm-none-eabi) skipped"
fi

# z3 4.8 (Ubuntu 24.04's package) runs out of memory on the base case of
# scripts/check-formal.sh, which z3 4.13 (CI's runner) proves in a second:
# below 4.13, install a release build into ~/.local (first on PATH).
z3_release=4.15.8
z3_ok() {
  "${1:-z3}" --version 2>/dev/null |
    awk '{split($3, v, "."); exit !(v[1] > 4 || (v[1] == 4 && v[2] >= 13))}'
}
if ! z3_ok && ! z3_ok "$HOME/.local/bin/z3"; then
  z3_dir=z3-$z3_release-x64-glibc-2.39
  tmp=$(mktemp -d)
  curl -sSfL "https://github.com/Z3Prover/z3/releases/download/z3-$z3_release/$z3_dir.zip" -o "$tmp/z3.zip"
  mkdir -p "$HOME/.local/opt" "$HOME/.local/bin"
  python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$tmp/z3.zip" "$HOME/.local/opt"
  chmod +x "$HOME/.local/opt/$z3_dir/bin/z3"
  ln -sf "$HOME/.local/opt/$z3_dir/bin/z3" "$HOME/.local/bin/z3"
  rm -rf "$tmp"
  echo "z3 $z3_release installed in ~/.local/bin (put it first on PATH)"
fi

if ! command -v rustup >/dev/null && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
fi
export PATH=$HOME/.cargo/bin:$PATH
rustup update stable --no-self-update
rustup component add rustfmt clippy
rustup target add thumbv7em-none-eabihf wasm32-wasip2
command -v wasm-tools >/dev/null || cargo install --locked wasm-tools

if ! command -v elan >/dev/null && [ ! -x "$HOME/.elan/bin/elan" ]; then
  curl -sSfL https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh \
    | sh -s -- -y --default-toolchain none
fi

if ! command -v frama-c >/dev/null && command -v docker >/dev/null; then
  docker pull -q "${QED_FRAMA_C_IMAGE:-framac/frama-c:33.0}" >/dev/null
fi

# The full word table of step 37 is not installed here: it is optional and
# off by default (scripts/fetch-lexicon.sh fetches it on demand).

echo "installed: $(rustc --version); $("$HOME"/.elan/bin/elan --version 2>/dev/null || elan --version)"
