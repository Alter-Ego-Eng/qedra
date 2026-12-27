# qed as a library

A program can use qed without running the `qed` command: it gives named
texts, and gets results as values. It writes no temporary directory, and
nothing in a text can end it. There is a Rust crate, `qedra-core`, a
Python package, `qedra`, and a package for Node.js, `@qedra/core`. None is
published yet: build them from the repository.

The operations have the names of the commands ([the command
line](cli.md)): `parse`, `fmt`, `check`, `check_all` (`qed check DIR`),
`apply`, `merge`, `review`, `ir_lower`, `lower`, `generate` (`qed gen`), `render`,
`context` and [`evaluate`](evaluate.md). They are a model,
[`model/self/library.tuml`](../../model/self/library.tuml), from which come the
[reference of the library](../reference/library.md) and every
binding.

## Python

```python
import qedra

workspace = qedra.Workspace({
    "shop.tuml": """Model Shop, version 1, uses Catalog.

An Order has:
  - product: reference to Product
  - quantity: integer from 1 to 99, initially 0
""",
    "catalog.tuml": """Model Catalog, version 1.

A Product has:
  - code: text of at most 9 characters
""",
})

checked = workspace.check("shop.tuml")
assert checked.verdict is qedra.Verdict.Fails
problem = checked.problems[0]
assert problem.rule == "R.InitialRange"
assert problem.element == "Order.quantity"
assert (problem.location.line, problem.location.column) == (5, 5)
```

`uses Catalog` finds `catalog.tuml` among the texts of the same directory, as
files do. A result is a frozen dataclass, of the [types](types.md) generated from the
same model (`qedra.library_types`; those of the IR are `qedra.qed_types`), so a
type checker knows each. Its `json` is what the command
prints with `--format json`, byte for byte
([the JSON contract](../reference/json-contract.md)); only `check_all` names
the files as the workspace does, where `qed check DIR` puts `DIR/` first.

A patch gives the new text; nothing is written:

```python
patch = """Patch for Shop, version 1.

Replace:
  An Order has:
    - product: reference to Product
    - quantity: integer from 1 to 99, initially 1
"""
applied = workspace.apply("shop.tuml", patch)
assert applied.verdict is qedra.Verdict.Passes
assert "initially 1" in applied.text

model = qedra.load(applied.model)  # the IR, typed
assert model.classes[0].name == "Order"
```

A profile is a text too: `local` is `profiles/local.toml`, and a name that
ends with `.toml` is a path.

```python
workspace = qedra.Workspace({
    "lamp.tuml": """Model Lamp, version 1.

A Lamp has:
  - level: integer from 0 to 10, initially 0

State machine Switch for a Lamp:
  - states: Off (initial), On
  - on press, Off becomes On
  - on press, On becomes Off
""",
    "profiles/firmware.toml": 'name = "firmware"\ncartridges = ["c-embedded"]\n',
})
generated = workspace.generate("lamp.tuml", "firmware")
files = {file.path: file.text for file in generated.files}
assert "c-embedded/lamp.h" in files
```

## JavaScript and TypeScript

```typescript
import { Verdict, Workspace } from "@qedra/core";

const shop = new Workspace({
  "shop.tuml": `Model Shop, version 1, uses Catalog.

An Order has:
  - product: reference to Product
  - quantity: integer from 1 to 99, initially 0
`,
  "catalog.tuml": `Model Catalog, version 1.

A Product has:
  - code: text of at most 9 characters
`,
});

const checked = await shop.check("shop.tuml");
if (checked.verdict !== Verdict.Passes) {
  for (const { rule, element, message, location } of checked.problems) {
    console.log(`${location?.line}: ${element ?? ""} ${rule}: ${message}`);
  }
}
```

The operations are those of Python, in camel case (`checkAll`, `irLower`), and
each gives a promise: qed works on a thread of its own, and the program goes on.
Results are frozen objects, of the [types](types-in-typescript.md) generated from the
same model.

```typescript
import { MisuseError, Workspace, load } from "@qedra/core";
import type { Expr } from "@qedra/core/qed-types";

const workspace = new Workspace(
  { "box.tuml": "Model Box, version 1.\n\nA Box has:\n  - lid: boolean\n" },
  { milliseconds: 5_000 },
);

// The IR, typed: a whole number of a model is a bigint.
const { content } = await workspace.parse("box.tuml");
const model = content === null ? null : load(content);
console.log(model?.version === 1n, model?.classes[0]?.name);

function operators(e: Expr): number {
  return e.kind === "Binary" ? 1 + operators(e.lhs) + operators(e.rhs) : 0;
}
console.log(model?.classes[0]?.invariants.map((rule) => operators(rule.expr)));

// A signal stops a call, which then fails with the signal's reason.
const signal = AbortSignal.timeout(10_000);
await workspace.check("box.tuml", [], { signal });

try {
  await workspace.check("lid.tuml");
} catch (e) {
  if (!(e instanceof MisuseError)) throw e;
  console.log(e.message); // the workspace has no text of that name
}
```

