"""A made-up context function for the Observatory fixture, named by
profiles/firestore.toml (`context = "observatory_tenancy:tenant"`).

A server binds the tenant of each request (its team's database, the caller's
roles) in a ContextVar; the generated store calls `tenant(request)` on every
repository call. None: the default database, and a trusted caller.
"""

from contextvars import ContextVar

from observatory_firestore.access import Request, Tenant

CURRENT: ContextVar[Tenant | None] = ContextVar("tenant", default=None)
CALLS: list[Request] = []


def tenant(request: Request) -> Tenant | None:
    CALLS.append(request)
    return CURRENT.get()
