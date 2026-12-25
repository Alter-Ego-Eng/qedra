#!/usr/bin/env bash
# Every model qed ships generates a service that compiles and passes clippy,
# with the lints that leave it no way to panic (strict_lints, lib-tools.sh),
# for every deployment profile. Heavy: run it in CI or on aec, not locally.
# Usage: scripts/check-generated-services.sh [QED]
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
mapfile -t strict < <(strict_lints rust-axum)
[ ${#strict[@]} -gt 0 ] || exit 1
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
    cp "$out/rust-axum/versions.lock" "$out/rust-axum/Cargo.lock"
    if (cd "$out/rust-axum" && cargo clippy -q --all-targets -- -D warnings "${strict[@]}"); then
      echo "compiles, clippy-clean: $model ($profile)"
    else
      echo "FAIL: $model ($profile)"; status=1
    fi
    # Nothing but the versions qed ships, which are audited.
    if ! scripts/service-versions.sh covers "$out/rust-axum/Cargo.lock"; then
      echo "FAIL: versions, $model ($profile)"; status=1
    fi
    if [ "$model $profile" = "model/domain/shop.tuml cloud" ]; then
      cat crates/cartridges/rust-axum/tests/rust/auth_oidc.rs >> "$out/rust-axum/src/auth.rs"
      if (cd "$out/rust-axum" && cargo test -q tests::); then
        echo "tokens are checked: $model ($profile)"
      else
        echo "FAIL: tokens, $model ($profile)"; status=1
      fi
    fi
  done
done
rm -rf "$work"
exit $status