It needs Node.js 20.17 or later. Calls share Node's pool of threads
(`UV_THREADPOOL_SIZE`, four by default) with its files and names of hosts: more calls
at once than that wait for one another.

## Rust

```rust
use qed_core::library::{Library, Operations, Verdict, settings};
use qed_core::Workspace;

let texts = Workspace::new([(
    "box.tuml",
    "Model Box, version 1.\n\nA Box has:\n  - lid: Ild\n\nA Lid has:\n  - round: boolean\n",
)]);
let mut settings = settings();
settings.milliseconds = 5_000;
# settings.gateless = true; // The documentation's tests have no gate.
let library = Library::open(texts, settings)?;

let checked = library.check("box.tuml", &[])?;
assert_eq!(checked.verdict, Verdict::Fails);
assert_eq!(checked.problems[0].fixes[0].edit.text, "Lid");
# Ok::<(), qed_core::library::Failure>(())
```

The modules of the crate (`checking`, `applying`, `generating`, …) are the
same work without the limits below, on the caller's thread: what the `qed`
command itself calls.

## Several writers

`merge(file, base, theirs, takes)` merges the text of that name with another change of the same
base ([Merging models](merging.md)); the conflicts are data, and
`takes` decides them (`["Box.depth=theirs"]`). `apply` gives the patch with [what it
was written against](patches.md#what-a-patch-was-written-against) as `patch`:
keep that one, and it can be applied later to a workspace whose model has changed.

```python
base = "Model Box, version 1.\n\nA Box has:\n  - lid: boolean\n"
ours = base + "  - depth: integer from 1 to 9, initially 1\n"
theirs = base + "  - colour: text of at most 9 characters\n"
merged = qedra.Workspace({"box.tuml": ours}).merge("box.tuml", base, theirs, [])
assert merged.verdict is qedra.Verdict.Passes
assert not merged.conflicts
assert "depth" in merged.text and "colour" in merged.text
```

## Problems and failures

What is wrong with a text is always a problem of the result, never an
exception: a text that does not read, a model the gate or a generator
refuses, a text beyond the limits. An exception (in Rust, a `Failure`) says
why there is no result:

| Python | Rust | When |
| --- | --- | --- |
| `MisuseError` | `Misuse` | a text, a profile or a cartridge that is not there; a value out of its bounds |
| `TimeLimitError` | `TimeLimit` | the call took longer than it may |
| `GateFailedError` | `GateFailed` | the gate cannot be run, or is of another version |
| `FaultError` | `Fault` | a fault of qed, such as a panic; the program goes on |

The errors of JavaScript have Python's names.

## The gate

A verdict is `Passes`, `Fails` or `NotChecked`, and `gate` says which gate
answered. The Python package and that for Node.js hold the gate they were built with. A Rust
program finds it as the command does (`$QED_CHECK`, next to the program, on
the `PATH`), or names it in the settings. It runs as a process, once for each
question. With `gateless`, or where there is none, texts are still read,
patched and generated from, and the verdict is `NotChecked`: it is never
`Passes` without a gate that said so.

## Texts from outside

The settings limit what a text may ask for. Each has a default:

| Setting | Default | Limits |
| --- | --- | --- |
| `milliseconds` | 30000 | the time of a call |
| `text_bytes` | 4 MiB | one text |
| `total_bytes` | 32 MiB | all the texts together |
| `nesting` | 300 | the operators and parentheses of one sentence |
| `steps` | 1000000 | the work of one rule on one object in [`evaluate`](evaluate.md): beyond, it is undecided |

A model whose derived values and calls would take too much memory once
written out (each twice the one before) is refused with a problem.

**What the time limit stops.** The caller has its answer when the time is
over, whatever qed is doing. The gate is killed. The transformations (the
lowering and most generators), the printers and the search for fixes look at
the clock and stop; so does every operation between its parts.

**What it does not stop.** One part that does not look at the clock, such as
the reading of one text or a generator written in Rust, runs to its end on
its own thread after the caller has its answer: it uses a processor and
memory until then, which the other limits keep bounded. A program that must
be sure that nothing goes on runs the command as a process and kills it.

A call runs on a thread of its own, so a workspace may be used from many
threads at once; in Python the interpreter's lock is released meanwhile, and
Ctrl-C stops the call. JavaScript has one thread: a call given an `AbortSignal` stops
with it. The library reads no file and runs no program but the
gate, which it hands its question in a file of the temporary directory that
only the user can read. A profile that names programs of its own
(`[commands]`) is refused.

## Building the Python package

```sh
(cd lean && lake build qed-check)
pip install maturin
bindings/python/build.sh        # the wheel, in bindings/python/dist
```

One wheel serves Python 3.10 and later on its platform.

## Building the package for Node.js

```sh
(cd lean && lake build qed-check)
bindings/node/build.sh          # the archive, in bindings/node
```

The archive serves one platform, that it was built on; `npm install FILE` installs it.
