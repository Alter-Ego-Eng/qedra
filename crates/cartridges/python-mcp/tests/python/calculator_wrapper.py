"""An example wrapper for the Calculator fixture: the hook a team writes once
for every tool (limits, envelopes, dispatch). The generated server calls
`around(tool, arguments, options, call)`; `call(arguments)` runs the library
within the tool's contract, and `call.context` is the caller's workspace."""

from typing import Any, Mapping


def around(tool, arguments: Mapping[str, Any], options: Mapping[str, Any], call) -> Any:
    result = call(arguments)
    envelope = {"tool": tool.name, "result": result, "workspace": call.context.name}
    if tool.result.optional and result is None:
        envelope["found"] = False
    if options.get("detail") == "brief":
        return envelope
    units = {p.name: p.unit for p in tool.parameters if p.unit}
    return {**envelope, "inputs": dict(arguments), "units": units,
            "result_unit": tool.result.unit, "runs": tool.runs}
