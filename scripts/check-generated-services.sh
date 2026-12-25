#!/usr/bin/env bash
# Every model qed ships generates a service that compiles and passes clippy,
# for every deployment profile. Heavy: run it in CI or on aec, not locally.
# Usage: scripts/check-generated-services.sh [QED]
set -euo pipefail
cd "$(dirname "$0")/.."
qed=$(realpath "${1:-target/debug/qed}")
work=$(mktemp -d)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$work/target}
status=0
for model in model/domain/shop.tuml model/fixtures/described.tuml \
             model/fixtures/shop-refunds.tuml model/fixtures/parts.tuml \
             model/domain/pump.tuml model/domain/sampler.tuml \
             model/fixtures/dial.tuml model/fixtures/rounds.tuml \
             model/fixtures/basket.tuml model/fixtures/pool.tuml \
             model/fixtures/bom.tuml model/fixtures/deliveries.tuml \
             model/fixtures/optional-ends.tuml model/domain/house.tuml \
             model/fixtures/site.tuml; do
  for profile in local cloud; do
    out=$work/$(basename "$model" .tuml)-$profile
    "$qed" gen "$profile" --model "$model" --out "$out" >/dev/null
    if (cd "$out/rust-axum" && cargo clippy -q --all-targets -- -D warnings); then
      echo "compiles, clippy-clean: $model ($profile)"
    else
      echo "FAIL: $model ($profile)"; status=1
    fi
  done
done
rm -rf "$work"
exit $status
