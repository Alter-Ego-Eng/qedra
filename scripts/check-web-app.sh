#!/usr/bin/env bash
# The web application generated from the example
# (docs/guide/web-applications.md): it is the one committed; it compiles under
# the strictest options and is laid out as prettier does; what a browser
# receives has no licence but permissive ones and asks no other host; and in a
# real browser every flow of the model is followed, with axe on each screen and
# state, light and dark, wide and narrow. Pictures of each are left in
# DIR/screenshots when a DIR is given, for people to look at.
# Needs node 22.18 or later with npm, which installs what the lock files name,
# and the browser of Playwright (`npx playwright install --with-deps chromium`);
# without node only the committed files are checked, with a message, unless
# QED_REQUIRE_TOOLS=1. Usage: check-web-app.sh [DIR]
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=$(realpath "${QED:-target/debug/qed}")
root=$PWD
tests=$root/crates/cartridges/web-app/tests/web
team=$root/model/fixtures/application/web
"$qed" gen web --model model/fixtures/application/house-planner.tuml --check
has node "a web application" && has npm "a web application" || exit 0
if [ $# -gt 0 ]; then mkdir -p "$1"; work=$(realpath "$1")
else work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; fi
# The same places as in the repository, so that the team's files find the
# generated ones.
mkdir -p "$work/generated/web/house_planner" "$work/model/fixtures/application"
rm -rf "$work/generated/web/house_planner/web-app"
cp -r generated/web/house_planner/web-app "$work/generated/web/house_planner"
cp -r "$team" "$work/model/fixtures/application/"
# Its files only: what npm put beside them stays there.
find "$tests" -maxdepth 1 -type f -exec cp {} "$work" \;
# The view in three dimensions, which the team's files mount.
components/scene/build.sh
ln -sfn "$root/components" "$work/components"
cd "$work"
app=$work/generated/web/house_planner/web-app
ln -sfn generated/web/house_planner/web-app app
npm ci --ignore-scripts --no-audit --no-fund --loglevel error
(cd "$app" && npm ci --ignore-scripts --no-audit --no-fund --loglevel error)
prettier=node_modules/prettier/bin/prettier.cjs
node "$prettier" --no-config --check app/src app/index.html app/*.json app/vite.config.ts \
  model/fixtures/application/web ./*.ts ./*.js
(cd "$app" && node node_modules/typescript/bin/tsc)
node app/node_modules/typescript/bin/tsc -p .
node node_modules/eslint/bin/eslint.js
echo "tsc and eslint: the application, the team's files, the tests"
# Nothing copyleft in what a browser receives: what is installed for running.
(cd "$app" && node -e '
  const { packages } = JSON.parse(require("node:fs").readFileSync("package-lock.json", "utf8"));
  const kept = Object.entries(packages).filter(([path, p]) => path !== "" && !p.dev);
  const free = ["MIT", "ISC", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0", "0BSD"];
  for (const [path, p] of kept) {
    if (!free.includes(p.license)) throw new Error(`${path}: ${p.license}`);
  }
  console.log(`licences: ${kept.map(([path, p]) => `${path.replace("node_modules/", "")} ${p.license}`).join(", ")}`);
')
(cd "$app" && node node_modules/vite/bin/vite.js build --logLevel warn)
# The same page with a component that fails.
cp faulty.ts app/src/faulty.ts
sed -i.bak 's|from ".*/outside.ts"|from "./faulty.ts"|' app/src/main.ts
(cd "$app" && node node_modules/vite/bin/vite.js build --logLevel warn --outDir dist-faulty)
mv app/src/main.ts.bak app/src/main.ts; rm app/src/faulty.ts
if grep -rhoE "https?://[a-zA-Z0-9./-]+" app/dist | sort -u \
  | grep -vE '^http://www\.w3\.org/|^https://react\.dev/errors/?'; then
  echo "the page names another host" >&2; exit 1
fi
gzip -c app/dist/assets/*.js | wc -c | sed 's/$/ bytes of script, compressed/'
node units.ts
node node_modules/@playwright/test/cli.js test
