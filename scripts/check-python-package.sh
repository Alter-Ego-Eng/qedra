#!/usr/bin/env bash
# Static checks of a generated Python package, as generated (nothing formats
# or fixes it): ruff's rules with its security (S) and bug (B) sets and its
# layout, mypy in strict mode, bandit. No finding is accepted: one is fixed
# in the cartridge.
# --no-style leaves out the layout and the rules of style: for a package whose
# cartridge does not lay out its lines yet (python-mcp).
# Usage: check-python-package.sh [--no-style] DIR [mypy options...]
set -euo pipefail
. "$(dirname "$0")/lib-tools.sh"
style=1
if [ "$1" = --no-style ]; then style=0; shift; fi
dir=$1; shift
cd "$dir"
name=$(basename "$(dirname "$PWD")")/$(basename "$PWD")
if [ $style = 0 ]; then
  if has ruff "rules of $name"; then
    ruff check --quiet --no-cache --target-version py310 --select E4,E7,E9,F,B,S .
    echo "ruff (correctness, security): $name"
  fi
elif has ruff "rules and layout of $name"; then
  # With the generated pyproject (the context module is first party). Magic
  # trailing commas are ignored, so the layout is ruff's own.
  ruff check --quiet --no-cache --target-version py310 \
    --extend-select E,W,I,N,UP,B,S,SIM,C4,PIE,RET,RUF .
  ruff format --quiet --isolated --no-cache --check \
    --config "format.skip-magic-trailing-comma=true" .
  echo "ruff (rules, security, layout): $name"
fi
packages=()
for init in */__init__.py; do packages+=("$(dirname "$init")"); done
if has mypy "types of $name"; then
  mypy --strict --cache-dir=/dev/null --no-error-summary "$@" "${packages[@]}"
  echo "mypy --strict: $name"
fi
if has bandit "bandit on $name"; then
  bandit --quiet --recursive "${packages[@]}"
  echo "bandit: $name"
fi
