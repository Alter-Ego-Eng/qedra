"""Data files of a format of one's own, read and edited (step 50)."""

import json
import pathlib

import pytest

import qedra

EXCHANGE = pathlib.Path(__file__).resolve().parents[3] / "examples/exchange"
FILE = "data/stock.cat"
GRAMMAR = "grammars/catalogue.print.ebnf"
METAMODEL = "metamodels/catalogue.tuml"


@pytest.fixture(name="workspace")
def fixture_workspace() -> qedra.Workspace:
    names = (FILE, GRAMMAR, METAMODEL)
    return qedra.Workspace({n: (EXCHANGE / n).read_text() for n in names})


def test_a_file_is_read_as_the_command_reads_it(workspace: qedra.Workspace) -> None:
    read = workspace.read_data(FILE, GRAMMAR, METAMODEL)
    assert read.problems == ()
    assert read.gate is not None
    assert read.json == (EXCHANGE / "data/stock.json").read_text()
    lid = workspace.read_records(FILE, GRAMMAR, METAMODEL, ["#10"])
    assert lid.json is not None
    (record,) = json.loads(lid.json)
    assert record["referrerCount"] == 3


def test_an_edit_gives_the_bytes_the_command_gives(workspace: qedra.Workspace) -> None:
    edits = (EXCHANGE / "data/edits.json").read_text()
    edited = workspace.edit_data(FILE, GRAMMAR, METAMODEL, edits)
    assert edited.text == (EXCHANGE / "data/edited.cat").read_text()
    assert edited.json == (EXCHANGE / "data/report.json").read_text()


def test_what_cannot_be_done_is_a_problem(workspace: qedra.Workspace) -> None:
    refused = workspace.edit_data(FILE, GRAMMAR, METAMODEL, '{"remove": ["#10"]}')
    assert refused.text is None
    assert "still referred to by" in refused.problems[0].message
