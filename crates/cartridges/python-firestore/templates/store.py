# What `store.py` holds that is the same for every model, in parts: each starts
# after a line `#: name` and is what a `FixedPart` of that name writes
# (model/transformations/python-firestore.tuml), at the margin of its place.
#: helpers
def _check(query: str, given: Iterable[Any]) -> None:
    for v, x in zip(PARAMETERS[query], given, strict=True):
        contract.check(v, x)


def _collection(shape: Shape, parent: str | None) -> str:
    return shape.collection if parent is None else f"{parent}/{shape.collection}"


def _require(client: Any, tx: Any, path: str) -> dict[str, Any]:
    """The data of a document that must exist."""
    snap = client.document(path).get(transaction=tx)
    if not snap.exists:
        raise NotFoundError(f"no document at {path}")
    return snap.to_dict() or {}


def _token(shape: Shape, snap: Any) -> Any:
    if shape.concurrency == "update-time":
        return snap.update_time
    if shape.concurrency == "version":
        return (snap.to_dict() or {}).get(contract.VERSION)
    return None


def _wrap(shape: Shape, cls: type[T], snap: Any) -> Read[T]:
    value = contract.value_of(shape, cls, snap.to_dict() or {})
    return Read(value, snap.id, snap.reference.path, _token(shape, snap))
#: referrers
"""The documents of `shape` whose `field` refers to `path`, at most `limit`."""
if shape.parent is None:
    source = client.collection(shape.collection)
else:
    source = client.collection_group(shape.collection)
query = source.where(filter=FieldFilter(field, "==", path)).limit(limit)
return list(query.get(transaction=tx))
#: fill
def _fill(client: Any, tx: Any, shape: Shape, data: dict[str, Any]) -> None:
    """Check that the documents `data` refers to exist, and copy their values."""
    for f in shape.fields:
        if f.kind != "reference" or f.name not in data:
            continue
        path = data[f.name]
        source = {} if path is None else _require(client, tx, path)
        for c in shape.copies:
            if c.reference == f.name:
                data[c.field] = source.get(c.attr)
#: dependents
"""The documents keeping copies of values `data` changes, with their new
copies; RefusedError when there are more than a transaction can write."""
out: list[tuple[Any, dict[str, Any]]] = []
for other in model.SHAPES.values():
    mine = [c for c in other.copies if c.source == shape.name]
    for reference in sorted({c.reference for c in mine}):
        given = [c for c in mine if c.reference == reference and c.attr in data]
        change = {c.field: data[c.attr] for c in given}
        if not change:
            continue
        for doc in _referrers(client, tx, other, reference, path, MAX_COPIES + 1):
            out.append((doc.reference, change))
        if len(out) > MAX_COPIES:
            more = f"more than {MAX_COPIES} documents copy what this changes"
            raise RefusedError(f"{path}: {more}")
return out
#: from
"""The query in its order, equal values by path, going on after a page."""
way = firestore.Query.DESCENDING if descending else firestore.Query.ASCENDING
query = query.order_by(v.name, direction=way).order_by("__name__")
if after is None:
    return query
key, path = contract.position(v, collection, parent, after)
return query.start_after({v.name: key, "__name__": client.document(path)})
#: page
"""The page of the first `limit` documents, and where to go on when there are
more."""
items = [_wrap(shape, cls, snap) for snap in snaps[:limit]]
if len(snaps) <= limit:
    return Page(items, None)
last = snaps[limit - 1]
return Page(items, contract.cursor(last.get(key), last.reference.path))
#: linked
def _linked(client: Any, snaps: Iterable[Any], field: str) -> dict[str, Any]:
    """The documents the references `field` lead to, by path, each read once and
    all together; NotFoundError when one is gone."""
    paths = {snap.get(field) for snap in snaps} - {None}
    refs = [client.document(path) for path in sorted(paths)]
    found = {snap.reference.path: snap for snap in client.get_all(refs) if snap.exists}
    for path in sorted(paths - found.keys()):
        raise NotFoundError(f"no document at {path}")
    return found
#: value
def _value(read: Any, name: str) -> Any:
    return getattr(read.value, name)
#: store
"""The repositories of the model, on one Google Cloud project.

`client_factory(database)` makes the client of a database (tests give
the emulator's); by default `firestore.Client(project, database=…)`.
"""
#: fields
self._project = project
self._database = database
self._factory = client_factory
self._clients: dict[str, Any] = {}
#: client
"""The client of the database a call goes to, once the caller may
make it (`action` is read or write)."""
#: client_of
database = tenant.database or self._database
client = self._clients.get(database)
if client is None:
    if self._factory is not None:
        client = self._factory(database)
    else:
        client = firestore.Client(project=self._project, database=database)
    self._clients[database] = client
return client
#: create
"""Create a document; ConflictError if it exists, NotFoundError without
its parent or a document it refers to."""
if not isinstance(value, cls):
    raise InvalidError(f"a {shape.name} is made from a {cls.__name__}")
#: create_values
data = contract.document(shape, value)
key = contract.key_of(shape, value)
client = self.client(shape.name, "write")
where = _collection(shape, parent)
ref = client.collection(where).document(key)
#: create_write
if ref.get(transaction=tx).exists:
    raise ConflictError(f"{ref.path} exists already")
tx.create(ref, data)
#: get
"""The document at `path`, or None."""
snap = self.client(shape.name, "read").document(path).get()
return _wrap(shape, cls, snap) if snap.exists else None
#: list
client = self.client(shape.name, "read")
query = client.collection(_collection(shape, parent)).order_by("__name__")
#: update
"""Change some values; ConflictError if the document changed since `token`
was read, NotFoundError if it does not exist."""
#: update_client
client = self.client(shape.name, "write")
ref = client.document(path)
#: found
snap = ref.get(transaction=tx)
if not snap.exists:
    raise NotFoundError(f"no document at {path}")
#: update_write
copies = _dependents(client, tx, shape, path, data)
if shape.concurrency == "version":
    version = (snap.to_dict() or {}).get(contract.VERSION, 0)
    data[contract.VERSION] = version + 1
tx.update(ref, data)
for other, change in copies:
    tx.update(other, change)
#: delete
"""Delete a document: False when there is none. RefusedError while it has
parts or another document refers to it; ConflictError if it changed since
`token` (when given) was read."""
#: delete_write
if token is not None:
    contract.check_token(shape, token, _token(shape, snap))
for part in shape.parts:
    if list(ref.collection(part).limit(1).get(transaction=tx)):
        raise RefusedError(f"{path} has {part}: delete them first")
for other in model.SHAPES.values():
    for f in other.fields:
        refers = f.target == shape.name
        if refers and _referrers(client, tx, other, f.name, path, 1):
            raise RefusedError(f"a {other.name} refers to {path}")
tx.delete(ref)
return True
