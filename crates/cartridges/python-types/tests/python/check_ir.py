"""qed's own types in Python (generated/self/python) read and write its canonical
IR JSON byte for byte: every IR JSON of the repository, and what `qed parse` prints
of every model. Usage: check_ir.py ROOT QED"""

from __future__ import annotations

import copy
import subprocess
import sys
from pathlib import Path

from qed_types import Binary, DecodeError, Expr, Model, decode, encode


def binaries(e: Expr) -> int:
    match e:
        case Binary():
            return 1 + binaries(e.lhs) + binaries(e.rhs)
        case _:
            return 0


def refused(text: str, *words: str) -> None:
    try:
        decode(Model, text)
    except DecodeError as e:
        assert all(w in str(e) for w in words), e
        return
    raise AssertionError(f"accepted: {text[:60]}")


def main(root: Path, qed: str) -> None:
    files = 0
    for path in sorted(root.glob("model/**/*.json")):
        text = path.read_text()
        if not text.startswith("{") or '\n  "irVersion"' not in text:
            continue
        assert encode(decode(Model, text)) == text, path
        files += 1
    models = 0
    operators = 0
    for folder in ("model/domain", "model/fixtures", "model/self"):
        for path in sorted((root / folder).glob("*.tuml")):
            done = subprocess.run(
                [qed, "parse", str(path)], capture_output=True, text=True, check=False
            )
            if done.returncode != 0:
                continue
            model = decode(Model, done.stdout)
            assert encode(model) == done.stdout, path
            assert decode(Model, encode(model)) == model, path
            rules = [r for c in model.classes for r in c.invariants]
            operators += sum(binaries(r.expr) for r in rules)
            models += 1
            last = done.stdout
    assert files > 50 and models > 60 and operators > 100, (files, models, operators)
    refused(last.replace('"irVersion"', '"version2"', 1), "has a key", "irVersion")
    refused(last.replace('"irVersion": 1', '"irVersion": "1"', 1), "a whole number")
    refused("[]", "expected an object (Model)")
    assert copy.deepcopy(model) == model
    print(f"{files} files and {models} models: the same bytes after Python's types")


main(Path(sys.argv[1]), sys.argv[2])
