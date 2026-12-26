"""A made-up library for the Register fixture (model/fixtures/register.tuml)."""

members = []


def join(member) -> int:
    members.append(member)
    return len(members)


def find_member(wanted: str, most: int) -> str | None:
    del most
    return next((m.name for m in members if m.email == wanted), None)


def members_at_level(level: int) -> int:
    return sum(m.level == level for m in members)
