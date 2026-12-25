# Contained objects and objects of several kinds (2026-12-25)

Records hold records. A project has its settings (exactly one object), an
optional pin point, and an elevation that is either computed (`auto`), not
wanted (`none`), or a list of heights. Until now qed's language could write
these classes, but the gate could not check a rule that reads the elevation's
heights only when there are some, and every store refused a single
contained object. This note records the design.

## What is needed

1. **A single contained object.** One object of a class, held by another
   (exactly one, or optional), with no identity of its own: its life is its
   owner's.
2. **A union of kinds of value.** A value that is one of several shapes,
   each with attributes of its own: the elevation is `auto`, `none`, or a
   list of heights.
3. One spelling for each, in words a non-developer reads, read by grammars
   free of LR conflicts.
4. Rules that read into a contained object, and that read the attributes of
   one kind only where that kind is known to be held.
5. Every layer: gate, stores (Firestore, PostgreSQL), services (Rust,
   Python MCP), exports (Alf, OCL), and a clean refusal where a target has
   no such value (fixed-size targets).

## What UML, fUML and Alf have

| Need | UML 2.5.1 | fUML / Alf | qed |
| --- | --- | --- | --- |
| A contained object | a property with `aggregation = composite` and multiplicity 1 or 0..1 (§9.5.3, §11.5.3) | Alf `compose` on a property (Alf 1.1 §10.5.2); fUML: a composite link destroys its parts with its whole | `- settings: Settings`, `- pin: optional PinPoint` |
| A reference | a property without composition | a plain property | `- owner: reference to Person` |
| A union of kinds | an abstract class with specializations, its generalization set `{complete, disjoint}` (§9.7) | classification: an object is of exactly one concrete class; Alf `instanceof`, casts `(Kind)x` | `An Elevation is abstract.`, `A ListedElevation is a kind of Elevation and has: …` |
| A kind test | `oclIsKindOf` (OCL 2.4 §7.5.9) | Alf `x instanceof K` (§8.5.5) | `the elevation is a ListedElevation` |
| Reading a kind's attribute | OCL `oclAsType(K).a` | Alf `((K)x).a` | `the heights of the elevation`, where the kind is known |

UML and fUML have no value-level tagged union: a union of shapes is a class
hierarchy, and a value of it is an object of one concrete class. Alf has no
`switch` on classes either; it has `instanceof` and casts. qed's own
metamodel already writes unions this way (`An Expr is abstract.` and its
kinds), and its generated IR has them as tagged JSON
(`{"KindTest": {...}}`).

## The decision

**No new declaration words.** A contained object is an attribute whose type
is a class, without `reference to`: `- settings: Settings` (exactly one),
`- pin: optional PinPoint` (zero or one). A union is an abstract class with
kinds, contained once: `- elevation: Elevation`. These spellings existed;
what changes is what they mean in every layer. Reasons:

- They are UML's composite properties and generalization sets, so the
  semantics stays a subset of fUML/Alf (CLAUDE.md), and the exports are
  direct.
- A new `one of: … or …` value union would be a second way to say what a
  class hierarchy says, against one canonical spelling per construct, and
  would need its own diagrams, exports and gate rules.
- A model's reader already reads `is abstract` and `is a kind of`.

**One new condition: the kind test.** `VALUE is a KIND` (or `is an KIND`):
`the elevation is a ListedElevation`. Its negation is the model's negation,
`not (the elevation is a ListedElevation)`; there is no `is not a`, so that
each meaning has one spelling. The word after `is a` is capitalised, which
tells it from `is a ClassTypeRef` in transformations only by where it is
written: both read a class name, and the model grammar's `is` is followed by
a comparison word, `one of`, `present`, `absent` or `a`/`an` and a class.
The grammar stays LR(1) (`qed grammar model --check`): the case of a
decreasing operation (`- if the shape is a Leaf: 0`) reads the same
production. The IR is `Expr::KindTest { value, kind }`, the kind a reference
to a class.

**Narrowing, so that a union is read only where its kind is known.** An
attribute declared by one kind only (`the heights of the elevation`) may be
read only where a kind test has shown it:

- on the right of `and`, when the left side tests the kind;
- on the right of `or`, when the left side is `not (… is a K)`;
- in the chosen value of a conditional value whose condition tests it
  (`(the top of the elevation if the elevation is a ListedElevation,
  otherwise 0)`), and in the other value for the tests that fail.

