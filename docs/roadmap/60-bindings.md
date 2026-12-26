# qed as a library (step 60)

Asked by the maintainer on 2026-12-26: bindings for Python, TypeScript, Java and
others, so that a program uses qed as a library and not only as a separate
process.

**Status: planned.** Nothing is built.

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
- **60b.** Python first, which both projects use: wheels with generated types,
  against the shared cases; the gate as the process it is, inside the wheel.
  With `evaluate`: rules on facts supplied, three-valued.
- **60c.** The gate in the process, behind the same interface.
- **60d.** TypeScript for Node, then for the browser, with the playground (step
  53).
- **60e.** The C interface and Java.
- **60f.** Command cartridges written against the library: a function in Python
  or TypeScript that takes the model and gives files (step 50).

Open, for the maintainer: which names to reserve on PyPI, npm and Maven Central.
