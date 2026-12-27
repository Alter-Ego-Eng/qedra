#!/usr/bin/env bash
# Resources of the generated embedded code and hardware, per model: how close
# each comes to the least the model needs.
# - state: bits the model needs at least (each ranged integer, enumeration,
#   boolean and the current state, exactly) versus the bytes of the C state
#   (sizeof, with padding) and the flip-flops of the synthesised circuit;
# - code: .text of the C, at -Os, for the host and for a Cortex-M4
#   (arm-none-eabi-gcc), and the deepest stack frame of any function;
# - hardware: cells after synthesis (yosys).
# Prints a Markdown table; --json FILE also writes the numbers.
# Usage: scripts/measure-resources.sh [--json FILE]
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
json_out=
[ "${1:-}" = --json ] && json_out=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

rows=()
echo "| Model | State: least bits | Least bytes (byte-aligned fields) | C state, Cortex-M4 (bytes) | Rust state, Cortex-M4 (bytes) | Flip-flops | C .text host -Os (bytes) | C .text Cortex-M4 -Os (bytes) | Rust .text Cortex-M4 (bytes) | Deepest stack frame (bytes) | Cells |"
echo "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
for model in model/domain/pump.tuml model/domain/sampler.tuml model/domain/probe.tuml; do
  name=$(basename "$model" .tuml)
  "$qed" parse "$model" >"$work/$name.json"
  # The least bits: from the IR, for the class with the state machine.
  read -r bits octets cls < <(python3 -I - "$work/$name.json" <<'EOF'
import json, math, sys
m = json.load(open(sys.argv[1]))
enums = {e["id"]: len(e["literals"]) for e in m["enums"]}
def need(n): return max(1, math.ceil(math.log2(n))) if n > 1 else 0
def byte(bits): return 1 if bits <= 8 else 2 if bits <= 16 else 4 if bits <= 32 else 8
total = 0
octets = 0
for c in m["classes"]:
    if not c.get("statemachine"): continue
    for a in c["attrs"]:
        t = a["type"]; upper = a["multiplicity"]["upper"]
        if "PrimTypeRef" in t:
            p = t["PrimTypeRef"]["prim"]
            if p == "Int" and a["range"]:
                one = need(a["range"]["max"] - a["range"]["min"] + 1)
            elif p == "Bool": one = 1
            elif p == "String" and a["length"]: one = 8 * a["length"]
            else: one = 32
        elif "EnumTypeRef" in t: one = need(enums.get(t["EnumTypeRef"]["target"], 2))
        else: one = 32
        if upper is not None and upper > 1:
            # a list of at most `upper` values, and its count
            octets += byte(one) * upper + byte(need(upper + 1))
            one = one * upper + need(upper + 1)
        else:
            octets += byte(one) if one <= 32 else (one + 7) // 8
        total += one
    total += need(len(c["statemachine"]["states"]))
    octets += 1
    cls = c["name"]
print(total, octets, cls)
EOF
)
  "$qed" gen embedded --model "$model" --out "$work/$name" >/dev/null
  src=$work/$name/c-embedded
  printf '#include <stdio.h>\n#include "%s.h"\nint main(void){printf("%%zu\\n", sizeof(%s_t));return 0;}\n' "$name" "$name" >"$work/size.c"
  gcc -I "$src" "$work/size.c" -o "$work/size" && cstate=$("$work/size")
  # The state on the target (short enumerations on the Arm embedded ABI).
  if command -v arm-none-eabi-gcc >/dev/null; then
    printf '#include "%s.h"\n%s_t qed_state;\n' "$name" "$name" >"$work/state.c"
    arm-none-eabi-gcc -std=c11 -Os -mcpu=cortex-m4 -mthumb -c -I "$src" "$work/state.c" -o "$work/state.o"
    cstate=$((16#$(arm-none-eabi-nm -S "$work/state.o" | awk '/qed_state/{print $2}')))
  fi
  gcc -std=c11 -Os -fstack-usage -c -I "$src" "$src/$name.c" -o "$work/$name.o"
  host=$(size -A "$work/$name.o" | awk '$1==".text"{print $2}')
  stack=$(sort -t$'\t' -k2 -n "$work/$name.su" | tail -1 | cut -f2)
  arm=n/a
  if command -v arm-none-eabi-gcc >/dev/null; then
    arm-none-eabi-gcc -std=c11 -Os -mcpu=cortex-m4 -mthumb -c -I "$src" "$src/$name.c" -o "$work/$name.arm.o"
    arm=$(arm-none-eabi-size -A "$work/$name.arm.o" | awk '$1==".text"{print $2}')
  fi
  # no_std Rust on the same target: the state (size_of, through a static of
  # that size) and the code of the crate (.text, opt-level s).
  rstate=n/a; rtext=n/a
  if rustup target list --installed 2>/dev/null | grep -qx thumbv7em-none-eabihf; then
    crate=$work/$name/rust-no-std
    pkg=$(sed -n 's/^name = "\(.*\)"/\1/p' "$crate/Cargo.toml" | head -1)
    mkdir -p "$work/size-$name/src"
    printf '[package]\nname = "qed-size"\nversion = "0.0.0"\nedition = "2024"\n[lib]\ncrate-type = ["staticlib"]\n[dependencies]\nmodel = { package = "%s", path = "%s" }\n[workspace]\n[profile.release]\nopt-level = "s"\npanic = "abort"\n' "$pkg" "$crate" >"$work/size-$name/Cargo.toml"
    printf '#![no_std]\n#[unsafe(no_mangle)]\npub static QED_STATE: [u8; core::mem::size_of::<model::%s>()] = [0; core::mem::size_of::<model::%s>()];\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! { loop {} }\n' "$cls" "$cls" >"$work/size-$name/src/lib.rs"
    (cd "$work/size-$name" && CARGO_TARGET_DIR=$work/target cargo build -q --release --target thumbv7em-none-eabihf)
    rstate=$((16#$(arm-none-eabi-nm -S "$work/target/thumbv7em-none-eabihf/release/libqed_size.a" 2>/dev/null | awk '/QED_STATE/{print $2}')))
    (cd "$crate" && CARGO_TARGET_DIR=$work/target CARGO_PROFILE_RELEASE_OPT_LEVEL=s \
       cargo rustc -q --lib --release --target thumbv7em-none-eabihf -- --emit obj="$work/$name.rs.o")
    rtext=$(arm-none-eabi-size -A "$work/$name.rs.o" | awk '$1 ~ /^\.text/ {s+=$2} END {print s}')
  fi
  ffs=n/a; cells=n/a
  if command -v yosys >/dev/null \
     && "$qed" gen hardware --model "$model" --out "$work/$name-hw" >/dev/null 2>&1; then
    # The package first: the module names it.
    files=$(printf '%s ' "$work/$name-hw"/verilog/*_pkg.sv "$work/$name-hw"/verilog/"$name".sv)
    yosys -p "read_verilog -sv -DSYNTHESIS $files; synth -top $name; stat" >"$work/yosys.log" 2>&1 \
      || { tail -20 "$work/yosys.log" >&2; exit 1; }
    # The last statistics block: its cell count and its flip-flops.
    sed -n '/Printing statistics/h;/Printing statistics/!H;${x;p}' "$work/yosys.log" >"$work/stat.log"
    # yosys before 0.40: "Number of cells: N"; later: "N cells".
    cells=$({ grep -m1 -E 'Number of cells|^ +[0-9]+ +cells$' "$work/stat.log" || true; } | { grep -oE '[0-9]+' || true; } | head -1)
    cells=${cells:-n/a}
    # Flip-flop cells: "$_SDFFE_PP0N_ 41" (older) or "41 $_SDFFE_PP0N_" (newer).
    ffs=$({ grep -E 'DFF' "$work/stat.log" || true; } | { grep -oE '(^| )[0-9]+( |$)' || true; } | awk '{n+=$1} END {print n+0}')
  fi
  echo "| $name | $bits | $octets | $cstate | $rstate | $ffs | $host | $arm | $rtext | $stack | $cells |"
  rows+=("{\"model\":\"$name\",\"least bits\":$bits,\"least bytes\":$octets,\"c state bytes\":$cstate,\"rust state bytes\":\"$rstate\",\"rust text cortex-m4\":\"$rtext\",\"flip-flops\":\"$ffs\",\"c text host\":$host,\"c text cortex-m4\":\"$arm\",\"deepest stack frame\":$stack,\"cells\":\"$cells\"}")
done
if [ -n "$json_out" ]; then
  { echo "["; (IFS=$'\n'; echo "${rows[*]}") | sed '$!s/$/,/' | sed 's/^/  /'; echo "]"; } >"$json_out"
fi