Elsewhere the gate refuses the read with rule **E.KindRead** and the fix
(test the kind first). This is the totality check where a union is read: a
rule can never read an attribute the object does not have, and the
generated code never needs a fallback. A kind test of a class that is not a
kind of the value's class, or of a value that is not an object, breaks
**E.KindTest**. The resolver (Rust) and the gate (Lean,
`Qed/Gate/Expressions/Typing.lean`, with its soundness proof) narrow the
same way: the context carries the facts `(object, kind)` known to hold.

**Well-formedness: S.Containment.** Every class contained exactly once
(required, single, by value) must be makeable: a concrete class whose
required single contained objects are all makeable, or an abstract class
one of whose kinds is. So no cycle of required containment (a Project that
needs Settings that need a Project) and no abstract class without a
concrete kind held where an object is required. An optional object or a
list breaks a cycle, as it does in every store. Proven sound in
`lean/Qed/Gate/Containment.lean`.

**Not enforced: "contained in one class only".** UML lets a class be the
type of composite properties of several classes; each object still has one
owner, because contained objects are values: copying an object copies what
it contains. qed's own metamodel relies on this (an `Expr` is contained in a
`Binary`, an `Invoke`, a `Choice`, …), so a class-level rule would reject
it. Stores that need one parent refuse sharing themselves: Firestore
refuses a class that is both contained once and listed as a subcollection,
and the PostgreSQL lowering a class contained once and also referred to or
listed.

## Each layer

| Layer | A contained object | A union |
| --- | --- | --- |
| Gate | navigation typed through the class (`Member`), S.Containment | kind tests (E.KindTest), narrowing (E.KindRead) |
| PostgreSQL (`sql-postgres`) | a `jsonb` column in the owner's row | the same, with a `kind` key |
| Rust services (`rust-axum`) | a nested struct, stored through `tokio_postgres::types::Json` | an enum `#[serde(tag = "kind")]`, one variant per concrete kind |
| Firestore (`python-firestore`) | a map field of the document, checked on every write | a map with a `kind` key; queries filter `elevation.kind`; fields by dotted paths (`settings.level`) |
| MCP (`python-mcp`) | a pydantic model | a discriminated union on `kind` |
| Fixed-size targets | refused: "a contained object" (construct `ContainedObject`) | refused: "a class hierarchy" |
| OCL export | `self.settings.level` | `oclIsKindOf`, `oclAsType(K).a` |
| Alf export | `compose` on the property | refused for kind tests (`instanceof` and casts not written yet) |

**PostgreSQL: `jsonb`, not prefixed columns.** Both were considered.
Prefixed columns (`settings_level`, `settings_unit_name`) keep each value
typed and constrained by SQL, but a union needs every kind's columns in the
row, all nullable, with a `CHECK` per kind tying the tag to which are set;
an optional contained object makes every column nullable; a list inside a
contained object needs a table again, and the column names grow with the
depth. `jsonb` was chosen:

- one wire shape on every target: the same tagged JSON as the Rust services
  (serde), Firestore (maps) and MCP (pydantic), so a value moves between
  them unchanged;
- the row is the unit of change: a contained object has no identity and is
  written with its owner, atomically, with no join;
- unions, optional objects and lists of values inside need no extra
  columns or tables.

The cost: SQL does not check the values inside the document. The services
check them: the Rust service decodes it into its typed struct or enum
(serde, `deny_unknown_fields`), and Firestore and MCP check every field's
range, length and list size on writes. Rules over contained objects and kind
tests are not generated for services yet (refused with that reason), and
the Rust service does not yet check ranges inside a contained object.

## What is open

- Services: rules that read a contained object or test a kind; ranges
  inside contained objects in the Rust service; enumerations, decimals and
  times inside contained objects in the Rust service.
- PostgreSQL: `CHECK` constraints on the shape of the document
  (`jsonb_typeof`, the `kind` tag).
- Alf: kind tests as `instanceof`, reads of a kind's attributes as casts.
- Firestore and PostgreSQL: lists of objects inside a contained object.
- OCL import of `oclIsKindOf`.

## Sources

- OMG, *Unified Modeling Language 2.5.1*, §9.5 (properties, aggregation),
  §9.7 (generalization sets): <https://www.omg.org/spec/UML/2.5.1/>
- OMG, *Action Language for Foundational UML (Alf) 1.1*, §8.5.5
  (classification expressions), §10.5.2 (property definitions, `compose`):
  <https://www.omg.org/spec/ALF/1.1/>
- OMG, *Semantics of a Foundational Subset for Executable UML Models
  (fUML) 1.5*, composite links: <https://www.omg.org/spec/FUML/1.5/>
- OMG, *Object Constraint Language 2.4*, §7.5.9 (`oclIsKindOf`,
  `oclAsType`): <https://www.omg.org/spec/OCL/2.4/>
