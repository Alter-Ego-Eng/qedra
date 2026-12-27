# qed as a library (step 60)

Asked by the maintainer on 2026-12-26: bindings for Python, TypeScript, Java and
others, so that a program uses qed as a library and not only as a separate
process.

**Status (2026-12-26): in progress.** Done: the core library (60a), the Python
package (60b, but for the texts as types), with `evaluate`, rules on facts, and the
package for Node.js (60d, but for the browser), `diff`, questions and several
patches (2026-12-27), generated from a
model of the interface and typed by the generated types, and the types of
the data of a user's model in Python and in TypeScript (60g). See
[qed as a library](../guide/library.md), [the types](../guide/types.md) and
[the types in TypeScript](../guide/types-in-typescript.md).

## Who needs it, and for what

- **ink** calls qed from Python, as a process: `fmt`, `check`, `parse` and
  `apply --dry-run` when an agent writes or edits a design, `ir lower` when it
  is built. Speed is not its problem (measured there on 2026-12-26: 11 to 29 ms
  for `fmt`, `parse` and `ir lower`, 76 to 143 ms for `check`). It asks for, most
  useful first: named texts in memory, instead of a temporary directory written
  for each request so that `uses` resolves; problems as data, and no panic that
  takes its server down, since the input is not trusted; the evaluation of
  lowered rules on facts it supplies, with "unknown" where one is missing, which
  it wrote itself; a smaller install (`qed` as it builds it is 296 MB, with
  its debug information). It would not give up results equal to the command's
  byte for byte, a version it can pin, and a time limit.
- **A downstream project in Python** generates its store and servers from a
  model in its build, and reads the model in tests and tools. It wants a
  dependency that `pip` installs and pins, not a binary each machine must find.
- **Editors and web pages** (steps 25 and 53, the playground) want the reading,
  the printing and the review of a model without a server.

## What is there

- The crates `tuml`, `tuml-ocl` and `tuml-review` are Rust libraries already;
  reading, applying a patch, printing, lowering and generating are functions of
  libraries.
- What the commands add to them (finding used models, running the gate,
  profiles, the change loop) is in the binary only: the crate `qedra` has no
  library.
- The gate is a Lean program, called as a process with a file. It starts in
  milliseconds, but its answer is proved for the code Lean compiled: a port of
  it to another language would lose what makes it worth asking.
- One JSON contract (`qed.v1`), the IR's JSON Schema, and metamodels from which
  types can be generated.

## The principle: bindings are generated

Asked by the maintainer on 2026-12-26: no glue is written by hand for each
language. The interface of the library is a model of qed,
[`model/self/library.tuml`](../../model/self/library.tuml): its operations with
their parameters and results, the results and problems, the settings, the
ways a call fails, each described once.
[`model/transformations/interface.tuml`](../../model/transformations/interface.tuml)
makes from it the interface as any language offers it
(`model/self/interface.tuml`), and one printing grammar prints each file, all in
the fixed point of `qed gen self`:

| Grammar | Prints |
| --- | --- |
| `library.rust.print.ebnf` | the trait `qed_core` implements: a missing or different operation does not compile |
| `library.pyo3.print.ebnf` | the Python binding: the class, its conversions and calls |
| `library.python.print.ebnf` | the exceptions |
| `library.stubs.print.ebnf` | the typed stub |
| `library.napi.print.ebnf` | the binding for Node.js: the class, its conversions and calls |
| `library.native.print.ebnf` | what that binding offers, as TypeScript sees it |
| `library.errors.print.ebnf` | the errors of JavaScript |
| `library.typescript.print.ebnf` | the class a program uses |
| `library.docs.print.ebnf` | the [reference](../reference/library.md) |

The results, the problems and the IR are the types that the `python-types`
cartridge writes from the same models (`generated/self/python/library_types` and
`qed_types`, below), and `typescript-types` for TypeScript.

