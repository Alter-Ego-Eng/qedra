# Objects owned by exactly one of two owners (2026-12-25)

A downstream engineering application has objects that belong to exactly one
of two kinds of owner. Its concrete case: a Project, a top-level Firestore
collection (`projects/{code}`) with subcollections of its own, is owned
either by a Team (key `code`, 20 hexadecimal digits) or by a user's
personal space (a `PersonalSpace` class, keyed by its 20-digit tenant id).
Until now the model wrote it as an id and a tag:

```
An OwnerKind is one of: Team, User.
A Project has:
  - owner: text of exactly 20 characters written as a TenantId
  - owner kind: OwnerKind
```

with a hand-written rule tying the two, and nothing checked that `owner`
names a team that exists. Firestore has no foreign keys; PostgreSQL could
check it but had nothing to check. This note records the design.

## What is needed

1. Each object has exactly one owner, of one of two classes: never both,
   never neither, checked by the gate on the instances a model writes and by
   every store on every write.
2. The owner is a reference the store checks exists, as references are
   checked today.
3. No separate tag: which owner holds the object is said by the reference
   itself.
4. Navigation to the owner, and a condition that tests which owner holds it.
5. Queries: the projects of one owner (newest first); the owner of a
   project; all the projects a user can see (the personal ones and those of
   every team the user is a member of).
6. One spelling in the controlled natural language, LR(1) grammars, and
   every layer: gate, stores, services, exports, a clean refusal where a
   target has no such value.

## What UML and OCL have

| Shape | UML 2.5.1 | OCL 2.4 |
| --- | --- | --- |
| Two associations, an object at exactly one of the owner ends | the `{xor}` constraint between the associations (§7.6.4, the standard example of a constraint on several elements; drawn as a dashed line labelled `{xor}`) | `self.floor->size() + self.wall->size() = 1`, or `self.floor->isEmpty() xor self.wall->isEmpty()` |
| One reference typed by a union | a property whose type is an abstract class whose generalization set is `{complete, disjoint}` (§9.7), the kinds being the owners | `self.owner.oclIsKindOf(Team)` |
| Composition in two wholes | a class the type of composite properties of two classes: each object is in one whole at a time (§9.5.3), with no constraint that it is in one at all | none needed in UML; a store that keeps parts in their own table must record and check the whole |

## The options weighed

**A. Two associations under `{xor}`.** The model writes an association to
each owner, the end at the owner optional, and one sentence says exactly
one of them holds an object:

```tuml
Model Workspaces, version 1.

A Team has:
  - code: text of exactly 20 characters

A PersonalSpace has:
  - user: text of at most 40 characters

A Project belongs to a Team or a PersonalSpace and has:
  - code: identifier

Association TeamProjects:
  - team: optional Team
  - projects: list of Project

Association SpaceProjects:
  - space: optional PersonalSpace
  - projects: list of Project
```

**B. One reference typed by an abstract class.** `An Owner is abstract.`,
`A Team is a kind of Owner …`, `A PersonalSpace is a kind of Owner …`, and
`- owner: reference to Owner` on the project; `the owner is a Team` is a
kind test, and the attributes of Team are read where the test holds
(narrowing, step 58).

| | A: `{xor}` between associations | B: reference to an abstract class |
| --- | --- | --- |
| UML/OCL | a standard constraint, exported to OCL as is | standard typing; exclusivity is the type's |
| What the model says | the owners as they are; Team and PersonalSpace stay independent classes | an `Owner` superclass invented for the reference: Team becomes a kind of Owner, which it is not in the domain, and a class has one superclass only, so a second such pair (a Document owned by a Team or a Project) cannot be said |
| Navigation | `the team`, `the space`: optional ends, read with `is present`, as every optional end already is | `the owner`, narrowed by kind tests |
| Which owner | `the team is present` (no new condition: one spelling per meaning) | `the owner is a Team` |
| PostgreSQL | two nullable foreign keys, each to its table, and `CHECK (num_nonnulls(team_id, space_id) = 1)` | no single foreign key can name two tables: the lowering would write the same two columns, or give up the foreign key |
| Firestore | two reference fields, each checked to exist on write as references are today, exactly one set | one field holding a path to either collection; the existence check needs the path's collection |
| Rust services | two `Option<Uuid>` fields checked on every write | an enum of references, new to the cartridge |
| Queries by owner | one equality on one field: `team == …` | one equality on one field: `owner == …` |
| All the projects of a user | two queries (`team in […]` in chunks of 30, `space == …`), merged | one field: `owner in […]`, in chunks of 30 |
| Work in qed | a sentence, a gate check, the stores' check: the associations, their keys, their navigation, their existence checks exist | references to abstract classes are refused by every store today (`… is abstract, so it has no table to refer to`); each layer would need them first |

