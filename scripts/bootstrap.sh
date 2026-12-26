#!/usr/bin/env bash
# The bootstrap (step 56g): qed of the previous stage builds this one.
#
#   stage N-1  qed built from BASE (default: the parent commit);
#   stage N    this commit's sources, with generated/self written by stage
#              N-1 from this commit's models, then built;
#   check      stage N regenerates every committed output byte for byte
#              (scripts/check-generated.sh), its own IR included.
#
# As compilers compare stage 2 with stage 3: qed is generated from its models
# by its previous version and still reaches the committed fixed point. It
# fails when stage N-1 cannot read this commit's models (a language feature
# used by qed's own models in the commit that adds it), when the sources do
# not build on what stage N-1 generates, or when stage N does not reproduce
# the committed outputs.
#
# When a commit changes the generator together with the hand-written code its
# output calls, what stage N-1 generates cannot build: the chain breaks there,
# as it does for a compiler whose runtime changes with it. Such a break is
# declared in scripts/bootstrap-breaks.tsv (the base commit, a tab, the
# reason); stage N is then built on the committed output, and must still
# reproduce it. A break nobody declared fails, and so does a declared one
# that is none. Heavy: builds qed twice (CI or aec).
set -euo pipefail
cd "$(dirname "$0")/.."
base=${1:-HEAD^}
base_commit=$(git rev-parse "$base^{commit}")
root=$(pwd)
work=$(mktemp -d)
cleanup() {
  git worktree remove --force "$work/previous" 2>/dev/null || true
  git worktree remove --force "$work/stage" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
# The Lean gate of this commit, for both stages.
export QED_CHECK=${QED_CHECK:-$root/lean/.lake/build/bin/qed-check}
[ -x "$QED_CHECK" ] || { echo "bootstrap: build the Lean gate first (cd lean && lake build)" >&2; exit 2; }

echo "bootstrap: stage N-1 is $(git rev-parse --short "$base_commit")"
git worktree add -q --detach "$work/previous" "$base_commit"
cargo build -q -p qedra --manifest-path "$work/previous/Cargo.toml" --target-dir "$work/target-previous"
previous="$work/target-previous/debug/qed"

git worktree add -q --detach "$work/stage" HEAD
cd "$work/stage"
if ! "$previous" gen self; then
  echo "bootstrap: stage N-1 cannot generate qed's IR from this commit's models" >&2
  echo "  (do not use a language feature in model/self/ in the commit that adds it)" >&2
  exit 1
fi
if git diff --quiet -- generated/self; then
  echo "bootstrap: stage N-1 generates the committed generated/self"
else
  echo "bootstrap: stage N-1 generates a different generated/self (this commit changes the generator):"
  git diff --stat -- generated/self
fi
reason=$(awk -F'\t' -v base="$base_commit" '$1 == base { print $2 }' scripts/bootstrap-breaks.tsv)
if [ -z "$reason" ]; then
  if ! cargo build -q -p qedra --target-dir "$work/target-stage"; then
    echo "bootstrap: this commit does not build on what stage N-1 generates" >&2
    echo "  (split it, or declare the break in scripts/bootstrap-breaks.tsv)" >&2
    exit 1
  fi
  git checkout -q -- generated/self
  built="stage N-1's output"
else
  if cargo build -q -p qedra --target-dir "$work/target-stage" 2>/dev/null; then
    echo "bootstrap: a break is declared, but stage N builds on stage N-1's output: remove it" >&2
    exit 1
  fi
  echo "::warning::bootstrap: the chain breaks at this commit: $reason"
  git checkout -q -- generated/self
  cargo build -q -p qedra --target-dir "$work/target-stage"
  built="the committed output"
fi
QED="$work/target-stage/debug/qed" scripts/check-generated.sh
echo "bootstrap: stage N, built on $built, reproduces every committed output"
