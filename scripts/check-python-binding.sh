#!/usr/bin/env bash
# The Python binding (step 60b): build the wheel, install it in an
# environment of its own, and check it: the shared cases byte for byte
# against the command, what programs rely on, the guide's examples, mypy
# --strict and ruff on the package as generated, bindings rustfmt- and
# clippy-clean. Needs the Lean gate and target/debug/qed. Heavy: CI or aec.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)
exe=
case "$(uname -s)" in Linux | Darwin) ;; *) exe=.exe root=$(cygpath -m "$root") ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
python3 -m venv "$work/venv"
export PATH="$work/venv/bin:$work/venv/Scripts:$PATH" # Scripts: on Windows
pip install --quiet --disable-pip-version-check -r bindings/python/requirements-dev.txt
# WHEEL_ARGS: more arguments for maturin (.github/workflows/packages.yml).
# shellcheck disable=SC2086
bindings/python/build.sh --locked ${WHEEL_ARGS:-}
wheel=$(ls bindings/python/dist/*.whl)
echo "wheel: $(basename "$wheel"), $(stat -c %s "$wheel" 2>/dev/null || stat -f %z "$wheel") bytes"
pip install --quiet --disable-pip-version-check "$wheel"
installed=$(python -c 'import pathlib, qedra; print(pathlib.Path(qedra.__file__).parent)')
echo "installed: $(du -sk "$installed" | cut -f1) KiB"
# From elsewhere, so that the installed package is the one tested.
cd "$work"
QED=${QED:-$root/target/debug/qed$exe} python -m pytest -q -p no:cacheprovider "$root/bindings/python/tests"
echo "tests: $wheel"
cd "$root/bindings/python"
mypy --strict --cache-dir=/dev/null python/qedra tests
ruff check --no-cache python tests
ruff format --no-cache --check python tests
cargo fmt --check
cargo clippy --quiet --locked --release --features pyo3/extension-module -- -D warnings
echo "mypy --strict, ruff, rustfmt, clippy: bindings/python"
