"""What a program relies on when it reads models it did not write."""

from __future__ import annotations

import dataclasses
import os
import pathlib
import pickle
import signal
import stat
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

import pytest

import qedra
from qedra.qed_types import encode

SHOP = """Model Shop, version 1, uses Catalog.

An Order has:
  - product: reference to Product
  - quantity: integer from 1 to 99, initially 1
"""
CATALOG = """Model Catalog, version 1.

A Product has:
  - code: text of at most 9 characters
"""
TEXTS = {"shop.tuml": SHOP, "catalog.tuml": CATALOG}


UNIX = pytest.mark.skipif(sys.platform == "win32", reason="the slow gate is a script of sh")


def slow_gate(directory: pathlib.Path) -> str:
    gate = directory / "qed-check"
    gate.write_text('#!/bin/sh\n[ "$1" = --version ] && exit 2\nexec sleep 600\n')
    gate.chmod(gate.stat().st_mode | stat.S_IXUSR)
    return str(gate)


def test_named_texts_resolve_each_other() -> None:
    checked = qedra.Workspace(TEXTS).check("shop.tuml")
    assert checked.verdict is qedra.Verdict.Passes
    assert checked.gate is not None
    assert checked.gate.startswith("qed-check ")
    alone = qedra.Workspace({"shop.tuml": SHOP}).check("shop.tuml")
    assert alone.verdict is qedra.Verdict.Fails


def test_problems_are_values() -> None:
    texts = {**TEXTS, "shop.tuml": SHOP.replace("Product\n", "Prodct\n")}
    (problem,) = qedra.Workspace(texts).check("shop.tuml").problems
    assert problem.severity is qedra.Severity.Error
    assert problem.location == qedra.Location(file="shop.tuml", line=4, column=27)
    assert problem.fixes[0].edit.text == "Product"
    with pytest.raises(dataclasses.FrozenInstanceError):
        problem.rule = "other"  # type: ignore[misc]
    assert pickle.loads(pickle.dumps(problem)) == problem  # noqa: S301


def test_documents_are_data() -> None:
    parsed = qedra.Workspace(TEXTS).parse("shop.tuml")
    assert parsed.content is not None
    model = qedra.load(parsed.content)
    assert model.uses == ("Catalog",)
    assert model.classes[0].attrs[1].range is not None
    # The types keep qed's own JSON, byte for byte.
    assert encode(model) == parsed.content.json
    assert qedra.data(parsed.content)["uses"] == ["Catalog"]


def test_without_a_gate_nothing_passes() -> None:
    checked = qedra.Workspace(TEXTS, gateless=True).check("shop.tuml")
    assert (checked.verdict, checked.gate) == (qedra.Verdict.NotChecked, None)


def test_misuse_is_an_exception() -> None:
    workspace = qedra.Workspace(TEXTS)
    with pytest.raises(qedra.MisuseError, match="no text named nothing"):
        workspace.check("nothing.tuml")
    with pytest.raises(qedra.MisuseError, match="no value it may have"):
        workspace.context("shop.tuml", "Everything")  # type: ignore[arg-type]
    with pytest.raises(qedra.MisuseError):
        qedra.Workspace(TEXTS, milliseconds=0)
    with pytest.raises(qedra.GateFailedError):
        qedra.Workspace(TEXTS, gate="/no/such/gate").check("shop.tuml")
    for error in (qedra.MisuseError, qedra.TimeLimitError, qedra.FaultError):
        assert issubclass(error, qedra.QedError)


@pytest.mark.skipif(os.name != "posix", reason="a shell script as the gate")
def test_a_call_ends_at_its_time_limit(tmp_path: pathlib.Path) -> None:
    workspace = qedra.Workspace(TEXTS, gate=slow_gate(tmp_path), milliseconds=500)
    start = time.monotonic()
    with pytest.raises(qedra.TimeLimitError, match="500 milliseconds"):
        workspace.check("shop.tuml")
    assert time.monotonic() - start < 30


