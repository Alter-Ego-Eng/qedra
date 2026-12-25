#!/usr/bin/env bash
# The versions of the libraries of generated Rust services: one list for all
# of them (crates/cartridges/rust-axum/templates/versions.{toml,lock}).
#   service-versions.sh update       take the newest versions the list allows
#   service-versions.sh audit        known vulnerabilities, yanked versions and
#                                    unknown sources (cargo-deny, scripts/deny.toml)
#   service-versions.sh covers LOCK  whether every package of a service's
#                                    Cargo.lock is in the list, at its version
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
root=$PWD
list=$root/crates/cartridges/rust-axum/templates/versions
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

project() { # the list as a project cargo can read
  mkdir "$work/project"
  cp "$list.toml" "$work/project/Cargo.toml"
  cp "$list.lock" "$work/project/Cargo.lock"
  touch "$work/project/lib.rs"
}

packages() { # name and version of each package of a registry
  awk '/^name = /{n=$3} /^version = /{v=$3} /^source = /{print n, v}' "$1" | sort -u
}

case ${1:-} in
  update)
    project
    (cd "$work/project" && cargo update)
    # Without the project itself, which no service has.
    awk 'BEGIN { RS = ""; ORS = "\n\n" } !/name = "qed-service-versions"/' \
      "$work/project/Cargo.lock" | sed '$ d' > "$list.lock"
    ;;
  audit)
    has cargo-deny "audit of the libraries of generated services" || exit 0
    project
    cargo deny --manifest-path "$work/project/Cargo.toml" \
      --config "$root/scripts/deny.toml" check advisories sources
    ;;
  covers)
    extra=$(comm -13 <(packages "$list.lock") <(packages "$2"))
    if [ -n "$extra" ]; then
      echo "not in versions.lock (scripts/service-versions.sh update):" >&2
      echo "$extra" >&2
      exit 1
    fi
    ;;
  *) sed -n '2,9p' "$0" >&2; exit 2 ;;
esac
