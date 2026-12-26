# qed as a library (step 60)

Asked by the maintainer on 2026-12-26: bindings for Python, TypeScript, Java and
others, so that a program uses qed as a library and not only as a separate
process.

**Status: planned.** Nothing is built.

## Who needs it, and for what

- **ink** runs `qed` and `qed-check` and reads their [JSON
  contract](../reference/json-contract.md) for each step of a design: a process,
  a file and a parse of the whole model per question. It keeps the model in
  memory, asks often (check, evaluate preferences, apply a small change) and
  wants the answer while a person waits.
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
   dataclasses, TypeScript interfaces and Java records, by the `self` cartridge.
   A change of the metamodel changes every binding, or fails its build.

| Language | Binding | Package |
| --- | --- | --- |
| Python | PyO3, one wheel for each platform (stable ABI), typed stubs | `qedra` on PyPI |
| TypeScript, Node | napi-rs, with prebuilt binaries | `@qedra/core` on npm |
| TypeScript, browser | WebAssembly: read, print, review, lower, generate; the gate only if Lean's runtime compiles to it, else "not checked" | `@qedra/web` |
| Java, Kotlin, Scala | the C interface through the Foreign Function and Memory API (Java 22 and later) | a jar with the libraries inside |
| C, C++, C#, Go and others | the C interface: bytes in, bytes out, one function to free them | a header and a library |
| Rust | `qedra-core` itself | crates.io |

A C interface of a few functions carries every language that has no binding of
its own. UniFFI is the alternative to compare first: it writes the bindings of
Python, Kotlin and Swift from one description, at the price of its own runtime.

## What must hold

- **The same answer.** Every binding passes one shared set of cases (the
  sessions, the gate's fixtures, the generated files), byte for byte against the
  command. That test is what a binding is.
- **No fault of qed ends the program that uses it**: a panic becomes an error at
  the border; the size, the depth and the time of a model from outside are
  limited. A process gives this for nothing, a library must earn it: it is the
  reason to keep the process as a choice.
- **Threads.** Lean's runtime wants each thread registered; the library does
  this, and is tried under many threads.
- **Versions.** The library, the gate and the generated types are of one version,
  checked when they load. The contract follows semantic versioning (step 52).
- **Trust.** Packages are built in CI from the tag, with their provenance, and
  contain the gate they were tested with.

## To measure first

- What a call costs today, by part (start, reading, gate, output), on a model of
  ink's and on a large one: a checker that stays open may give most of the gain
  for little work.
- The size of a wheel with Lean's runtime linked in: its shared library is over
  200 MB, a static link holds only what is used (`qed-check` is 9 MB).
- Whether linking the runtime into Python, Node and Java starts and stops
  cleanly.

## Steps

- **60a.** `qedra-core`: the commands' work as a library, the binary on top;
  the measurements; a checker that stays open (`qed-check --serve`).
- **60b.** Python, with generated types, against the shared cases; tried in the
  downstream project's build.
- **60c.** The gate in the process, behind the same interface.
- **60d.** TypeScript for Node, then for the browser, with the playground (step
  53).
- **60e.** The C interface and Java.
- **60f.** Command cartridges written against the library: a function in Python
  or TypeScript that takes the model and gives files (step 50).

Open, to ask before 60a: which language ink calls qed from, and which calls it
makes most; which of the packages' names to reserve.
