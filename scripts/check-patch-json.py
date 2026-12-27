#!/usr/bin/env python3
"""Patches as JSON (step 63a), with a JSON Schema validator of others: every
patch of the repository, written as JSON by qed, is valid against the schema
qed prints, and is the same patch when it is read back; broken answers are
refused by the schema. Usage: check-patch-json.py QED_BINARY (needs `pip
install jsonschema`)."""

import copy
import glob
import json
import pathlib
import re
import subprocess
import sys
import tempfile

from jsonschema import Draft202012Validator

qed = sys.argv[1]
status = 0


def run(*args):
    done = subprocess.run([qed, *args], capture_output=True, text=True)
    return done.stdout if done.returncode == 0 else None


def fail(what):
    global status
    status = 1
    print(f"FAIL: {what}")


def schema(*extra):
    s = json.loads(run("grammar", "patch", "--format", "json-schema", *extra))
    Draft202012Validator.check_schema(s)
    return Draft202012Validator(s)


def examples():
    """The patches in the documentation."""
    for path in ["README.md", *sorted(glob.glob("docs/**/*.md", recursive=True))]:
        text = re.sub(r"````.*?````", "", pathlib.Path(path).read_text(), flags=re.S)
        for i, m in enumerate(re.finditer(r"^```tpatch\n(.*?)```", text, re.S | re.M)):
            yield f"{path} block {i + 1}", m.group(1)


def words(text):
    return " ".join(text.split())


def first(errors):
    return errors[0].message[:200] if errors else ""


any_model = schema()
files = [
    p
    for d in ("model", "docs", "bench")
    for p in sorted(glob.glob(f"{d}/**/*.tpatch", recursive=True))
]
patches = [(p, pathlib.Path(p).read_text()) for p in files] + list(examples())
# The model each patch of a session was written on.
on = {p: pathlib.Path(p).parent / "model" for p in files if p.startswith("model/sessions/")}
good, unread, named = 0, [], 0
with tempfile.TemporaryDirectory() as tmp:
    tmp = pathlib.Path(tmp)
    for label, text in patches:
        (tmp / "p.tpatch").write_text(text)
        data = run("patch", str(tmp / "p.tpatch"), "--format", "json")
        if data is None:
            unread.append(label)
            continue
        good += 1
        answer = json.loads(data)
        if errors := list(any_model.iter_errors(answer)):
            fail(f"{label} is not valid: {first(errors)}")
        # One line, as a service writes it.
        (tmp / "p.json").write_text(json.dumps(answer))
        back = run("patch", str(tmp / "p.json"))
        if back is None or back != run("patch", str(tmp / "p.tpatch")):
            fail(f"{label} is another patch after JSON")
        elif words(back) != words(text) and "tuml::" not in text:
            print(f"note: {label} is laid out in other words")
        kinds = {k for o in answer["patch"]["operations"] for k in o}
        last = label in on and not pathlib.Path(
            re.sub(r"round-(\d+)", lambda m: f"round-{int(m[1]) + 1}", label)
        ).exists()
        # A tool's record is not offered to an LLM.
        if last and "Original" not in kinds:
            model = on[label].read_text().strip()
            if pathlib.Path(model).exists():
                named += 1
                if errors := list(schema("--vocabulary", model).iter_errors(answer)):
                    fail(f"{label} is not valid for {model}: {first(errors)}")
print(f"{good} patches are the same after JSON, and valid; {named} for their model too")
# Rounds a session refuses for their syntax are the only ones that do not read.
print(f"{len(unread)} do not read as patches: {', '.join(unread)}")
if good < 200 or len(unread) > 12:
    fail("too few patches read")

shop = schema("--vocabulary", "model/domain/shop.tuml")
answer = {
    "refusal": None,
    "patch": {
        "model": "Shop",
        "version": 1,
        "description": None,
        "operations": [{"Removal": {"what": None, "name": "Customer"}}],
    },
}


def broken(what, change, validator=any_model):
    a = copy.deepcopy(answer)
    change(a)
    if validator.is_valid(a):
        fail(f"the schema accepts {what}")
    else:
        print(f"ok: the schema refuses {what}")


for v in (any_model, shop):
    if not v.is_valid(answer):
        fail("the schema refuses a patch that removes Customer")
refusal = {"refusal": {"elements": ["Order"], "reason": "It has no battery."}, "patch": None}
if not shop.is_valid(refusal):
    fail("the schema refuses a refusal")


def operation(o):
    return lambda a: a["patch"].update(operations=[o])


broken("an answer without a patch or null", lambda a: a.pop("patch"))
broken("a patch without operations", lambda a: a["patch"].update(operations=[]))
broken("another key", lambda a: a["patch"].update(note="x"))
broken("a version in words", lambda a: a["patch"].update(version="1"))
broken("an unknown operation", operation({"Delete": {"name": "Order"}}))
broken("two operations in one", operation({"Use": {"models": ["A"]}, "Change": {"declarations": ["B"]}}))
broken("an addition of nothing", operation({"Addition": {"declarations": []}}))
broken("a removal of no kind", operation({"Removal": {"what": "class", "name": "Order"}}))
broken("a patch for another model", lambda a: a["patch"].update(model="Pump"), shop)
broken("a patch for another version", lambda a: a["patch"].update(version=2), shop)
broken("removing what the model has not", operation({"Removal": {"what": None, "name": "Pump"}}), shop)
broken("removing from what the model has not", operation({"RemovalOfItems": {"target": "a Pump", "items": ["rate"]}}), shop)
sys.exit(status)
