#!/usr/bin/env bash
# Replay the recorded change sessions in model/sessions/ through the change
# loop (`qed change --patches`), and compare each transcript and resulting
# model with the committed ones, byte for byte. A session directory holds:
#   model         the path of the model it changes (one line)
#   request.txt   the change asked for
#   profiles      (optional) profiles the result must also pass, one per line
#   round-N.tpatch the patch proposed in round N
#   transcript.json, result.tuml (if a patch passed): the expected outcome
# QED_BLESS=1 rewrites the expected files instead of comparing.
# Needs the Lean gate (lean/.lake/build/bin/qed-check) and target/debug/qed.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0
for s in model/sessions/*/; do
  s=${s%/}
  name=$(basename "$s")
  model=$(cat "$s/model")
  patches=$(ls "$s"/round-*.tpatch | sort -V)
  rounds=$(echo "$patches" | wc -l)
  profiles=""
  if [ -f "$s/profiles" ]; then
    while read -r p; do profiles="$profiles --profile $p"; done <"$s/profiles"
  fi
  cp "$model" "$work/before.tuml"
  rm -f "$work/transcript.json"
  set +e
  # shellcheck disable=SC2086
  "$qed" change "$model" --request-file "$s/request.txt" --patches $patches \
    --rounds "$rounds" --dry-run --transcript "$work/transcript.json" $profiles \
    >"$work/result.tuml" 2>"$work/log"
  status=$?
  set -e
  cmp -s "$model" "$work/before.tuml" || { echo "FAIL $name: $model was modified"; fail=1; }
  if [ "${QED_BLESS:-0}" = 1 ]; then
    cp "$work/transcript.json" "$s/transcript.json"
    if [ $status = 0 ]; then cp "$work/result.tuml" "$s/result.tuml"; else rm -f "$s/result.tuml"; fi
    echo "blessed $name"
    continue
  fi
  if ! diff -u "$s/transcript.json" "$work/transcript.json"; then
    echo "FAIL $name: transcript differs"; fail=1
  fi
  if [ -f "$s/result.tuml" ]; then
    [ $status = 0 ] || { echo "FAIL $name: expected a passing patch"; cat "$work/log"; fail=1; }
    diff -u "$s/result.tuml" "$work/result.tuml" || { echo "FAIL $name: result differs"; fail=1; }
  else
    # An answer that says no has a status of its own (step 63b).
    expected=1
    if grep -q '"outcome": "refused"' "$s/transcript.json"; then expected=3; fi
    [ $status = $expected ] || { echo "FAIL $name: expected no passing patch (exit $expected), got $status"; fail=1; }
  fi
  # The same session through the command source, from an "LLM" that wraps
  # each patch in prose and a Markdown fence: the same transcript.
  set +e
  # shellcheck disable=SC2086
  "$qed" change "$model" --request-file "$s/request.txt" \
    --command "python3 -I scripts/replay-llm.py $s" \
    --rounds "$rounds" --dry-run --transcript "$work/command.json" $profiles >/dev/null 2>"$work/log"
  set -e
  if ! diff -u "$s/transcript.json" <(sed 's/"source": "command"/"source": "patches"/' "$work/command.json"); then
    echo "FAIL $name: the command source gives another transcript"; cat "$work/log"; fail=1
  fi
  [ $fail = 1 ] || echo "ok: $name ($rounds rounds, exit $status; patches and command sources agree)"
done
exit $fail