Another language needs its grammars, not another description. Written by hand
stay the work itself (`crates/core`) and the runtime of each language
(`bindings/python/src`: the interpreter's lock, exceptions, signals;
`bindings/node/native/src` and `bindings/node/src`: Node's threads, stopping a call), named in `model/self/architecture.tuml`. Nothing of the
generation is Rust but the list of the files
(`crates/cartridges/self/src/library.rs`). What a grammar cannot do is write
one list twice (the parameters of a signature, then those of a call), so the
interface holds such lists as often as they are written.

## The proposal: one core, thin bindings, generated types

1. **A library crate, `qedra-core`**, holds what the commands do, on texts and
   models in memory: no reading of files unless asked, no printing, no exit, no
   shared state. The binary becomes its first client, so the two cannot differ.
2. **One small interface**, the same in every language, and in the words of the
   commands: `Workspace` (named texts), then `parse`, `check`, `apply`,
   `review`, `render`, `context`, `generate` (files as a map in memory) and
   `evaluate`. What goes in and out is the JSON contract. Diagnostics are values,
   never exceptions; an exception is a fault of qed.
3. **The gate, in the process where that is safe.** Lean compiles to C, and its
   runtime can be linked: the entry point takes the IR's bytes and gives the
   diagnostics' bytes (`@[export]`). Where it cannot be linked (a platform
   without it, a host that forbids native code) the library keeps one checker
   process and asks it again and again. The caller sees no difference, except
   that every result says which gate answered and its version. A library
   without a gate says "not checked", never "passes".
4. **Types generated from the metamodels**, not written: the IR as Python
   dataclasses, TypeScript interfaces and Java records, by the `self` cartridge
   (see below).
   A change of the metamodel changes every binding, or fails its build.

| Language | Binding | Package |
| --- | --- | --- |
| Python | PyO3, one wheel for each platform (stable ABI), typed stubs | `qedra` on PyPI |
| TypeScript, Node | napi-rs, with prebuilt binaries | `qedra` on npm |
| TypeScript, browser | WebAssembly: read, print, review, lower, generate; the gate only if Lean's runtime compiles to it, else "not checked" | `@qedra/web` |
| Java, Kotlin, Scala | the C interface through the Foreign Function and Memory API (Java 22 and later) | a jar with the libraries inside |
| C, C++, C#, Go and others | the C interface: bytes in, bytes out, one function to free them | a header and a library |
| Rust | `qedra-core` itself | crates.io |

A C interface of a few functions carries every language that has no binding of
its own. UniFFI is the alternative to compare first: it writes the bindings of
Python, Kotlin and Swift from one description, at the price of its own runtime.

## Types that tools can check

Asked by the maintainer on 2026-12-26: qed declares its schemas and data types,
so that static checkers (mypy, ty, `tsc`) and validators at run time (pydantic,
zod) use them; and the grammars too, if they can be types. There are three levels.

**1. qed's own data**: the IR, the problems, the changes. The JSON Schemas exist;
the types are generated from the same metamodels.

- Python: frozen dataclasses with `py.typed`, a union of classes for each
  abstract class, so that `match` and `isinstance` narrow it and a checker says
  which case is missing. The library itself needs no validator; `qedra[pydantic]`
  adds the adapters.
- TypeScript: interfaces with a `kind` to narrow on; zod schemas aside.
- The IR's JSON names a case by its key (`{"PrimTypeRef": {…}}`), which no checker
  narrows. The types have the better shape, and the reading and writing of the
  JSON stays inside the library.

**2. The data of a user's model**: a cartridge gives a `Customer` as a type, with
what the model says of each value. Bounds are written in `annotated-types`, which
pydantic, msgspec, beartype and Hypothesis read alike:

```python
EmailAddress = NewType("EmailAddress", str)

@dataclass(frozen=True)
class Customer:
    email: Annotated[EmailAddress, MaxLen(254)]
```

- A kind of text (step 59) is a type of its own: a checker refuses an
  `EmailAddress` where a `TaxCode` is asked.
