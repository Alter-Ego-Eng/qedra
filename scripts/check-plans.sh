#!/usr/bin/env bash
# Plans do what they say (step 64a). For every recorded session of
# model/sessions, in a project with generated files: the files that differ
# after applying the patch and generating again are exactly those of the plan
# made before, and `qed apply` of the kept plan gives the same project, byte for
# byte. A plan of a project that has changed since, or that was edited, writes
# nothing.
# Usage: [EVERY=N] scripts/check-plans.sh [SESSION...]
# Needs the Lean gate and target/debug/qed (or QED).
set -euo pipefail
cd "$(dirname "$0")/.."
set -- "${@%/}"
root=$PWD
qed=${QED:-$root/target/debug/qed}
export QED_CHECK=${QED_CHECK:-$root/lean/.lake/build/bin/qed-check}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
n=0 files=0 fail=0

# The files of a project, each with its digest.
state() { (cd "$1" && find . -type f ! -path ./plan.json ! -path ./edited.json ! -path ./p.tpatch ! -path ./note ! -path ./said | LC_ALL=C sort | xargs -r -d '\n' sha256sum); }

# NAME MODEL PATCH PROFILES...
one() {
  local name=$1 model=$2 patch=$3; shift 3
  local dir=$work/$name file status
  file=model/$(basename "$model")
  # A model that the patch creates is named after itself.
  mkdir -p "$dir/model" "$dir/profiles"
  cp "$(dirname "$model")"/*.tuml "$dir/model/"
  rm -f "$dir/model/result.tuml"
  for p in "$@"; do cp "profiles/$p.toml" "$dir/profiles/"; done
  cp "$patch" "$dir/p.tpatch"
  cd "$dir"
  for p in "$@"; do
    "$qed" gen "$p" --model "$file" >note 2>&1 || true
  done
  state . >"$work/before"
  cp -r . "$work/by-hand"
  set +e
  # shellcheck disable=SC2046
  "$qed" plan "$file" p.tpatch $(printf -- "--profile %s " "$@") --out plan.json >said 2>note
  status=$?
  set -e
  mv said "$work/said"
  jq -r '(.models[].path), (.profiles[].files[].path)' plan.json | LC_ALL=C sort -u >"$work/planned"
  (
    cd "$work/by-hand"
    "$qed" apply "$file" p.tpatch >note 2>&1 || true
    if [ "$status" = 0 ]; then
      for p in "$@"; do "$qed" gen "$p" --model "$file" >note 2>&1 || true; done
      # `qed gen` leaves what it no longer makes; the plan removes it.
      jq -r '.profiles[].files[] | select(.alteration == "Removed") | .path' "$dir/plan.json" | xargs -r -d '\n' rm
    fi
  )
  state "$work/by-hand" >"$work/after"
  { diff "$work/before" "$work/after" || true; } | sed -n 's#^[<>] [0-9a-f]*  \./##p' | LC_ALL=C sort -u >"$work/differ"
  if ! diff "$work/planned" "$work/differ" >"$work/note"; then
    echo "FAIL $name: planned (<) is not what changes (>)"; head -20 "$work/note"; fail=1
  fi
  if [ "$status" = 0 ]; then
    # Edited: nothing is written.
    jq '.changes = []' plan.json >edited.json
    if "$qed" apply edited.json >note 2>&1; then echo "FAIL $name: an edited plan is applied"; fail=1; fi
    state . | cmp -s - "$work/before" || { echo "FAIL $name: an edited plan writes"; fail=1; }
    "$qed" apply plan.json >note 2>&1 || { echo "FAIL $name: the plan is not applied"; cat note; fail=1; }
    state . | diff - "$work/after" >"$work/note" || { echo "FAIL $name: the plan gives another project"; head "$work/note"; fail=1; }
    # Applied already: the model has changed since.
    if "$qed" apply plan.json >note 2>&1; then echo "FAIL $name: a plan is applied twice"; fail=1; fi
  elif "$qed" apply plan.json >note 2>&1; then
    echo "FAIL $name: the plan of a refused change is applied"; fail=1
  fi
  files=$((files + $(wc -l <"$work/planned"))) n=$((n + 1))
  cd "$root"
  rm -rf "$dir" "$work/by-hand"
}

sessions() { # SESSION...
  local s model profiles p
  for s in "$@"; do
    model=$(cat "$s/model")
    case $(basename "$model") in
      pump.tuml) profiles="embedded hardware wasm types" ;;
      shop.tuml) profiles="local cloud types" ;;
      *) profiles="types" ;;
    esac
    for p in "$s"/round-*.tpatch; do
      # shellcheck disable=SC2086
      one "$(basename "$s")-$(basename "$p" .tpatch)" "$model" "$p" $profiles
    done
  done
  [ $fail = 0 ] && echo "ok: $n plans, $files files: what changes is what was planned"
  return $fail
}
# In four parts at once: each a run of this script on some of the sessions.
if [ $# -gt 0 ]; then
  sessions "$@"
else
  all=()
  k=0
  for s in model/sessions/*; do
    # With EVERY=5, each session of a domain model, and one in five of qed's own.
    case $(basename "$s") in self-*) k=$((k + 1)); [ $((k % ${EVERY:-1})) = 0 ] || continue ;; esac
    all+=("$s")
  done
  pids=()
  for i in 0 1 2 3; do
    part=()
    for ((k = i; k < ${#all[@]}; k += 4)); do part+=("${all[k]}"); done
    scripts/check-plans.sh "${part[@]}" &
    pids+=($!)
  done
  status=0
  for p in "${pids[@]}"; do wait "$p" || status=1; done
  exit $status
fi