**C. Composition in two wholes** (`- projects: list of Project` on Team and
on PersonalSpace) does not fit the downstream case: a project is
referenced, not contained, and has a life and subcollections of its own.
Lists of parts already lower to one nullable key per whole in the part's
table; by value semantics each part is in one whole, and recording that it
is in exactly one is left open (below).

## The decision

**A: `A Project belongs to a Team or a PersonalSpace and has:`**, the UML
`{xor}` constraint between the two associations, written where the class is
declared, like `is a kind of` (`A Project belongs to a Team or a
PersonalSpace.` when the class has no attributes). Reasons:

- It keeps the domain as it is: Team and PersonalSpace stay unrelated
  classes, and a class may belong to one pair while being related to others
  freely; B forces an `Owner` superclass that the domain does not have, and
  uses up the single superclass.
- Every store already has what A needs: optional association ends are
  foreign keys (PostgreSQL), reference fields checked to exist on write
  (Firestore), `Option<Uuid>` fields (Rust). A adds one check where B would
  add a new kind of reference to every layer.
- It is a constraint UML and OCL name, so the exports are direct (OCL), and
  the meaning stays a subset of fUML: the associations are unchanged, the
  sentence only constrains them.
- The one place where B is better, one `in` query over a single field for
  "all the projects a user can see", is a query concern: A answers it with
  two queries merged, which a generated helper can do (open, below).

