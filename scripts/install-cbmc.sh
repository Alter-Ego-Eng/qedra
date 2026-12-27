#!/usr/bin/env bash
# CBMC, the bounded model checker of scripts/check-agreement.sh: the official
# package of a release (github.com/diffblue/cbmc), pinned by version and
# SHA-256 (GitHub's digest of the release asset), unpacked without root into
# ~/.local/opt with a link in ~/.local/bin, which must come first on PATH (CI
# adds it with $GITHUB_PATH). It runs qed's checks and is never shipped with
# qed. Its licence is the original (four-clause) BSD licence. The version matters:
# qed reads the formula that CBMC writes, so another one is replaced.
set -euo pipefail
release=6.11.0
case $(uname -m) in
  x86_64)
    asset=ubuntu-24.04-cbmc-$release-Linux.deb
    sha256=b3721aa541038384d7801ea3aeabbcddc3e8845ac8f1cbff637cf8dec7481ac8 ;;
  aarch64)
    asset=ubuntu-24.04-arm64-cbmc-$release-Linux.deb
    sha256=9eb8f41a7dcda8eac6338b8367d77831431f767691e4535209925bd85e315ae7 ;;
  *) echo "no CBMC package for $(uname -m)" >&2; exit 1 ;;
esac

cbmc_ok() { [ "$("${1:-cbmc}" --version 2>/dev/null | cut -d' ' -f1)" = "$release" ]; }
if cbmc_ok || cbmc_ok "$HOME/.local/bin/cbmc"; then
  exit 0
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sSfL "https://github.com/diffblue/cbmc/releases/download/cbmc-$release/$asset" -o "$tmp/cbmc.deb"
echo "$sha256  $tmp/cbmc.deb" | sha256sum -c --quiet -
to=$HOME/.local/opt/cbmc-$release
mkdir -p "$to" "$HOME/.local/bin"
dpkg-deb -x "$tmp/cbmc.deb" "$to"
ln -sf "$to/usr/bin/cbmc" "$HOME/.local/bin/cbmc"
cbmc_ok "$HOME/.local/bin/cbmc" || { echo "CBMC $release does not run here" >&2; exit 1; }
echo "CBMC $release installed in ~/.local/bin (put it first on PATH)"
