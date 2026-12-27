#!/usr/bin/env python3
"""The exported grammars accept every model and patch in the repository, and
reject malformed input. Usage: check-grammar.py QED_BINARY (needs `pip install lark`)."""
import glob, re, subprocess, sys
from lark import Lark
from lark.exceptions import LarkError

qed = sys.argv[1]

def grammar(start, *extra):
    text = subprocess.run([qed, "grammar", start, "--format", "lark", *extra],
                          check=True, capture_output=True, text=True).stdout
    return Lark(text, parser="earley")

def blocks(lang):
    for path in ["README.md", *glob.glob("docs/**/*.md", recursive=True)]:
        # Blocks nested in a ```` fence are examples of output, not models.
        text = re.sub(r"````.*?````", "", open(path).read(), flags=re.S)
        for i, m in enumerate(re.finditer(rf"^```{lang}\n(.*?)```", text, re.S | re.M)):
            yield f"{path} block {i + 1}", m.group(1)

status = 0
def expect(parser, label, text, ok):
    global status
    try:
        parser.parse(text)
        accepted = True
    except LarkError:
        accepted = False
    verdict = "accepts" if accepted else "rejects"
    good = accepted == ok
    if not good:
        status = 1
    print(f"{'ok' if good else 'FAIL'}: {verdict} {label}")

model = grammar("model")
target = grammar("target")
transformation = grammar("transformation")
targets = sorted(glob.glob("model/targets/*.tuml"))
transformations = sorted(glob.glob("model/transformations/*.tuml"))
# Sessions keep copies of the packages they use: each text is read once.
seen = set()
for path in sorted(glob.glob("model/**/*.tuml", recursive=True)):
    text = open(path).read()
    if path not in targets and path not in transformations and text not in seen:
        seen.add(text)
        expect(model, path, text, True)
for path in transformations:
    expect(transformation, path, open(path).read(), True)
expect(transformation, "a mapping without items (invalid)",
       "Transformation T, version 1, from A to B.\n\nMake a C from a D:\n", False)
for label, text in blocks("tuml"):
    parser = target if text.startswith("Target ") else \
        transformation if text.startswith("Transformation ") else model
    expect(parser, label, text, True)
expect(model, "a model without a version (invalid)", "Model Shop.\n", False)

for path in targets:
    expect(target, path, open(path).read(), True)
expect(target, "a type without its bits (invalid)",
       'Target C, version 1.\n\nIntegers are stored in the first type that holds their range:\n  - "int": signed, from 0 to 1\n', False)

patch = grammar("patch")
patches = sorted(glob.glob("model/patches/*.tpatch"))
for path in patches:
    expect(patch, path, open(path).read(), True)
for label, text in blocks("tpatch"):
    expect(patch, label, text, True)
expect(patch, "an unknown operation (invalid)", "Patch for Shop, version 1.\nDelete Order.\n", False)

shop = grammar("patch", "--vocabulary", "model/domain/shop.tuml")
# Each patch with the vocabulary of the domain model its header names.
for path in patches:
    text = open(path).read()
    name = re.match(r"Patch for (.*), version", text).group(1).lower().replace(" ", "-")
    vocabulary = shop if name == "shop" else grammar("patch", "--vocabulary", f"model/domain/{name}.tuml")
    expect(vocabulary, f"{path} with the {name} vocabulary", text, True)
expect(shop, "removing an attribute that does not exist (vocabulary)",
       "Patch for Shop, version 1.\nRemove from an Order:\n  - discount\n", False)
expect(shop, "a patch for another version (vocabulary)",
       "Patch for Shop, version 2.\nRemove Customer.\n", False)
expect(shop, "removing a transition that exists (vocabulary)",
       "Patch for Shop, version 1.\nRemove from state machine Lifecycle for an Order:\n  - on cancel, Placed becomes Cancelled\n", True)
sys.exit(status)
