#!/usr/bin/env bash
# End to end: values marked as secret or personal data (step 58c). Generate
# the service of model/fixtures/patients.tuml for the `local` profile, start
# it with Docker Compose, and check on PostgreSQL that a secret is stored as a
# hash and never given back, that wrong guesses are counted and stop, sent
# together too, that no marked value reaches the log, and that a request has a
# limit of size and time. Needs Docker with
# the compose plugin, and Python 3.
# Usage: scripts/e2e-secrets.sh [QED]
set -euo pipefail
cd "$(dirname "$0")/.."
qed=$(realpath "${1:-target/debug/qed}")
work=$(mktemp -d)
"$qed" gen local --model model/fixtures/patients.tuml --out "$work" >/dev/null
dir=$work/deploy-compose
compose=(docker compose -f "$dir/compose.yaml")
cleanup() {
  status=$?
  if [ $status -ne 0 ]; then "${compose[@]}" logs --no-color --tail 80 || true; fi
  "${compose[@]}" down -v --remove-orphans >/dev/null 2>&1 || true
  rm -rf "$work"
  exit $status
}
trap cleanup EXIT
sh "$dir/secrets.sh"
"${compose[@]}" up -d --build
python3 scripts/e2e_secrets.py "$dir/secrets/api-token" "${compose[*]}"
echo "e2e secrets: all checks passed"
