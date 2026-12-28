#!/usr/bin/env bash
# The GitHub recipe of docs/guide/plan.md, run as GitHub would run it: the
# scripts of integrations/github/qed-plan.yml themselves, on a repository with
# the fixture project and a pull request that also tries to be run.
# Needs target/debug/qed (or QED) and the Lean gate.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export QED_CHECK=${QED_CHECK:-$root/lean/.lake/build/bin/qed-check}
mkdir "$work/bin" "$work/run"
ln -s "${QED:-$root/target/debug/qed}" "$work/bin/qed"
step() { # NAME: the script of that step
  awk -v name="- name: $1" 'index($0, name) {on=1; next} on && /run: \|/ {body=1; next} on && /^      - / {exit} body {sub(/^          /, ""); print}' \
    integrations/github/qed-plan.yml
}
step "Plan what the pull request changes" >"$work/plan.sh"
step "Say it on the pull request" >"$work/say.sh"
grep -q 'qed plan' "$work/plan.sh" && grep -q 'gh api' "$work/say.sh"
cat >"$work/bin/gh" <<'GH'
#!/usr/bin/env bash
# gh api PATH ...: no comment yet; a body is kept.
for a in "$@"; do case $a in body=@*) cp "${a#body=@}" "$SAID" ;; esac; done
GH
chmod +x "$work/bin/gh"
git() { command git -c user.name=t -c user.email=t@example.invalid -c init.defaultBranch=main "$@"; }
origin=$work/server/a/b
mkdir -p "$origin/profiles" && cd "$origin"
git init -q .
cp -r "$root/model/fixtures/owners/." .
cp "$root/profiles/types.toml" profiles/
"$work/bin/qed" gen types --model model/infusion.tuml >/dev/null
git add -A && git commit -qm main
git checkout -q -b change
sed -i 's/300/400/' model/infusion.tuml
# A profile of the pull request that runs a program, and a link.
printf '\n[commands.evil]\nprogram = ["touch", "%s/ran"]\n' "$work" >>profiles/types.toml
sed -i 's/^cartridges = .*/cartridges = ["python-types", "evil"]/' profiles/types.toml
ln -s /etc/hostname model/link.tuml
git add -A && git commit -qm change
head=$(git rev-parse HEAD)
git checkout -q --detach main && git merge -q --no-ff -m merge change
git update-ref refs/pull/1/merge HEAD
git checkout -q main
cd "$work/run"
export PATH="$work/bin:$PATH" HEAD=$head PR=1 GH_TOKEN=none GH_REPO=a/b SAID="$work/said.md"
export GITHUB_SERVER_URL="file://$work/server" GITHUB_STEP_SUMMARY="$work/summary"
bash -e "$work/plan.sh"
bash -e "$work/say.sh"
status=0
has() { grep -qF -- "$1" "$work/said.md" || { echo "WRONG: it does not say: $1" >&2; status=1; }; }
has '### `model/infusion.tuml`'
has 'values never seen before'
has 'two for Dosing'
has 'generated/types/infusion/python-types'
if grep -qE 'link|root:' "$work/said.md"; then echo "WRONG: it follows a link" >&2; status=1; fi
if [ -e "$work/ran" ]; then echo "WRONG: a program of the pull request ran" >&2; status=1; fi
[ $status = 0 ] && echo "ok    the plan is on the pull request, and nothing of it ran" || cat "$work/said.md" >&2
exit $status
