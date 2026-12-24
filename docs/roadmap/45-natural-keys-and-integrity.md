# Natural keys, constraints and indexes (step 45)

Asked by the maintainer on 2026-12-15.

## Natural (business) keys by default

qed does not rely on generated or auto-incremented identifiers by default.
A class states what identifies its objects with stereotypes and annotations
(step 41's UML profiles): one or more identifying keys, each on one
attribute or several, in priority order (`Identified by the country and the
number, then by the tax code`). The first is the primary key; the others
are alternate keys. A surrogate key is allowed only when written, with its
reason (`identified by a generated number, because …`), and the review page
shows it as such.

The gate checks that every stored class has a key; that key attributes are
mandatory, immutable after creation (step 41) and of types that can be
compared; that no key is a prefix of another key of the same class; and,
for each association, that the end that refers to another class refers to
one of its keys. The natural order of answers (step 44) is the primary key.

## Integrity enforced, everywhere

Every key becomes a unique constraint, and every reference a foreign key
with its rule on delete and update stated in the model (refuse by default,
never cascade silently). Every unique constraint and foreign key is indexed.
This is not only SQL: each cartridge enforces the same constraints by its
own means. A Rust service checks them before writing, an in-memory store
keeps a map per key, embedded C keeps a sorted array or a fixed-size table
with a lookup, and hardware a content-addressable table. Conformance tests
(`qed conform`) try a duplicate key and a dangling reference on every
target.

## Proposed improvements to indexes and constraints

qed proposes improvements as patches to the model or profile, never as
edits to generated code:
- an index for each query whose filter or order the existing indexes do
  not serve (from the queries of step 44 and the navigation of step 28d),
  and one that covers a frequent projection;
- removing an index that no query uses, or that another index makes
  redundant (a prefix of it);
- a unique constraint or key that the rules already imply (`no two
  customers have the same email`), and a rule the data would break before a
  constraint is added;
- foreign keys for references that lack one.

Outside SQL, the same analysis chooses the data structure: a map or sorted
array keyed for a lookup a query makes, a bounded table on embedded
targets. With step 30's monitoring it can also use measured query
frequencies. Every proposal names the query or rule it serves, the cost
of the index in memory and in writes, and passes the gate before it is
offered.

## Migration

Existing services use a generated `id`. A model that adds an identifying
key keeps the `id` column until a migration (step 30) moves references to
the natural key; the generators refuse a stored class without a key only
once that migration exists.

## Progress

- 2026-12-24: a first target with natural keys and integrity on every
  write: the `python-firestore` cartridge ([Firestore stores](../guide/firestore.md)).
  A document's id is the class's `identifier` attribute or a key the
  profile names, with a pattern (a SHA-256 in hexadecimal, `H-01`), or ids
  Firestore generates when the profile says so; keys never change.
  References are checked to exist on every write, a document is not deleted
  while it has parts or another refers to it (refused, never cascaded), and
  the composite indexes are derived from the model's queries. Open: the key
  and immutability in the language (in the profile meanwhile), the class's
  rules checked on writes, proposals of indexes and constraints, cascades
  of composition stated in the model.
- 2026-12-24: the Firestore store after its first downstream model: list
  queries over a composed list or a collection group read copied values as
  finders do (kept in step in the same transaction, 499 copies at most);
  key patterns checked by the path functions too; composite indexes only
  where Firestore needs one (equalities alone merge single-field indexes),
  and collection-group overrides only for group queries and the lookups of
  references held in subcollections; texts name collections as the profile
  does; the generated Python passes `ruff format` and `ruff check` (`N`,
  `I`); `qed check --profile-file PATH`. Open: the default plural is
  spelling only (`hypothesises`), in `model/self/naming.tuml`.
