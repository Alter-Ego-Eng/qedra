# Existing code

qed can read an existing codebase into the *structure* level of a model. It
does this deterministically, without an LLM, and without touching the code.
This is the first step of reverse engineering (roadmap step 18). The levels
above structure (contracts, behaviour, executable models) are added concept
by concept where they matter, and libraries stay at the structure level.

## The structure lift

```sh
qed lift DIR > graph.json
```

`qed lift` reads every Python, Rust, C, C++, Go, Java, TypeScript and
JavaScript file under `DIR` and writes its
*concept graph* as canonical JSON, one concept per line:

- **Concepts:** modules, classes, functions, methods, and module and class
  attributes. Each has a qualified name (`package.module.Class.method`), a file
  and span, a signature and the first paragraph of its docstring.
- **Dependencies:** the concepts each one uses. These are resolved through
  imports (relative imports, aliases, re-exports in `__init__.py`, `import *`),
  base classes, and `self.` and `cls.` members, including inherited ones.
- **Libraries:** a name imported from outside the codebase becomes an
  external concept, such as `<numpy>`. It stays abstract.

The lift is a syntax scan of declarations. It does no type inference and
evaluates nothing. It is fast: the Python standard library (about a thousand
files) takes under a second in a release build. Given the same files, it
gives the same bytes.

### Rust, C, C++, Go, Java and TypeScript

The same graph, read the way each language names things:

| | Rust | C |
| --- | --- | --- |
| Modules | One per file, named from the crate (`Cargo.toml`): `src/walk/mod.rs` in crate `fd-find` is `fd_find.walk`; inline `mod` blocks too. `tests/`, `benches/`, `examples/` and `src/bin/` files are crates of their own (`fd_find_tests.cli`). | One per file, by path: `src/jv.c` is `src.jv`, `src/jv.h` is `src.jv_h`. |
| Concepts | Functions, structs, enums, unions, traits, type aliases, constants, statics, `macro_rules!`; methods of `impl` and trait blocks under their type. | Functions, structures, unions, enumerations and their constants, typedefs, globals, `#define` macros. Both branches of `#if … #else` are read; a second definition becomes a second span. |
| Names | `use` trees (`crate::`, `self::`, `super::`, groups, `as`, `*`), paths in bodies (`a::b::c`, `Self::f`, `self.f`). | One global namespace: a name resolves to its definition in a `.c` file before a declaration in a header. |
| Descriptions | `///` and `//!` comments. | `/** … */` comments. |
| Tests | `#[test]` functions (also `#[tokio::test]`). | — |
| Visibility | `pub`. | Not `static`. |

**C++** follows C, with what C++ adds: namespaces (nested, anonymous,
`inline`, `a::b`), classes, structs and enumerations with their members,
member functions defined in the class or out of it (`void Parser::parse()
{` joins the class `Parser`), aliases (`using X = …`), `using a::b`, and
templates, read through. A declaration in a header and its definition in a
source file share their qualified name (`fmt.v11.buffer.grow`), so a change
to either reaches the users of both. Names resolve through the enclosing
classes (with their bases) and namespaces, then by qualified name. Tests
written with googletest are named `Suite.Name`; Catch2 and doctest test
cases by their line (`test_case_30`). A `.h` file is C in a codebase with
`.c` files, unless it uses `::`, `namespace` or `template <`; C++
otherwise. A header whose text is Fortran (an `interface` block, `!`
comments) is not read. A macro call that stands alone
(`PYBIND11_NAMESPACE_BEGIN(detail)`, no `;`) is passed over, so what follows
is read as written; `A::A::f` is `A::f`. Directories holding
`CMakeCache.txt` are build trees and are not read.

In C and C++, conditional branches that open a body the same way (`#ifdef
WIN32 int umain(…) { #else int main(…) { #endif`) are alternatives: the
last one is read, or the braces would not match.

A Rust crate with no library (`src/main.rs` without `src/lib.rs`) can only
be tested by running its binary, so its integration tests depend on `main`.
The same holds for tests that ask Cargo for the binary (`cargo_bin`). A
change that reaches `main` therefore selects every such test: that is what
running the binary means, and the selection says so.

