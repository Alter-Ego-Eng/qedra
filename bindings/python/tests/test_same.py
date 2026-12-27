"""The library gives what the command prints, byte for byte.

The cases are those of `bindings/cases.json`, which every binding runs.
"""

from __future__ import annotations

import json
import os
import pathlib
import subprocess
from collections.abc import Iterator
from typing import Any

import pytest

import qedra

ROOT = pathlib.Path(__file__).resolve().parents[3]
QED = pathlib.Path(os.environ.get("QED", ROOT / "target/debug/qed"))
(GATE,) = (pathlib.Path(qedra.__file__).parent / "bin").glob("qed-check*")


def texts(directory: str, ends: str) -> dict[str, str]:
    files = sorted((ROOT / directory).iterdir())
    return {f.name: f.read_text() for f in files if f.name.endswith(ends)}


def cases(group: dict[str, Any]) -> Iterator[tuple[dict[str, str], str, str | None]]:
    """The texts, the file and the patch of each case."""
    for session in group.get("sessions", []):
        directory = f"model/sessions/{session}"
        model = pathlib.PurePosixPath((ROOT / directory / "model").read_text().strip())
        for patch in texts(directory, ".tpatch").values():
            yield texts(str(model.parent), ".tuml"), model.name, patch
    if "directory" not in group:
        return
    files = texts(group["directory"], group["files"])
    every = dict(files)
    if "with" in group:
        every |= texts(group["with"], ".tuml")
    for name in group.get("texts", []):
        every[name] = (ROOT / group["directory"] / name).read_text()
    if group.get("profiles"):
        profiles = texts("profiles", ".toml")
        every |= {f"profiles/{name}": text for name, text in profiles.items()}
    for file in files:
        if group.get("facts"):
            # The facts of a model are beside it.
            facts = (ROOT / group["directory"] / file).with_suffix(".json")
            yield {**every, "facts.json": facts.read_text()}, file, None
            continue
        yield every, file, None


def command(
    directory: pathlib.Path,
    given: tuple[dict[str, str], str, str | None],
    call: dict[str, Any],
) -> str | dict[str, str]:
    """What the command prints or writes for the same call."""
    every, file, patch = given
    for name, text in every.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, newline="\n")
    if patch is not None:
        (directory / "patch").write_text(patch, newline="\n")
    done = subprocess.run(
        [QED, *(a.replace("{file}", file) for a in call["command"])],
        cwd=directory,
        env={**os.environ, "QED_CHECK": str(GATE)},
        capture_output=True,
        text=True,
        check=False,
    )
    if call["gives"] == "files":
        # One that refuses after some cartridges has written theirs.
        out = directory / "out"
        files = (
            [f for f in out.rglob("*") if f.is_file()] if not done.returncode else []
        )
        return {f.relative_to(out).as_posix(): f.read_text() for f in files}
    if "written" in call:
        # A command that refuses writes nothing.
        written = directory / call["written"].replace("{file}", file)
        return "" if done.returncode else written.read_text()
    return done.stdout


def library(
    workspace: qedra.Workspace,
    given: tuple[dict[str, str], str, str | None],
    call: dict[str, Any],
) -> str | dict[str, str]:
    every, file, patch = given
    names: dict[str, Any] = {"{file}": file, "{patch}": patch}
    if "facts.json" in every:
        names["{facts}"] = json.loads(every["facts.json"])

    def given_as(value: Any) -> Any:
        if isinstance(value, list):
            return [given_as(v) for v in value]
        if not isinstance(value, str):
            return value
        # `text:NAME` is the text of that name.
        if value.startswith("text:"):
            return every[value.removeprefix("text:")]
        return names.get(value, value)

    arguments = {name: given_as(value) for name, value in call["arguments"].items()}
    result = getattr(workspace, call["operation"])(**arguments)
    if call["gives"] == "files":
        return {f.path: f.text for f in result.files}
    value = getattr(result, call["gives"])
    return value.json if isinstance(value, qedra.Document) else value or ""


GROUPS: list[dict[str, Any]] = json.loads((ROOT / "bindings/cases.json").read_text())


@pytest.mark.skipif(not QED.exists(), reason="the qed command is not built")
@pytest.mark.parametrize("group", GROUPS, ids=lambda g: g.get("directory", "sessions"))
def test_the_library_gives_what_the_command_prints(
    group: dict[str, Any], tmp_path: pathlib.Path
) -> None:
    count = 0
    for number, given in enumerate(cases(group)):
        workspace = qedra.Workspace(given[0], milliseconds=600_000)
        for call in group["calls"]:
            if number and call.get("once"):
                continue
            count += 1
            printed = command(tmp_path / str(count), given, call)
            made = library(workspace, given, call)
            if "leading" in call and isinstance(printed, str) and isinstance(made, str):
                # `qed check .` names a file with the directory it was given.
                printed = printed.replace(call["leading"], "")
                made = made.replace(call["leading"], "")
            assert made == printed, (given[1], call["command"])
    assert count
