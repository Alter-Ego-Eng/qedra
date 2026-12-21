#!/usr/bin/env bash
# z3 for scripts/check-formal.sh (yosys-smtbmc's solver): a release build,
# never Ubuntu's package. z3 4.8 (Ubuntu 24.04's) runs out of memory on the
# base case and is far slower; 5.x proves it quickly. The build is pinned by
# version and SHA-256 (GitHub's digest of the release asset) and installed
# into ~/.local/bin, which must come first on PATH (CI adds it with
# $GITHUB_PATH). 5.4.1 is the newest release built for glibc 2.39 (Ubuntu
# 24.04); 5.4.2 and later need glibc 2.43. Nothing is done when a z3 of 5.1
# or later is already found.
set -euo pipefail
release=5.4.1
asset=z3-$release-x64-glibc-2.39
sha256=b548bac48ef2452b4e09ea2945cf4b011d5f43fcf39e4799df268ee7e0769d85

z3_ok() {
  "${1:-z3}" --version 2>/dev/null |
    awk '{split($3, v, "."); exit !(v[1] > 5 || (v[1] == 5 && v[2] >= 1))}'
}
if z3_ok || z3_ok "$HOME/.local/bin/z3"; then
  exit 0
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sSfL "https://github.com/Z3Prover/z3/releases/download/z3-$release/$asset.zip" -o "$tmp/z3.zip"
echo "$sha256  $tmp/z3.zip" | sha256sum -c --quiet -
mkdir -p "$HOME/.local/opt" "$HOME/.local/bin"
python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$tmp/z3.zip" "$HOME/.local/opt"
chmod +x "$HOME/.local/opt/$asset/bin/z3"
ln -sf "$HOME/.local/opt/$asset/bin/z3" "$HOME/.local/bin/z3"
echo "z3 $release installed in ~/.local/bin (put it first on PATH)"
