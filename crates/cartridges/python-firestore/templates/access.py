# What `access.py` holds that is the same for every model, in parts: each starts
# after a line `#: name` and is what a `FixedPart` of that name writes
# (model/transformations/python-firestore.tuml), at the margin of its place.
#: requests
@dataclass(frozen=True)
class Request:
    """A call of a repository: the class, and `read` or `write`."""

    cls: str
    action: str


@dataclass(frozen=True)
class Tenant:
    """Where a call goes and who makes it: the database (None: the
    default) and the caller's roles (None: a trusted server)."""

    database: str | None = None
    roles: frozenset[str] | None = None
#: allowed
def allowed(roles: frozenset[str], cls: str, action: str) -> bool:
    """Whether one of the roles may read or write the class."""
    for role in roles:
        read, write = ROLES.get(role, (frozenset(), frozenset()))
        if cls in write or (action == "read" and cls in read):
            return True
    return False


def resolve(given: Any, default: str = DEFAULT_DATABASE) -> Tenant:
    """The tenant of a call from what the context function gave."""
    if given is None:
        return Tenant(default)
    if isinstance(given, str):
        given = Tenant(given)
    if not isinstance(given, Tenant):
        raise TypeError("the context gives a database id, a Tenant or None")
    database = given.database or default
    if not isinstance(database, str):
        raise TypeError("a database id is a text")
    return Tenant(database, given.roles)


def authorize(tenant: Tenant, cls: str, action: str) -> None:
    """Raise DeniedError when the tenant's roles do not allow the call."""
    if tenant.roles is not None and not allowed(tenant.roles, cls, action):
        raise DeniedError(f"no role of the caller may {action} {cls}")
#: callers
class Server:
    """The server itself as a caller, acting on its own: nothing is checked for it.
    Give `SERVER` on purpose; a missing identity is never taken for it."""


SERVER = Server()

# Who makes a call: the identity authentication gave, or the server.
Caller = str | Server


def identify(caller: Caller) -> str | None:
    """The caller's identity, None for the server; DeniedError when it is missing
    (None, an empty text), as for a user who is not signed in."""
    if isinstance(caller, Server):
        return None
    if not isinstance(caller, str) or not caller:
        raise DeniedError("a call names its caller")
    return caller


@dataclass(frozen=True)
class Holder:
    """Who holds an actor: on the documents of `cls` (None: every caller), the
    caller named by their field `user`, or by the field `user` of a document of
    their subcollection `parts` whose fields have the `values`."""

    cls: str | None
    user: str | None = None
    parts: str | None = None
    values: tuple[tuple[str, Any], ...] = ()


@dataclass(frozen=True)
class Right:
    """A right of an actor, held on the documents of `on` (None: everywhere):
    the document itself, or the one its reference field `via` leads to; `up`
    counts the documents to go up first, 1 for the parent."""

    actor: str
    on: str | None = None
    via: str | None = None
    up: int = 0


@dataclass(frozen=True)
class QueryRight:
    """A right to ask a query, held where its `objects` say: each names a document
    the query is asked about, and the right the caller needs there; the parameter
    `caller` is the caller's identity."""

    actor: str
    objects: tuple[tuple[str, Right], ...] = ()
    caller: str | None = None


def moves(cls: str, changed: Mapping[str, Any]) -> bool:
    """Whether changing these values of a document may change who holds a right on
    it: the reference a right goes through, or the text that names a holder."""
    rights = RIGHTS.get((cls, "change"), ())
    if any(r.via in changed for r in rights if r.via is not None and r.up == 0):
        return True
    return any(name in changed for name in holder_names(cls))


def holder_names(cls: str) -> set[str]:
    """The texts of a document that name who holds an actor on it (the author of a
    comment, the user of a space)."""
    holders = [h for hs in HOLDERS.values() for h in hs if h.cls == cls]
    return {h.user for h in holders if h.user is not None and h.parts is None}
