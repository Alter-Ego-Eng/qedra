#!/usr/bin/env bash
# Firestore stores: the Python stores generated for the Observatory fixture
# (model/fixtures/observatory.tuml, profile `firestore`) and the Workspaces
# fixture (model/fixtures/workspaces.tuml, its own profile file: queries
# merged from several) are regenerated and compared with the committed ones; its plain-Python parts (checks of writes,
# paths, roles, tenants) are checked with python3 alone
# (crates/cartridges/python-firestore/tests/python/check_pure.py), and the
# package with ruff when it is installed.
#
# The conformance suites (test_emulator.py, test_workspaces.py) run only against the Firestore
# emulator: set FIRESTORE_EMULATOR_HOST to a running emulator (host:port), on
# CI or a remote machine, with `google-cloud-firestore` installed
# (pip install 'google-cloud-firestore>=2.16,<3'). Without the variable it is
# skipped, with a message, unless QED_REQUIRE_EMULATOR=1. It never reaches
# production: a `demo-` project and anonymous credentials. This script starts
# no emulator and installs nothing.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
"$qed" gen firestore --model model/fixtures/observatory.tuml --check
"$qed" gen --profile-file model/fixtures/workspaces.firestore.toml \
  --model model/fixtures/workspaces.tuml --check
export PYTHONPATH="$PWD/generated/firestore/observatory/python-firestore:$PWD/generated/firestore/workspaces/python-firestore:$PWD/crates/cartridges/python-firestore/tests/python"
export PYTHONDONTWRITEBYTECODE=1
python3 crates/cartridges/python-firestore/tests/python/check_pure.py
# Lint-clean and in `ruff format` layout as generated (no formatter runs at
# generation time): checked when ruff is installed, never installed here.
# Magic trailing commas are ignored, so the layout is ruff's own.
if command -v ruff >/dev/null; then
  for store in observatory workspaces; do (
    cd generated/firestore/$store/python-firestore
    # With the generated pyproject (the context module is first party):
    # ruff's default rules and the common extra sets a project enables.
    ruff check --no-cache --target-version py310 \
      --extend-select E,W,I,N,UP,B,SIM,C4,PIE,RET .
    ruff format --isolated --no-cache --check \
      --config "format.skip-magic-trailing-comma=true" .
  ) done
else
  echo "skipped: ruff is not installed (the lint and layout checks)"
fi
if [ -z "${FIRESTORE_EMULATOR_HOST:-}" ]; then
  if [ "${QED_REQUIRE_EMULATOR:-0}" = 1 ]; then
    echo "FAIL: FIRESTORE_EMULATOR_HOST is not set" >&2; exit 1
  fi
  echo "skipped: the emulator suite (set FIRESTORE_EMULATOR_HOST to a running Firestore emulator)"
  exit 0
fi
if ! python3 -c 'import google.cloud.firestore' 2>/dev/null; then
  echo "FAIL: python3 has no google-cloud-firestore (pip install 'google-cloud-firestore>=2.16,<3')" >&2
  exit 1
fi
cd crates/cartridges/python-firestore/tests/python
python3 -m unittest -v test_emulator test_workspaces
