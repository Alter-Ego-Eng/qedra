#!/usr/bin/env bash
# The view in three dimensions (components/scene, step 51e): the types of its
# contract are those its model gives (when there is a qed to ask), it builds,
# type-checks under the strictest options, is laid out as prettier does and
# lint-clean; its logic is tested in Node.js and what it draws in Chromium,
# without a screen, by the processor; the packed archive holds what it should.
# Needs node 24 with npm (scripts/fetch-node.sh) and a browser
# (npx playwright install chromium-headless-shell). Heavy: CI or aec.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
if [ -x "$qed" ] || [ "${QED_REQUIRE_TOOLS:-}" = 1 ]; then
  "$qed" fmt --check components/scene/contract/scene.tuml
  QED=$qed components/scene/contract/generate.sh --check
else
  echo "scene: no qed, the generated types are not compared"
fi
cd components/scene
./build.sh
npx --no-install tsc -p tsconfig.all.json
npx --no-install prettier --check --log-level warn src example tests ./*.json README.md
npx --no-install oxlint -c oxlint.json --deny-warnings src example tests
node --test --test-reporter=dot tests/*.test.ts || node --test tests/*.test.ts
node --test --test-reporter=spec tests/browser/*.test.ts
# What the package holds, and how much of it a page receives.
npm pack --silent >/dev/null
tar -tzf ./*.tgz | sort >example/built/held
for file in dist/index.js dist/index.d.ts dist/tree-worker.js dist/generated/index.js \
  contract/scene.tuml LICENSE THIRD-PARTY-NOTICES.txt README.md; do
  grep -qx "package/$file" example/built/held || { echo "scene: no $file in the package"; exit 1; }
done
rm example/built/held ./*.tgz
for file in page.js tree-worker.js; do
  echo "$file: $(wc -c <"example/built/$file") bytes, $(gzip -9c "example/built/$file" | wc -c) compressed"
done
if grep -lE '\beval\(|new Function\(' example/built/*.js; then echo "scene: evaluates text"; exit 1; fi
