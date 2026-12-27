#!/usr/bin/env bash
# The types of the contract, from contract/scene.tuml into generated/scene.
# Arguments go to qed: --check compares with what is committed.
set -euo pipefail
cd "$(dirname "$0")/../../.."
"${QED:-target/debug/qed}" gen --profile-file components/scene/contract/types.toml \
  --model components/scene/contract/scene.tuml --out generated/scene "$@"