The words were chosen to read as the domain says it ("a load belongs to a
floor or a wall") and not to clash: `belongs` comes after a class name
where only `has`, `is` and `,` could, so the model grammar stays LR(1)
(`qed grammar model --check`). It is written with exactly two owners, each
after its article, joined by `or`; the IR keeps them as `owners` on the
class (`list of references to Class`), in the order written.

**Not a new condition.** Which owner holds an object is `the team is
present`, the test every optional end has; `the team of the project` is read
as any optional end is (a comparison that reads it holds only when it is
there). A `belongs to a Team` condition would be a second spelling of it.

## Each layer

| Layer | What it does |
| --- | --- |
| Grammars | `class_body` gains `owners ( "and" "has" … \| "." )`, `owners = "belongs" "to" small_article UPPER "or" small_article UPPER` (model/grammar/qed/classes.ebnf); the printing grammar `owned` (tuml.print.ebnf) |
| Metamodel (sessions `self-owners`, `self-diagnostics-owners`, `self-psm-owners`, `self-sql-owners`, `self-sentences-owners`) | `Class.owners`; rules S.Owners, I.Owner; `Table.owner columns`; `CreateTable.one owner`, `owners`; `ClassDeclaration.owners` |
| Gate (`lean/Qed/Gate/Owners.lean`, proven sound) | S.Owners: two distinct classes of the model other than the class, which is neither abstract nor a kind of another; for each, exactly one association of two ends relates them, its end at the owner optional and single, its end at the class a list. I.Owner: every instance of the class is linked to exactly one owner, written at either end: the only objects a model creates |
| MDA (`lowering.tuml`, `oracle.rs`) | the table's `owner columns`: the keys of the owner ends |
| PostgreSQL (`sql.tuml`, `sql.print.ebnf`) | `CONSTRAINT "project_one_owner" CHECK (num_nonnulls("team_id", "space_id") = 1)` |
| Rust services (`rust-axum`) | two `Option<Uuid>` fields; `violations()` refuses a create or an update that leaves both or neither set (422, before the database) |
| Firestore (`python-firestore`) | two reference fields, each checked to exist on write as before; `Shape.owners`, and `contract.check_owners` refuses a create, or an update merged with the stored document, without exactly one; each repository gets `of_team(team)` and `of_space(space)`, the objects of one owner by its path |
| MCP (`python-mcp`) | the pydantic model has one optional field per owner, the owner's identifier, and a `model_validator` refusing anything but exactly one; `contract.py` checks the same (`Part.owners`) |
| Fixed-size targets | refused with the reason of associations ("the Load, which belongs to a Floor or a Wall, needs storage for links between objects") |
| OCL export | `inv oneOwner: self.team->size() + self.space->size() = 1` |
| Alf export | refused: Alf has no constraints; the OCL export writes it |

## The downstream queries

1. *The projects of an owner, newest first.* The repository's `of_team` and
   `of_space` give the projects of one owner by its path, in path order.
   Ordered, it is a query of the model with the owner as a parameter:

   ```
   Query team projects with wanted (Team):
     each Project such that the team is equal to the wanted, ordered by the updated, highest first.
   ```

   No new construct was needed (2026-12-25): a parameter's type may already
   name a class, the resolver reads `the team` as the end and the gate types
   the comparison (`Alike`: the same class on both sides, `Q.Type`
   otherwise). What was missing was in the targets. Its meaning is OCL's
   `Project.allInstances()->select(p | p.team = wanted)->sortedBy(p |
   -p.updated)`: an end with no object is equal to no object and differs
   from every one. PostgreSQL compares the foreign key, tested for `NULL`
   first so that no third truth value reaches the `WHERE` clause and the
   key's index still serves it (`("project"."team_id" IS NOT NULL AND
   "project"."team_id" = $1)`, `IS NULL OR … <> $1` for a difference);
   services take the id in the query string (`?wanted=<uuid>`). Firestore
   takes the owner's path, checked against the paths of its collection, and
   filters the reference field by `==`, ordered by `updated` descending then
   by path: a composite index (`team ASC, updated DESC, __name__ ASC`),
   which `firestore.indexes.json` declares; one read per project, one when
   there is none. Its `!=` would leave out the documents without the field,
   which the model has differ from every object, so `is not equal to` on an
   end that may be absent is refused there.
2. *The owner of a project.* `the team of the project` in the model; in the
   stores, the reference field is the owner's key or path: a key lookup.
3. *Every project a user can see.* Done on 2026-12-25, again without a new
   construct: the language already had a quantifier over the list of
   another object (`ElementsOf`, the IR of `there is a member of the
   members of the team such that …`), and `or` between it and a
   navigation:

   ```
   Query visible projects with wanted (text of at most 40 characters):
     each Project such that the user of the space is equal to the wanted or (there is a member of the members of the team such that the user of the member is equal to the wanted), ordered by the updated, highest first.
   ```

   OCL: `Project.allInstances()->select(p | p.space.user = wanted or
   p.team.members->exists(m | m.user = wanted))->sortedBy(p |
   -p.updated)`. The gate types it as any condition. Considered and not
   needed: a membership test against a list read from other objects (`the
   team is one of the teams of …`), which would have been a second
   spelling of the same reading. Firestore answers it by a plan of several
   queries (`crates/cartridges/python-firestore/src/fanout.rs`): each
   branch of the `or` on its own; a branch reading the referenced
   document's values (`the user of the space`) looks the documents up,
   then queries the projects whose reference is `in` their paths, 30 at a
   time; a branch quantifying over the referenced document's list looks
   the elements up across every parent (a collection group on `members`),
   takes their parents' paths (the teams), then the same `in`. The answers
   are merged by path and sorted in memory as ordered, so the lookups need
   one collection-group override (`members.user`) and no composite index.
   Cost: one read per membership, per space and per project found, plus one
   per query that finds nothing; one query per 30 teams. With option B
   (one `owner` field) the `in` would have covered both owners in one
   field, saving the space's query only. PostgreSQL could answer it with
   `EXISTS` over the members' table (contained lists of objects are a
   table with the whole's key); services refuse it for now, with the
   reason.

## What is open

- Services: `EXISTS (SELECT 1 FROM "member" WHERE "team_id" =
  "project"."team_id" AND "user" = $1)` for a quantifier over a contained
  list of an object reached through an end.
- Members related to a team by an association rather than contained in it:
  the language cannot quantify over an association end of another object
  (`there is a member of the members of the team` where `members` is an
  end of Team) yet.
- A limit and pages for queries merged from several.
- A class that belongs to an owner pair and is also a kind of another class,
  or a pair with more than two owners (`a Floor, a Wall or a Roof`): the
  sentence names two; the IR, a list, allows more later.
- An owner of the class's own class (a part of an assembly or of a part).
- Composition in two wholes: a `CHECK` that a part is in exactly one of its
  wholes' lists in PostgreSQL, and the same in Firestore.
- The Alf export, if Alf gains constraints, and the OCL import of the
  invariant.

## Sources

- OMG, *Unified Modeling Language 2.5.1*, §7.6.4 (constraints; the `{xor}`
  example), §9.5.3 (composite properties), §9.7 (generalization sets):
  <https://www.omg.org/spec/UML/2.5.1/>
- OMG, *Object Constraint Language 2.4*, §7.5.3 (navigation over
  association ends of multiplicity 0..1), §11.7 (`size`, `isEmpty`), §11.5.4
  (`xor`): <https://www.omg.org/spec/OCL/2.4/>
- Google Cloud, *Firestore: query limitations* (`in` takes at most 30
  values): <https://firebase.google.com/docs/firestore/query-data/queries>
