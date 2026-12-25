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
