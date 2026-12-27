#!/usr/bin/env bash
# The GitHub recipe of docs/guide/ownership.md, run as GitHub would run it: the
# script of integrations/github/qed-may.yml itself, on a repository with the
# fixture project, with a `gh` that answers from files and keeps the status
# it is told. Needs target/debug/qed (or QED) and the Lean gate; jq.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export QED_CHECK=${QED_CHECK:-$root/lean/.lake/build/bin/qed-check}
mkdir "$work/bin" "$work/api"
ln -s "${QED:-$root/target/debug/qed}" "$work/bin/qed"
# The last step: from its `run: |` to the end of the file.
awk '/- name: May it be merged\?/ {on=1} on && /run: \|/ {body=1; next} body {sub(/^          /, ""); print}' \
  integrations/github/qed-may.yml >"$work/may.sh"
grep -q 'qed may base head' "$work/may.sh"
cat >"$work/bin/gh" <<'GH'
#!/usr/bin/env bash
# gh api [--paginate] [--slurp] PATH [--jq FILTER] [-f KEY=VALUE]...
set -euo pipefail
jq=. ; slurp= ; fields=()
shift
while [ $# -gt 0 ]; do
  case $1 in
    --paginate) ;;
    --slurp) slurp=1 ;;
    --jq) jq=$2; shift ;;
    -f) fields+=("$2"); shift ;;
    *) path=$1 ;;
  esac
  shift
done
case $path in
  */statuses/*) printf '%s\n' "${fields[@]}" | sed -n 's/^state=//p' >>"$API/status"; exit 0 ;;
  *'/pulls?'*) file=$API/pulls.json ;;
  *) file=$API/$(sed 's#.*/pulls/##; s#/#-#g' <<<"$path").json ;;
esac
[ -f "$file" ] || { echo "gh: no answer for $path" >&2; exit 1; }
if [ -n "$slurp" ]; then jq -s . "$file"; else jq -r "$jq" "$file"; fi
GH
chmod +x "$work/bin/gh"

# main has the policy, `free` the same models without one; the change is of a
# rate that two clinicians answer for.
git() { command git -c user.name=t -c user.email=t@example.invalid -c init.defaultBranch=main "$@"; }
origin=$work/server/a/b
mkdir -p "$origin" && cd "$origin"
git init -q .
cp -r "$root/model/fixtures/owners/." .
git add -A && git commit -qm main
git checkout -q -b free && git rm -q owners.tuml && git commit -qm free
git checkout -q -b change main
sed -i 's/300/400/' model/infusion.tuml
git diff --quiet && { echo "the change changes nothing" >&2; exit 1; }
git commit -qam change
head=$(git rev-parse HEAD)
pull() { # NUMBER BRANCH
  git checkout -q --detach "$2" && git merge -q --no-ff -m merge change
  git update-ref "refs/pull/$1/merge" HEAD
  echo '{"user": {"login": "ben"}}' >"$work/api/$1.json"
  echo '[{"author": {"login": "ben"}, "committer": {"login": "web-flow"}}]' >"$work/api/$1-commits.json"
  echo '[]' >"$work/api/$1-reviews.json"
}
pull 1 main
pull 2 free
git checkout -q main

review() { # LOGIN COMMIT STATE
  printf '{"user": {"login": "%s", "type": "User"}, "state": "%s", "commit_id": "%s"}' "$1" "$3" "$2"
}
status=0
expect() { # WHAT STATE PULLS
  rm -rf "$work/run" "$work/api/status" && mkdir "$work/run"
  jq -n --arg h "$head" --arg all "$3" '[$all | split(" ")[] | {number: tonumber, head: {sha: $h}}]' >"$work/api/pulls.json"
  (cd "$work/run" && env API="$work/api" PATH="$work/bin:$PATH" HEAD="$head" GH_TOKEN=none GH_REPO=a/b \
    GITHUB_SERVER_URL="file://$work/server" GITHUB_RUN_ID=1 GITHUB_STEP_SUMMARY="$work/run/summary" \
    bash -e "$work/may.sh") || true
  said=$(tail -n 1 "$work/api/status" 2>/dev/null || echo none)
  if [ "$said" = "$2" ]; then echo "ok    $1: $said"; else
    echo "WRONG $1: $said, not $2" >&2; cat "$work/run/summary" >&2 || true; status=1; fi
}
expect "no policy on the branch" success "2"
expect "nobody approved" failure "1"
expect "the same commit for a branch without a policy too" failure "1 2"
expect "the same, in the other order" failure "2 1"
echo "[$(review ada "$head" APPROVED)]" >"$work/api/1-reviews.json"
expect "one of two" failure "1"
echo "[$(review ada "$head" APPROVED), $(review ben "$head" APPROVED)]" >"$work/api/1-reviews.json"
expect "one of two, and who proposed it" failure "1"
old=$(git rev-parse main)
echo "[$(review ada "$head" APPROVED), $(review carla "$old" APPROVED)]" >"$work/api/1-reviews.json"
expect "one of two, and one of an earlier commit" failure "1"
echo "[$(review ada "$head" APPROVED), $(review carla "$head" APPROVED)]" >"$work/api/1-reviews.json"
expect "both" success "1"
expect "both, and a branch without a policy" success "2 1"
echo "[$(review ada "$head" APPROVED), $(review carla "$head" APPROVED), $(review carla "$head" DISMISSED)]" >"$work/api/1-reviews.json"
expect "both, one dismissed since" failure "1"
rm "$work/api/1-reviews.json"
expect "GitHub does not answer" error "1"
expect "GitHub does not answer, and a branch without a policy" error "2 1"
expect "a pull request without a merge" error "3"
exit $status
