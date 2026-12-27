#!/usr/bin/env bash
# The Lean gates: every rule has the proof the catalogue claims
# (`check-proofs.sh`), valid models pass, broken fixtures
# (domain, platform and target) produce exactly the diagnostics recorded next
# to them, every target model passes the target gate,
# every domain model lowers to a platform model that passes the platform gate,
# the bounded views and procedures qed makes from every model are those the
# Lean view and procedure gates make (step 21e), which refuse wrong ones, and
# the trace of every generated directory passes the trace gate.
set -euo pipefail
cd "$(dirname "$0")/.."
qed=target/debug/qed
gate=lean/.lake/build/bin/qed-check
status=0

scripts/check-proofs.sh || { echo "FAIL: the proofs of the Lean gate"; status=1; }

for f in model/domain/*.tuml model/self/*.tuml model/units/*.tuml model/lexicon/*.tuml model/kinds/*.tuml model/fixtures/infusion.tuml model/pssm/*.tuml model/fixtures/gate/*.tuml; do
  # The case of PSSM's suite whose meaning is another in qed (model/pssm/suite.tuml):
  # its last state cannot be reached, as the gate says.
  [ "$f" = model/pssm/transition-011c.tuml ] && continue
  if QED_CHECK=$gate "$qed" check "$f" >/dev/null; then echo "pass: $f"
  else echo "FAIL (expected to pass): $f"; status=1; fi
done

for f in model/fixtures/gate/*.ir.json; do
  expected=${f%.ir.json}.expected.json
  if diff <("$gate" "$f" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), indent=2, sort_keys=True))') "$expected"; then
    echo "diagnostics as expected: $f"
  else
    echo "FAIL (diagnostics differ): $f"; status=1
  fi
done
# The example of the fUML and Alf conformance statement passes the gate.
examples=$(mktemp -d)
python3 - docs/reference/fuml-alf.md "$examples" <<'PY'
import re, sys
for i, block in enumerate(re.findall(r"```tuml\n(.*?)```", open(sys.argv[1]).read(), re.S)):
    open(f"{sys.argv[2]}/example-{i}.tuml", "w").write(block)
PY
for f in "$examples"/*.tuml; do
  if QED_CHECK=$gate "$qed" check "$f" >/dev/null; then echo "pass: docs/reference/fuml-alf.md ($(basename "$f"))"
  else echo "FAIL (expected to pass): docs/reference/fuml-alf.md ($(basename "$f"))"; status=1; fi
done
rm -r "$examples"

# Assemblies: the models of a directory checked together.
if QED_CHECK=$gate "$qed" check model/domain >/dev/null; then echo "assembly passes: model/domain"
else echo "FAIL (expected to pass): assembly model/domain"; status=1; fi
for d in model/fixtures/assembly/*/; do
  d=${d%/}
  if diff <(QED_CHECK=$gate "$qed" check "$d" --format json || true) "$d.expected.json"; then
    echo "assembly diagnostics as expected: $d"
  else
    echo "FAIL (assembly diagnostics differ): $d"; status=1
  fi
done
for f in model/fixtures/platform/*.psm.json; do
  expected=${f%.psm.json}.expected.json
  if diff <("$gate" --platform "$f" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), indent=2, sort_keys=True))') "$expected"; then
    echo "platform diagnostics as expected: $f"
  else
    echo "FAIL (platform diagnostics differ): $f"; status=1
  fi
done
for f in model/fixtures/targets/*.target.json; do
  expected=${f%.target.json}.expected.json
  if diff <("$gate" --target "$f" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), indent=2, sort_keys=True))') "$expected"; then
    echo "target diagnostics as expected: $f"
  else
    echo "FAIL (target diagnostics differ): $f"; status=1
  fi
done
for f in model/fixtures/language/*.language.json; do
  expected=${f%.language.json}.expected.json
  if diff <("$gate" --language "$f" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), indent=2, sort_keys=True))') "$expected"; then
    echo "language diagnostics as expected: $f"
  else
    echo "FAIL (language diagnostics differ): $f"; status=1
  fi
done
# A broken trace of the shop model: each trace rule, generated from
# model/self/trace.tuml, reports its own element (step 28c).
for f in model/fixtures/trace/*.trace.json; do
  expected=${f%.trace.json}.expected.json
  if diff <("$gate" --trace "$f" model/fixtures/shop.ir.json | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), indent=2, sort_keys=True))') "$expected"; then
    echo "trace diagnostics as expected: $f"
  else
    echo "FAIL (trace diagnostics differ): $f"; status=1
  fi
done
for f in model/targets/*.tuml; do
  if QED_CHECK=$gate "$qed" check "$f" >/dev/null; then echo "target passes: $f"
  else echo "FAIL (target expected to pass): $f"; status=1; fi
done
# Every domain model lowers for every deployment profile, and the result
# passes the platform gate (`qed lower` runs it).
for f in model/domain/*.tuml; do
  for profile in local cloud; do
    if QED_CHECK=$gate "$qed" lower "$f" --profile "$profile" >/dev/null; then
      echo "lowers and passes the platform gate: $f ($profile)"
    else
      echo "FAIL (lowering): $f ($profile)"; status=1
    fi
  done
done
# Each patch applies to the domain model its header names
# (`Patch for Sampler, …` → model/domain/sampler.tuml).
for p in model/patches/*.tpatch; do
  expected=model/fixtures/$(basename "${p%.tpatch}").tuml
  name=$(sed -n '1s/^Patch for \(.*\), version .*/\1/p' "$p" | tr 'A-Z ' 'a-z-')
  if QED_CHECK=$gate "$qed" apply "model/domain/$name.tuml" "$p" --dry-run | diff - "$expected" >/dev/null; then
    echo "patch applies and passes the gate: $p"
  else
    echo "FAIL (patch): $p"; status=1
  fi
