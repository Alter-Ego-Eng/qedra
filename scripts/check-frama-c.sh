#!/usr/bin/env bash
# Deductive proofs of the generated C, with Frama-C's WP and Alt-Ergo, from
# the ACSL contracts the c-embedded cartridge writes. For every embedded model:
#   - no run-time error: no signed overflow, no unsigned wrap, no narrowing
#     cast that loses a value, no access outside an array, no invalid pointer
#     (-wp-rte with the unsigned warnings on);
#   - every function meets its contract: every event takes the transition the
#     model says, which leaves the state and the values the model says and
#     changes nothing else, or is refused when the model says and changes
#     nothing; PREFIX_rules_hold returns true exactly for a valid object; a
#     valid object stays valid; and, when every rule is plain arithmetic and
#     no integrator's function is called, no event fails its own rule check:
#     the gate's proof, done again on the C;
#   - every loop terminates.
# Then a self-test: a weakened guard must make the proof fail, so the proof
# cannot pass vacuously.
# Frama-C from PATH, else the official image (QED_FRAMA_C_IMAGE, default
# framac/frama-c:33.0) through Docker. Heavy: CI or `aec`.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
image=${QED_FRAMA_C_IMAGE:-framac/frama-c:33.0}
timeout=${QED_WP_TIMEOUT:-30}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
chmod 777 "$work"

# prove ARGS...: Frama-C's WP with what every run has in common.
prove() {
  local args=(-wp -wp-prover alt-ergo -wp-timeout "$timeout" -wp-par "$(nproc)"
              -wp-cache none "$@")
  if command -v frama-c >/dev/null; then
    (cd "$work" && frama-c "${args[@]}" 2>&1)
  else
    docker run --rm -v "$work:/w" -w /w "$image" \
      sh -c 'why3 config detect >/dev/null 2>&1; frama-c "$@"' frama-c "${args[@]}" 2>&1
  fi
}

# wp DIR FILE: prove one C file; print the summary; fail unless every goal is
# proved:
#   - the loop invariants, in a run of their own: the goals for run-time
#     errors would add what they know to each, and slow it down;
#   - everything else, run-time errors included; then what that left, with the
#     copy an event works on (`next`, a local whose address only the rule
#     check is given) taken as a plain variable (-wp-unalias-vars): a sum
#     over a list is then read before and after the copy from the same memory.
wp() {
  local dir=$1 file=$2 loops rest
  loops=$(prove -wp-prop=@invariant -cpp-extra-args="-I$dir" "$dir/$file" || true)
  rest=$(prove -wp-prop=-@invariant -wp-rte -warn-unsigned-downcast -warn-unsigned-overflow \
           -cpp-extra-args="-I$dir" "$dir/$file" -then -wp -wp-unalias-vars next || true)
  grep -E 'User Error|error' <<<"$loops$rest" || true
  # The goals of the two, and what the last run of each left: `Proved goals:
  # 416 / 419`, then `3 / 3` for those three. A prover that failed to run is
  # an error, not a goal left.
  { sed 's/^/loops /' <<<"$loops"; sed 's/^/rest /' <<<"$rest"; } |
    sed -nE 's/^([a-z]+) .*Proved goals: +([0-9]+) \/ ([0-9]+).*/\1 \2 \3/p' |
    awk '!($1 in all) { all[$1] = $3 } { left[$1] = $3 - $2 }
         END { if (!("rest" in all)) { print "no goal was tried"; exit 1 }
               total = all["loops"] + all["rest"]; open = left["loops"] + left["rest"]
               printf "Proved goals: %d / %d\n", total - open, total; exit open > 0 }' ||
    { grep -E '\[wp\] \[(Timeout|Unknown|Failure|Failed)\]' <<<"$loops$rest" | tail -20; return 1; }
}

status=0
for model in model/domain/pump.tuml model/domain/sampler.tuml model/domain/probe.tuml \
             model/fixtures/rounds.tuml model/fixtures/basket.tuml \
             model/fixtures/pool.tuml model/fixtures/locker.tuml; do
  name=$(basename "$model" .tuml)
  "$qed" gen embedded --model "$model" --out "$work/$name" >/dev/null
  if wp "$name/c-embedded" "$name.c"; then
    echo "Frama-C WP: every goal proved: $model"
  else
    echo "FAIL: Frama-C WP left goals unproved: $model"; status=1
  fi
done

# Self-test: loosen the guard that keeps the remaining volume above a dose
# (`remaining > 100` to `remaining > 0`). The C still compiles, but a tick
# can now take the remaining below zero: WP must fail. (Loosening the other
# guard, `delivered <= 4900`, would not do: the rule "never more than
# programmed" already implies it, and WP uses the rule.)
c=$work/pump/c-embedded/pump.c
guard='((int32_t)self->remaining > 100)'
grep -qF "$guard" "$c" || { echo "FAIL: self-test guard not found"; exit 1; }
# The first occurrence in the code, not in a contract (the postconditions'
# `ensures` repeat the guard under \old).
awk '!done && !/ensures/ && sub(/\(int32_t\)self->remaining > 100/, "(int32_t)self->remaining > 0") { done = 1 } { print }' "$c" >"$c.new" && mv "$c.new" "$c"
grep -q "remaining > 0" "$c" || { echo "FAIL: self-test guard not loosened"; exit 1; }
if wp pump/c-embedded pump.c >/dev/null; then
  echo "FAIL: a loosened guard was proved: the proof is vacuous"; status=1
else
  echo "Self-test: a loosened guard is not proved"
fi
exit $status
