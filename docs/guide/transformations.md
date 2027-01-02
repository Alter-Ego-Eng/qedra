# Model transformations

qed writes its own model transformations in qed. A transformation says how
instances of a **target metamodel** are made from instances of **source
metamodels**. It is written in the same controlled natural language as
models: a deterministic parser reads it, and an interpreter written in Rust
(`qed-transform`) runs it. One grammar,
[`transformation.print.ebnf`](../../model/grammar/transformation.print.ebnf),
prints the one canonical form (`qed fmt`) and reads transformations: the
parser is compiled from it ([self-hosting](self-hosting.md)), but for values
and conditions, and never backtracks.

The first transformation written this way is the one every fixed-size
cartridge relies on: what each event of a state machine does, and each
class's rules as values, from the bounded view of a model
([`model/transformations/procedures.tuml`](../../model/transformations/procedures.tuml)).
Two more are run by qed: the lowering of a domain model to its platform
([`lowering.tuml`](../../model/transformations/lowering.tuml)), and the data
structures of qed's own metamodels, which the self cartridge prints in Rust
and Lean
([`structure.tuml`](../../model/transformations/structure.tuml)). Three
make the code of cartridges, printed by printing grammars: the PostgreSQL
schema of a service
([`sql.tuml`](../../model/transformations/sql.tuml)); the whole embedded
C, from the bounded view, the model, the C target and the procedures: in
the header the enumerations, structures, prototypes and ACSL contracts,
and in the source the `init` functions, the predicates and `rules_hold`
functions with the helper functions their loops call, the events with the
operations they call, the queries on lists, and the functions of the
library operations
([`c-embedded.tuml`](../../model/transformations/c-embedded.tuml), the
`c-embedded` cartridge's only way to write C); the `no_std` Rust crate
([`rust-no-std.tuml`](../../model/transformations/rust-no-std.tuml)); the
SystemVerilog package and modules
([`verilog.tuml`](../../model/transformations/verilog.tuml)); and the
[types of a model's data](types.md), in two steps: what they are
([`data-types.tuml`](../../model/transformations/data-types.tuml)), then
how Python writes them
([`python-types.tuml`](../../model/transformations/python-types.tuml)) and
how TypeScript does
([`typescript-types.tuml`](../../model/transformations/typescript-types.tuml)),
where a third adds the names a module uses
([`typescript-imports.tuml`](../../model/transformations/typescript-imports.tuml)):
it reads the module the second made, since `there is a Call within …` looks
through inputs only;
and the [MCP server](mcp.md) of a library, in two steps too: what it serves
([`tool-server.tuml`](../../model/transformations/tool-server.tuml)), then
the package in Python
([`python-mcp.tuml`](../../model/transformations/python-mcp.tuml)). The
[store of documents](firestore.md) of a model, whatever its language
([`document-store.tuml`](../../model/self/document-store.tuml)), is made by
one, all but its rights
([`document-store.tuml`](../../model/transformations/document-store.tuml)),
and read by two: one writes the package in Python
([`python-firestore.tuml`](../../model/transformations/python-firestore.tuml)),
one the rules and the indexes Firestore reads beside it
([`firestore.tuml`](../../model/transformations/firestore.tuml)).

## A first look

```tuml
Transformation Branches, version 1, from Qed to Procedure.
> One branch per transition of a state machine.

Make a Branch from a Transition:
  - transition: the id of the transition
  - source: the source of the transition
  - target: the target of the transition
  - guarded: whether the transition has a guard
```

- The header names the source metamodels, in order, and the target
  metamodel. Metamodels are models such as
  [`model/self/qed.tuml`](../../model/self/qed.tuml), found by their model
  name: next to the transformation, then in `model/self/`.
- `Make a Branch from a Transition:` is a **mapping**. It has one item per
  attribute of the made class, in any order. `qed check` refuses a mapping
  that leaves an attribute unset, sets one twice, or names one the class does
  not have.
- A class with no attributes is made by a mapping with no items, which ends
  with a period: `Make a ThisExpression from an AttrRef.` When it is a kind
  of an abstract class, the output names it (`"ThisExpression"`), as
  canonical JSON writes such a kind.
- Inside a mapping, the source object is named by its class in words:
  `BoundedClass` is `the bounded class`. When two source metamodels define a
  class of the same name, the first one wins; write `a Range of Qed` to name
  the other.
- The first mapping is the entry: it makes the output from the first input,
  or from every input when it has a source for each (`Make a Platform from
  a Model and a Profile:`).
- Two sources of one class need names: `Make a Pair from a Kind (the child)
  and a Kind (the parent):` reads them as `the child` and `the parent`.
- Several mappings may make one class from the same sources when each has a
  label: `Make a Secret, the token, from a Settings:` is chosen by `a
  Secret, the token, from the settings`.

## Values

| Written | Means |
| --- | --- |
| `the source of the transition` | an attribute; over a list, the attribute of each element, flattened |
| `the distinct source of ...` | the same, keeping the first of equal values |
| `the distinct of ...` | an attribute named `distinct` (a query's): `distinct` followed by `of` is a name |
| `the first of ...`, `the last of ...` | the first and the last element of a list; an error when it is empty, since no value would be right: say first what an empty list gives (`(the first of the bindings of the operation if the operation has a bindings, otherwise nothing)`) |
| `the number of ...` | how many elements a list has |
| `the last of the item`, `the first of the range` | of an object rather than a list, its attribute `last` or `first` (a procedure's `Item` has one) |
| `the part of the values of the class before the value` | the elements of a list before the first equal to a value, in order; an error when the value is not in the list. A loop invariant repeats this way what the checks before the loop found (`for each earlier value of the part of ... before the value, the conjuncts of the earlier value`) |
| `for each machine of the machines of the class, an Operation from ...` | the value for each element, with the element named, as one list (a `such that` may come before the comma) |
| `each move of the moves of the event such that ...` | the elements of a list that meet a condition |
| `the numbers from 0 to (the capacity of the list minus 1)` | the whole numbers from one to another, both included, as a list; none when the last is smaller, and at most 65,536. A loop over them makes something for each position (a register of a circuit) |
| `for each parameter of the params of the operation and each argument of the arguments of the call, ...` | two lists walked side by side: the elements at the same position, both named, as far as the shorter list goes |
| `each Call within the rule such that ...` | every object of a class inside a value, at any depth, the value itself included, in the order they are written: the condition names each by its class (`the call`), and `for each fold of (each Accumulate within the procedures), ...` gives it another name |
| `the length of the name of the class` | how many characters a text has. Of an object, its attribute `length`, as for `first` and `last` |
| `the capacity of the value minus 1` | an integer less another, read from the left |
| `the Transition identified by ...`, `each Transition identified by ...` | the objects of that class with these ids, from any input |
| `a Branch from each move of ..., and the event` | the mapping that makes a `Branch` from these sources, once per element of the first; nothing gives nothing |
| `a Value from the guard of the transition` | when `Value` is abstract, the mapping that makes one of its kinds from an object of this kind (below) |
| `whether ...` | a condition as a truth value |
| `12`, `negative 3`, `"text"`, `true`, `false` | literals |
| `negative the min of the range` | an integer negated |
| `nothing` | no value, for an optional attribute; no element, for a list (where a list is made, a single value is a list of one) |
| `a new line`, `a blank line` | the texts of one and of two line breaks, which a quoted text cannot hold: `the description followed by a blank line followed by "Model element ..."` |
| `the texts "<stdbool.h>" and "<stdint.h>"` | a list of texts written in place, in order (texts joined by `followed by` make one text) |
| `"/api/" followed by the plural of the table` | texts joined into one text (a number among texts is written in digits); otherwise a list of the parts, where a list adds its elements, nothing adds none, and adjacent texts among lists are one element, a join in parentheses too (`the name of the class followed by "_t *self" followed by (for each parameter of ..., ...)`) |
| `the concatenation of (for each move of the moves of the event, ...)` | the texts of a list joined into one text, in order |
| `the description of the move indented by 2` | each line of a text after so many spaces, its trailing spaces removed: a description under a bullet |
| `the snake case of ...`, `the kebab case of ...`, `the plural of ...`, `the camel case of ...`, `the constant case of ...`, `the pascal case of ...`, `the words of ...` | the naming conventions of the platform: `itemCount` is `item_count`, `item-count`; the plural of `order_line` is `order_lines`; `Progress` in camel case is `progress`; `itemCount` in constant case is `ITEM_COUNT`, as C names enumeration values; `EUR` in pascal case is `Eur` and `itemCount` `ItemCount`, as Rust names types and variants; the words of `startInfusion` are `start infusion`, as models write it ([lowering](lowering.md)) |
| `the article of the name of the class`, `the capital article of ...` | `a` or `an` before a name, as qed's language writes it: `an` before `Order`, `a` before `User`, `Euro` or `One`; from the first letter, past any symbol before it. The capital article is `A` or `An` |
| `the first line of the description of the value` | a text up to its first line break, without the spaces at its end, for a note that has one line. An attribute a transformation adds cannot be named like this or another phrase read before `of` (`words`, `plural`, `number`, ...): it could never be read, and is refused |
| `the single line of the description of the class`, `the sentence case of ...`, `the phrase of ...` | the prose of a description inside another text: the whole of it on one line; with its first letter capital, as a title (`start infusion` is `Start infusion`); as a part of another sentence, its first letter in lowercase and without its last period (`How a label rounds.` is `how a label rounds`) |
| `the decimal of the min of the range with decimals 2` | a count of `10^-decimals` written as a decimal number, as models write a measure with decimals: `60` with 2 decimals is `0.6`, `3000` is `30`, `-5` is `-0.05`; nothing when the count is nothing. `with` ends a name, so a name before it needs no parentheses; `by` is part of a name when `of` follows it (`the satisfied by of the requirement`) |
| `("large" if the size of the kind is greater than 10, otherwise "small")` | the value of the first case whose condition holds, otherwise the last; as in models |
| `(a Secret, the url, from the settings followed by ...)` | a value in parentheses, where a single value is read |
| `each kind of the kinds of the shapes sorted by the name of the kind` | the elements in the order of a value of each (texts or numbers); equal ones stay in the list's order |

Objects already made by a mapping are read like the inputs' objects: `the
name of the secret`, where the secret was made a moment before, gives the
name the mapping wrote.

Inside a value, `followed by` joins whole values: `the name of the class
followed by "_id"` is the name, then `_id`. The object of `the ... of`, the
list of `each ... of`, the ids of `identified by` and the sources of `a ...
from` are single values, so they never take a `followed by` that comes
after them; parentheses make one value of a join.

Words that go on with a value (`such that`, `sorted by`, `before`,
`minus`, `indented by`, `followed by`, `and`, `or`, `, and`) belong to the
innermost value that can take them: in `each x of each y of the zone such
that the y is big`, the condition chooses among the `y`. Parentheses give
them to the outer value: `each x of (each y of the zone) such that …`.
`qed fmt` writes the parentheses where they are needed, and a value that
ends with a `from` list is written in parentheses before a comma (`for each
x of (a Y from the z), …`). Each text has one reading: qed checks that its
grammar is unambiguous (`qed grammar transformation --check`).

**Derived attributes** add a name to a source class for the whole
transformation:

```text
The moves of an Event are each Transition identified by the transitions of the event.
```

One written with `are` is a list: a single value is a list of one, nothing
an empty list. A derived attribute may use itself, as the chain of a
class's ancestors does:

```text
The chain of a Kind are (the chain of the Kind identified by the parent of the kind followed by the kind if the kind has a parent, otherwise the kind).
```

A derived attribute belongs to the class of that name in the first source
that has one. When an earlier source has a class of the same name, it
names the metamodel, as a mapping's source does: the C transformation reads
from the bounded view and from the procedures, which both have a `Value`,
so the names an expression of the procedures reads are

```text
The names of a Value of Procedure are nothing.
```

for the kinds without names of their own, written after them (the first
attribute whose class the object is of is taken).

A cycle (a kind that is its own ancestor) stops with an error after 256
derived attributes computed within one another, rather than running
forever.

An input object is copied as it is when the input and the output have the
same metamodel: a transformation from Qed to Qed writes `- associations:
the associations of the model` and changes only what it makes. It is
copied too when its class is declared alike in both metamodels, from a
package they share: qed's sentences use the IR's Expressions, so
`- value: the value of the derived` keeps the expression as it is, for the
printing grammar to write (step 56a). A reference
holds an id, so a text fits it (`- target: the name of the state machine`
for a `reference to Enum`).

## Using another transformation

The transformations of several targets read a model alike: the class an
event belongs to, the type an integer is stored in, the names a value
reads. What they share is written once, in a transformation that others
use, as models use models:

```tuml
Transformation Reading, version 1, from Bounded and Procedure and Qed and Target.
> What fixed-size targets read of a model alike.

The model class of a BoundedClass is the Class identified by the class of the bounded class.
```

```tuml
Transformation Prefixes, version 1, from Bounded and Procedure and Qed and Target to C using Reading.

The prefix of a BoundedClass is the snake case of the name of the model class of the bounded class.
```

- `using` comes last in the first sentence and names one transformation or
  several (`using Reading and Naming`), found by their names: `Reading` is
  `reading.tuml`, next to the one that uses it, then in
  `model/transformations/`, then among those built into qed.
- The derived attributes, mappings and refusals of the one used are read as
  if written after its own. Its own definition of an attribute of a class
  stands instead of theirs, and the first mapping, the entry, is always its
  own.
- Both read the same source metamodels in the same order, so that a class
  name means the same in each, and make the same target; the one used may
  name no target (no `to`), and then only defines attributes.

`qed check` reads a transformation with those it uses. qed's own shared
one is
[`bounded-reading.tuml`](../../model/transformations/bounded-reading.tuml),
used by the C, the `no_std` Rust and the SystemVerilog transformations. Code
that runs a transformation reads it with `qed_transform::shipped`, or with
`qed_transform::using` and a way to find the others.

## Kinds

A mapping may make an abstract class. `a Value from the guard of the
transition` then picks, among the mappings that make a kind of `Value`, the
one whose source is closest to the object's own class, as ATL's rules do.
The procedure transformation turns each kind of expression into a value
this way:

```text
Make a Constant from an IntLit:
  - value: the value of the int lit

Make a Binary from a Binary:
  - operator: the op of the binary
  - left: a Value from the lhs of the binary
  - right: a Value from the rhs of the binary
```

Two mappings equally close to an object are an error, and so is an object
of a kind no mapping makes.

A mapping may hold only for some objects of its class: `when` and a
condition after its sources, as ATL's filters and QVT's `when` clauses
do. Mappings whose condition does not hold are left out before the
closest is chosen, so one class of the source may make different classes
of the target by its values. The Alf export writes a negative number as
a negation, Alf having no negative literals:

```text
Make a NaturalLiteral from an IntLit and a Model when the value of the int lit is at least 0:
  - value: the value of the int lit

Make a Unary from an IntLit and a Model when the value of the int lit is less than 0:
  - operator: "Negate"
  - operand: a NaturalLiteral, the magnitude, from the int lit

Make a NaturalLiteral, the magnitude, from an IntLit:
  - value: negative the value of the int lit
```

Labelled mappings are chosen the same way: `an Expression, the minimum,
from the range` picks, among the mappings labelled `the minimum` that
make a kind of `Expression`, the one whose condition holds.

Derived values are chosen otherwise: of the definitions of a name, the
first written whose class the object belongs to is taken. A definition
for a general class therefore comes after those for its kinds, as a last
case:

```text
The bound name of a Loop is (the variable of the loop if the loop has a variable, otherwise "").

The bound name of an Accumulate is the variable of the accumulate.

The bound name of a Value of Procedure is "".
```

Written the other way round, the definitions for a `Loop` and an
`Accumulate` would never be used: the check refuses that, naming the
definition hidden and the one that hides it.

## Instances

A small object whose shape is fixed is written where it is used, its
fields given in its class's order, each once, with commas between them and
`and` before the last:

```text
Make a Clause, the readable, from a Parameter:
  - kind: "Requires"
  - terms: a Call with function "\\valid_read" and arguments (a Binary with operator "Add", left (an Atom with text the c name of the parameter) and right (an Atom with text "1"))
```

The C contract `requires \valid_read(values + 1);` needs no labelled mapping
for each of its nodes. A field's value is put in parentheses unless it is a
single word, a text, a number or `the …`, and so is an instance followed by
more words. The class must be one of the target's and not abstract; `qed
check` and every run say which fields are missing or out of order.

## Conditions

These forms are the model language's own:
- comparisons: `is equal to`, `is not equal to`, `is less than`,
  `is greater than`, `is at least`, `is at most`;
- `there is an other of ... such that ...`;
- `not (...)`.

As in models, `and` and `or` are never mixed without parentheses.

Three forms belong to transformations:
- `the move has a guard` and `the other has no guard`: an optional value is
  present, or a list has an element;
- `the type of the attribute is a ClassTypeRef`: an object is of that class
  or of one of its kinds;
- `there is a Call within ... such that ...`: any object of that class
  contained in the value, at any depth, the value itself included; without
  `such that`, any object of that class (`there is a Loop within the value
  of the rule`). The class is read in each object's own metamodel, so two
  sources may each have a class of that name.

## Refusals

Some inputs have no output: a list of values without a maximum cannot be an
array column. A **refusal** says which, and why:

```text
Refuse an Attribute if not (the type of the attribute is a ClassTypeRef) and the multiplicity of the attribute has no upper: "a list of values needs a maximum to be stored: write `list of at most N ...`".
```

A refusal of a source class is checked on every object of that class in
the inputs, before the output is made. A refusal of a target class (`of
Psm` when a source has a class of that name) is checked on the output,
read again as an instance of the target: two columns with one name are
found where the columns are. Every refusal that applies is reported, one
per line, as `element: reason`, and there is no output. The element is the
object's id, or its class in words and its name (`profile local`), or what
`at` names:

```text
Refuse a Table of Psm at the source of the table if the first of (each other of the tables of the database of the platform such that the name of the other is equal to the name of the table) is not equal to the table: "its join table " followed by the name of the table followed by " has the name of another table; rename one of them".
```

The inputs are named by their class everywhere (`the model`, `the
profile`), unless a nearer name hides them, and so is the output in a
refusal of a target class (`the platform`). A number where a text is
stored, as in a reason, is written in digits.

## The lowering

`model/transformations/lowering.tuml` makes the platform-specific model
of a service from a domain model and a profile ([lowering](lowering.md)):
tables, operations, security, observability, scaling and deployment, with
the refusals of the platform. It reads two inputs, the model (`qed parse`)
and the profile (`qed profile NAME`):

```text
qed parse model/domain/shop.tuml > shop.json
qed profile local > local.json
qed transform model/transformations/lowering.tuml --input shop.json --input local.json
```

It is the lowering `qed lower` and `qed gen` run (`qed_mda::lower`). Its
oracle is a second lowering written in Rust (`qed_mda::oracle`): on every
model of the repository and both service profiles, the two give the same
platform, or both refuse, the Rust's reason among the transformation's
(`crates/mda/tests/oracle.rs`); and so on profiles and models with seeded
faults.

## Running and checking

```text
qed check model/transformations/procedures.tuml
qed fmt --check model/transformations/procedures.tuml
qed view model/domain/pump.tuml --target c > view.json
qed parse model/domain/pump.tuml > pump.json
qed transform model/transformations/procedures.tuml --input view.json --input pump.json
```

Inputs and output are canonical JSON, so the output is the same, byte for
byte, as the output of `qed view MODEL --target c --procedures`, which runs
the same transformation inside qed.

A transformation starts from its first mapping. One transformation can
make several outputs from the same inputs, sharing its derived attributes:
`--entry LABEL` starts from the first mapping labelled `the LABEL`.
[`c-embedded.tuml`](../../model/transformations/c-embedded.tuml) makes the
C header from its first mapping and the source from `Make a File, the
source, from …` (`--entry source`).

An error in a transformation does not hide the others: `qed check` reads
on at the next item of a mapping, or at the next derived attribute, refusal
or mapping, and reports every error, one a line, with its place:

```text
qed: shapes.tuml: line 3, column 18: expected "is" or "are", found 1
shapes.tuml: line 6, column 16: expected ":", found "the"
```

## How a transformation is trusted

Five checks keep the procedure transformation honest:

- **A hand-written Rust oracle**
  (`qed_cartridge_api::procedure::oracle`). It must give the same procedures
  on every model of the repository, for both the C and the Rust targets.
  Seven edits of the transformation (a guard test reversed, `distinct`
  dropped, the wrong attribute read) must each give a wrong result on some
  model.
- **An interpreter of procedures** (`qed-sim`). It agrees with the
  interpreter of models at every step of the tests derived from every model.
- **A Lean gate** (`lean/Qed/Procedures.lean`, rule `P.Refines`). The
  transformation is written a third time, in Lean (`ofView`), and the
  procedures qed makes, before the target's rewrites, must equal its
  result on every model and target the fixed-size targets accept
  (`scripts/check-gate.sh`; `qed view MODEL --target T --procedures
  --transformed` prints them, `qed-check --procedures VIEW IR PROCEDURES`
  compares). `Qed.Procedures.sound` proves that no diagnostic means
  equality; wrong refused states, branch order, guards, writes and ranges
  are each refused.
- **A refinement proof** (`lean/Qed/Refinement.lean`). Two semantics of an
  event, on an object and its arguments: the model's (the first transition
  from the object's state whose guard holds, in the machine's order;
  otherwise refused when every transition from that state has a guard, not
  allowed when none leaves it) and the procedure's (the first branch whose
  condition holds; otherwise refused in its refused states).
  `Qed.Refinement.refines` proves they agree for every object, every
  argument and every outside world (the results of operations, the room in
  lists, the rules checked on the result); `ofView_refines` applies it to
  every procedure the Lean transformation makes, so procedures that pass
  the gate above do what the model says. Values are integers, booleans,
  enumeration values, texts and lists: decimals are left out of this
  semantics, and so are the target's rewrites, which `qed-sim` checks.
- **A fixture** (`model/fixtures/transform/switch.tuml`). It holds the cases
  the domain models lack: parameters without a range, read or not.

## Limits

- No arithmetic yet, and texts are only joined and named (step 34b):
  transformations mostly build objects from objects. The rewrites that target models choose (step 21d,
  [targets](targets.md)) need positions and arithmetic, so they are written
  in Rust (`qed_cartridge_api::rewrite`) and checked back to back by
  `qed-sim`.
- Recursion is bounded by depth (256), not proved to terminate: step 35b
  plans structural recursion checked by the gate.
- Printers are Rust: they translate procedures, values included, to C,
  Rust and SystemVerilog (steps 21b and 21c), and decide nothing about what
  an event does.
