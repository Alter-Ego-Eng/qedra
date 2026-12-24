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
# the committed outputs. Heavy: builds qed twice (CI or aec).
set -euo pipefail
cd "$(dirname "$0")/.."
base=${1:-HEAD^}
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

echo "bootstrap: stage N-1 is $(git rev-parse --short "$base")"
git worktree add -q --detach "$work/previous" "$base"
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
cargo build -q -p qedra --target-dir "$work/target-stage"
git checkout -q -- generated/self
QED="$work/target-stage/debug/qed" scripts/check-generated.sh
echo "bootstrap: stage N, built on stage N-1's output, reproduces every committed output"
