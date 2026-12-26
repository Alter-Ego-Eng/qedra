# Target models

Every cartridge for a fixed-size target follows conventions of its language:
which type stores an integer, which words a generated name must avoid, and
how the result of an event is spelled. In qed these conventions are not
hidden in the generators: they are **target models**, written in the same
controlled natural language as domain models, checked by a Lean gate, and
read by the cartridges.

| Target model | Used by |
| --- | --- |
| [`model/targets/c.tuml`](../../model/targets/c.tuml) | `c-embedded` |
| [`model/targets/rust.tuml`](../../model/targets/rust.tuml) | `rust-no-std`, `rust-axum`, `self` (reserved words) |
| [`model/targets/systemverilog.tuml`](../../model/targets/systemverilog.tuml) | `verilog` |
| [`model/targets/wit.tuml`](../../model/targets/wit.tuml) | `wasm-component` |
| [`model/targets/lean.tuml`](../../model/targets/lean.tuml) | `self` (Lean structures of qed's metamodels) |
| [`model/targets/python.tuml`](../../model/targets/python.tuml) | `python-mcp`, `python-firestore`, `python-types` (reserved words; the types of values); read by `qed translate` on Python sources (typing, unbounded integers, idioms) |
| [`model/targets/typescript.tuml`](../../model/targets/typescript.tuml) | `typescript-types` (names every object has; the types of values) |

The idea comes from AndroMDA, whose cartridges kept their type mappings in
mapping files; qed adds what AndroMDA never had: proofs that the mappings are
right, once for every model.

## The language

```tuml
Target Rust, version 1.
> Rust 2024.

Language:
  - typing is static
  - absent values have optional types
  - unsigned overflow traps
    > A panic with debug assertions; release builds wrap unless
    > `overflow-checks` is set.
  - errors are result types

Integers are stored in the first type that holds their range:
  - "u8": unsigned 8 bits, from 0 to 255
  - "u16": unsigned 16 bits, from 0 to 65535
  - "i32": signed 32 bits, from negative 2147483648 to 2147483647

Values are written:
  - truth values: "bool"
  - integers: "i64"
  - text: "String"
  - optional values: "Option<{}>"
  - lists: "Vec<{}>"

Reserved words, written with the prefix "r#":
  "as", "break", "type".

Statuses:
  - out of range: "OutOfRange"
    > A parameter is outside its range.
  - not allowed: "NotAllowed"
    > The current state has no transition on the event.
  - refused: "Refused"
    > No condition of the event's transitions holds.
  - rule broken: "RuleBroken"
    > The result would break a range or a rule of the model.

Refused:
  - an integer without a range
    > needs a range (`integer from ... to ...`): no_std Rust types have a fixed width
  - a range wider than 32 bits
    > has a range that does not fit 32-bit integers, in which calculations are made
```

- **Language** facts (step 20b): what decides how code in the language is
  lifted into a model and written from one. Each fact is one sentence, with
  its evidence as a description:
  - typing: `typing is static`, `typing is dynamic`;
  - absent values: `no value is absent`, `pointers may be null`,
    `absent values have optional types`, `any value may be null`;
  - integer overflow, for unsigned and for signed integers:
    `unsigned overflow wraps`, `… is undefined`, `… traps`, `… saturates`,
    `… cannot happen`;
  - errors: `errors are status codes`, `… result types`, `… exceptions`,
    `… panics`.

  The C lifter reads them (`qed translate`): its report says what C does
  where a lifted effect can leave its type (`unsigned overflow wraps; signed
  overflow is undefined`).
- **Storage.** An integer is stored in the first listed type that holds its
  range. Hardware writes `Integers are stored in registers exactly as wide as
  their range.` instead, and Lean `Integers are stored as unbounded integers.`
  A type may list its other spellings in code: `"int32_t": signed 32 bits,
  from negative 2147483648 to 2147483647, also written "int", "signed",
  "signed int"`. Generators write the first name; lifters read them all.
- **Values** (`Values are written:`): the type a generator writes for each
  kind of value: `truth values`, `integers` (those whose type is not chosen
  from their range), `decimals`, `text`, `identifiers`, and the forms that
  hold another value, `optional values`, `lists` and `values of their own
  kind` (`Box<{}>` in Rust), where `{}` stands for the type held. The self
  cartridge writes qed's own Rust and Lean types from the Rust and Lean
  target models (`Vec<Expr>`, `Array Expr`); each kind is spelled once, and
  `{}` appears exactly in the forms (rule `T.Values`). The service,
  `no_std` and WebAssembly cartridges read the same tables (WIT writes
  `list<{}>`); services store identifiers as text, so they write the
  target's `text` for them.
- **Reserved words**, and how a name that is one is escaped: with a prefix
  (`r#type` in Rust, `%flags` in WIT), a suffix (`int_` in C), or both
  (`«class»` in Lean: written with the prefix "«" and the suffix "»").
- **Statuses**: each has a meaning (`ok`, `invalid argument`, `out of range`,
  `not allowed`, `refused`, `rule broken`), and a name in the target's own
  style. Cartridges ask for a meaning, never for a spelling.
- **Refused** constructs, and why: an integer without a range, a range wider
  than 32 bits, a value without an initial value, a decimal, text, an
  identifier, a reference to an object, an optional value, several values (any
  list), a list without a maximum, an association, a class hierarchy, a call
  to an operation. A
  fixed-size target that stores bounded lists refuses only lists without a
  maximum: they are stored as an array of N elements and a count. The reason completes a sentence about the
  element at fault: "the count" + "needs a range ...". A model with such a
  construct is refused with exactly this text.
- **Emulated** constructs: rewrites between procedures that give the
  printer only what its language has (step 21d). The hardware target
  writes:

  ```text
  Emulated:
    - lists unrolled
      > SystemVerilog has no loops that synthesise into one clock cycle on data of varying length: ...
  ```

  A list of at most N becomes N values and a count; sums, quantifiers,
  additions and queries read or write the N positions
  (`qed_cartridge_api::rewrite`). The rewrite applies to procedures, rules
  and queries before printing, so the printer decides nothing about lists.
  `qed-sim` checks it back to back with the model on every model with
  lists, and four kinds of wrong unrolling are caught.

  The C target writes `quantifiers as loops`: each `there is …`,
  `for each …` and `the sum of …` becomes a loop value that names the
  event's arguments and enclosing elements its condition reads, and the C
  printer writes it as a static function with one bounded loop. Rust
  targets list no rewrite for quantifiers: their iterators are the
  language's own.

  Whatever the target, the rewrite then marks each sum over a list
  (`the sum, for each item of the items, of …`) with the interval of each
  summed value and of the sum, and each value computed in rounds with the
  intervals of its start, of its variable and of where the rounds stop,
  found from the ranges they read, as the gate follows them. Printers
  read these to state loop invariants (ACSL in C) rather than compute
  them again.

- **Idioms** (step 20c): constructs of the language with a known meaning in
  model terms, each with that meaning as its description. Generators write
  them natively only when they are listed; lifters read them only when they
  are listed. The catalogue has `compound assignments` and `named constants`
  (read by the C lifter), `quantifiers as iterators` and `sums as
  iterators` (written by the Rust printer, which refuses quantifiers and sums
  when they are missing, since Rust targets have no emulation for them), and
  `choices as selections` ([conditional values](language.md#conditional-values)
  as `core::hint::select_unpredictable`, written by the Rust printers, which
  refuse conditional values without it):

  ```text
  Idioms:
    - sums as iterators
      > `the sum of the L` is `l.iter().sum::<i64>()`: the values are within
      > their ranges and the list within its maximum, so the sum fits 64 bits.
  ```

  An idiom and an emulation never write the same construct: a target that
  writes quantifiers or sums as iterators does not also rewrite them as
  loops or unroll its lists.

Code names are quoted and taken literally. `qed fmt` prints the canonical
form, `qed check` runs the target gate, `qed parse` prints the JSON
(`docs/reference/target.v1.schema.json`), and `qed grammar target` exports the
grammar.

## What the target gate proves

`lean/Qed/TargetGate.lean`, run on every target model in CI:

| Rule | Specification |
| --- | --- |
| `T.TypeRange` | a type's stated range is exactly what its bits hold, signed (two's complement) or unsigned |
| `T.Covers` | with first-type storage, some type holds every 32-bit integer |
| `T.Exact` | only first-type storage lists types |
| `T.Unique` | types are listed once; statuses and reserved words share one namespace, each declared once |
| `T.Escape` | a non-empty prefix or suffix (or both), and an escaped word is not itself reserved |
| `T.Outcomes` | a target with statuses has exactly one for out of range, not allowed, refused and rule broken; the others at most one |
| `T.Refuses` | a fixed-width target refuses integers without a range and ranges wider than 32 bits; no construct is refused twice |
| `T.Emulation` | a rewrite is stated once, and what it needs holds: a target that unrolls lists refuses lists without a maximum and accepts lists with one |
| `T.Fact` | each language fact states one thing, and nothing is stated twice |
| `T.Overflow` | overflow `cannot happen` exactly when integers are stored as unbounded integers |
| `T.Spelling` | another spelling of a type names that type only: type names and spellings are all distinct |
| `T.Idiom` | an idiom is listed once; iterators exclude the emulations of the same construct (quantifiers as loops, lists unrolled) |

Two theorems state what cartridges rely on. For a target that passes the gate:

- `choose_sound`: the type chosen for a range is one of the target's types,
  its range is what its bits hold, and it holds every value of the range;
- `choose_total`: every range within 32 bits has a type. With `T.Refuses`,
  every integer a cartridge stores has a range within 32 bits, so a generator
  never meets a range without a type.

The cartridges use the same first-match rule (`qed_cartridge_api::targets::choose`).
For lifters, `lookup_sound`: the type a name in code stands for (its name
or a spelling) is one of the target's types, and its range is what its bits
hold; with `T.Spelling`, no name stands for two types.

## The bounded view

Cartridges for fixed-size targets generate from one view of a model: its
classes as fixed-size values (each with its kind: an integer with its range,
a boolean or an enumeration) and its state machines grouped by event, with
typed parameters. As with AndroMDA's metafacades, the shape of the view is
generated: [`model/self/bounded.tuml`](../../model/self/bounded.tuml), turned
into Rust and Lean types by the `self` cartridge. The logic that computes it,
and refuses what the target states it cannot store, is hand-written
(`qed_cartridge_api::bounded`).

`qed view MODEL --target c|rust|systemverilog|wit` prints the view as JSON
(`docs/reference/view.v1.schema.json`): what a target makes of a model, or
the refusal, in the target's words:

```console
$ qed view model/domain/shop.tuml --target c
qed: model/domain/shop.tuml: Places: unsupported: the association Places needs storage for links between objects; not supported on C targets yet
```

The view is checked in Lean (`lean/Qed/ViewGate.lean`, rule `B.Faithful`):
`viewOf` computes it a second time from the model, independently of the
Rust, and every view qed gives must equal it (`scripts/check-gate.sh` runs
`qed-check --view VIEW.json IR.json` on every model and fixed-size
target). `Qed.ViewGate.sound` proves that no diagnostic means equality.
Together with the [procedure gate and the refinement
proof](transformations.md), this links a model to what its events do on
every fixed-size target, before the target's rewrites.

The printers that lay out code stay hand-written Rust: they are where
determinism and exact formatting live, and a template language would turn
them into unverified code.