- Personal data can be a type that is not a `str` (`Personal[EmailAddress]`,
  read by `.reveal()`): then writing one to a log is an error of types, before
  the program runs. No generator of qed protects a value that early today.
- A static checker does not see ranges or rules: those are checked when an object
  is made, or proved by the gate.

**3. Texts in a language**: a model, a patch, a condition.

- No type system of these languages can say "a text of this grammar": Python's
  has nothing for it, and TypeScript's template types stop at small regular
  shapes. A type can say **that a text was read**: `ModelText`, `PatchText` and
  `ConditionText` are made only by the parser, and a function that asks for one
  cannot be given a plain string.
- At run time the type is the parser: a field of a pydantic model declared
  `PatchText` reads the text when the object is made, and its error holds the
  line, the column and the hint of the problem.
- A type may know its model: `ConditionText` for the class `Order` of a workspace
  accepts `the total is greater than 100` and refuses a name that `Order` lacks.
- Such a type carries its grammar. JSON Schema has room for a regular pattern
  only, but some LLM interfaces take a grammar for an argument: the type gives it
  (`qed grammar` exports it already, with the names of a model), so an agent
  writes a well-formed patch the first time, and elsewhere is told the problem.
- Literals in a program can be checked before it runs, by a command that finds
  them and reads each (`qed lint src/`), or a plugin of the checker later. This
  is worth its cost only if projects write models inside their programs.

### What was built (2026-12-26)

Levels 1 and 2 for Python, by one cartridge, `python-types`
([guide](../guide/types.md)):

- The generator is written in qed: a metamodel of the types of data, whatever the
  language (`model/self/data-types.tuml`), and the transformation that makes them;
  a metamodel of the Python written (`model/self/python.tuml`), its transformation
  and its printing grammar. The Rust gives the inputs and two files that are the
  same for every model.
- **Level 2**: `qed gen types --model MODEL`. All that is proposed above, and each
  unit is a type too. An object checks its values and the rules it can evaluate;
  the others are named with the reason in the generated code (`UNCHECKED_RULES`).
- **Level 1**: `generated/self/python/qed_types`, part of `qed gen self --check`, by
  the settings of `profiles/self.toml` alone. `decode(Model, text)` and
  `encode(model)` keep every IR JSON of the repository byte for byte. The types of
  any other metamodel come by naming it in `[types] models`.

Found while building it:

- A type checker does **not** see personal data given to a logger or an f-string:
  both take any object. The value is then protected by how it prints. After
  `reveal()`, or in the text `encode` gives, nothing protects it.
- pydantic reads the types as they are. msgspec needs a hook for personal data,
  Hypothesis a strategy for it, and beartype does not read the bounds of
  `annotated-types`: "read alike" above says too much.
- An error of pydantic repeats what it was given, and a dataclass cannot turn that
  off; `decode` never repeats a value.
