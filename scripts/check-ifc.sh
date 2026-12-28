#!/usr/bin/env bash
# IFC, the package beside qed (components/ifc): its parts pass qed's gates, its test files
# are what their script writes, and nothing of qed depends on it. With `python`, its
# Python package too; with `outside`, its edits judged by IfcOpenShell, on the test files
# and on published ones (fetched by commit and digest into $SAMPLES, never committed);
# MOST says how many things of each kind are edited in each file, LARGE=1 takes the largest file
# too, which adds a quarter of an hour.
# Needs qed and qed-check (QED, QED_CHECK).
set -euo pipefail
cd "$(dirname "$0")/.."
qed=$(realpath "${QED:-target/debug/qed}")
QED_CHECK=$(realpath "${QED_CHECK:-lean/.lake/build/bin/qed-check}")
export QED_CHECK
ifc=components/ifc
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for p in qedra qedra-core qedra-records tuml; do
  if cargo tree -q -p "$p" -e normal --prefix none | grep "^qedra-ifc "; then
    echo "$p depends on qedra-ifc" >&2; exit 1
  fi
done
"$qed" fmt --check --canonical $ifc/metamodels/*.tuml
for m in $ifc/metamodels/*.tuml; do "$qed" check "$m" >/dev/null; done
python3 $ifc/tests/make.py --check

cargo build -q --release -p qedra-ifc
program=$(realpath "${CARGO_TARGET_DIR:-target}/release/qedra-ifc")
building=$ifc/metamodels/building.tuml
flats=$ifc/tests/files
for v in IFC2X3 IFC4 IFC4X3; do
  g=$work/$v.print.ebnf
  "$program" grammar $v >"$g"
  "$qed" grammar "$g" --check --metamodel $building
done
# qed's own command reads and edits such a file too, by the same parts.
"$qed" read $flats/flat-4.ifc --grammar "$work/IFC4.print.ebnf" --metamodel $building --record '#14' >"$work/project.json"
grep -q '"Project"' "$work/project.json"
echo '{}' >"$work/none.json"
"$qed" edit $flats/flat-4.ifc --grammar "$work/IFC4.print.ebnf" --metamodel $building --edits "$work/none.json" --out "$work/same.ifc"
cmp $flats/flat-4.ifc "$work/same.ifc"
echo "ok: the parts of $ifc pass the gates"

for what in "$@"; do
  python3 -m venv "$work/venv"
  bin=$work/venv/bin
  case $what in
  python)
    "$bin/pip" install --quiet "maturin==1.9.6" "pytest==8.4.2" "ruff==0.14.10" "mypy==1.19.1"
    "$bin/ruff" check $ifc/python $ifc/tests
    "$bin/mypy" --strict $ifc/python/python
    (cd $ifc/python && "$bin/maturin" build --quiet --release --locked --out "$work/dist")
    "$bin/pip" install --quiet "$work"/dist/*.whl
    "$bin/python" -I -m pytest -q -p no:cacheprovider $ifc/python/tests
    ;;
  outside)
    "$bin/pip" install --quiet "ifcopenshell==0.9.0.post1" "numpy==2.5.5" "pytest==8.4.2"
    samples=${SAMPLES:-$work/samples}
    mkdir -p "$samples"
    files=()
    while read -r name sum url; do
      [ "$name" != clinic.ifc ] || [ "${LARGE:-0}" = 1 ] || continue
      [ -e "$samples/$name" ] || curl -sSfL --retry 5 --retry-all-errors -o "$samples/$name" "$url"
      echo "$sum  $samples/$name" | sha256sum --check --quiet
      files+=("$samples/$name")
    done < <(grep -v '^#' $ifc/tests/samples.txt)
    "$bin/python" -I $ifc/tests/judge.py "$program" $flats/*.ifc --most 8
    "$bin/python" -I $ifc/tests/judge.py "$program" "${files[@]}" --most "${MOST:-2}"
    ;;
  *) echo "check-ifc.sh [python] [outside]" >&2; exit 2 ;;
  esac
done
