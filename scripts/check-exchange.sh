#!/usr/bin/env bash
# The example of a cartridge written in qed and kept outside it
# (examples/exchange), used as an outside project would: from its own
# directory, with qed and its gate by their paths. Its committed files are
# what qed gives, byte for byte. QED_BLESS=1 writes them instead.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=$(realpath "${QED:-target/debug/qed}")
QED_CHECK=$(realpath "${QED_CHECK:-lean/.lake/build/bin/qed-check}")
export QED_CHECK
# The package that reads and edits data files stands on qed's models and
# grammars; nothing of qed but the command and the bindings asks for it.
for p in qedra-core qedra-codegen qedra-mda qedra-transform tuml; do
  if cargo tree -q -p $p -e normal --prefix none | grep "^qedra-records "; then
    echo "$p depends on qedra-records" >&2; exit 1
  fi
done
if cargo tree -q -p qedra-records -e normal --prefix none | grep "^qedra-" | grep -v "^qedra-records "; then
  echo "qedra-records depends on more of qed than its models" >&2; exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# A copy, away from qed's repository: nothing of it may be needed.
cp -r examples/exchange "$work/project"
cd "$work/project"
format=(--grammar grammars/catalogue.print.ebnf --metamodel metamodels/catalogue.tuml)
same() { # COMMITTED MADE
  if [ "${QED_BLESS:-0}" = 1 ]; then cp "$2" "$OLDPWD/examples/exchange/$1"; else diff -u "$1" "$2"; fi
}
"$qed" fmt --check --canonical metamodels/*.tuml models/*.tuml transformations/*.tuml
for f in metamodels/*.tuml models/*.tuml; do "$qed" check "$f" >/dev/null; done
"$qed" grammar grammars/catalogue.print.ebnf --check --metamodel metamodels/catalogue.tuml
"$qed" cartridge-test --profile-file exchange.toml --model models/market.tuml | tee "$work/test"
! grep -q "warning" "$work/test" || { echo "a part of the example is not used" >&2; exit 1; }
"$qed" check models/market.tuml --profile-file exchange.toml
"$qed" gen --profile-file exchange.toml --model models/market.tuml --out "$work/out" >/dev/null
if [ "${QED_BLESS:-0}" = 1 ]; then
  rm -rf "$OLDPWD/examples/exchange/generated"
  cp -r "$work/out" "$OLDPWD/examples/exchange/generated"
else
  # From another directory too: the paths are the profile's.
  (cd / && "$qed" gen --profile-file "$work/project/exchange.toml" --model "$work/project/models/market.tuml" --out "$work/project/generated" --check)
fi
# What it writes reads back.
"$qed" read "$work/out/catalogue/market.cat" "${format[@]}" >"$work/market.json"
"$qed" read data/stock.cat "${format[@]}" >"$work/stock.json"
same data/stock.json "$work/stock.json"
# An edit of nothing changes nothing.
echo '{}' >"$work/none.json"
"$qed" edit data/stock.cat "${format[@]}" --edits "$work/none.json" --out "$work/none.cat"
cmp data/stock.cat "$work/none.cat"
"$qed" edit data/stock.cat "${format[@]}" --edits data/edits.json --out "$work/edited.cat" --report "$work/report.json"
same data/edited.cat "$work/edited.cat"
same data/report.json "$work/report.json"
# The same edits again give the same bytes.
"$qed" edit data/stock.cat "${format[@]}" --edits data/edits.json --out "$work/again.cat" --report "$work/again.json"
cmp "$work/edited.cat" "$work/again.cat"
cmp "$work/report.json" "$work/again.json"
# A record still referred to is not removed, and the command says who does.
echo '{"remove": ["#10"]}' >"$work/remove.json"
if "$qed" edit data/stock.cat "${format[@]}" --edits "$work/remove.json" --out "$work/never.cat" 2>"$work/said"; then
  echo "a record still referred to was removed" >&2; exit 1
fi
grep -q "#10 cannot be removed: it is still referred to by #20, #21, #40" "$work/said"
[ ! -e "$work/never.cat" ]
echo "ok: the example project generates, reads and edits its files"
