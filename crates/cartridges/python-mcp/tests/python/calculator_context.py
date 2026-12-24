"""A made-up context factory for the Calculator fixture: the caller's
workspace, bound per request in a ContextVar, as a cloud deployment binds it.
The generated server calls `workspace(tool)` once per tool call and gives what
it returns to the library as the keyword `workspace`."""

from contextvars import ContextVar
from dataclasses import dataclass, field


@dataclass
class Workspace:
    name: str
    readings: list[tuple[str, int]] = field(default_factory=list)
    calls: int = 0


CURRENT: ContextVar[Workspace] = ContextVar("workspace", default=Workspace("default"))


def workspace(tool) -> Workspace:
    ws = CURRENT.get()
    ws.calls += 1
    return ws
