"""Edits of a building in its own IFC file, every other byte left as it was."""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from . import _core

__all__ = ["Choice", "Edited", "Refused", "edit", "look"]


@dataclass(frozen=True, slots=True)
class Choice:
    """What may answer a question: the `field` of the edit that answers it, and its `values`."""

    field: str
    values: tuple[str, ...]


class Refused(ValueError):  # noqa: N818 - what it says, as in the command
    """Nothing was done, and why: each reason in words for a person.

    Where the refusal is a question (how to treat a drawing that a type shares), `choices` says
    what may be answered, so that nobody reads it from the words.
    """

    def __init__(self, reasons: Sequence[str], choices: Sequence[Choice] = ()) -> None:
        super().__init__("; ".join(reasons))
        self.reasons = list(reasons)
        self.choices = list(choices)


@dataclass(frozen=True, slots=True)
class Edited:
    """The new file, and what was done: an instance of `Report` (`metamodels/edits.tuml`)."""

    data: bytes
    report: dict[str, Any]


def _reasons(e: ValueError) -> Refused:
    first = e.args[0] if e.args else str(e)
    asked = getattr(e, "choices", [])
    choices = [Choice(c["field"], tuple(c["values"])) for c in asked]
    return Refused(first if isinstance(first, list) else [str(first)], choices)


def look(data: bytes) -> dict[str, Any]:
    """The spaces, windows and doors of an IFC file, with their sizes in millimetres and square metres."""
    try:
        seen: dict[str, Any] = json.loads(_core.look(data))
    except ValueError as e:
        raise _reasons(e) from None
    return seen


def edit(data: bytes, edits: Sequence[Mapping[str, Any]]) -> Edited:
    """The file with all of `edits` made, in their order; or `Refused`, and none of them made."""
    change = json.dumps({"edits": [dict(e) for e in edits]})
    try:
        new, report = _core.edit(data, change)
    except ValueError as e:
        raise _reasons(e) from None
    return Edited(bytes(new), json.loads(report))
