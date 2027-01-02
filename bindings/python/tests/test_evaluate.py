"""Rules on facts from Python: dictionaries, dataclasses, unknown values."""

from __future__ import annotations

import datetime as dt
import json
from dataclasses import dataclass
from decimal import Decimal

import pytest

import qedra
from qedra import Cause, Outcome, Unknown, Within, fact

SHELF = """Model Shelves, version 1.

A Board has:
  - span: measure in metres with 2 decimals from 0.1 to 5
  - load: integer from 0 to 500
  - checked: moment
  - owner: optional text of at most 20 characters, personal data

Rule "short enough" for a Board:
  the span is at most 1.2.

Rule "signed" for a Board:
  the owner is absent or the length of the owner is at least 3.
"""


class Personal:
    """As the types of a model hold personal data."""

    def __init__(self, value: str) -> None:
        self._value = value

    def reveal(self) -> str:
        return self._value


@dataclass(frozen=True)
class Board:
    """As `qed gen types` writes it: a measure with decimals is a count."""

    id: str
    span: int
    load: int
    checked: dt.datetime
    owner: Personal | None = None


NOON = dt.datetime(2026, 12, 24, 12, tzinfo=dt.timezone.utc)


def outcomes(evaluated: qedra.Evaluated) -> dict[str, Outcome]:
    return {f"{j.object} {j.name}": j.outcome for j in evaluated.judgements}


def test_dictionaries_and_dataclasses_say_the_same() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    board = Board("b", 125, 10, NOON, Personal("Ada"))
    values = {"span": 1.25, "load": 10, "checked": NOON, "owner": "Ada"}
    for given in (
        board,
        {"class": "Board", "name": "b", "values": values},
        {"class": "Board", "name": "b", "values": {**values, "span": Decimal("1.25")}},
        {"class": "Board", "name": "b", "values": {**values, "span": "1.25"}},
    ):
        evaluated = workspace.evaluate("shelves.tuml", [given])
        assert evaluated.misfits == ()
        assert outcomes(evaluated) == {
            "b short enough": Outcome.Fails,
            "b signed": Outcome.Holds,
        }
        (finding,) = evaluated.judgements[0].findings
        assert (finding.measured, finding.difference) == ("1.25", "0.05")
        assert finding.unit == "metres"


def test_a_field_of_a_dataclass_may_be_unknown() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    board = Board("b", 100, 10, NOON)
    given = fact(board, name="top", span=Unknown("not drawn"))
    (span, _) = workspace.evaluate("shelves.tuml", [given]).judgements
    assert (span.object, span.outcome) == ("top", Outcome.Undecided)
    (reason,) = span.reasons
    assert (reason.cause, reason.feature, reason.text) == (
        Cause.Unknown,
        "span",
        "not drawn",
    )
    with pytest.raises(TypeError, match="Board has no depth"):
        fact(board, depth=1)


def test_a_number_may_be_known_within_limits() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    values = {"load": 10, "checked": NOON, "owner": "Ada"}

    def span(given: Within) -> qedra.Judgement:
        fact = {"class": "Board", "name": "b", "values": {**values, "span": given}}
        return workspace.evaluate("shelves.tuml", [fact]).judgements[0]

    assert span(Within(1.1, 0.01)).outcome is Outcome.Holds
    assert span(Within(Decimal("1.30"), percent=1)).outcome is Outcome.Fails
    undecided = span(Within("1.20", 0.01, source="a tape"))
    assert undecided.outcome is Outcome.Undecided
    (reason,) = undecided.reasons
    assert (reason.cause, reason.text) == (
        Cause.Uncertain,
        "give or take 0.01, a tape",
    )
    with pytest.raises(TypeError, match="give one"):
        Within(1.2)


def test_a_person_is_asked_and_answers() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    values: dict[str, object] = {"load": 10, "checked": NOON, "owner": "Ada"}
    given = {"class": "Board", "name": "b", "values": values}
    (inquiry,) = workspace.inquire("shelves.tuml", [given]).inquiries
    assert inquiry.question.startswith("What is the span of Board b, in metres")
    assert [d.name for d in inquiry.decides] == ["short enough"]

    def answer(text: str) -> qedra.Answered:
        return workspace.answer(
            "shelves.tuml", inquiry.class_name, inquiry.feature, text
        )

    refused = answer("long")
    assert refused.fact is None and "write a number" in (refused.refusal or "")
    read = answer("about 1.1")
    assert read.said == "from 1 to 1.2 metres"
    assert read.fact is not None
    values["span"] = json.loads(read.fact)
    assert not workspace.inquire("shelves.tuml", [given]).inquiries


def test_facts_that_do_not_fit_are_data() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    facts = [
        {
            "class": "Board",
            "name": "b",
            "values": {"span": 9, "load": "x", "wood": 1, "owner": "A" * 21},
        },
        {"class": "Table", "name": "t"},
    ]
    evaluated = workspace.evaluate("shelves.tuml", facts)
    assert [(m.object, m.feature, m.rule) for m in evaluated.misfits] == [
        ("t", None, "I.Class"),
        ("b", "span", "I.Range"),
        ("b", "load", "I.Type"),
        ("b", "wood", "I.Slot"),
        ("b", "owner", "I.Range"),
    ]
    # Personal data is not repeated.
    assert "AAA" not in evaluated.json
    assert set(outcomes(evaluated).values()) == {Outcome.Undecided}


def test_what_is_no_fact_is_an_exception() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    for wrong in ("text", {"class": "Board"}, [object()], [{"values": {"x": 1j}}]):
        with pytest.raises(TypeError):
            workspace.evaluate("shelves.tuml", wrong)
    with pytest.raises(TypeError, match="time zone"):
        workspace.evaluate("shelves.tuml", [dt.datetime(2026, 1, 1)])
    with pytest.raises(ValueError, match="JSON"):
        workspace.evaluate("shelves.tuml", [{"values": {"span": float("nan")}}])
    with pytest.raises(qedra.MisuseError):
        workspace.evaluate("shelves.tuml", [3])


def test_personal_data_is_shown_only_when_asked() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF})
    board = Board("b", 100, 10, NOON, Personal("Al"))
    hidden = workspace.evaluate("shelves.tuml", [board]).judgements[1]
    # That there is an owner, or that the name is too short.
    (_, finding) = hidden.findings
    assert (hidden.outcome, finding.hidden, finding.measured) == (
        Outcome.Fails,
        True,
        None,
    )
    shown = workspace.evaluate("shelves.tuml", [board], personal=True).judgements[1]
    assert (shown.findings[1].hidden, shown.findings[1].measured) == (False, "2")


def test_a_rule_that_takes_too_much_work_is_undecided() -> None:
    workspace = qedra.Workspace({"shelves.tuml": SHELF}, steps=2)
    evaluated = workspace.evaluate("shelves.tuml", [Board("b", 100, 10, NOON)])
    causes = {r.cause for j in evaluated.judgements for r in j.reasons}
    assert causes == {Cause.TooMuchWork}


def test_a_model_that_fails_is_not_evaluated() -> None:
    text = SHELF.replace("at most 1.2", "at most the length")
    evaluated = qedra.Workspace({"shelves.tuml": text}).evaluate("shelves.tuml", [])
    assert evaluated.verdict is qedra.Verdict.Fails
    assert evaluated.problems
    assert evaluated.judgements == ()
