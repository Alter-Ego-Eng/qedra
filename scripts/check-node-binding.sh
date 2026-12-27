#!/usr/bin/env bash
# The library for Node.js (step 60d): build the package, install it in a
# folder of its own, and check it: the shared cases byte for byte against the
# command, what programs rely on, the guide's examples, tsc with the strictest
# options and prettier on the package and its tests, the binding rustfmt- and
# clippy-clean. Needs the Lean gate, target/debug/qed, and node with npm
# (scripts/fetch-node.sh). Heavy: CI or aec.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)
exe=
case "$(uname -s)" in Linux | Darwin) ;; *) exe=.exe root=$(cygpath -m "$root") ;; esac
binding=$root/bindings/node
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$binding/build.sh" --locked
archive=$(ls "$binding"/*.tgz)
echo "package: $(basename "$archive"), $(wc -c <"$archive") bytes"
# From elsewhere, so that the installed package is the one tested.
cp "$binding"/tests/*.ts "$work"
cd "$work"
echo '{ "private": true, "type": "module" }' >package.json
npm install --ignore-scripts --no-audit --no-fund --silent "$archive"
echo "installed: $(du -sk node_modules/qedra | cut -f1) KiB"
node guide.ts "$root/docs/guide/library.md" .
cp -r "$binding"/node_modules/{@types,undici-types,typescript,@typescript} node_modules/
cp "$binding/tsconfig.json" options.json
cat >tsconfig.json <<'JSON'
{
  "extends": "./options.json",
  "compilerOptions": { "rootDir": ".", "noEmit": true, "allowImportingTsExtensions": true },
  "include": ["*.ts"]
}
JSON
node node_modules/typescript/bin/tsc
echo "tsc: the package as a program sees it, its tests and the guide's examples"
for example in example-*.ts; do node "$example" >/dev/null; done
export QED_ROOT=$root QED=${QED:-$root/target/debug/qed$exe}
QED_GATE=$(ls "$PWD"/node_modules/qedra/prebuilt/*/qed-check*)
[ -z "$exe" ] || QED_GATE=$(cygpath -m "$QED_GATE")
export QED_GATE
node --test --test-reporter=dot ./*.test.ts || node --test ./*.test.ts
echo "tests: $(basename "$archive")"
cd "$binding"
node node_modules/prettier/bin/prettier.cjs --no-config --check \
  "$root"/generated/self/typescript/*.ts src/*.ts tests ./*.json
cd native
cargo fmt --check
cargo clippy --quiet --locked --release --target-dir "${CARGO_TARGET_DIR:-target}" -- -D warnings
echo "tsc, prettier, rustfmt, clippy: bindings/node"
