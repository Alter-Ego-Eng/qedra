"""The JSON that the types of every language read, write and refuse alike
(`cases.json`, shared with `typescript-types`), in Python: the same bytes, the
same words, and no value in them."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import contacts_types
import parcels_types

MODELS: dict[str, Any] = {"contacts": contacts_types, "parcels": parcels_types}
SECRET = "ada@example.org"


def main() -> None:
    cases = json.loads((Path(__file__).parent.parent / "cases.json").read_text())
    wrong = 0
    for case in cases:
        types = MODELS[case["model"]]
        expected = case.get("refuses") or case.get("writes", case["reads"])
        try:
            made = types.decode(getattr(types, case["type"]), case["reads"])
            given = types.encode(made)
        except types.DecodeError as e:
            given = str(e)
            assert SECRET not in given, given
            assert e.__context__ is None or SECRET not in repr(e.__context__)
        if given != expected:
            print(f"{case['type']} {case['reads'][:200]!r}\n  {given}\n  {expected}")
            wrong += 1
    if wrong:
        sys.exit(f"{wrong} cases differ")
    print(f"{len(cases)} cases of JSON: read, written and refused as they say")


main()
