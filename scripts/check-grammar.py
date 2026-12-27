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

# An answer that says no, and free text before the answer (step 63b).
remove = "Patch for Shop, version 1.\nRemove Customer.\n"
no = "This cannot be done to Order and Customer, because:\n> The model says nothing of it.\n"
for label, parser in [("patch", patch), ("vocabulary", shop)]:
    expect(parser, f"a refusal ({label})", no, True)
    expect(parser, f"a refusal without names ({label})", "This cannot be done, because:\n> No.\n", True)
    expect(parser, f"a refusal without a reason ({label}, invalid)", "This cannot be done, because:\n", False)
    expect(parser, f"a patch then a refusal ({label}, invalid)", remove + no, False)
expect(shop, "a refusal about what does not exist (vocabulary)",
       "This cannot be done to Battery, because:\n> No.\n", False)
thought = grammar("patch", "--vocabulary", "model/domain/shop.tuml", "--free-text")
line = "Answer to qed:\n"
for label, text, ok in [
    ("the answer alone", line + remove, True),
    ("free text, then a patch", "The customer goes: it's unused.\n\n" + line + remove, True),
    ("free text, then a refusal", "Hmm.\n  Answer to qed: \t\n" + no, True),
    ("the delimiter inside lines of the free text",
     'I end with "Answer to qed:".\n> Answer to qed:\nAnswer to qed: soon\nAnswer to\n' + line + remove, True),
    ("a draft in the free text", remove + "No.\n" + line + no, True),
    ("no delimiter (invalid)", "Here it is.\n" + remove, False),
    ("the delimiter twice (invalid)", line + "So:\n" + line + remove, False),
    ("free text after the answer (invalid)", line + remove + "It does what was asked.\n", False),
    ("two patches (invalid)", line + remove + remove, False),
    ("a patch and a refusal (invalid)", line + remove + no, False),
    ("nothing after the delimiter (invalid)", "Hmm.\n" + line, False),
]:
    expect(thought, f"free text first: {label}", text, ok)
sys.exit(status)
