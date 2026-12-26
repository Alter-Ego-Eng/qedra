#!/usr/bin/env bash
# MCP servers: the Python server generated for the Calculator fixture
# (model/fixtures/calculator.tuml, profile `mcp`) is regenerated and compared
# with the committed one, then imported with a made-up library and wrapper
# (crates/cartridges/python-mcp/tests/python/): it must list its tools, every
# number with a range and every parameter with a description, refuse
# arguments outside the contract, and call the library within it.
# The contract, the routing table and the tool sets are checked with plain
# python3 first (check_contract.py: they do not import the SDK). The server
# needs the `mcp` package (`pip install 'mcp>=1.10,<2'`); without it the
# import is skipped, with a message, unless QED_REQUIRE_TOOLS=1.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=${QED:-target/debug/qed}
"$qed" gen mcp --model model/fixtures/calculator.tuml --check
export PYTHONPATH="$PWD/generated/mcp/calculator/python-mcp:$PWD/crates/cartridges/python-mcp/tests/python"
export PYTHONDONTWRITEBYTECODE=1
python3 crates/cartridges/python-mcp/tests/python/check_contract.py
scripts/check-python-package.sh generated/mcp/calculator/python-mcp --ignore-missing-imports
# Personal data (model/fixtures/register.tuml): generated aside, not committed.
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
"$qed" gen --profile-file model/fixtures/register.mcp.toml \
  --model model/fixtures/register.tuml --out "$work/register" >/dev/null
scripts/check-python-package.sh "$work/register/python-mcp" --ignore-missing-imports
if ! python3 -c 'import mcp' 2>/dev/null; then
  missing "python3 has no mcp package (pip install 'mcp>=1.10,<2')"
  exit 0
fi
python3 crates/cartridges/python-mcp/tests/python/check_server.py
PYTHONPATH="$work/register/python-mcp:$PYTHONPATH" \
  python3 crates/cartridges/python-mcp/tests/python/check_register.py