done

# The procedure gate: on every model a fixed-size target accepts, the
# procedures of the transformation written in qed (before the target's
# rewrites) are exactly those of `Qed.Procedures.ofView`.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
agree=0
for f in model/domain/*.tuml model/fixtures/*.tuml model/fixtures/transform/*.tuml $(find model/sessions -name '*.tuml' | sort); do
  head -c 6 "$f" | grep -q '^Model' || continue
  "$qed" ir lower "$f" >"$work/m.json" 2>/dev/null || continue
  for t in c rust systemverilog; do
    "$qed" view "$f" --target "$t" >"$work/v.json" 2>/dev/null || continue
    "$qed" view "$f" --target "$t" --procedures --transformed >"$work/p.json"
    if "$gate" --procedures "$work/v.json" "$work/m.json" "$work/p.json" >"$work/d.json"; then
      agree=$((agree + 1))
    else
      echo "FAIL (procedures differ from the model's): $f ($t)"; head -c 600 "$work/d.json"; echo; status=1
    fi
  done
done
if [ "$agree" -ge 20 ]; then echo "procedures as the Lean gate makes them: $agree models and targets"
else echo "FAIL: only $agree models and targets checked by the procedure gate"; status=1; fi
# Self-test: each kind of wrong procedure is refused (P.Refines).
"$qed" parse model/domain/sampler.tuml >"$work/m.json"
"$qed" view model/domain/sampler.tuml --target c >"$work/v.json"
"$qed" view model/domain/sampler.tuml --target c --procedures --transformed >"$work/p.json"
for mutation in refused order guarded write range rule selection computation; do
  python3 - "$work/p.json" "$mutation" >"$work/wrong.json" <<'PY'
import json, sys
p = json.load(open(sys.argv[1]))
ps = p["machines"][0]["procedures"]
m = sys.argv[2]
if m == "refused":
    for q in ps: q["refused"] = []
elif m == "order":
    for q in ps: q["branches"].reverse()
elif m == "guarded":
    for q in ps:
        for b in q["branches"]: b["guarded"] = not b["guarded"]
elif m == "write":
    for q in ps:
        for b in q["branches"]:
            for w in b["writes"]: w["value"] = {"Constant": {"value": 0}}
elif m == "range":
    for q in ps:
        for a in q["arguments"]: a["range"] = None
elif m == "rule":
    for r in p["rules"]: r["value"] = {"Truth": {"value": True}}
elif m == "selection":
    for q in p["selections"]: q["condition"] = None
elif m == "computation":
    p["computations"].append({"operation": "made up", "cases": []})
print(json.dumps(p))
PY
  if "$gate" --procedures "$work/v.json" "$work/m.json" "$work/wrong.json" >"$work/d.json"; then
    echo "FAIL: wrong procedures ($mutation) pass the procedure gate"; status=1
  elif grep -q '"P.Refines"' "$work/d.json"; then
    echo "procedure gate refuses wrong $mutation: $(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["message"])' "$work/d.json")"
  else
    echo "FAIL: wrong procedures ($mutation) refused without P.Refines"; status=1
  fi
done

# The bounded-view gate: every view qed gives a fixed-size target is the one
# `Qed.ViewGate.viewOf` computes from the model.
views=0
for f in model/domain/*.tuml model/fixtures/*.tuml model/fixtures/transform/*.tuml $(find model/sessions -name '*.tuml' | sort); do
  head -c 6 "$f" | grep -q '^Model' || continue
  "$qed" ir lower "$f" >"$work/m.json" 2>/dev/null || continue
  for t in c rust systemverilog wit; do
    "$qed" view "$f" --target "$t" >"$work/v.json" 2>/dev/null || continue
    if "$gate" --view "$work/v.json" "$work/m.json" >"$work/d.json"; then
      views=$((views + 1))
    else
      echo "FAIL (view differs from the model's): $f ($t)"; head -c 600 "$work/d.json"; echo; status=1
    fi
  done
done
if [ "$views" -ge 20 ]; then echo "bounded views as the Lean gate makes them: $views models and targets"
else echo "FAIL: only $views models and targets checked by the view gate"; status=1; fi
# Self-test: each kind of wrong view is refused (B.Faithful).
"$qed" parse model/domain/pump.tuml >"$work/m.json"
"$qed" view model/domain/pump.tuml --target c >"$work/v.json"
for mutation in transition order range value machine; do
  python3 - "$work/v.json" "$mutation" >"$work/wrong.json" <<'PY'
import json, sys
v = json.load(open(sys.argv[1]))
c = v["classes"][0]
m = sys.argv[2]
if m == "transition":
    e = next(e for e in c["events"] if len(e["transitions"]) > 1)
    e["transitions"].pop()
elif m == "order":
    c["events"].reverse()
elif m == "range":
    k = next(x["kind"]["IntKind"] for x in c["values"] if "IntKind" in x["kind"])
    k["range"]["max"] += 1
elif m == "value":
    c["values"].pop()
elif m == "machine":
    c["machine"] = None
print(json.dumps(v))
PY
  if "$gate" --view "$work/wrong.json" "$work/m.json" >"$work/d.json"; then
    echo "FAIL: a wrong view ($mutation) passes the view gate"; status=1
  elif grep -q '"B.Faithful"' "$work/d.json"; then
    echo "view gate refuses wrong $mutation: $(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["message"])' "$work/d.json")"
  else
    echo "FAIL: a wrong view ($mutation) refused without B.Faithful"; status=1
  fi
done

# The trace gate: the trace of every directory generated from a domain model
# names only elements of that model, with spans in order (step 21e).
traces=0
for f in model/domain/*.tuml; do
  stem=$(basename "$f" .tuml)
  "$qed" parse "$f" >"$work/m.json"
  for d in generated/*/"$stem"; do
    [ -d "$d" ] || continue
    "$qed" trace "$f" --dir "$d" >"$work/t.json"
    if "$gate" --trace "$work/t.json" "$work/m.json" >"$work/d.json"; then
      traces=$((traces + 1))
    else
      echo "FAIL (trace): $d"; head -c 600 "$work/d.json"; echo; status=1
    fi
  done
