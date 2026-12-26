"""The Python examples of `docs/guide/library.md` run as written."""

from __future__ import annotations

import pathlib
import re
from typing import Any

GUIDE = pathlib.Path(__file__).resolve().parents[3] / "docs/guide/library.md"


def test_the_examples_of_the_guide_run() -> None:
    examples = re.findall(r"^```python\n(.*?)^```$", GUIDE.read_text(), re.M | re.S)
    assert len(examples) >= 3
    names: dict[str, Any] = {}
    for example in examples:
        exec(example, names)  # noqa: S102