- `rust-axum` and `python-mcp` write some values differently in JSON (decimals,
  measures with decimals, a name that is a word of Python, owners): the types follow
  `rust-axum`. The [guide](../guide/types.md#json) has the table.

**The same in TypeScript (2026-12-26)**, by the cartridge `typescript-types`
([guide](../guide/types-in-typescript.md)): a metamodel, two transformations and a
grammar, and nothing changed in what Python has of its own. What was found:

- `data-types.tuml` lacked one thing that was not Python's: whether a whole number may be
  beyond ±(2^53 - 1) (`wide`). A model that gives no range allows it, so the type is a
  `bigint` there: honest, and a reason to give ranges.
- Types are gone when a TypeScript program runs, so each has a schema beside it that the
  compiler compares with the type. The choice between a class and an object literal went
  to neither: an interface with a protected member no literal has, and a function that
  makes the object. A copy with `...` that nothing checked is then an error of types.
- An error shows no value, but a deep comparison of two personal values finds them alike,
  and `+` or a template takes one without a word from the compiler: it shows as
  `[personal data]`.
- `JSON.parse` rounds large numbers and drops one of two equal keys in silence: `decode`
  reads the text itself.
- 93 cases of JSON, written once, hold the two languages to the same bytes and the same
  words. Writing them found a hole in Python's reader: `1e999999999`, eleven characters,
  was accepted for a decimal and written as a billion digits.

Left: level 3, the parameters of events, queries and operations, and more of the
rules (`is not translated yet`).

## What must hold

- **The same answer.** Every binding passes one shared set of cases (the
  sessions, the gate's fixtures, the generated files), byte for byte against the
  command. That test is what a binding is.
- **No fault of qed ends the program that uses it**: a panic becomes an error at
  the border; the size and the depth of a model from outside are limited. A call
  takes a time limit and can be cancelled: a process can be killed, a call in a
  library cannot, so the work itself looks at the clock. A process gives this for nothing, a library must earn it: it is the
  reason to keep the process as a choice.
- **Threads.** Lean's runtime wants each thread registered; the library does
  this, and is tried under many threads.
- **Versions.** The library, the gate and the generated types are of one version,
  checked when they load. The contract follows semantic versioning (step 52).
- **Trust.** Packages are built in CI from the tag, with their provenance, and
  contain the gate they were tested with.

## To measure first

- What a call costs on a large model, by part (start, reading, gate, output):
  on ink's the whole is under 150 ms, so speed alone does not justify a binding.
- The size of a wheel with Lean's runtime linked in: its shared library is over
  200 MB, a static link holds only what is used (`qed-check` is 9 MB).
- Whether linking the runtime into Python, Node and Java starts and stops
  cleanly.

## Steps

- **60a.** `qedra-core`: the commands' work as a library, the binary on top;
  texts in memory, time limits; a release build without debug information.
  **Done (2026-12-26):** `crates/core`, of which the `qed` command is a client
  for `parse`, `fmt`, `check`, `apply`, `ir lower`, `lower`, `gen`, `render`
  and `context`; `change`, `lsp` and `lift` use its functions. Compared with
  the binary of the commit before on 2988 calls (every model, gate fixture and
  session of the repository), standard output, error, status and files are
  the same but where the contract was broken (a transformation checked with
  `--format json` gave a sentence). `bindings/cases.json` holds the cases on
  which the library is compared with the command, for every binding.
  Limits on size, nesting and growth, since a stack that overflows or a
  memory that runs out cannot be caught; what the time limit stops is in the
  guide. Left in the binary: `fix`, `change`, `trace`, `lift`,
  `conform`, `translate`, `grammar` and `view`.
- **60b.** Python first, which both projects use: wheels with generated types,
  against the shared cases; the gate as the process it is, inside the wheel.
  With `evaluate`: rules on facts supplied, three-valued.
  Levels 1 and 3 of the types come with it: the data, and the texts as types.
  **Done (2026-12-26):** the package in `bindings/python`, generated from the
  model, with `scripts/check-python-binding.sh` and a CI job, a wheel of
  7.8 MB (20 MB installed); its results and
  the IR (`qedra.load`) are the generated types. **Left:** the
  texts as types; types for the other metamodels (`qedra.data` gives them as
  parsed JSON); wheels for macOS and Windows, built from the tag.

  **`diff` done (2026-12-27):** [What a change does](../guide/library.md#what-a-change-does),
  with `ask`, `apply_all` and `rebase`, whose work was there. Decided on the way:

  - *One source.* Renames are those a merge finds, which knows from the metamodel what names
    an element; the review had rules of its own, which missed a renamed class. It asks for one
    thing more than a merge: a renamed element without parts is described as before, or a
    person would not be told that one thing took the place of another. On 191 pairs of models
    (every session of the repository, and the refunds of the shop) the review stayed the same, byte for byte, but
    for one, where a class is now renamed, and the words "of X of X" of a declaration described otherwise.
  - *What differs* is found by the properties of the metamodel, and each has words of its own
    or those of the sentence, so nothing is forgotten. That test found what `qed diff` never told: rights,
    actors, preferences and readings.
  - *A comparison is data* as in the findings of `evaluate` (subject, relation, value, unit),
    read by the same code (`qed_model::comparisons`, `qed_model::units`), and so is the strictness of the
    review's hazards.
  - *Two operations*, one for a text and one for a patch: a text that may be either would
    be read wrongly one day.
  - *The gate is not asked*: what changes can be shown while the change is refused.

  Left of it: the impact on generated code (`--impact`), the reason of the requester, and how
  many changes there are of each kind (a program counts them).

  **What `optional` gives and a rule takes back (2026-12-27).** A program that fills a model
  learnt from the service, not from the gate, that a value was required: `level: optional integer`
  with a rule `the level is at least 3`. The gate now warns (`R.Required`), by a finding proved
  true: the rule holds on no object without the value, by the evaluator of instances. No model of
  the repository or of the documentation is warned of. *Left:* values read in quantifiers, sums and calls; a
  rule of a class about a value that a class above it leaves optional is let be on purpose.

  **`evaluate` done (2026-12-26):** [Rules on facts](../guide/evaluate.md), in
  the library, in Python and as `qed evaluate`. The interface is
  `library.tuml`; `interface.tuml` gained parameters that hold data of the
  caller's language. The evaluator is a crate of its own, `crates/evaluate`,
  which reads facts or instances and depends on the model only, so that
  questions (step 55), which ask the gate's evaluator, can use it; its contract is `Judging` of
  `interpreters.tuml`. Decided on the way:

  - *A second evaluator* beside the simulator's `eval`: that one holds 64-bit
    whole numbers of fixed-size targets, no links, texts, decimals or objects,
    and searches thousands of states, which richer values would slow. Tests
    hold the two to the same answers, and the new one to the gate's on every
    model of the repository.
  - *The model as written is evaluated*, not lowered: numbers are fractions in
    the units of the model, so a finding says `26.5 centimetres`. The gate
    reads the lowered model, so the comparison with it also tests the lowering.
  - *Numbers between bounds*: an unknown number has the range of its attribute,
    and sums, extremes and products carry it on. The smallest of a list fails
    its bound as soon as one known item does.
  - *What is not given is unknown*, its initial value included; links are open
    unless the caller says that the facts are `closed`.

  Left of it: values with no exact form (`exp`, `ln`, trigonometry) between
  bounds, as square roots are; a value that is unknown twice in one comparison
  (`the width minus the width`); wheels and the other bindings.
- **60c.** The gate in the process, behind the same interface.
- **60d.** TypeScript for Node, then for the browser, with the playground (step
  53). **Done for Node (2026-12-26):** the package in `bindings/node`, generated from
  the same model as Python's by four grammars, with `scripts/check-node-binding.sh` and
  a CI job. *napi-rs, not WebAssembly*, for Node: a limit of time must stop a call and
  the gate is a program that a call runs and kills; WebAssembly has neither threads of
  that kind nor processes, so both would be written again in JavaScript, and the shared
  cases would then test another library. It costs one build for each platform.
  For the browser, where there is no other way, WebAssembly stays the plan: a worker that
  is ended gives the time limit, and results say "not checked".
  **Left:** the browser; builds for macOS, Windows and Linux with musl, from the tag; the
  names on npm.
- **60e.** The C interface and Java.
- **60f.** Command cartridges written against the library: a function in Python
  or TypeScript that takes the model and gives files (step 50).
- **60g.** *Done for Python and TypeScript (2026-12-26).* Types of a user's model
  (level 2), a cartridge for each. It needs no binding and can come first: the values of the Python
  servers and stores are its first users.

Names (2026-12-27): `qedra` on PyPI and on npm, without a scope, as the crate; for Java, the
group `io.github.alter-ego-eng`, when there is something to publish. Wheels and the npm package
are built and tested on five platforms by `.github/workflows/packages.yml`
([packaging](../packaging.md)).