| | Go | Java | TypeScript and JavaScript |
| --- | --- | --- | --- |
| Modules | One per package (a directory), named from `go.mod`: `pkg/cmd/pr` in module `github.com/cli/cli/v2` is `cli.pkg.cmd.pr`. The files of a package share it. | One per package (`package org.acme.util;`), shared by its files; the directory when there is none. | One per file, by path: `src/util/parse.ts` is `src.util.parse`. |
| Concepts | Functions, types (structs, interfaces), constants, variables; methods under their receiver's type. | Classes, interfaces, enumerations (with their constants), records, annotation types; methods, constructors and fields; nested types. Overloads share a concept. | Functions, classes with their methods and properties, interfaces, type aliases, enumerations, namespaces, top-level `const`/`let`/`var` (a function when its value is one), CommonJS `exports.f`. |
| Names | Imports by path, `pkg.F`, `recv.m` through the receiver's type, embedded types as bases. | Imports (single, `*`, `static`), `extends` and `implements` as bases, members of the enclosing classes unqualified. | `import` (named, default, `* as`), `export … from` (re-exports), `require`; relative paths, `index` files, and workspace packages by the name in their `package.json`. |
| Descriptions | The `//` comment above a declaration. | `/** … */` (Javadoc). | `/** … */` (JSDoc). |
| Tests | `TestX`, `BenchmarkX`, `ExampleX`, `FuzzX` in `_test.go` files. | Methods annotated `@Test` (and JUnit's `@ParameterizedTest`, `@RepeatedTest`, …). | `describe`, `it` and `test` calls, named by their title and nested as written; a test file without them is a test script. |
| Visibility | A capital initial. | `public`; interface members. | Everything (exports are not yet distinguished). |

## Models, one per module

```sh
qed lift DIR --tuml OUT
```

This writes one structure-level model per module, `OUT/<path>.tuml` (a Python
file loses its `.py`; `x.rs`, `x.c` and `x.h` give `x.rs.tuml`, `x.c.tuml` and
`x.h.tuml`), with
test files left out. Each model:
- **is named** after the module's dotted path in capitals
  (`django.db.models.query` becomes `DjangoDbModelsQuery`);
- **uses** the models of the other modules it depends on, and the libraries
  it imports;
- **declares** its public top-level classes and functions as elements
  defined in code, each described by the first paragraph of its docstring.

```tuml
Model JsonDecoder, version 1, uses JsonScanner and the library Re.
> Implementation of JSONDecoder

A JSONDecoder is defined in code.
> Simple JSON <https://json.org> decoder

Operation py scanstring is defined in code.
```

The models are written by qed's own printer, so they are canonical, and they
pass the gate. The Python 3.12 standard library gives 693 models in about
4 seconds. Private names (a leading `_`) and methods stay in the concept graph
only. Each model is then made precise concept by concept, by patches
([the structure level](language.md#models-of-existing-code-the-structure-level)).

### Checking the models together

```sh
qed check OUT
```

`qed check` on a directory checks every model in it, then the models as one
assembly (rules `A.*` in [diagnostics](../reference/diagnostics.md#assembly-gate)):
a `uses` names a model of the assembly, no two models share a name, and a
library is not one of the assembly's own models. Modules that depend on each
other in a cycle are reported once per tangle, with one cycle spelled out:

```text
std/asyncio/base_events.tuml:1:7: warning[A.Cycle] AsyncioBaseEvents: AsyncioBaseEvents depends on itself: AsyncioBaseEvents → AsyncioEvents → AsyncioWindowsEvents → AsyncioBaseEvents; 12 models depend on each other: …
```

The Python 3.12 standard library (693 models) is checked in 4 seconds and has 8
such tangles. A cycle is a fact about the code, not a refusal: the warning
names where to cut (a model both use, or a contract in place of a direct
use), and the next `qed lift` shows whether the cut was made.

### From an element defined in code to a port

An operation defined in code becomes a *port* when a patch gives it a
contract, as a [bridge](language.md#bridges-operations-of-libraries):

```tuml
Model Shop, version 1.

Operation total with items (integer from 0 to 50) gives integer from 0 to 5000.
```

The generated code calls the hand-written `total` through that interface,
and checks the result against the contract. The hand-written code stays in
its own files: nothing generated overwrites it, and nothing has to subclass
generated code. Moving the boundary is one patch either way: an operation
with a contract can be made executable in the model, or returned to code.

## Problems the lift shows

```sh
qed lift DIR --check [--format text|json]
```

lists what the structure level establishes is wrong, or at least not in
the code, in the format of `qed check` (file, line, rule, element, hint):

- `C.Import` (Python): an import of one of the codebase's own modules names
  nothing there: `from ada.core.vector_utils import global_2_local_nodes`
  when that module has no such name, or `ada.visualize` when the package was
  removed. The import fails, unless the name is made at build time (such
  as a `version.py` written by the build), which the hint says to note.
- `C.Undefined` (C, C++): a function declared in a header is defined nowhere
  in the C and C++ code read, with how many concepts use it. When nothing
  uses it, it is a dead declaration. When something does, a library, a
  generated file or another language must provide it.

Only facts are reported. A module that makes names at run time
(`globals()`, `exec`, `vars`, `@enum.global_enum`, `__getattr__`, `from x
import *`) is not checked. The same holds for dunder names, names a module
binds in a block, a loop or a tuple, or declares `global`, and modules on
disk that were not read. Declarations named by a macro, names passed to a
macro call, pure virtual, defaulted and deleted functions, and SFINAE
probes (used only inside `decltype`) are left out too.

Measured: the Python 3.12 standard library gives one finding (an import of
`test.test_tools`, which this installation does not ship). A 2.5-million-line
C, C++, Fortran and Python codebase went from 17,126 findings at first to
16: Fortran headers read as C, C++ headers read as C, and macro-made names
were the noise, each fixed by a general rule.

## What it is used for

```sh
qed lift DIR --outline FILE
qed lift DIR --impact FILE:LINE... [--depth N]
qed lift DIR --rank ISSUE.txt [--top N]
```

- `--outline` prints one file at the structure level: signatures and
  docstrings, no bodies. For an agent, this is a fraction of the tokens of
  the file.
- `--impact` gives the concepts a change at those lines reaches: the concepts
  that use the changed ones, directly or through others. It also lists the
  tests among them.
  - A static scan cannot tell which method a call on an object reaches, so a
    reached method also reaches its class, and the users of the class are
    reached in turn.
  - A test that takes a parameter named after a pytest fixture depends on
    that fixture. The fixture is looked up in the test's module, then in
    `conftest.py` files up the tree, then by its name anywhere.
  - `--depth` limits the number of steps.
- `--rank` ranks the source files against a text such as an issue:
  - Okapi BM25 over the words of each file's names, docstrings and path, with
    identifiers split into their parts;
  - bonuses for a file path the text names (a traceback line), for a
    qualified name that ends one of the file's concepts
    (`QuerySet.bulk_create`), and for the identifiers the file declares,
    weighted by how rare they are;
  - test files left out.

Together, these let qed sit between an agent and a large codebase. The agent
gets the files a task is about, their outline, and the impact of a change
with the tests to run, without reading whole files.

## Edits of generated code, lifted back

Code that qed generated is sometimes edited directly: a limit is tightened
in the C firmware during a test campaign, a name changed in a review. The
model must stay the source, so such an edit becomes a model patch, or is
refused:

```sh
qed lift generated/embedded/pump --model model/domain/pump.tuml --profile embedded --out edit.tpatch
qed apply model/domain/pump.tuml edit.tpatch
qed gen embedded --model model/domain/pump.tuml
```

The lift has no inverse of each generator to maintain. It uses the
generators themselves:

1. It compares the code in the directory with the code generated from the
   model, file by file and line by line, and finds the edited regions.
2. For each region it proposes small changes of the model that could
   explain it. A changed number may be the same number in the model, or one
   off (`less than 10` is printed `<= 9`). A changed name may be the model's
   name in words (`alarm count` for `alarm_count`) or in one word
   (`AirInLine` for `PUMP_ALARM_AIR_IN_LINE`). A changed comparison may be
   its words (`at most` for `<=`), and a changed comment may be the same
   phrase in a description.
3. It regenerates from each proposal and keeps the one that brings the code
   closest to the edited code, then repeats.
4. It accepts a model only when regenerating reproduces every edited region
   exactly, and only one that a patch reaches: `Replace:` of whole
   declarations, as the patch shows.
5. It runs the gate on that model.

So there are three outcomes:

- **A patch**, printed or written with `--out`. The command also lists
  other places that regenerating changes because they come from the same
  model element. Tighten one guard in `pump.c`, and the same guard changes
  in the Rust code, since both come from one transition.
- **A patch the gate rejects.** The edit is lifted, but the model it makes
  is unsafe, for example a guard loosened so far that a volume can leave its
  range. The command prints the patch and the gate's diagnostics, with the
  fix the gate suggests.
- **A refusal.** No change of the model reproduces the edit, for example a
  call added to a branch. Each such edit is listed with the model element it
  sits in, traced from the generated comments, and its line in the model.
  Change the model instead, or move the code to a hand-written file behind a
  port.

A lift is deterministic and fast: about a quarter of a second for the pump
firmware, gate included. In the language of bidirectional transformations,
the lift is a lens whose laws are checked rather than assumed. For every
domain model and every profile that generates from it, the tests
(`crates/roundtrip/tests/laws.rs`) check three things:

- unedited code lifts to no patch;
- code edited as if one number or one name of the model had changed lifts
  to a patch that regenerates it exactly;
- an edit in one place lifts to a patch that reproduces it and propagates it.

The agent tools expose the lift too, as the `lift` tool of `qed mcp`. The
guard hook points to it when an agent tries to edit a generated file.

## Does the code still behave as the model?

A lift reads the text of an edit. `qed conform` runs the code instead. It
asks whether the embedded C in a directory, as generated or as edited,
behaves as the model:

```sh
qed conform generated/embedded/pump --model model/domain/pump.tuml
```

qed runs the model with an interpreter of its state machines and derives
tests from it. Each test is a sequence of events. The tests run on the
interpreter and on the C, compiled with gcc and a small driver, and every
step must agree: the outcome (`ok`, `refused`, `rule_broken`, …), the
state and every value. This is back-to-back testing, with the model as the
reference. The tests come from the model alone, in four ways:

- **Boundary values.** A parameter takes the ends of its range, one past
  each end and the middle, and every number the model's conditions, rules
  and operations compare with, plus one either side.
- **A breadth-first search** over the objects the events reach, keeping a
  test each time a new combination of state, event, outcome and
  transition appears.
- **A search toward each transition not yet fired.** Objects are ranked by
  how far they are from making its condition hold (the *branch distance*
  of search-based testing). For the pump, that takes 28 events: nine
  alarms before the tenth puts it out of service.
- **Random walks**, seeded, so the tests are the same on every run.
- **The rules, on objects no event makes.** Events never break a rule, so a
  rule missing from the generated `pump_rules_hold` would show nowhere: the function is
  also called on objects one value away from those the events reach.

An integrator's function (one the model names but does not define, such as
the probe's `median`) is an input of the test. The driver's version of it
returns the results the test chooses: values across its range, one outside
it (a broken contract), and a refusal when it may refuse.

When the code differs, the command prints the shortest test it found, up
to the step that differs, and both lines. Each line gives the outcome, the
index of the state, then every value in the order of the class. Loosen the
pump's alarm limit from `< 9` to `<= 9` in `pump.c`, and the command
reports this:

```text
Pump: the C differs from the model after:
  init
  program 1 101
  start
  occlusion
  ...
  occlusion
  model: ok 6 1 101 0 1 9
  C:     rule_broken 2 1 101 0 0 9
```

The tests are checked against mutants, in `crates/sim/tests/back_to_back.rs`:
every condition made weaker or stronger, every bound moved by one and
every rule left out must fail a test, or be proved to change nothing; one
in the pump and one in the sampler show only on objects the tests do not
reach, and the proof of the C finds them. All kinds of mistakes, and what the proofs of the C find of them, are measured in
[Faults and proofs](../benchmarks/proofs.md).

`qed conform` is the first part of the conformance ladder: tests derived
from the model, run back to back, and checked against mutants. Learning a
model from code that qed did not generate, with automata learning and the
model as the mapper, comes next.

Hand-written C, not generated by qed, can be lifted into a model and
checked the same way, through a binding: see [Translating hand-written
C](translation.md).

## Limits

- **`qed conform` runs embedded C.** Each class with a state machine is
  run through the functions the c-embedded cartridge generates. Other
  targets come next. Real, decimal and text values are not run.

- **Python, Rust, C, C++, Go, Java, TypeScript and JavaScript.** Kotlin,
  C# and SystemVerilog follow. Rust macros are not expanded, and C macros
  are not either: a name a macro makes is not seen. Method calls on a value
  (`x.m()` in Go, Java or TypeScript) resolve only through `this`, a
  receiver or a class name, since the scan infers no types. JavaScript
  regular expression literals are read as text and may hide what follows
  on their line.
- **Edits lifted back are small changes of the model.** These are
  numbers, names, comparisons and description phrases. A new branch, a new
  field or a restructured function is refused: write it in the model. A
  lifted patch replaces whole declarations, even when one transition
  changed, so review it with `qed diff`, which shows the one change.
- **Ports are next.** The models do not yet state the contracts at which
  generated and hand-written code meet. Patches cannot yet change a model's
  `uses` clause either: the lift rewrites it.
- **Dynamic Python is out of reach of a syntax scan.** This covers
  `getattr`, monkey-patching and names built at run time. A dependency the
  scan cannot resolve is left out, not guessed.
