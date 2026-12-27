# Firestore stores

The `firestore` profile stores the classes of a model in
[Google Cloud Firestore](https://cloud.google.com/firestore), from Python, on
the official `google-cloud-firestore` client. qed generates typed repositories
(create, get, list, update, delete per collection, and one method per query of
the model), the composite indexes the queries need, and the security rules.
Every write is checked against the model before it reaches Firestore.

```sh
qed check model/fixtures/observatory.tuml
qed gen firestore --model model/fixtures/observatory.tuml
# writes generated/firestore/observatory/python-firestore/
#   observatory_firestore/model.py     a dataclass per class, the contract of each field
#   observatory_firestore/contract.py  the checks of every write (plain Python)
#   observatory_firestore/paths.py     the path of each document
#   observatory_firestore/access.py    roles and tenants (plain Python)
#   observatory_firestore/store.py     the Store and its repositories (Firestore)
#   firestore.indexes.json             the indexes the queries need
#   firestore.rules                    who may read Firestore directly
#   pyproject.toml                     a package needing google-cloud-firestore
```

Only `store.py` imports Firestore; the other modules are plain Python, so the
checks of writes can be tested anywhere.

The package is printed in `ruff format` layout (88 columns, or the profile's
`line_length`, which `pyproject.toml` then gives ruff) and passes `ruff
check` with its default rules and the `E`, `W`, `I`, `N`, `UP`, `B`, `SIM`,
`C4`, `PIE` and `RET` sets: errors end in `Error`, and the profile's context
module is imported as first-party code, after the third-party imports
(`pyproject.toml` names it in `[tool.ruff.lint.isort] known-first-party`). It passes `mypy --strict`: the three
`@firestore.transactional` lines carry `# type: ignore[untyped-decorator,
misc, unused-ignore]`, as the client library's decorator is untyped. No
formatter runs when generating; the layout is part of the output, the same
on every machine. Texts name collections as
the profile does (`collection = "hypotheses"`: "The hypotheses at …").

## Classes, composition and keys

A class is a collection of documents, its attributes their fields. A class
composed in another (a `list of` objects, not of references) is a
subcollection of each of its documents:

```tuml
Model Reviews, version 1.

A Project has:
  - code: identifier
  - title: text of at most 120 characters
  - revisions: list of Revision
  - threads: list of Thread

A Revision has:
  - number: integer from 1 to 9999
  - summary: text of at most 400 characters

A Thread has:
  - subject: text of at most 120 characters
  - open: boolean, initially true
  - comments: list of Comment

A Comment has:
  - author: text of at most 60 characters
  - body: text of at most 4000 characters
```

| In the model | In Firestore |
| --- | --- |
| a class `Project` | the collection `projects` (the profile may name it) |
| `- threads: list of Thread` in `Project` | the subcollection `projects/{project}/threads/{thread}`; a part is created only in an existing whole |
| an attribute | a field, named in snake case (`maxLoad` is `max_load`) |
| `integer from 1 to 9999`, `measure in metres with 2 decimals from 0.1 to 10` | an integer, a number in its unit; checked against the range and the resolution |
| `decimal greater than 0 and at most 1` ([ranges of decimals](measures.md#ranges-of-decimals)) | a number, checked against its range, an excluded bound included or not (`must be greater than 0 and at most 1`) |
| `decimal at least 0`, `decimal less than 1` ([ranges with one bound](measures.md#ranges-with-one-bound)) | a number, checked against its one bound (`must be at least 0`) |
| `text of at most 120 characters`, `text of at least 3 and at most 40 characters`, `text of exactly 64 characters` | a text, checked against its lengths (`has fewer than 3 characters`) |
| `text written as a Digest` ([text formats](text-formats.md)) | a text the format's pattern matches whole (`re.fullmatch`; `is not written as Digest`), with the lengths the format fixes when the model states none (`2 uppercase letters`: exactly 2 characters) |
| `moment`, `date` ([times](times.md)) | a moment is a Firestore timestamp, written and read as a `datetime` in UTC (a naive one, or one in another zone, is refused: `must be a moment in UTC`); a date is its ISO 8601 text (`"2026-12-24"`, whose order is the days' order), read back as a `date` |
| an enumeration | the name of the value (`"Observing"`), one of the values |
| `optional …` | the field is `null` when absent |
| `list of at most 4 text`, `list of at least 1 and at most 4 text` | an array of so many values, each checked (`needs at least 1 values`) |
| `, initially true` | the default of the dataclass's field |
| an association with one end to one object, `reference to …` | a field holding the path of the referenced document (`instruments/CAM-1`), which must exist when written; each key of the path matches its pattern, so a malformed reference is refused before the write (`is not the path of a document it may refer to`) |

A document's id is the model's identifier of the object. By default it is the
class's one `identifier` attribute (`code` above). The language cannot yet
mark another attribute as the key, so the profile does, with an optional
pattern: a natural key such as `H-01`, or a run's SHA-256 in hexadecimal.
A key written as a text format (`- digest: text written as a Digest`) has
the format's pattern already: the profile need not repeat it, and a
`key_pattern` other than the format's is refused. `generated` lets
Firestore make the ids (comments, notes):

```toml
[firestore.classes.Revision]
key = "number"

[firestore.classes.Run]
key = "digest"                 # written as a Digest: the format's pattern
                               # serves; else key_pattern = "[0-9a-f]{64}"

[firestore.classes.Comment]
key = "generated"
```

A key is one text, identifier or integer, never optional, and never changes.
Keys are also checked as Firestore checks document ids (no `/`, not `.` or
`..`, not `__…__`, at most 1,500 bytes), and against the profile's pattern:
by writes and by the path functions alike, with the same error
(`InvalidError: campaign does not match C-[0-9]{2,6}`, or `exposure is not
written as Digest` for a key with a format), so a path to a document that
could never exist is never built.

Paths are functions (`paths.comment_path(project, thread, comment)`), and
repositories take the keys of the parents first:

```python
from observatory_firestore.store import Store
from observatory_firestore.model import Campaign

store = Store("my-project")
read = store.campaigns.create("T-01", Campaign(code="C-07", title="Andromeda"))
read.value.status          # "Planned": the model's initial value
read.path                  # "telescopes/T-01/campaigns/C-07"
store.campaigns.update("T-01", "C-07", {"status": "Observing"}, token=read.token)
store.campaigns.list("T-01")
```

Each read gives a `Read`: the dataclass (`value`), the `key`, the `path`, and
the `token` an update gives back.

### Objects that belong to one of two owners

A class whose objects belong to one of two owners (`A Project belongs to a
Team or a PersonalSpace and has:`, with an association to each) has one
reference field per owner, each checked to exist when written, as every
reference is. Exactly one is set: `contract.check_owners` refuses a create
without it, and an update whose result, merged with the stored document,
lacks it (`a Project belongs to exactly one team or space`). Its
repository lists the objects of one owner by the owner's path:
`store.projects.of_team(paths.team_path("0123456789abcdef0123"))`, across
every parent when the class is a subcollection, in the order of their paths.
The objects of one owner in another order are a query with the owner as a
parameter (`Query team projects with wanted (Team): each Project such that
the team is equal to the wanted, ordered by the updated, highest first.`):
`store.projects.team_projects("teams/0123456789abcdef0123")`, one equality
on the reference field and an order, served by a composite index (below).
Design: `docs/research/exclusive-owners.md`.

### Contained objects and their kinds

An object contained once (`- settings: Settings`, `- pin: optional
PinPoint`) is not a document: it is a map field of its owner's document,
written and read with it. Its class is a frozen dataclass in `model.py` and
its contract a `Part`; every write checks its fields as the document's own
(`settings.level must be from 0 to 9`). An object of one of several kinds
(an abstract class, `- elevation: Elevation`) is a map naming its kind:
`{"kind": "ListedElevation", "heights": [120, 140]}`, each kind a dataclass
of the abstract class's. A query filters a field of a contained object by
its path (`the level of the settings is at least the least` is
`FieldFilter("settings.level", ">=", least)`) and a kind by its tag (`the
elevation is a ListedElevation` is `elevation.kind == "ListedElevation"`).
A class contained once and also listed (a subcollection), a reference
inside a contained object, and a list of objects inside one are refused
with the reason.

## Writes

Every write is checked before the call (`contract.InvalidError`, nothing written):
types, ranges, resolutions, lengths (most and fewest characters), text
formats, list sizes (most and fewest values), enumerations, key patterns and
the shape of references. It then runs in a transaction, which also
checks what Firestore holds:

| Write | Refused when |
| --- | --- |
| create | the document exists (`ConflictError`), its parent or a referenced document does not (`NotFoundError`) |
| update | the class is immutable, the key would change, the document changed since its token was read (`ConflictError`) |
| delete | the document has parts, or another document refers to it (`RefusedError`): integrity is never given up silently |
| any | the caller's roles do not allow it (`DeniedError`, when the context gives roles) |

The errors are those of `contract`, each a subclass of a built-in error:
`InvalidError` (`ValueError`), `NotFoundError` (`LookupError`),
`ConflictError` and `RefusedError` (`RuntimeError`), `DeniedError`
(`PermissionError`).

**Immutable classes** are create-only: the repository has no `update`, and a
second create of the same key fails, so a run recorded once stays as it was.
The language cannot say it yet (no stereotype in the metamodel,
`model/self/qed.tuml`): `immutable = true` in the profile says it.

**Optimistic concurrency** is per class: `update-time` (the update gives the
update time it read, compared inside the transaction), `version` (the
document holds `_version`, raised by every update) or `none` (the last write
wins). Deletes check the token when one is given.

## Queries

Each [query](language.md#queries) of the model becomes a method of a
repository: a finder of a class's, a query for a class of the class whose list
it reads.

| Query | Firestore |
| --- | --- |
| `each Telescope such that the active is equal to true, ordered by the name` | `collection("telescopes").where(active == True).order_by("name")` |
| `each Exposure such that …` (a part of another class) | a collection-group query across every campaign |
| `Query pinned notes for a Campaign: each note of the notes such that …` | the subcollection of one campaign (`NotFoundError` without it) |
| `the distinct band of each Exposure` | the values of one field, each once, in order |
| `ordered by the seconds, highest first` | `order_by("seconds", DESCENDING)`, then by path, so that equal keys keep the documents' order as on every target |
| `with wanted (Instrument)`: `each Exposure such that the instrument is equal to the wanted` | `where(instrument == wanted)`: the parameter is the path of an instrument's document |

Parameters are checked against their contracts before the query runs. A
parameter that is an object of a stored class (`wanted (Instrument)`) is the
path of its document, a `str` checked against the paths of that collection
(`InvalidError` for `telescopes/T-01`), and is compared with a reference
field by equality. The query reads one document per answer, plus one read
when there is none; a reference that may be absent (an owner's end) leaves
out the documents without it, which is what `is equal to` means in the
model, while `is not equal to` is refused: Firestore's `!=` would leave
those documents out too, and the model has them differ from every object.

**Indexes.** `firestore.indexes.json` holds the indexes the queries and the
store's own lookups need, and no others; the file is sorted and has no
repeats. Deploy it with `firebase deploy --only firestore:indexes` or
`gcloud firestore indexes composite create`. JSON has no comments, so the
reasons are here:

- **Composite indexes** (`indexes`), only for a query that needs one: an
  equality with an inequality or an order (`the band is equal to the wanted
  and the seconds is at least the minimum`, `the instrument is equal to the
  wanted, ordered by the seconds`: the reference, then the order), or
  several orders (`highest
  first` orders by the key, then by the path). Fields come as Firestore
  wants them: equalities first (by field name), then the range or the order.
  Equalities alone need none: Firestore answers them by merging single-field
  indexes.
- **Single-field overrides** (`fieldOverrides`) add collection-group
  indexes, which Firestore never makes on its own (its automatic indexes
  serve one collection):
  - for each field a query across parents (a collection group) filters by
    equality or orders by, when it needs no composite index (`the distinct
    band of each Exposure`, `the kind of the instrument is equal to
    Spectrograph`);
  - for each reference held in a subcollection, because the store looks it
    up across every parent: a delete asks whether any document refers to the
    deleted one, and an update of a copied value finds the documents that
    copy it. A reference in a top-level collection is looked up with its
    automatic index, and gets no override.

  An override replaces the field's automatic indexes, so each keeps them
  (ascending, descending and array-contains in the collection) besides the
  collection-group ones.

**Queries merged from several.** A finder whose condition is a disjunction
(`… or …`), or quantifies over the list of a referenced document, is
answered by several Firestore queries whose answers are merged. The
projects a user can see, those of their personal space and those of every
team they are a member of (`model/fixtures/workspaces.tuml`, generated with
its own profile file `model/fixtures/workspaces.firestore.toml`):

```
Query visible projects with wanted (text of at most 40 characters):
  each Project such that the user of the space is equal to the wanted or (there is a member of the members of the team such that the user of the member is equal to the wanted), ordered by the updated, highest first.
```

`store.projects.visible_projects("ada")` runs each branch of the `or` on
its own:

| Branch | Firestore |
| --- | --- |
| a comparison of the queried documents' values | one query on the collection |
| `the user of the space is equal to the wanted`: values of the document a reference leads to | the personal spaces whose user is `ada`, then the projects whose `space` is `in` their paths |
| `there is a member of the members of the team such that …`: a list of objects of that document, stored as its subcollection | the members whose user is `ada` across every team (a collection group), their parents' paths (`snap.reference.parent.parent.path`, the teams), then the projects whose `team` is `in` those paths |

Firestore's `in` takes at most 30 values: the paths are taken once each,
sorted, in chunks of 30 (`contract.chunks`), one query a chunk. The answers
are kept by path, so a project two branches find (or two memberships of
one team) comes once, and sorted in memory as the query is ordered, equal
keys by path, as a single ordered query gives them (`contract.merged`). The
sub-queries are not ordered, so they need no composite index: the
collection-group lookup needs a single-field override (`members.user`,
collection group), which `firestore.indexes.json` declares; `in` on a
top-level collection's reference uses its automatic index.

**Reads.** Firestore charges one read per document a query returns, and
one for a query that returns none. For a user with `m` memberships, of `t`
distinct teams, and `s` personal spaces, whose visible projects are `p`:
`max(m, 1) + max(s, 1)` reads for the lookups, plus one query per chunk of
30 teams and per chunk of 30 spaces, each returning its projects: `p` reads
plus one per chunk that returns none. A user in 45 teams with 200 projects
reads about 45 + 1 + 200 documents in five queries (two lookups, two chunks
of teams, one of spaces). Every answer is
read before the first is returned, unless the query gives pages.

**Pages.** A query that says `in pages of at most 50` gives a
`contract.Page` instead of a sequence, and takes two more arguments:

```python
page = store.projects.recent_projects(team, caller="ada", limit=20)
page.items                      # at most 20; without `limit`, the 50 of the model
page.after                      # a text for the next page; None on the last
store.projects.recent_projects(team, caller="ada", limit=20, after=page.after)
```

The answers are ordered by the query's key, then by path, and `after` holds
both of the last one: rows with equal keys are neither skipped nor repeated
at the end of a page, and rows that arrive meanwhile move none. It is not
signed and need not be: a text that is not a position in this query raises
`InvalidError`, another only starts elsewhere in the same answers, and the
caller's rights are checked on every page. A page reads one document more
than it gives, to know whether others follow.

In a merged query each branch reads its first answers only, in order: a page of
`n` reads at most `n + 1` documents a chunk, plus the lookups, however many
projects there are. The branches are then ordered in Firestore, so
`firestore.indexes.json` declares their composite indexes (`team`, `updated`,
path): deploy it before the code that asks.

**Pairs.** `each use of the uses with its run` gives rows with both documents,
read in two round trips: the uses, then all their runs together (`get_all`),
each once. That costs one read per use and one per distinct run.

```python
for row in store.projects.runs_using(project, "H-12", caller="ada"):
    row.use.value.version, row.run.value.finished
```

Rows ordered by a value of the other document are sorted in memory, equal
ones by the path of the answer. The query's right covers both documents, as it
covers any answer. A pair of a merged query, or in pages, is refused for now.

**Values of another document.** Firestore has no joins. A query that reads a
value through an association (`each Exposure such that the kind of the
instrument is equal to Spectrograph`) is answered from a copy kept in the
queried documents (`instrument__kind`). Finders, queries over a composed list
(`each exposure of the exposures such that the kind of the instrument of the
exposure is equal to Spectrograph`: one campaign's subcollection) and queries
across parents (collection groups) read copies alike. The repositories keep
the copies in step: a create or an update that sets the reference reads the
referenced document in the same transaction; an update of the copied value
rewrites every copy in the same transaction, wherever the copying documents
are (a subcollection is searched across parents), or refuses (`RefusedError`)
when more than 499 documents hold one, since a transaction writes at most
500. Copies are only made for the queries that need them, and never written
by clients.

What Firestore cannot answer as the model means it is refused when
generating, with the reason:

- a disjunction inside a conjunction (`(… or …) and …`; the whole
  condition as `… or …` is merged, above), a negation, arithmetic, lists,
  quantifiers other than `there is` over the subcollection of a referenced
  document, `for each` over one, a projection of merged answers;
- a comparison of an optional value (Firestore leaves out documents without
  it, the model does not), or an ordering by one; an end that may be absent
  compared with an object is kept for `is equal to` only;
- an inequality on two fields, or an inequality on one field and an order by
  another (Firestore would order by the first);
- a value read through two associations (`the code of the owner of the
  hypothesis of the use`: a copy of a copy, kept in step at every step), or
  through one that may be absent, or a reference itself;
- a query that follows an association again and again, or reads a list of
  values.

## Tenants: one database per team

A project can hold several Firestore databases, each with its own CMEK key
(set up outside qed). The profile names a context function, `module:function`
as `[mcp] context` does; the store calls it on every repository call with an
`access.Request` (the class, and `read` or `write`). It gives the database's
id, an `access.Tenant` (the database and the caller's roles), or `None` for
the default database (`database` in the profile, `(default)` unless it says
otherwise):

```python
# observatory_tenancy.py
from contextvars import ContextVar
from observatory_firestore.access import Request, Tenant

CURRENT: ContextVar[Tenant | None] = ContextVar("tenant", default=None)

def tenant(request: Request) -> Tenant | None:
    return CURRENT.get()      # bound per request by the server
```

Clients are made once per database. A `Tenant` with roles has every call
checked against the roles of the profile; without roles the caller is trusted
(a server acting on its own).

## Rules from roles

`firestore.rules` follows `clients`:

- `clients = "none"` (the default): rules deny every client; all access goes
  through a server with a service account, which rules do not govern.
- `clients = "read"`: a client reads the classes one of its roles may read,
  its roles listed in a custom claim of its token (`claim`, `roles` by
  default). Clients never write: only the server checks the contracts and
  keeps copies and references in step. The same rules serve every database.

Without actors in the model, roles are in the profile: the classes each role
reads and writes (writing implies reading). A model with actors and rights
(below) is refused with `[firestore.roles]` (one source of rights) and with
`clients = "read"`: rules cannot read the memberships the rights go through.

## Personal data

A value the model marks as `personal data`
([language](language.md#personal-data-and-secrets)) is left out when its object
is printed (`repr`), and no error quotes a value. Two uses are refused, since the
value would be in paths, requests and addresses: as the key of a document
(`key = "email"`: use a generated key), and as the order of a query in pages,
whose position to go on after holds it. Callers who may read the object get the
value, and it is stored as any other.

## Actors and rights

A model's actors and rights ([the language](language.md#actors-and-rights),
docs/research/roles.md) are checked by the store on every call. Every
repository method then takes the caller's identity, keyword-only:

```python
store.projects.create(Project(title="Plan"), caller="ada")
store.projects.list(caller="ada")              # those Ada may read
store.projects.visible_projects("ada", caller="ada")
store.teams.create(Team(code=...), caller=access.SERVER)  # the server itself
```

`access.SERVER` is the server acting on its own: nothing is checked, so it is
named on purpose. A missing caller (`None`, an empty text) is refused, never
taken for the server: a user who is not signed in gets nothing. A call the
caller may not make raises `contract.DeniedError` before
anything is written; a list (and `of_team`) leaves out what the caller may
not read. `access.py` holds the tables: `HOLDERS` (where each actor is
held), `SPECIFIC` (each actor and those that are a kind of it), `RIGHTS` per
class and action, `QUERY_RIGHTS` per query.

Holding is read in Firestore, inside the write's transaction: a field of the
document (`the user of a PersonalSpace`), or the memberships of a
subcollection (`teams/T/members` where `user == caller` and `role ==
"Editor"`, one read). A change is checked against the stored document, and
also against the changed one when it may change who holds the right: the
reference it goes through, or the text naming the holder (a personal space
cannot be given to someone else). A part's right may go through the document
it is in (`A Viewer may read a Revision of its team.`: `Right(…, via="team",
up=1)`, the team of the revision's project): one more read per call, and one
for a whole list, whose documents are in the same one. A query about a document asks there
too (`A Viewer may query the recent revisions of its team.`), before it says
whether the document exists. A caller writes the text that
names a holder (the author of a comment, the user of a space) with their own
identity only, whatever right lets them write: nobody comments in another's
name; the server may. An attribute that
holds who created the document (`- author: text …, the caller who creates it`)
is written by the store: left out or given, it is the caller, and no caller
changes it; the server names who it acts for, and an empty name is refused.
Copying the values of a document asks for
the right to read it. A refusal says neither who asked nor which document;
only `get` tells a document that is missing (`None`) from a refused one, so
answer both alike where that matters. Actors held by nothing are the tenant's roles (`Tenant.roles` from
the context function): the caller's credentials. Holder conditions are
equalities of the element's values with literals; anything else is refused,
as are rights on events (a store has no state machines).

## The profile

```toml
name = "firestore"
cartridges = ["python-firestore"]

[firestore]
database = "(default)"                     # when the context names none
context = "observatory_tenancy:tenant"     # optional: the database per call
clients = "read"                           # or "none" (the default)
claim = "roles"                            # the token's claim listing roles
concurrency = "update-time"                # or "version", or "none"
package = "observatory_firestore"          # optional: <model>_firestore
line_length = 100                          # optional: 88 (ruff's default)

[firestore.classes.Exposure]
key = "digest"                             # or "generated"; default: the identifier
key_pattern = "[0-9a-f]{64}"               # optional: default, the key's format
immutable = true
collection = "exposures"                   # optional: the plural in snake case
                                           # (spelling only: name irregular
                                           # plurals, `hypotheses`)
concurrency = "update-time"                # optional: the profile's

[firestore.roles.observer]
read = ["Telescope", "Campaign", "Exposure", "Instrument"]

[firestore.roles.astronomer]
read = ["Telescope", "Instrument"]
write = ["Campaign", "Exposure", "Note"]
```

`line_length` is from 88 to 320: the fixed parts of the package
(`contract.py`, the store's helpers) write every statement but their `def`
lines on one line of at most 88 columns, and those `def` lines are laid out
again, so the package is in ruff's layout at every width from 88.

A class, role or attribute the model does not have, a key that is optional or
not a text, identifier or integer, a pattern with quotes, a pattern other
than the one of the key's text format, a context that is
not `module:function`, or `clients = "read"` without roles are refused.

What the cartridge refuses in the model, until it stores it: inheritance,
state machines (their events are writes of their own), a single contained
object, a class composed in two classes or in itself, lists of references,
one-to-one and many-to-many associations.

## Checks

- `cargo test -p qedra-cartridge-python-firestore` regenerates the stores of
  the Observatory and of the Workspaces and compares them with
  `generated/firestore/observatory/python-firestore/` (`QED_BLESS=1`
  records it) and `generated/firestore/workspaces/python-firestore/`, and
  checks the mapping, indexes, rules and refusals.
- The stores of every model of the repository, of this documentation and of
  the tests, under four profiles, are compared with a record of what the
  cartridge wrote (`tests/back_to_back.txt`; `QED_BLESS=1` records a change
  that is meant).
- `scripts/check-firestore.sh` checks the plain-Python parts with `python3`
  alone (`tests/python/check_pure.py`: writes inside and outside the model,
  paths, roles, tenants, the chunks and the merge of merged queries),
  everywhere.
- With `FIRESTORE_EMULATOR_HOST` set to a running Firestore emulator (CI, or
  a remote machine), the same script runs the conformance suite
  (`tests/python/test_emulator.py`): documents and subcollections, create-only
  classes, concurrency, references and copies, deletes that keep integrity,
  every query, tenants and roles; and `tests/python/test_workspaces.py`: an
  owner's projects newest first, and the projects a user can see across 31
  teams (two chunks), each once, in order. Without the variable it is skipped. It
  uses a `demo-` project and anonymous credentials, so it never reaches
  production; it starts no emulator itself.

## How it is made

The cartridge says what the store of a model is, an instance of
[`document-store.tuml`](../../model/self/document-store.tuml) that names
nothing of Python nor of the client library, and refuses what Firestore
cannot hold. Two transformations written in qed make the files from it: the
package ([`python-firestore.tuml`](../../model/transformations/python-firestore.tuml)),
and the rules and indexes
([`firestore.tuml`](../../model/transformations/firestore.tuml)). Code that
is the same for every model is in
`crates/cartridges/python-firestore/templates/`. A store in another language
needs a transformation of its own, not another reading of the model
([Self-hosting](self-hosting.md)).

## Next: a TypeScript client and change feeds

Not in this increment, designed so that the Python store already fits it:

- **A TypeScript client** generated from the same shapes: the interfaces of
  the documents, the paths, and read-only repositories on the Firebase web
  SDK, for clients that read directly under the rules (`clients = "read"`).
  The database comes from the same tenant (`getFirestore(app, database)`).
- **Live listeners**: per repository, `watch(parents…, on_change)` for a
  document or a collection, and per query `watch_QUERY(…)`, built on
  `on_snapshot` (Python) and `onSnapshot` (TypeScript). Each delivers
  `Change(kind, read)` with `kind` one of `added`, `modified`, `removed`,
  in the query's order, and the `Read` of the document (its token included,
  so an update can follow). The indexes are those of the queries; copies make
  the queries that read other documents listenable; the rules decide which
  listeners a client may open.
- **Immutable classes as an append-only feed**: since they never change, a
  listener of an immutable collection only sees `added`, which a client can
  resume from the last key it saw.

## Not yet

Language changes this cartridge would like, kept in the profile meanwhile:

- **Keys**: an attribute marked as the identifier, with a pattern (`Identified
  by the digest`, [step 45](../roadmap/45-natural-keys-and-integrity.md)).
- **Immutability**: a class whose objects never change after creation (step
  41's stereotypes).
- **Rules from rights**: security rules for clients that read directly,
  derived from the model's actors and rights (step 36).
- **Denormalisation hints**: which values to copy and how many copies a write
  may rewrite; today the cartridge copies exactly what queries read, and
  refuses past one transaction.
- **Optional results**: a query that gives at most one document.

Also open: the class's rules (`Rule … for a …`) are not checked on writes yet
(only types and bounds are); derived values are not stored; composition is
not deleted in cascade (a whole with parts is refused); copies of values
through optional references; a limit and pages for merged queries.
