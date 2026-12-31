#!/usr/bin/env bash
# The generated C and the generated SystemVerilog are proved to do what the
# model says, and so to do the same as each other (`qed agree`, roadmap step
# 62c). For every fixed-size model, from any object the model allows, with
# any arguments, and from the reset:
#   - the C, read by CBMC: every event's answer and object, every query,
#     the check of the rules, no undefined behaviour, no loop left unfinished;
#   - the SystemVerilog, read by Yosys: every register after every event, the
#     status, a cycle without an event, every query;
#   - each transition is taken by some run of the code, so that the proof is
#     not empty.
# First the meaning the code is compared with is run back to back with the
# interpreter of the model. Last, a self-test: slips of a printer, made in
# the text of the code, must each be refused.
#
#   scripts/check-agreement.sh          the models of CI, on every change
#   scripts/check-agreement.sh --all    every model (the workflow `proofs`)
#
# Needs CBMC (scripts/install-cbmc.sh), Yosys, z3 (scripts/install-z3.sh)
# and gcc. QED_AGREE_KEEP: a folder for every question, as SMT-LIB.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
keep=()
[ -z "${QED_AGREE_KEEP:-}" ] || keep=(--keep "$QED_AGREE_KEEP")

# timed-transitions counts milliseconds, in 32 bits without a sign.
both=(model/domain/pump.tuml model/fixtures/badge.tuml model/fixtures/governor.tuml
      model/fixtures/gate/timed-transitions.tuml)
c_only=(model/domain/probe.tuml model/fixtures/pool.tuml)
if [ "${1:-}" = --all ]; then
  both+=(model/domain/sampler.tuml model/fixtures/infusion.tuml)
  c_only+=(model/fixtures/basket.tuml model/fixtures/ends.tuml model/fixtures/locker.tuml
           model/fixtures/rounds.tuml)
fi

# QED_AGREE_SKIP_MEANING: the coverage job has run this test already, with the
# other tests, and building it again would change the objects its profiles are for.
if [ -z "${QED_AGREE_SKIP_MEANING:-}" ]; then
  QED_NEED_Z3=1 cargo test -q -p qedra-sim --test meaning
  echo "meaning: the same as the interpreter of the model, on every fixed-size model"
fi

status=0
# generate PROFILE MODEL: its code, in $work/PROFILE/NAME.
generate() {
  "$qed" gen "$1" --model "$2" --out "$work/$1/$(basename "$2" .tuml)" >/dev/null
}
for model in "${both[@]}"; do
  name=$(basename "$model" .tuml)
  generate embedded "$model"
  generate hardware "$model"
  "$qed" agree "$work/embedded/$name" "$work/hardware/$name" --model "$model" "${keep[@]}" || status=1
done
for model in "${c_only[@]}"; do
  name=$(basename "$model" .tuml)
  # A model whose hardware starts to be accepted belongs in the other list.
  if generate hardware "$model" 2>/dev/null; then
    echo "FAIL: $model has hardware now: compare it too"; status=1
  fi
  generate embedded "$model"
  "$qed" agree "$work/embedded/$name" --model "$model" "${keep[@]}" || status=1
done

# Self-test: each of these slips, made in the text of the pump or of the
# governor, must be refused, and as a difference from the model: a text that
# no tool reads, or a question without an answer, does not count.
tried=0
slip() { # what, profile, model, file, from, to
  local what=$1 profile=$2 model=$3 file=$4 from=$5 to=$6 name dir
  name=$(basename "$model" .tuml)
  dir=$work/slip
  rm -rf "$dir"; cp -r "$work/$profile/$name" "$dir"
  python3 -I - "$dir/$file" "$from" "$to" <<'PY' || { echo "FAIL: self-test: $what: the text is not there"; status=1; return; }
import sys
path, old, new = sys.argv[1:]
text = open(path).read()
if old not in text:
    sys.exit(1)
open(path, "w").write(text.replace(old, new))
PY
  tried=$((tried + 1))
  if "$qed" agree "$dir" --model "$model" >"$work/slip.log" 2>&1; then
    echo "FAIL: self-test: $what: accepted"; status=1
  elif ! grep -q ': differs$' "$work/slip.log"; then
    echo "FAIL: self-test: $what: no difference shown"; head -5 "$work/slip.log"; status=1
  fi
}
pump=model/domain/pump.tuml governor=model/fixtures/governor.tuml
c=c-embedded sv=verilog
slip "C: a cast too narrow" embedded $pump $c/pump.c "(uint16_t)remaining_value" "(uint8_t)remaining_value"
slip "C: the sides of a subtraction swapped" embedded $pump $c/pump.c "(int32_t)self->remaining - dose" "dose - (int32_t)self->remaining"
slip "C: a comparison mistaken, in the contract too" embedded $pump $c/pump.c "self->alarm_count < 9" "self->alarm_count <= 9"
slip "C: a branch left out" embedded $pump $c/pump.c "} else if ((self->therapy == PUMP_THERAPY_RUNNING) && ((int32_t)self->alarm_count >= 9)) {" "} else if (false) {"
slip "C: two states with one code" embedded $pump $c/pump.h "PUMP_THERAPY_ALARMED," "PUMP_THERAPY_ALARMED = 2,"
slip "C: an answer nothing here gives, with the code of another" embedded $pump $c/pump.h "PUMP_RULE_BROKEN," "PUMP_RULE_BROKEN = 4,"
slip "C: a loop one short" embedded $governor $c/governor.c "position < 4U" "position < 3U"
slip "C: a loop that does not end" embedded $governor $c/governor.c "position++" "position += 0U"
slip "C: a loop past the end of the array, in every run" embedded $governor $c/governor.c "position < 4U; position++" "position <= 4U; position++"
slip "C: a null pointer not looked for" embedded $pump $c/pump.c "if (self == NULL) {" "if (false) {"
slip "SystemVerilog: a cast too narrow" hardware $pump $sv/pump.sv "13'(" "12'("
slip "SystemVerilog: a register without its sign" hardware $governor $sv/governor.sv "logic signed [5:0] offset," "logic [5:0] offset,"
slip "SystemVerilog: a register that never loads" hardware $pump $sv/pump.sv "alarm <= alarm_d;" ""
slip "SystemVerilog: a register with the next value of another" hardware $pump $sv/pump.sv "delivered <= delivered_d;" "delivered <= remaining_d;"
slip "SystemVerilog: a reset to another value" hardware $pump $sv/pump.sv "therapy <= pump_pkg::PUMP_THERAPY_IDLE;" "therapy <= pump_pkg::PUMP_THERAPY_DONE;"
slip "SystemVerilog: two states with one code" hardware $pump $sv/pump_pkg.sv "PUMP_THERAPY_ALARMED," "PUMP_THERAPY_ALARMED = 2,"
slip "SystemVerilog: refused answered as not allowed, everywhere" hardware $pump $sv/pump.sv "PUMP_REFUSED" "PUMP_NOT_ALLOWED"
[ "$status" != 0 ] || echo "self-test: $tried slips of a printer, each refused"
exit $status
