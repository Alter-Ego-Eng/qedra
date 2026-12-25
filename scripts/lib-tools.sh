# Sourced by the check scripts: a check whose tool is missing is skipped with
# a message on a developer's machine, and fails where QED_REQUIRE_TOOLS=1
# (CI), so that a skipped check never looks like one that passed.

# missing WHAT: say it is skipped, or stop.
missing() {
  if [ "${QED_REQUIRE_TOOLS:-0}" = 1 ]; then
    echo "FAIL: $1" >&2
    exit 1
  fi
  echo "skipped: $1"
}

# has TOOL WHAT: whether TOOL is on the path; when it is not, WHAT is skipped.
has() {
  command -v "$1" >/dev/null && return 0
  missing "$1 is not installed ($2)"
  return 1
}

# accepted TOOL OUTPUT: the rules whose findings are accepted in that output,
# one a line (scripts/accepted-findings.tsv, which gives the reasons).
accepted() {
  awk -F '\t' -v tool="$1" -v output="$2" \
    '!/^#/ && NF { if (NF != 4 || $4 == "") { print "accepted-findings.tsv: line " NR ": tool, rule, output and reason" > "/dev/stderr"; exit 1 }
       if ($1 == tool && $3 == output) print $2 }' \
    "$(dirname "${BASH_SOURCE[0]}")/accepted-findings.tsv"
}

# The clippy lints generated Rust passes beyond the defaults: no panic, no
# unchecked index, no arithmetic that may overflow, no silent cast.
strict_lints() {
  local lint rules
  rules=$(accepted clippy "$1") || return 1
  for lint in unwrap_used expect_used panic unreachable todo unimplemented \
              indexing_slicing string_slice arithmetic_side_effects \
              cast_possible_truncation cast_sign_loss mem_forget exit; do
    grep -qx "$lint" <<<"$rules" || printf -- '-D\nclippy::%s\n' "$lint"
  done
}
