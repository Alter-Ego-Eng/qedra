"""Facts, written for the library from what a program holds: dictionaries, and
the dataclasses that `qed gen types` makes."""

from __future__ import annotations

import datetime as dt
import enum
import json
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, fields, is_dataclass
from decimal import Decimal
from typing import Any, TypeAlias

Data: TypeAlias = Iterable[object]
"""Objects: each a dictionary with its `class`, its `name` and its `values`, a
dataclass of a model's types, or what `fact` makes of one."""


@dataclass(frozen=True, slots=True)
class Unknown:
    """A value that is not known, and why: `Unknown("no riser in the file")`.

    Of a list, `known` holds the items it is known to have.
    """

    reason: str
    known: tuple[object, ...] = ()


@dataclass(frozen=True, slots=True)
class Within:
    """A number known within limits: `Within(1.20, 0.01)`, give or take 0.01 in the
    unit of the model, or `Within(1.20, percent=0.5)`, a part of the value.

    The limits are ends that the value is never beyond, and not a standard
    deviation. `source` is said where a rule is undecided because of them.
    """

    value: int | float | str | Decimal
    limit: int | float | str | Decimal | None = None
    percent: int | float | str | Decimal | None = None
    source: str = ""

    def __post_init__(self) -> None:
        if (self.limit is None) == (self.percent is None):
            raise TypeError("a number is known within a limit or a percent: give one")


def fact(given: object, /, name: str | None = None, **values: object) -> dict[str, Any]:
    """An object of a dataclass as facts, with other values for some of its fields:
    `fact(step, riser=Unknown("not drawn"))`."""
    if not is_dataclass(given) or isinstance(given, type):
        raise TypeError(f"{type(given).__name__} is no dataclass of a model's types")
    made = _object(given)
    unknown = values.keys() - made["values"].keys()
    if unknown:
        raise TypeError(f"{made['class']} has no {', '.join(sorted(unknown))}")
    if name is not None:
        made["name"] = name
    made["values"].update((k, _written(v)) for k, v in values.items())
    return made


def encode(facts: Data) -> str:
    """The facts as the library reads them. Personal data is in them."""
    if isinstance(facts, (str, bytes, Mapping)) or not isinstance(facts, Iterable):
        raise TypeError("facts are a list of objects")
    return json.dumps([_written(f) for f in facts], allow_nan=False)


def _object(given: Any) -> dict[str, Any]:
    kind = type(given)
    values = {
        f.name.rstrip("_"): _written(getattr(given, f.name)) for f in fields(kind)
    }
    made = {"class": kind.__name__, "typed": True, "values": values}
    if isinstance(values.get("id"), (str, int)):
        made["name"] = str(values["id"])
    return made


def _written(value: Any) -> Any:
    if value is None or isinstance(value, (bool, int, float)):
        return value
    if isinstance(value, enum.Enum):
        return value.value
    if isinstance(value, str):
        return value
    if isinstance(value, Unknown):
        return {"unknown": value.reason, "known": [_written(v) for v in value.known]}
    if isinstance(value, Within):
        by, much = (
            ("within", value.limit)
            if value.percent is None
            else ("percent", value.percent)
        )
        return {
            "value": _written(value.value),
            by: _written(much),
            "source": value.source,
        }
    if isinstance(value, Decimal):
        return format(value, "f")
    if isinstance(value, dt.datetime):
        if value.tzinfo is None:
            raise TypeError("a moment without a time zone: say which, such as UTC")
        return value.astimezone(dt.timezone.utc).isoformat().replace("+00:00", "Z")
    if isinstance(value, dt.date):
        return value.isoformat()
    if isinstance(value, Mapping):
        return {str(k): _written(v) for k, v in value.items()}
    if isinstance(value, Iterable):
        return [_written(v) for v in value]
    if callable(getattr(value, "reveal", None)):
        # Personal data: the library is told, and does not repeat it.
        return _written(value.reveal())
    if is_dataclass(value) and not isinstance(value, type):
        return _object(value)
    raise TypeError(f"a fact cannot hold a {type(value).__name__}")
