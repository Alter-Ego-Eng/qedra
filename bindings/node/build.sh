#!/usr/bin/env bash
# Build the package of `qedra` for this platform into bindings/node: the
# generated modules (generated/self/typescript) go into src/generated, the
# binding and the Lean gate into prebuilt/PLATFORM, the JavaScript into dist;
# then `npm pack` makes the archive. Needs the gate (cd lean && lake build
# qed-check, or QED_CHECK), cargo and node with npm. Extra arguments go to
# cargo.
set -euo pipefail
cd "$(dirname "$0")"
root=../..
case "$(uname -s)" in Linux | Darwin) exe= ;; *) exe=.exe ;; esac
gate=${QED_CHECK:-$root/lean/.lake/build/bin/qed-check$exe}
[ -x "$gate" ] || { echo "build.sh: no gate at $gate: build it first (cd lean && lake build qed-check)" >&2; exit 2; }
rm -rf src/generated dist prebuilt ./*.tgz
mkdir -p src/generated
cp -r "$root"/generated/self/typescript/{errors.ts,library.ts,native.ts,library-types,qed-types} src/generated/
native=prebuilt/$(node -p 'process.platform + "-" + process.arch')
mkdir -p "$native"
target=${CARGO_TARGET_DIR:-$PWD/native/target}
cargo build --release --manifest-path native/Cargo.toml --target-dir "$target" "$@"
case "$(uname -s)" in
  Darwin) library=libqedra_node.dylib ;;
  Linux) library=libqedra_node.so ;;
  *) library=qedra_node.dll ;;
esac
cp "$target/release/$library" "$native/qedra.node"
name=qed-check$exe
cp "$gate" "$native/$name"
chmod 755 "$native/$name"
# Symbols of the gate, which only a debugger reads.
if [ -z "$exe" ] && command -v strip >/dev/null; then strip "$native/$name"; fi
cp "$root/LICENSE" .
python3 "$root/scripts/notices.py" native/Cargo.toml > THIRD-PARTY-NOTICES.txt
npm ci --ignore-scripts --no-audit --no-fund --silent
npx --no-install tsc
npm pack --silent
