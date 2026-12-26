"""qed as a library: models as named texts, checked, changed and generated from.

>>> import qedra
>>> ws = qedra.Workspace({"box.tuml": "Model Box, version 1.\\n"})
>>> ws.parse("box.tuml").reads
True

What is wrong with a text is a problem of the result. An exception
(`QedError`) is a misuse, a time limit, a gate that cannot run, or a fault of
qed.
"""

from __future__ import annotations

from qedra._core import Workspace
from qedra._documents import load
from qedra._results import (
    Applied,
    Checked,
    Correction,
    Detail,
    Document,
    Edit,
    Evaluation,
    FaultError,
    Fix,
    Formatted,
    GateFailedError,
    Generated,
    Location,
    Lowered,
    Metamodel,
    MisuseError,
    Parsed,
    Problem,
    QedError,
    Reviewed,
    Severity,
    TextFile,
    TimeLimitError,
    Verdict,
)

__all__ = [
    "Applied",
    "Checked",
    "Correction",
    "Detail",
    "Document",
    "Edit",
    "Evaluation",
    "FaultError",
    "Fix",
    "Formatted",
    "GateFailedError",
    "Generated",
    "Location",
    "Lowered",
    "Metamodel",
    "MisuseError",
    "Parsed",
    "Problem",
    "QedError",
    "Reviewed",
    "Severity",
    "TextFile",
    "TimeLimitError",
    "Verdict",
    "Workspace",
    "load",
]
