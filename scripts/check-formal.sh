#!/usr/bin/env bash
# Formal proofs of the generated SystemVerilog, with Yosys and yosys-smtbmc
# (the engine SymbiYosys drives). For every hardware model, from reset and for
# every input sequence of any length:
#   - prove (base case and k-induction): the ranges, the rules and the
#     encodings of enumerated registers hold in every cycle, and every cast
#     that narrows a value to its register loses nothing; every event takes
#     the transition the model says, which gives each register the value the
#     model says and leaves the others alone, or is refused and changes
#     nothing; every query answers what the model says;
#   - cover: every transition can happen and is kept (no rule undoes it).
# Then a self-test: a weakened condition must make the proof fail, so the
# proof cannot pass vacuously.
# QED_SMT_SOLVER (default z3, 5.1 or later, a release build that
# scripts/install-z3.sh installs: Ubuntu's 4.8 runs out of memory on the
# base case), QED_FORMAL_DEPTH (8),
# QED_FORMAL_COVER_DEPTH (40).
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
solver=${QED_SMT_SOLVER:-z3}
depth=${QED_FORMAL_DEPTH:-8}
cover_depth=${QED_FORMAL_COVER_DEPTH:-40}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

smt2() { # top, output, files...
  local top=$1 out=$2; shift 2
  yosys -q -p "read_verilog -sv -formal -DFORMAL $*; prep -top $top; async2sync; dffunmap; write_smt2 -wires $out"
}

# The failed assertion, with its source line (whose comment names the property).
explain() { # log, file
  grep -E 'Assert failed|Unreached cover|failed' "$1" | head -5
  grep -oE 'Assert failed in [a-z_0-9]+: [^ ]+:[0-9]+' "$1" | head -1 | sed -E 's/.*:([0-9]+)$/\1/' |
    while read -r line; do sed -n "${line}p" "$2"; done
}

status=0
for model in model/domain/pump.tuml model/domain/sampler.tuml; do
  name=$(basename "$model" .tuml)
  "$qed" gen hardware --model "$model" --out "$work/$name" >/dev/null
  src=$work/$name/verilog
  smt2 "$name" "$work/$name.smt2" "$src/${name}_pkg.sv" "$src/$name.sv"
  for mode in base induction cover; do
    case $mode in
      base) args=(--presat -t "$depth") ;;
      induction) args=(-i -t "$depth") ;;
      cover) args=(--presat -c -t "$cover_depth") ;;
    esac
    if yosys-smtbmc -s "$solver" "${args[@]}" "$work/$name.smt2" >"$work/$mode.log" 2>&1 \
       && grep -q 'Status: PASSED' "$work/$mode.log"; then
      case $mode in
        base) echo "formal base case ($depth cycles from reset): $model" ;;
        induction) echo "formal induction: $model: $(grep -c 'yosys-smt2-assert ' "$work/$name.smt2") assertions hold in every cycle" ;;
        cover) echo "formal cover: $model: $(grep -c 'Reached cover' "$work/$mode.log") transitions reachable from reset" ;;
      esac
    else
      echo "FAIL: formal $mode: $model"; explain "$work/$mode.log" "$src/$name.sv"; status=1
    fi
  done
done

# Self-test: let a tick start with only 50 left (instead of more than 100):
# the subtraction can wrap, which the rollback hides from the registers but
# not from the check of the cast. Only the logic is changed, not what the
# formal section says of it. (More faults, of every kind: `qed-bench proofs`.)
src=$work/pump/verilog
sed '0,/32'"'"'(remaining)) > 32'"'"'sd100)/s//32'"'"'(remaining)) > 32'"'"'sd50)/' "$src/pump.sv" >"$work/mutant.sv"
if cmp -s "$src/pump.sv" "$work/mutant.sv"; then
  echo "FAIL: self-test: the mutation did not apply"; exit 1
fi
smt2 pump "$work/mutant.smt2" "$src/pump_pkg.sv" "$work/mutant.sv"
if yosys-smtbmc -s "$solver" --presat -t "$depth" "$work/mutant.smt2" >"$work/mutant.log" 2>&1; then
  echo "FAIL: self-test: a wrapping subtraction was not found"; status=1
else
  echo "formal self-test: a weakened condition is caught: $(explain "$work/mutant.log" "$work/mutant.sv" | tail -1 | sed -E 's/.*\/\/ //')"
fi
exit $status
