"""The documents of results as data.

The one place where the types of qed's metamodels are to be plugged in (step
60, level 1): `load` then gives an object of the class that
`document.metamodel` names, instead of plain JSON.
"""

from __future__ import annotations

import json
from typing import Any

from qedra._results import Document


def load(document: Document) -> dict[str, Any]:
    """The document as parsed JSON (`docs/reference/ir.md` has its schema)."""
    data = json.loads(document.json)
    if not isinstance(data, dict):
        raise TypeError("a document of qed is a JSON object")
    return data
