#!/usr/bin/env bash
# Fetch the word data of step 37 and build qed's word table:
#   - Open English WordNet, 2026 edition (CC BY 4.0);
#   - VerbNet 3.4, a pinned commit of the official repository, and its licence.
# Each download is checked against its SHA-256; the table is built by
# scripts/build-lexicon.py into $QED_LEXICON (default
# ~/.local/share/qed/lexicon), with the notices of both sources in NOTICE.
# The table is never committed to qed's repository (scripts/build-verbs.py
# derives from it the small verb table compiled into qed). qed reads it for
# hints only, and only when QED_LEXICON names its directory: a model is
# accepted or refused the same way without it.
# Idempotent: nothing is fetched when the table of these releases is there.
set -euo pipefail

oewn_edition=2026
oewn_sha256=4be64823834af267cb311995bcd46fca7a64f1c7d5b5f21c3fd747f78b861c5c
verbnet_commit=ae8e9cfdc2c0d3414b748763612f1a0a34194cc1
verbnet_sha256=494281d96145d350189f9fb340ae7b801347ae7aa7b354b34a38d5a0c62037aa
licence_sha256=6a28570a960b693eb96800264ff1379eb374436dec6211b23b516e54b6e2f13f

oewn_url=https://github.com/globalwordnet/english-wordnet/releases/download/$oewn_edition-edition/english-wordnet-$oewn_edition.xml.gz
verbnet_url=https://codeload.github.com/cu-clear/verbnet/tar.gz/$verbnet_commit
licence_url=https://verbs.colorado.edu/~mpalmer/projects/verbnet/license.3.0.txt

out=${QED_LEXICON:-${XDG_DATA_HOME:-$HOME/.local/share}/qed/lexicon}
stamp="sources: oewn $oewn_edition sha256 $oewn_sha256; verbnet $verbnet_commit sha256 $verbnet_sha256"
if [ -f "$out/lexicon.tsv" ] && grep -qxF "# $stamp" "$out/lexicon.tsv"; then
  echo "word table up to date: $out/lexicon.tsv"
  echo "turn it on with: export QED_LEXICON=$out"
  exit 0
fi

here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/data"

fetch() { # URL FILE SHA256
  curl -sSfL "$1" -o "$2"
  echo "$3  $2" | sha256sum --check --quiet - ||
    { echo "checksum mismatch for $1" >&2; exit 1; }
}
fetch "$oewn_url" "$tmp/data/oewn.xml.gz" "$oewn_sha256"
fetch "$verbnet_url" "$tmp/data/verbnet.tar.gz" "$verbnet_sha256"
fetch "$licence_url" "$tmp/data/verbnet-license.txt" "$licence_sha256"
tar -xzf "$tmp/data/verbnet.tar.gz" -C "$tmp/data" --no-same-owner --no-same-permissions \
  "verbnet-$verbnet_commit/verbnet3.4"

python3 -I "$here/build-lexicon.py" "$tmp/data/oewn.xml.gz" \
  "$tmp/data/verbnet-$verbnet_commit/verbnet3.4" "$tmp/lexicon.tsv" "$stamp"

{
  echo "qed's word table is derived from the two works below, with their notices."
  echo
  echo "== Open English WordNet $oewn_edition =="
  echo "https://en-word.net/ - https://github.com/globalwordnet/english-wordnet"
  echo "Licensed under the Creative Commons Attribution 4.0 International licence,"
  echo "https://creativecommons.org/licenses/by/4.0/. Reduced to lemmas, senses,"
  echo "verb forms, hypernyms and antonyms. Open English WordNet is derived from"
  echo "Princeton WordNet 3.0, Copyright 2006 by Princeton University, under the"
  echo "WordNet licence: https://wordnet.princeton.edu/license-and-commercial-use"
  echo
  echo "== VerbNet 3.4 (commit $verbnet_commit) =="
  echo "https://github.com/cu-clear/verbnet. Reduced to classes, members and the"
  echo "syntax of frames. Its licence follows."
  echo
  cat "$tmp/data/verbnet-license.txt"
} > "$tmp/NOTICE"

mkdir -p "$out"
mv -f "$tmp/NOTICE" "$out/NOTICE"
mv -f "$tmp/lexicon.tsv" "$out/lexicon.tsv"
echo "word table built: $out/lexicon.tsv"
echo "turn it on with: export QED_LEXICON=$out"
