# Qedra

**Quod Erat Demonstrandum: trust by design for engineering with or without LLMs.**

Qedra (qed for short, and the name of its command) is a model-based
development framework. A system is described by a
model written in plain sentences that have exactly one meaning each. A
gate written and proved in Lean 4 checks every change to the model.
Deterministic Rust generators then produce the code: services, database
schemas, deployments, embedded C, `no_std` Rust, SystemVerilog,
WebAssembly components and web applications. People and LLM agents change the model, never the
generated code, and no change is accepted until the gate says **qed**.

Documentation: <https://alter-ego-eng.github.io/qedra/>. Slides for a
technical audience: <https://alter-ego-eng.github.io/qedra/pitch/> (also
[as a PDF](https://alter-ego-eng.github.io/qedra/pitch/qed-pitch.pdf)).

```tuml
Model Shop, version 1.

A Currency is one of: EUR, USD.

A Customer has:
  - name: text
  - email: text

An Order has:
  - total: decimal
  - item count: integer
  - paid amount: decimal
  - currency: Currency

Rule "non negative total" for an Order:
  the total is at least 0.

State machine Lifecycle for an Order:
  - states: Draft (initial), Placed, Paid, Delivered (final), Cancelled (final)
  - on place, Draft becomes Placed if the item count is greater than 0
  - on pay with amount (decimal), Placed becomes Paid if the amount is equal to the total, then set the paid amount to the amount
  - on deliver, Paid becomes Delivered
  - on cancel, Draft becomes Cancelled
  - on cancel, Placed becomes Cancelled

Association Places:
  - customer: Customer
  - orders: list of Order

Query large orders with minimum (decimal):
  each Order such that the total is at least the minimum.
> The orders worth at least the minimum, for follow-up by sales.

Query currencies in use:
  the distinct currency of each Order.
> The currencies customers have ordered in, each once.
```

These 36 lines (about 270 tokens) are the whole source of a Rust (axum)
service with PostgreSQL, authentication, OpenTelemetry and its Docker
Compose or Kubernetes deployment: about 11,000 tokens of generated code
per profile.

## How it works

```mermaid
flowchart LR
  P["Person"] -->|"writes"| X["Patch<br/>(model sentences)"]
  A["LLM agent<br/>(optional)"] -->|"proposes"| X
  C["Existing or<br/>edited code"] -->|"qed lift<br/>qed translate"| X
  X --> G{"Grammar and<br/>Lean gate"}
  G -->|"every problem,<br/>with a fix"| P
  G -->|"every problem,<br/>with a fix"| A
  G -->|"qed"| M["Model (.tuml)<br/>in Git"]
  M --> R["Review page:<br/>sentences, diagrams,<br/>before and after"]
  M --> L["Lowering to a profile:<br/>local, cloud, embedded,<br/>hardware, wasm"]
  L --> K["Rust generators<br/>(cartridges)"]
  K --> O["Generated code"]
  O -->|"qed conform:<br/>tests derived from the model"| T["Checked behaviour"]
```

1. **Change the model.** A change is a patch: sentences in the same
   language, naming the elements it adds, replaces or removes. A person
   writes it, or an LLM proposes it. Its grammar is published for
   constrained decoding.
2. **Verify.** The Lean gate checks the whole model and reports every
   problem at once. Each problem has its line, the element, the rule broken
   and a fix. The model in Git changes only when the gate passes.
3. **Review.** `qed diff` turns the change into sentences and before/after
   diagrams, and lists the generated files it affects.
4. **Transform and generate.** Model transformations lower the
   platform-independent model to a platform model for a profile. They add
   security, monitoring and scaling there, and a second Lean gate checks
   the result. Cartridges then write the code. The same model, profile and
   generator version always give the same bytes.
5. **Check the code.** `qed conform` derives tests from the model and runs
   them back to back on the code. It gives the shortest sequence of events
   where the code and the model disagree.

More: [a change, step by step](docs/guide/walkthrough.md) (a request to
checked C and Rust in four rounds), [how qed works](docs/overview.md),
[the language](docs/guide/language.md), [architecture](docs/guide/architecture.md).

## The Lean gate

The gate is a Lean 4 program. Each rule is a decidable checker with a
proof that it is sound with respect to its specification: 149 rules, each
with its theorem, which two independent checkers read again; `sorry` fails
the build. It covers structure, state machines, value
ranges, overflow, postconditions, contracts of calls, queries, and (on the
platform model) security. For example, this model has five errors:

```tuml
Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100, initially 0

State machine Behaviour for a Tank:
  - states: Idle (initial), Filling, Drained, Sealed (final)
  - on fill with amount (integer from 1 to 10), Idle becomes Filling, then set the level to the level plus the amount
  - on fill with amount (integer from 1 to 10), Filling becomes Filling, then set the level to the level plus the amount
  - on stop, Filling becomes Idle
  - on seal, Sealed becomes Idle
```

`qed check tank.tuml` reports all five in one pass, plus two warnings
(excerpt):

```text
tank.tuml:7:38: error[SM.Reachable] Tank.Behaviour.Drained: state Drained cannot be reached from the initial state
  hint: add a transition that ends in Drained, or remove the state
tank.tuml:11:3: error[SM.FinalNoExit] Tank.Behaviour[Sealed->Idle on seal]: "on seal, Sealed becomes Idle" leaves the final state Sealed
  hint: remove the transition, or make its source state not final
tank.tuml:8:3: error[R.EffectRange] Tank.Behaviour[Idle->Filling on fill]: the level may become anything from 1 to 110, outside its range (from 0 to 100)
  hint: add the condition "if the level is at most 90" before ", then"
tank.tuml:7:13: warning[SM.Progress] Tank.Behaviour.Idle: no final state can be reached from state Idle: an object that reaches it never ends
```

The hints are concrete: the range hint computes the exact condition (`at
most 90`), so it can be applied as written. On injected faults, hints
applied as written repaired 37 of 37 in one round, against 0 of 37 with
generic hints ([gate faults](docs/benchmarks/faults.md#gate-faults-concrete-hints)).
Because every number has a range, the embedded C uses the smallest
fixed-width type for each value, and the hardware registers are exactly as
wide as their ranges. All rules: [diagnostics](docs/reference/diagnostics.md).

## With or without AI

qed needs no LLM. Every step is a deterministic command: `qed fmt`,
`qed check`, `qed fix`, `qed apply`, `qed diff`, `qed gen`, `qed conform`,
`qed lift`, `qed translate`. A developer can write models and patches by
hand in VS Code, with completion and quick fixes from the language server.

With an LLM, qed is the medium the agent works through:

- the agent reads the model at the level of detail it needs (`context`:
  `structure`, `summary` or `full`), not the generated code;
- it writes a short patch, not a diff across many files;
- the gate answers with every problem and a fix, so repairs converge in
  about one round (below);
- a hook stops it from editing generated files, or models as plain text.

## qed as a harness

qed can drive the LLM itself, or sit under an agent you already use.

```mermaid
flowchart LR
  Q["Request in<br/>plain words"] --> S["Source: any LLM<br/>(Claude, or a command<br/>reading JSON)"]
  S -->|"patch"| F["Unique corrections<br/>(misspelt names)"]
  F --> GR{"Grammar"}
  GR -->|"every problem,<br/>one line each"| S
  GR --> GT{"Lean gate, and the<br/>profiles' gates<br/>and generators"}
  GT -->|"every problem,<br/>rule, line, fix"| S
  GT -->|"passes"| W["Model rewritten,<br/>review page,<br/>transcript"]
```

- **`qed change`** is the harness loop: a source proposes a whole patch; qed
  applies the corrections that have only one plausible answer, then the
  grammar, the gate and, with `--profile`, the lowering and every
  generator check it; all problems go back at once; it stops after a
  set number of rounds with the model unchanged. The model is written only
  by a patch that passes. Each round is in the transcript: outcome, rules
  broken, tokens.
- **Under a coding agent**, the MCP server (`qed mcp`) gives the agent the
  same steps as tools (`context`, `grammar`, `check`, `apply`, `review`,
  `generate`, `conform`, `lift`, `complete`), and the hook (`qed guard`)
  refuses edits of generated files and plain-text edits of models. The
  Claude Code plugin, the Gemini CLI extension and `AGENTS.md` install both
  ([Coding agents](docs/guide/agents.md)).
- **In CI**, recorded sessions replay through the same loop, byte for
  byte, without calling an LLM ([change loop](docs/guide/change-loop.md)).

## Seeing and working with the model

Diagrams are projections of the model, generated, never drawn by hand, so
they cannot drift from it. This is the order's state machine as `qed
render` draws it from the shop model above:

```mermaid
stateDiagram-v2
  direction LR
  state "Draft" as S_Draft
  state "Placed" as S_Placed
  state "Paid" as S_Paid
  state "Delivered" as S_Delivered
  state "Cancelled" as S_Cancelled
  [*] --> S_Draft
  S_Draft --> S_Placed : place if the item count is greater than 0
  S_Placed --> S_Paid : pay with amount (decimal) if the amount is equal to the total, then set the paid amount to the amount
  S_Paid --> S_Delivered : deliver
  S_Draft --> S_Cancelled : cancel
  S_Placed --> S_Cancelled : cancel
  S_Delivered --> [*]
  S_Cancelled --> [*]
```

- **Documentation page** (`qed render`): every class, rule and state
  machine as sentences and class and state diagrams.
- **Review page** (`qed diff`): a change as sentences, then merged diagrams
  with what was added and removed, the *hazards* a reviewer must check
  (safety, data, interface, behaviour, resources: a condition made weaker,
  a state removed, a range narrowed, drawn on a number line) and the
  generated files it touches ([example](docs/guide/review-example.md)). On every pull request
  that changes a model, a workflow posts it as a comment, rendered by
  GitHub; in a terminal it is drawn as coloured boxes.
- **In the editor**: VS Code shows the page or the review next to the text
  and, through the language server, completes exactly what the grammar
  allows, offers quick fixes and runs the gate on save. Any editor with an
  LSP client works (Neovim, Helix).
- **Back to the model**: `qed trace` maps a compiler, clippy, cppcheck or
  Verilator finding in generated code to the model line it comes from.
- **Requirements**: written in the model and traced to the elements that
  meet them, checked by the gate, listed on the review page when a change
  touches them, named by `qed trace` from a line of code and covered per
  requirement by `qed conform`
  ([Requirements and traceability](docs/guide/requirements.md)).

Editing is textual today: diagrams are read, not edited. Editing from the
diagrams is planned, each gesture producing a patch that the gate checks
([roadmap](docs/roadmap.md), step 25). See [Diagrams and
review](docs/guide/review.md) and [Editors](docs/guide/editors.md).

## People and agents on one codebase

```mermaid
sequenceDiagram
  participant A as Agent A
  participant B as Agent B
  participant Q as qed (grammar and gate)
  participant G as Git
  participant H as Person
  A->>Q: patch: refunds
  Q-->>A: 2 problems, each with rule, line and fix
  A->>Q: repaired patch
  Q->>G: model, patch and generated files
  B->>Q: patch: a new query (other elements)
  Q->>G: applied to the new model, gate run again
  H->>G: reads the review page: sentences and diagrams
```

A patch names the elements it changes, not lines of a file. Patches on
different elements therefore apply in either order, and the gate checks
each against the model as it is when it is applied. The model in Git is
always one that passed the gate. Every change has a review page that a
non-developer can read. Recorded agent sessions (`model/sessions/`) replay
in CI. When someone edits generated code directly, `qed lift` turns the
edit into a patch, or refuses it and names the model element to change
instead.

## From existing code into the model

```mermaid
flowchart LR
  S["Hand-written<br/>C or Python"] -->|"lift<br/>(deterministic)"| M["Model, binding<br/>and assumptions"]
  M --> G{"Lean gate"}
  G -->|"passes"| T1["Derived tests<br/>run on the source"]
  G -->|"passes"| GEN["Generated C and<br/>no_std Rust"]
  GEN --> T2["The same tests<br/>on the generated code"]
```

- `qed lift DIR` reads a project in Python, Rust, C, C++, Go, Java,
  TypeScript or JavaScript into a map of concepts (modules, types,
  functions, dependencies). Without an LLM, it ranks the files a text
  (an issue) is about, and gives the outline of a file, the impact of a
  change and the tests to run
  ([existing code](docs/guide/existing-code.md)).
- `qed translate` lifts a state machine written in C or Python into a
  model, and states each assumption the lift makes. It checks the model
  with the gate and runs the tests derived from the model on the source,
  then on the C and `no_std` Rust it generates. Code it cannot read stays
  outside the model, listed with the reason
  ([translation](docs/guide/translation.md)).

## Self-hosting

```mermaid
flowchart LR
  M["model/self/*.tuml<br/>(qed's metamodels)"] -->|"qed gen --profile self"| IR["IR types:<br/>Rust, Lean, JSON Schema"]
  IR -->|"compiled into"| Q["qed: parser, gate,<br/>transformations, cartridges"]
  Q -->|"reads"| M
```

qed's own data structures are generated by qed from nine metamodels in its
own language: the model IR, the platform model, target languages, the
words of the language, transformations, traces and others (about 9,700
tokens of model for 42,000 tokens of Rust and Lean). CI checks the fixed
point: regenerating gives the committed files byte for byte. The first
model transformation qed runs is written in qed and interpreted. The Lean
kernel and proofs stay hand-written: they are the trust anchor ([self-hosting](docs/guide/self-hosting.md)).

## Extending qed

New targets, rules and domains plug in without changing what exists:

- **a gate rule** is a Lean file with a property, a checker and a theorem
  that an empty report means the property holds;
- **a target language** is a target model (storage types, reserved words,
  statuses, refused constructs), checked by its own Lean gate and read by
  generators and translators alike;
- **a generator** is a Rust crate implementing one trait, a pure function
  from the model to files, listed in a profile;
- **a domain** (systems models, electronics, civil engineering) is a
  profile, its rules and its generators together.

See [Extending qed](docs/guide/extending.md).

## Numbers

All measured by scripts in this repository, without an LLM unless stated.
Details and raw results: [benchmarks at a glance](docs/benchmarks/summary.md).

| Measure | Result |
| --- | --- |
| Gate: `qed check` (release build, a shared laptop) | 14 to 37 ms per model; generation 22 to 35 ms |
| One pass: injected reading faults, 5 per model | 1.04 repair rounds with every problem shown, 5.00 when one is shown at a time; `qed fix` alone restores 99% of models, never to a wrong one |
| Gate faults, hints applied as written | 37 of 37 repaired in one round; 0 with generic hints |
| Model versus generated code | pump: 800 tokens of model, about 25,700 tokens of C, Rust, SystemVerilog and WebAssembly; shop: 270 tokens, about 11,000 per service profile |
| Context for an agent on SWE-bench Verified (404 held-out tasks) | a file of the fix in the top 5 for 78%; the code the fix changes: 589 tokens (median), against 8,518 for the files it touches |
| Resources of generated code | C state = the fewest whole bytes, rounded to alignment; circuit = the fewest bits plus 3 status bits; 16 KB WebAssembly component that imports nothing |
| Translation of 357 open-source files (held-out split) | Python: 10 of 154 lift and pass the gate; of these, the 3 that the sandbox could import agree with their model on about 300 derived tests each, in source, generated C and generated Rust. C: none yet |
| VerilogEval v2 (156 problems) | 12 expressible today (8%); 96 (62%) with the two constructs planned next |

The translation and VerilogEval rows show what qed covers today, which is
still a small part of real code. All results are published as measured,
with the development/held-out split stated.

## Determinism and supply chain

The same model, profile and generator version give the same bytes, and CI
checks it: every committed output is regenerated and compared, qed
regenerates itself byte for byte, and recorded LLM sessions replay exactly
without calling an LLM. Toolchains are pinned (`Cargo.lock`,
`lean-toolchain`). Generated embedded code depends only on `<stdint.h>`,
`<stdbool.h>` and `<stddef.h>`; the `no_std` Rust crate has no
dependencies; the WebAssembly component imports nothing. Releases ship
`qed` with its compiled gate and SHA-256 checksums
([packaging](docs/packaging.md#determinism-and-supply-chain)).

## Standards and limits

- **Standards.** The language's semantics are designed as a subset of OMG
  fUML/Alf; rules and queries export to OCL and import from it (`qed
  export --ocl`, `qed import --ocl`); the IR has a published JSON Schema;
  the embedded C follows MISRA C:2012 (checked by cppcheck) and carries
  ACSL contracts proved by Frama-C.
- **Limits today.** The behaviour language is bounded on purpose
  (comparisons, arithmetic, `set`, lists, calls to declared operations):
  algorithms over text and collections stay hand-written, behind declared
  operations whose contracts the gate checks. Generated services are Rust only. Translation reads one state
  machine per file, and most real files only partly. No LLM benchmark
  against other approaches has been run yet. qed is pre-alpha.

## Why qed

For developers used to classical tools:
- one source of truth that can be read, reviewed and diffed like code, and
  diagrams that are generated from it rather than drawn;
- generated code that is formatted, readable and free of any runtime
  dependency on qed;
- proofs where they matter (ranges, overflow, postconditions) and tests
  derived from the model;
- embedded and hardware targets come first: MISRA-oriented C, `no_std`
  Rust without heap or panics, and SystemVerilog proved by k-induction.

For AI coding experts:
- the LLM edits a small, typed model through a grammar, instead of
  thousands of lines of code;
- the verifier answers in milliseconds with every problem and a fix, which
  keeps repair loops to about one round;
- the generated code cannot drift from the model, and edits to it are
  lifted back or refused;
- several agents and people can work on one model at once, each change
  gated and readable.

## Quick start (from source)

```sh
cargo build --release
(cd lean && lake build)                                       # the Lean gate
target/release/qed check model/domain/shop.tuml               # verify a model
target/release/qed gen local --model model/domain/shop.tuml   # service + deployment
target/release/qed gen embedded --model model/domain/pump.tuml # C and no_std Rust
target/release/qed gen hardware --model model/domain/pump.tuml # SystemVerilog
target/release/qed translate model/fixtures/translate/coffee/coffee.py --out coffee/  # code -> model
```

Then follow the [tutorial](docs/tutorial/01-first-model.md).

## With a coding agent

With `qed` on `PATH`, in Claude Code:

```text
/plugin marketplace add Alter-Ego-Eng/qedra
/plugin install qedra@qedra
```

Gemini CLI, Codex and other agents: see [Coding agents](docs/guide/agents.md).

## Status

Pre-alpha (Milestone 0). What works today and what comes next:
[How qed works](docs/overview.md#what-works-today) and the
[roadmap](docs/roadmap.md).

## Documentation

- [How qed works](docs/overview.md): the loops, collaboration, what works today
- [User guide](docs/SUMMARY.md): installation, tutorial, language, command line
- [Reference](docs/reference/grammar.md): grammar (EBNF), IR schema, diagnostics
- [Benchmarks](docs/benchmarks/summary.md) and [research](docs/research/README.md)
- [Contributing](CONTRIBUTING.md)

## License

Apache-2.0. See [LICENSE](LICENSE).
