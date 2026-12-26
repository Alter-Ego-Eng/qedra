#!/usr/bin/env bash
# Put the pinned Node.js into DIR (DIR/bin/node, DIR/bin/npm), for a machine
# without one: the official release, checked against the SHA-256 published in
# https://nodejs.org/dist/v24.24.0/SHASUMS256.txt, written here. CI uses
# actions/setup-node with the same version. Usage: fetch-node.sh DIR
set -euo pipefail
version=24.24.0
dir=${1:?usage: fetch-node.sh DIR}
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) name=linux-x64 sum=e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17 ;;
  Linux-aarch64) name=linux-arm64 sum=1d72b6c0f94bed300f455af7a57c373b1b899cf6768c51176b336a200db5de31 ;;
  *) echo "fetch-node.sh: no pinned release for $(uname -sm)" >&2; exit 2 ;;
esac
[ "$("$dir/bin/node" --version 2>/dev/null || true)" = "v$version" ] && exit 0
file=$(mktemp); trap 'rm -f "$file"' EXIT
curl -sSfL --retry 5 -o "$file" "https://nodejs.org/dist/v$version/node-v$version-$name.tar.xz"
echo "$sum  $file" | sha256sum --check --quiet
rm -rf "$dir"; mkdir -p "$dir"
tar -xJf "$file" -C "$dir" --strip-components=1
"$dir/bin/node" --version