@pytest.mark.skipif(os.name != "posix", reason="signals")
def test_a_signal_stops_a_call_and_other_threads_run(tmp_path: pathlib.Path) -> None:
    workspace = qedra.Workspace(TEXTS, gate=slow_gate(tmp_path), milliseconds=600_000)
    # It runs while the call waits: the lock is not held.
    timer = threading.Timer(1, signal.raise_signal, [signal.SIGINT])
    timer.start()
    with pytest.raises(KeyboardInterrupt):
        workspace.check("shop.tuml")


def test_hostile_texts_do_not_end_the_program() -> None:
    deep = f'{SHOP}\nRule "r" for an Order:\n  {"(" * 100_000}the quantity.\n'
    doubling = SHOP + "".join(
        f"\nThe q{'a' * (n + 1)} of an Order is the {q} times the {q}.\n"
        for n, q in enumerate(["quantity", *(f"q{'a' * (n + 1)}" for n in range(39))])
    )
    for text in (deep, doubling, "\0", "(" * 1000, "Model", "\ud7ff" * 1000):
        workspace = qedra.Workspace({**TEXTS, "shop.tuml": text})
        assert workspace.check("shop.tuml").verdict is qedra.Verdict.Fails
        assert workspace.apply("shop.tuml", text, fix=True).text is None
        workspace.fmt("shop.tuml")
        workspace.ir_lower("shop.tuml")


def test_a_panic_is_an_exception_and_says_nothing_else() -> None:
    # In a process of its own, whose standard error is read.
    program = (
        "import qedra\n"
        "from qedra import _core\n"
        "try:\n    _core._panic()\n"
        "except qedra.FaultError as e:\n    print(e)\n"
        "ws = qedra.Workspace({'m.tuml': 'Model M, version 1.\\n'})\n"
        "print(ws.parse('m.tuml').reads)\n"
    )
    done = subprocess.run(
        [sys.executable, "-c", program], capture_output=True, text=True, check=True
    )
    assert "as asked" in done.stdout
    assert done.stdout.endswith("True\n")
    assert done.stderr == ""


def test_many_threads_share_a_workspace() -> None:
    workspace = qedra.Workspace(TEXTS)
    expected = workspace.check("shop.tuml")
    with ThreadPoolExecutor(16) as pool:
        results = pool.map(lambda _: workspace.check("shop.tuml"), range(100))
        assert all(r == expected for r in results)


def test_a_patch_gives_the_new_text_and_its_review() -> None:
    patch = (
        "Patch for Shop, version 1.\n\nAdd:\n  An Order has:\n"
        "    - note: text of at most 9 characters\n"
    )
    workspace = qedra.Workspace(TEXTS)
    applied = workspace.apply("shop.tuml", patch)
    assert applied.verdict is qedra.Verdict.Passes
    assert applied.text is not None
    assert "note" in applied.text
    assert [t.path for t in applied.texts] == ["shop.tuml"]
    assert "note" in (workspace.review("shop.tuml", patch).page or "")


def test_a_patch_for_the_model_of_today() -> None:
    patch = (
        "Patch for Shop, version 1.\n\nAdd:\n  An Order has:\n"
        "    - note: text of at most 9 characters\n"
    )
    workspace = qedra.Workspace(TEXTS)
    rebased = workspace.rebase("shop.tuml", patch, SHOP)
    assert rebased.kept
    assert "Written against:" in (rebased.patch or "")
    # Nobody says what it was written against.
    unknown = workspace.rebase("shop.tuml", patch, "")
    assert unknown.patch is None
    assert "written against" in unknown.problems[0].message
    asked = workspace.ask("shop.tuml", "Which products are nice?")
    assert not asked.answered
    assert asked.problems[0].hint is not None
    with pytest.raises(qedra.MisuseError):
        workspace.ask("shop.tuml", "Where is Product used?", limit=-1)


def test_choices_are_enumerations() -> None:
    assert [v.value for v in qedra.Detail] == ["Structure", "Summary", "Full"]
