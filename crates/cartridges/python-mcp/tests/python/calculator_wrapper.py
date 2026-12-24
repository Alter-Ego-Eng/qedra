"""An example wrapper for the Calculator fixture: the hook a team writes once
for every tool (limits, envelopes, dispatch). The generated server calls
`around(tool, arguments, options, call)`; `call(arguments)` runs the library
within the tool's contract."""

from typing import Any, Callable, Mapping


def around(tool, arguments: Mapping[str, Any], options: Mapping[str, Any],
           call: Callable[[Mapping[str, Any]], Any]) -> Any:
    result = call(arguments)
    if options.get("detail") == "brief":
        return {"tool": tool.name, "result": result}
    units = {p.name: p.unit for p in tool.parameters if p.unit}
    return {"tool": tool.name, "result": result, "inputs": dict(arguments),
            "units": units, "result_unit": tool.result.unit}
