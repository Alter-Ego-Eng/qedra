"""The documents of results, read."""

from __future__ import annotations

import json
from typing import Any

from qedra.library_types import Document, Metamodel
from qedra.qed_types import Model, decode


def load(document: Document) -> Model:
    """The model of a document, typed (`qedra.qed_types`)."""
    if document.metamodel is not Metamodel.Qed:
        raise ValueError(f"a {document.metamodel} is no model: read it with `data`")
    return decode(Model, document.json)


def data(document: Document) -> dict[str, Any]:
    """Any document as parsed JSON."""
    value = json.loads(document.json)
    if not isinstance(value, dict):
        raise TypeError("a document of qed is a JSON object")
    return value
