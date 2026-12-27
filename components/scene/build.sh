#!/usr/bin/env bash
# Build the package `qedra-scene`: the types of its contract
# (generated/scene) go into src/generated, the JavaScript into dist, and the
# example, bundled with its worker, into example/built. Needs node with npm
# (scripts/fetch-node.sh). `npm pack` then makes the archive.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf src/generated dist example/built ./*.tgz
mkdir -p src/generated example/built
cp ../../generated/scene/typescript-types/src/*.ts src/generated/
cp ../../LICENSE .
npm ci --ignore-scripts --no-audit --no-fund --silent
{
  echo "qedra-scene needs three.js, which a page that uses it hands on:"
  echo
  cat node_modules/three/LICENSE
} >THIRD-PARTY-NOTICES.txt
npx --no-install tsc
# Everything the browser receives, as an application would bundle it. The
# worker lies beside the page's script, where the package looks for it.
npx --no-install esbuild example/page.ts example/component.ts example/trial.ts tests/browser/large.ts \
  --bundle --minify --format=esm --target=es2022 --outdir=example/built \
  --entry-names='[name]' --log-level=warning
npx --no-install esbuild dist/tree-worker.js --bundle --minify --format=esm \
  --target=es2022 --outfile=example/built/tree-worker.js --log-level=warning
cp example/*.html example/*.css tests/browser/*.html example/built/
