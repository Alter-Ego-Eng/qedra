"""Check the generated Calculator package without the MCP SDK
(scripts/check-mcp.sh): the contract, the call within it with the context of
a tool call, optional results, the routing table and the tool sets. Needs
python3 only: neither the contract nor the routing imports the SDK."""

import sys

import calculator_context
import calculator_library
import calculator_wrapper
from calculator_mcp import contract, routing
from calculator_mcp.tools import TOOLS


def refused(f, error=ValueError) -> str:
    try:
        f()
    except error as e:
        return str(e)
    raise AssertionError("not refused")


def main() -> int:
    assert "mcp" not in sys.modules, "the contract or the routing imported the SDK"
    # The routing table covers every tool; the sets name known tools only.
    assert set(routing.ROUTES) == set(TOOLS), routing.ROUTES
    assert routing.ROUTES["mean_load"] == "worker" == TOOLS["mean_load"].runs
    assert routing.forwarded() == ("mean_load",), routing.forwarded()
    assert routing.tools_of("core") == ("rectangle_area", "filling_time", "label")
    assert all(set(m) <= set(TOOLS) for m in routing.SETS.values())
    print("refused:", refused(lambda: routing.tools_of("nightly")))

    # A call within the contract, with the workspace of the tool call.
    ws = calculator_context.Workspace("tanks")
    token = calculator_context.CURRENT.set(ws)
    try:
        def run(name, arguments, options=None):
            tool = TOOLS[name]
            call = contract.Call(tool, calculator_library,
                                 calculator_context.workspace(tool), "workspace")
            return calculator_wrapper.around(tool, arguments, options or {"detail": "brief"}, call)

        assert run("record_reading", {"tank": "T1", "level": 120})["result"] == 1
        found = run("last_level", {"tank": "T1"})
        assert found == {"tool": "last_level", "result": 120, "workspace": "tanks"}, found
        # Not found: a normal result, distinct from a refusal.
        missing = run("last_level", {"tank": "T2"})
        assert missing["result"] is None and missing["found"] is False, missing
        assert ws.calls == 3 and ws.readings == [("T1", 120)], ws
        print("refused:", refused(lambda: run("mean_load", {"loads": []})))
        print("refused:", refused(lambda: run("rectangle_area", {"width": 200, "depth": 1})))
        # A decimal's range may exclude a bound: a capacity of 0 is refused.
        assert run("utilisation", {"load": 5, "capacity": 10})["result"] == 0.5
        reason = refused(lambda: run("utilisation", {"load": 5, "capacity": 0}))
        assert "greater than 0 and at most 1000000" in reason, reason
        # A range with one bound: a load is at least 0, with no maximum, and
        # a utilisation above 1 is a result.
        assert run("utilisation", {"load": 3000, "capacity": 10})["result"] == 300
        reason = refused(lambda: run("utilisation", {"load": -1, "capacity": 10}))
        assert "must be at least 0" in reason, reason
        full = run("mean_load", {"loads": [10, 20]}, {"detail": "full"})
        assert full["result"] == 15 and full["runs"] == "worker", full
    finally:
        calculator_context.CURRENT.reset(token)
    assert TOOLS["last_level"].result.optional and not TOOLS["mean_load"].result.optional

    # Without a context, the library is called as before.
    class Plain:
        @staticmethod
        def rectangle_area(width, depth):
            return 20000.0
    print("contract broken:", refused(
        lambda: contract.Call(TOOLS["rectangle_area"], Plain)({"width": 1, "depth": 1}),
        contract.ContractBroken))
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
