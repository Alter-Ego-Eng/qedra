# What `store.py` holds when the model says who may do what, in parts: each starts
# after a line `#: name` and is what a `FixedPart` of that name writes
# (model/transformations/python-firestore.tuml), at the margin of its place.
#: scope
"""The document on which a right's actor is held, its class and path; None when
held everywhere, or when the field leading to it is empty. `docs` are the
values of the documents read so far, by path."""
if right.on is None:
    return None
at = path.rsplit("/", 2 * right.up)[0]
if right.via is None:
    return (right.on, at)
if at not in docs:
    docs[at] = client.document(at).get(transaction=tx).to_dict() or {}
target = docs[at].get(right.via)
return None if target is None else (right.on, str(target))
#: source
"""What tells whether a right holds on the document at `path`: the reference it
follows from there, or the document it looks at. Documents of a list with the
same sources have the same answer, read once."""
if right.on is None:
    return None
if right.via is not None and right.up == 0:
    return str(data.get(right.via))
return path.rsplit("/", 2 * right.up)[0]
#: holds
"""Whether the caller holds one of `actors`: by their credentials (`roles`), as
every caller, or on the document `where` (its class and path; `data`, its
values when they are known)."""
for actor in sorted(actors):
    holders = access.HOLDERS.get(actor, ())
    if not holders and roles is not None and actor in roles:
        return True
    for h in holders:
        if h.cls is None:
            return True
        if where is None or h.cls != where[0] or h.user is None:
            continue
        if h.parts is None:
            if data is None:
                data = client.document(where[1]).get(transaction=tx).to_dict()
            if (data or {}).get(h.user) == caller:
                return True
            continue
        query = client.collection(f"{where[1]}/{h.parts}")
        query = query.where(filter=FieldFilter(h.user, "==", caller))
        for field, value in h.values:
            query = query.where(filter=FieldFilter(field, "==", value))
        if list(query.limit(1).get(transaction=tx)):
            return True
return False
#: allowed_by
"""Whether a right of the action on the class lets the caller do it on the
document at `path`, whose values are `data`."""
docs = {path: data}
for right in access.RIGHTS.get((cls, action), ()):
    where = _scope(client, tx, right, path, docs)
    known = docs.get(where[1]) if where is not None else None
    actors = access.SPECIFIC[right.actor]
    if _holds(client, tx, caller, roles, actors, where, known):
        return True
return False
#: get_checked
"""The document at `path`, or None; DeniedError if the caller may not
read it."""
access.identify(caller)
client = self.client(shape.name, "read")
snap = client.document(path).get()
if not snap.exists:
    return None
data = snap.to_dict() or {}
self.allow(client, None, caller, shape.name, "read", path, data)
return _wrap(shape, cls, snap)
#: change_allowed
stored = snap.to_dict() or {}
self.allow(client, tx, caller, shape.name, "change", path, stored)
if access.moves(shape.name, data):
    merged = {**stored, **data}
    self.allow(client, tx, caller, shape.name, "change", path, merged)
self.allow_names(caller, shape.name, data)
#: allow
"""Raise DeniedError unless the caller may do the action on the document at
`path`; the server may."""
who = access.identify(caller)
if who is None:
    return
roles = self.roles(cls, action)
if not _allowed(client, tx, who, roles, cls, action, path, data):
    raise DeniedError(f"the caller may not {action} this {cls}")
#: allow_names
"""Raise DeniedError when the caller writes someone else's name where a
document says who holds an actor on it: whatever right lets them write, they
write in their own name."""
who = access.identify(caller)
given = [data.get(name) for name in access.holder_names(cls)]
if who is not None and any(name not in (None, who) for name in given):
    raise DeniedError(f"the caller writes a {cls} in their own name only")
#: signed
def signed(self, shape: Shape, value: Any, caller: access.Caller) -> Any:
    """The object with the caller as its creator, given or left out; the server
    says who it creates it for."""
    who = access.identify(caller)
    for name in access.CREATORS.get(shape.name, ()):
        given = getattr(value, name)
        if who is None and not given:
            raise InvalidError(f"the server gives the {name} of a {shape.name}")
        if who is not None and given not in ("", who):
            raise DeniedError(f"the caller creates a {shape.name} as themselves")
        if who is not None:
            value = replace(value, **{name: who})
    return value
#: keep_creators
"""Raise DeniedError when a caller changes who created a document."""
for name in access.CREATORS.get(shape.name, ()):
    if name in data and access.identify(caller) is not None:
        raise DeniedError(f"the {name} of a {shape.name} never changes")
    if name in data and not data[name]:
        raise InvalidError(f"the server gives the {name} of a {shape.name}")
#: allow_copies
"""Raise DeniedError unless the caller may read the documents whose values
`data` copies: a copy shows them."""
for reference, cls in sorted({(c.reference, c.source) for c in shape.copies}):
    path = data.get(reference)
    if path is not None and access.identify(caller) is not None:
        source = _require(client, tx, path)
        self.allow(client, tx, caller, cls, "read", path, source)
#: readable
"""The documents the caller may read, in their order: whether the caller holds
an actor on a document is read once per document."""
who = access.identify(caller)
if who is None:
    return list(snaps)
roles = self.roles(cls, "read")
seen: dict[tuple[Any, ...], bool] = {}
out = []
for snap in snaps:
    path, data = snap.reference.path, snap.to_dict() or {}
    rights = access.RIGHTS.get((cls, "read"), ())
    key = tuple(_source(r, path, data) for r in rights)
    if key not in seen:
        args = (client, None, who, roles, cls, "read", path, data)
        seen[key] = _allowed(*args)
    if seen[key]:
        out.append(snap)
return out
#: ask
"""Raise DeniedError unless the caller may ask the query with the parameters
`given`; the server may."""
who = access.identify(caller)
if who is None:
    return
client = self.client(cls, "read")
roles = self.roles(cls, "read")
for right in access.QUERY_RIGHTS.get(query, ()):
    if right.caller is not None and given[right.caller] != who:
        continue
    actors = access.SPECIFIC[right.actor]
    docs: dict[str, Mapping[str, Any]] = {}
    places: list[tuple[str, str] | None] = []
    for name, r in right.objects:
        places.append(_scope(client, None, r, str(given[name]), docs))
    asked = places or [None]
    if all(_holds(client, None, who, roles, actors, w) for w in asked):
        return
raise DeniedError(f"the caller may not ask {query}")
