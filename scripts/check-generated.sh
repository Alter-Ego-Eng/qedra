#!/usr/bin/env bash
# Every committed output of qed is what qed generates now, byte for byte:
# its own IR (the self-hosting fixed point) and the generated code of the
# domain models, for each profile. QED names the qed to run (the bootstrap,
# scripts/bootstrap.sh, runs it with a qed built from another stage).
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
"$qed" gen self --check
"$qed" gen local --model model/domain/shop.tuml --check
"$qed" gen cloud --model model/domain/shop.tuml --check
"$qed" gen embedded --model model/domain/pump.tuml --check
"$qed" gen embedded --model model/domain/sampler.tuml --check
"$qed" gen embedded --model model/domain/probe.tuml --check
"$qed" gen hardware --model model/domain/pump.tuml --check
"$qed" gen hardware --model model/domain/sampler.tuml --check
"$qed" gen wasm --model model/domain/pump.tuml --check
"$qed" gen wasm --model model/domain/sampler.tuml --check
"$qed" gen web --model model/fixtures/application/house-planner.tuml --check
