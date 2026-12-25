#!/usr/bin/env bash
# The tools the Rust tests call are here, with their versions. A test whose
# tool is missing skips and passes; CI runs this script before the tests, so
# there none can. Arguments: other tools to ask for.
set -euo pipefail
status=0
for tool in gcc python3 rustc rustfmt ruff "$@"; do
  if command -v "$tool" >/dev/null; then
    echo "$tool: $("$tool" --version 2>&1 | head -1)"
  else
    echo "FAIL: $tool is not installed" >&2
    status=1
  fi
done
exit $status
