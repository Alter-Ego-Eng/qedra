#!/usr/bin/env bash
# What reading and editing a data file by its grammar costs (step 50):
# instructions (valgrind) and the most memory held, on exchange files of
# 1, 10 and 50 MB in the format of examples/exchange. The figures of
# docs/benchmarks/exchange.md. Heavy: run it on a build machine.
#   scripts/measure-exchange.sh [MB...]
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q --release -p qedra
qed=$PWD/target/release/qed
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
format=(--grammar examples/exchange/grammars/catalogue.print.ebnf --metamodel examples/exchange/metamodels/catalogue.tuml)
echo '{"set": {"#10": {"quantity": 7}}, "copy": [{"of": "#10", "as": "?x", "for": ["#13"]}], "add": {"records": [{"Part": {"number": "?y", "name": "y", "quantity": 1}}]}}' >"$work/edits.json"
measure() { # NAME ARGS...
  local name=$1; shift
  /usr/bin/time -f "%M %U" -o "$work/time" "$qed" "$@" >/dev/null 2>"$work/err"
  valgrind --tool=callgrind --callgrind-out-file=/dev/null --log-file="$work/log" "$qed" "$@" >/dev/null 2>&1
  local n; n=$(grep -o 'Collected : [0-9]*' "$work/log" | grep -o '[0-9]*$')
  read -r kb cpu <"$work/time"
  printf '| %s | %s | %s | %s | %s | %s |\n' "$mb" "$name" "$((n / 1000000))" "$((n / bytes))" "$((kb / 1024))" "$cpu"
}
echo '| MB | Work | Million instructions | Instructions per byte | Most memory (MB) | CPU (s) |'
echo '| --- | --- | --- | --- | --- | --- |'
for mb in "${@:-1 10 50}"; do for mb in $mb; do
  python3 - "$mb" >"$work/file.cat" <<'PY'
import sys
most = int(sys.argv[1]) * 1_000_000
out = ["EXCHANGE 1;", "TITLE 'made for a measure';", "#1=SUPPLIER('s-1','North & Sons',$);"]
size, n = sum(map(len, out)), 10
while size < most:
    # A part, two records nobody described, a product that shares the parts.
    block = [
        f"#{n}=PART('part {n}, ''blue''',1,{n % 9973},(120,{n % 300},30));",
        f"#{n+1}=PLACEMENT((#{n}, #1), (0.25, -1.5, {n}.75), .ON., 'at #{n}');",
        f"#{n+2}=OUTLINE((({n % 7}.5, 1.25), (2.5, 3.125), (4.0, 5.5), (6.25, 7.0)), $);",
        f"#{n+3}=PRODUCT('p-{n}','Product {n}',*,#1,(#{n},#{max(10, n - 40)}),('a','b')); /* {n} */",
    ]
    out += block
    size += sum(map(len, block)) + 4
    n += 4
print("\n".join(out + ["END;"]))
PY
  bytes=$(stat -c %s "$work/file.cat")
  measure "read, positions only" read "$work/file.cat" "${format[@]}" --positions
  measure "read into JSON" read "$work/file.cat" "${format[@]}"
  measure "read one record and who refers to it" read "$work/file.cat" "${format[@]}" --record '#10'
  measure "edit three records" edit "$work/file.cat" "${format[@]}" --edits "$work/edits.json"
done; done
