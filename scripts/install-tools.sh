#!/usr/bin/env bash
# Install the tools that qed's checks use, as in CI (.github/workflows/ci.yml),
# on a Debian or Ubuntu machine such as the shared `aec` VM:
#   - Rust (rustup, stable) with rustfmt, clippy, and the bare-metal and
#     WebAssembly targets; wasm-tools;
#   - Lean through elan (the toolchain of lean/lean-toolchain is fetched by lake);
#   - cppcheck (MISRA C), Verilator, Yosys, the Arm GNU compiler; z3, a
#     pinned release build (scripts/install-z3.sh), never Ubuntu's package;
#   - CBMC, a pinned release (scripts/install-cbmc.sh);
#   - the Frama-C image for scripts/check-frama-c.sh (with Docker), or
#     nothing when frama-c is already on PATH.
# Rust and Lean go into the user's home; system packages need sudo.
# Idempotent: run it again to update.
set -euo pipefail

if command -v sudo >/dev/null && sudo -n true 2>/dev/null; then
  sudo apt-get update -q
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential pkg-config curl git ca-certificates python3 python3-pip \
    cppcheck verilator yosys gcc-arm-none-eabi libnewlib-arm-none-eabi
else
  echo "no sudo: system packages (cppcheck, verilator, yosys, gcc-arm-none-eabi) skipped"
fi

# z3: a pinned release build, never Ubuntu's package (scripts/install-z3.sh).
"$(dirname "$0")/install-z3.sh"

# CBMC, for scripts/check-agreement.sh: a pinned release (BSD licence).
"$(dirname "$0")/install-cbmc.sh"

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
