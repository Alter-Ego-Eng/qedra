#!/usr/bin/env bash
# Types generated in TypeScript (docs/guide/types.md): the types of the
# Contacts fixture (profile `types`) are those committed; they, those of a
# model that holds one of everything, qed's own (generated/self/typescript) and
# those of every model of the repository compile under the strictest options, with the newest compiler and the oldest
# that is served, and are laid out as prettier does; the compiler reports each
# wrong use of them and no right one; an object refuses what the model refuses
# and shows no personal data; JSON is read, written and refused as Python's
# types do (cases.json); and every IR JSON of the repository is read and
# written again, byte for byte. Needs node 22.18 or later with npm, which
# installs the compilers from the lockfile; without them nothing is checked
# but the committed files, with a message, unless QED_REQUIRE_TOOLS=1.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=$(realpath "${QED:-target/debug/qed}")
tests=$PWD/crates/cartridges/typescript-types/tests/typescript
shared=$PWD/crates/cartridges/python-types/tests
"$qed" gen types --model model/fixtures/contacts.tuml --check
has node "types in TypeScript" && has npm "types in TypeScript" || exit 0
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cp "$tests"/*.ts "$tests"/*.json "$work"
cp -r generated/self/typescript/*-types "$work"
"$qed" gen types --model "$shared/parcels.tuml" --out "$work/parcels" >/dev/null
(cd "$work" && npm ci --ignore-scripts --no-audit --no-fund --silent)
cp -r generated/types/contacts/typescript-types "$work/node_modules/contacts-types"
mv "$work/parcels/typescript-types" "$work/node_modules/parcels-types"
root=$PWD
cd "$work"
tsc=node_modules/typescript/bin/tsc
oldest=node_modules/typescript-oldest/bin/tsc
for package in contacts-types parcels-types; do
  node "$oldest" -p "node_modules/$package" --noEmit
  node "$tsc" -p "node_modules/$package"
  echo "tsc: $package"
done
# Every model of the repository gives types that compile, or a refusal that
# says why; and what is generated is laid out as prettier lays it out.
mkdir layout
for model in "$root"/model/{domain,fixtures}/*.tuml "$shared/parcels.tuml" \
  "$tests/../hostile.tuml"; do
  name=$(basename "$model" .tuml)
  if (cd "$root" && "$qed" gen types --model "$model" --out "$work/one") >out 2>&1; then
    mv one/typescript-types "layout/$name"
  elif ! grep -qE 'does not protect|make it abstract|without kinds' out; then
    cat out; exit 1
  fi
  rm -rf one
done
echo "$(ls layout | wc -l) models give types"
[ "$(ls layout | wc -l)" -gt 25 ]
cat >layout/tsconfig.json <<<'{ "extends": "../tsconfig.json", "include": ["*/src/*.ts"] }'
node "$tsc" -p layout
node check_load.ts layout
cp -r qed-types library-types layout
node node_modules/prettier/bin/prettier.cjs --no-config --check layout
node check_uses.ts "$tsc"
node check_uses.ts "$oldest"
node check_values.ts
node check_cases.ts "$shared/cases.json"
node check_ir.ts "$root" "$qed"
