"""The Python examples of the guide run as written."""

from __future__ import annotations

import pathlib
import re
from typing import Any

import pytest

GUIDE = pathlib.Path(__file__).resolve().parents[3] / "docs/guide"


@pytest.mark.parametrize(
    ("page", "least"), [("library.md", 3), ("evaluate.md", 1), ("own-cartridge.md", 1)]
)
def test_the_examples_of_the_guide_run(
    page: str, least: int, tmp_path: pathlib.Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    text = (GUIDE / page).read_text()
    # The models of the page, as files where the examples run.
    for model in re.findall(r"^```tuml\n(.*?)^```$", text, re.M | re.S):
        name = model.split()[1].rstrip(",").lower()
        (tmp_path / f"{name}.tuml").write_text(model)
    monkeypatch.chdir(tmp_path)
    examples = re.findall(r"^```python\n(.*?)^```$", text, re.M | re.S)
    assert len(examples) >= least
    names: dict[str, Any] = {}
    for example in examples:
        exec(example, names)  # noqa: S102
