#!/usr/bin/env bash
# Firestore stores: the Python store generated for the Observatory fixture
# (model/fixtures/observatory.tuml, profile `firestore`) is regenerated and
# compared with the committed one; its plain-Python parts (checks of writes,
# paths, roles, tenants) are checked with python3 alone
# (crates/cartridges/python-firestore/tests/python/check_pure.py).
#
# The conformance suite (test_emulator.py) runs only against the Firestore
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
export PYTHONPATH="$PWD/generated/firestore/observatory/python-firestore:$PWD/crates/cartridges/python-firestore/tests/python"
export PYTHONDONTWRITEBYTECODE=1
python3 crates/cartridges/python-firestore/tests/python/check_pure.py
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
python3 -m unittest -v test_emulator
