"""A made-up library for the Calculator fixture (model/fixtures/calculator.tuml):
the functions the generated MCP server calls, one per operation, each given
the caller's workspace (profiles/mcp.toml, `context`)."""


def rectangle_area(width: float, depth: float, workspace) -> float:
    return round(width * depth, 2)


def utilisation(load: float, capacity: float, workspace) -> float | None:
    share = load / capacity
    return None if share > 1000 else share


def time_to_fill(volume: int, flow_rate: int, workspace) -> int | None:
    minutes = volume * 60 // flow_rate
    return None if minutes > 525_600 else minutes


def mean_load(loads: list[int], workspace) -> int | None:
    return sum(loads) // len(loads) if loads else None


def label(value: int, rounding: str, prefix: str, workspace) -> str:
    step = {"Down": value // 10 * 10, "Up": -(-value // 10) * 10}
    return f"{prefix}{step.get(rounding, round(value, -1))}"


def record_reading(tank: str, level: int, workspace) -> int:
    workspace.readings.append((tank, level))
    return len(workspace.readings)


def last_level(tank: str, workspace) -> int | None:
    levels = [level for t, level in workspace.readings if t == tank]
    return levels[-1] if levels else None