done
if [ "$traces" -ge 9 ]; then echo "traces that pass the trace gate: $traces generated directories"
else echo "FAIL: only $traces generated directories traced"; status=1; fi
# Self-test: each kind of wrong trace is refused with its rule.
"$qed" parse model/domain/pump.tuml >"$work/m.json"
"$qed" trace model/domain/pump.tuml --dir generated/embedded/pump >"$work/t.json"
for mutation in X.Model X.Element X.Lines X.Order; do
  python3 - "$work/t.json" "$mutation" >"$work/wrong.json" <<'PY'
import json, sys
t = json.load(open(sys.argv[1]))
spans = next(f["spans"] for f in t["files"] if len(f["spans"]) > 2)
m = sys.argv[2]
if m == "X.Model":
    t["model"] = "Other"
elif m == "X.Element":
    spans[1]["element"] = "Pump.nothingOfThatName"
elif m == "X.Lines":
    spans[1]["last"] = spans[1]["first"] - 1
elif m == "X.Order":
    spans[1]["first"] = spans[0]["last"]
print(json.dumps(t))
PY
  if "$gate" --trace "$work/wrong.json" "$work/m.json" >"$work/d.json"; then
    echo "FAIL: a wrong trace ($mutation) passes the trace gate"; status=1
  elif grep -q "\"$mutation\"" "$work/d.json"; then
    echo "trace gate refuses $mutation: $(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["message"])' "$work/d.json")"
  else
    echo "FAIL: a wrong trace ($mutation) refused without $mutation"; status=1
  fi
done
exit $status
