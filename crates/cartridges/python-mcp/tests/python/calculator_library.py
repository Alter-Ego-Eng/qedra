"""A made-up library for the Calculator fixture (model/fixtures/calculator.tuml):
the functions the generated MCP server calls, one per operation."""

_LOG: list[tuple[str, int]] = []


def rectangle_area(width: float, depth: float) -> float:
    return round(width * depth, 2)


def time_to_fill(volume: int, flow_rate: int) -> int | None:
    minutes = volume * 60 // flow_rate
    return None if minutes > 525_600 else minutes


def mean_load(loads: list[int]) -> int | None:
    return sum(loads) // len(loads) if loads else None


def label(value: int, rounding: str, prefix: str) -> str:
    step = {"Down": value // 10 * 10, "Up": -(-value // 10) * 10}
    return f"{prefix}{step.get(rounding, round(value, -1))}"


def record_reading(tank: str, level: int) -> int:
    _LOG.append((tank, level))
    return len(_LOG)
