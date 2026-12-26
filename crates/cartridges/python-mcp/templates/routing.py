def tools_of(name: str) -> tuple[str, ...]:
    """The tools of the set `name`; ValueError for a set the profile lacks."""
    if name not in SETS:
        known = ", ".join(SETS) or "none"
        raise ValueError(f"no such tool set: {name} (sets: {known})")
    return SETS[name]


def forwarded(names: tuple[str, ...] | None = None) -> tuple[str, ...]:
    """The tools, among `names` (every tool when None), a gateway forwards."""
    chosen = tuple(ROUTES) if names is None else names
    return tuple(n for n in chosen if ROUTES[n] == "worker")
