"""Import the generated Calculator server, list its tools and call them
(scripts/check-mcp.sh). Needs the `mcp` package."""

import asyncio
import json
import sys

from calculator_mcp import contract
from calculator_mcp.server import create_server, server_of


def numbers(schema):
    """Every number of an input schema, with its path."""
    for name, prop in schema["properties"].items():
        items = prop.get("items", prop)
        if items.get("type") in ("integer", "number"):
            yield name, items


async def main() -> int:
    server = create_server()
    tools = await server.list_tools()
    names = sorted(t.name for t in tools)
    print("tools:", ", ".join(names))
    assert names == ["filling_time", "label", "last_level", "mean_load", "record_reading",
                     "rectangle_area", "utilisation"], names
    for t in tools:
        schema = t.inputSchema
        for name, prop in schema["properties"].items():
            assert prop.get("description"), f"{t.name}.{name} has no description"
        for name, n in numbers(schema):
            # A decimal may have one bound only, and either may be excluded.
            low = "minimum" in n or "exclusiveMinimum" in n
            high = "maximum" in n or "exclusiveMaximum" in n
            one = (t.name, name) == ("utilisation", "load")
            assert low and high != one, f"{t.name}.{name} has no range: {n}"
        assert t.annotations is not None
    by_name = {t.name: t for t in tools}
    assert by_name["record_reading"].annotations.readOnlyHint is False
    assert by_name["rectangle_area"].annotations.readOnlyHint is True
    width = by_name["rectangle_area"].inputSchema["properties"]["width"]
    assert (width["minimum"], width["maximum"], width["x-unit"]) == (0.1, 100, "metres"), width

    content = await server.call_tool("rectangle_area", {"width": 2.5, "depth": 4})
    print("rectangle_area:", content)
    text = json.dumps(content, default=str)
    assert "10.0" in text, text
    # Outside the range, more decimals than the resolution, a refusal: errors.
    for args in ({"width": 200, "depth": 1}, {"width": 1.234, "depth": 1}):
        try:
            await server.call_tool("rectangle_area", args)
        except Exception as e:  # the SDK's ToolError
            print("refused:", e)
        else:
            raise AssertionError(f"accepted {args}")
    try:
        await server.call_tool("mean_load", {"loads": []})
    except Exception as e:
        assert "refused" in str(e), e
    else:
        raise AssertionError("an empty mean was not refused")
    # The contract module alone: a library result outside the contract.
    class Broken:
        @staticmethod
        def rectangle_area(width, depth):
            return 20000.0
    from calculator_mcp.tools import TOOLS
    try:
        contract.call(TOOLS["rectangle_area"], Broken, {"width": 1, "depth": 1})
    except contract.ContractBroken as e:
        print("contract broken:", e)
    else:
        raise AssertionError("a result outside the contract was accepted")
    subset = await create_server(["label"]).list_tools()
    assert [t.name for t in subset] == ["label"]
    core = sorted(t.name for t in await server_of("core").list_tools())
    assert core == ["filling_time", "label", "rectangle_area"], core
    try:
        server_of("nightly")
    except ValueError as e:
        print("refused:", e)
    else:
        raise AssertionError("an unknown tool set was accepted")
    # The workspace of the tool call reaches the library; "not found" is a
    # result, not an error.
    await server.call_tool("record_reading", {"tank": "T1", "level": 120})
    found = json.dumps(await server.call_tool("last_level", {"tank": "T1"}), default=str)
    assert "120" in found and "default" in found, found
    missing = json.dumps(await server.call_tool("last_level", {"tank": "T9"}), default=str)
    assert "found" in missing, missing
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))
