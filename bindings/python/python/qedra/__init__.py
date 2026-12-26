"""qed as a library: models as named texts, checked, changed and generated from.

>>> import qedra
>>> ws = qedra.Workspace({"box.tuml": "Model Box, version 1.\\n"})
>>> ws.parse("box.tuml").reads
True

What is wrong with a text is a problem of the result. An exception
(`QedError`) is a misuse, a time limit, a gate that cannot run, or a fault of
qed. The IR has its types in `qedra.qed_types`.
"""

from __future__ import annotations

from qedra._core import Workspace
from qedra._documents import data, load
from qedra._errors import (
    FaultError,
    GateFailedError,
    MisuseError,
    QedError,
    TimeLimitError,
)
from qedra._facts import Unknown, fact
from qedra.library_types import (
    Applied,
    Cause,
    Checked,
    Conflict,
    Correction,
    Detail,
    Document,
    Edit,
    Evaluated,
    Evaluation,
    Finding,
    Fix,
    Formatted,
    Generated,
    Judgement,
    Location,
    Lowered,
    Merged,
    Metamodel,
    Misfit,
    Outcome,
    Parsed,
    Problem,
    Reason,
    Relation,
    Reviewed,
    Severity,
    TextFile,
    Verdict,
    Way,
)

__all__ = [
    "Applied",
    "Cause",
    "Checked",
    "Conflict",
    "Correction",
    "Detail",
    "Document",
    "Edit",
    "Evaluated",
    "Evaluation",
    "FaultError",
    "Finding",
    "Fix",
    "Formatted",
    "GateFailedError",
    "Generated",
    "Judgement",
    "Location",
    "Lowered",
    "Merged",
    "Metamodel",
    "Misfit",
    "MisuseError",
    "Outcome",
    "Parsed",
    "Problem",
    "QedError",
    "Reason",
    "Relation",
    "Reviewed",
    "Severity",
    "TextFile",
    "TimeLimitError",
    "Unknown",
    "Verdict",
    "Way",
    "Workspace",
    "data",
    "fact",
    "load",
]
