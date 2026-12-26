#!/usr/bin/env bash
# Types generated in Python (docs/guide/types.md): the types of the Contacts
# fixture (profile `types`) are those committed; they and those of a model that
# holds one of everything are clean under ruff, mypy and bandit as generated;
# mypy reports each wrong use of them and no right one; an object refuses what
# the model refuses and prints no personal data, and reads the cases of JSON it
# shares with TypeScript (cases.json); pydantic reads them as they are, when it
# is installed. Then qed's own types (generated/self/python): the
# same checks, and every IR JSON of the repository read and written again, byte
# for byte. Needs python3 with `annotated-types`; without it nothing is
# imported, with a message, unless QED_REQUIRE_TOOLS=1.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=${QED:-target/debug/qed}
tests=$PWD/crates/cartridges/python-types/tests
contacts=$PWD/generated/types/contacts/python-types
own=$PWD/generated/self/python
"$qed" gen types --model model/fixtures/contacts.tuml --check
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
"$qed" gen types --model "$tests/parcels.tuml" --out "$work/parcels" >/dev/null
parcels=$work/parcels/python-types
if ! python3 -c 'import annotated_types' 2>/dev/null; then
  missing "python3 has no annotated-types package (pip install annotated-types)"
  exit 0
fi
export PYTHONDONTWRITEBYTECODE=1
export PYTHONPATH="$contacts:$parcels:$own"
export MYPYPATH="$contacts:$parcels:$own"
for package in "$contacts" "$parcels" "$own"; do
  MYPYPATH= scripts/check-python-package.sh "$package"
done
if has mypy "uses of the types"; then
  python3 "$tests/python/check_uses.py"
fi
python3 "$tests/python/check_values.py"
python3 "$tests/python/check_ir.py" "$PWD" "$qed"
python3 "$tests/python/check_cases.py"
