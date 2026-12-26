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
             model/fixtures/site.tuml model/fixtures/bookings.tuml \
             model/fixtures/patients.tuml model/fixtures/contacts.tuml \
             model/fixtures/handlers.tuml; do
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
    # Hand-written tests of a module, run inside the service.
    case "$model $profile" in
      "model/domain/shop.tuml cloud") module=auth; tests=auth_oidc ;;
      "model/fixtures/bookings.tuml local") module=date; tests=date ;;
      *) continue ;;
    esac
    cat "crates/cartridges/rust-axum/tests/rust/$tests.rs" >> "$out/rust-axum/src/$module.rs"
    if (cd "$out/rust-axum" && cargo test -q "$module::tests"); then
      echo "tested in the service ($tests): $model ($profile)"
    else
      echo "FAIL: $tests, $model ($profile)"; status=1
    fi
  done
done
rm -rf "$work"
exit $status
