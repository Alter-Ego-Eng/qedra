# How qed works

qed keeps one source of truth, a model in controlled natural language.
Everything else is either checked against it or generated from it. This
page shows the loops that connect the people, the LLMs, the model and the
code, and what works today.

## The layers

```mermaid
flowchart TB
  subgraph Authors["Authors"]
    P["People<br/>(editor, command line)"]
    A["LLM agents<br/>(MCP, plugin, qed change)"]
  end
  subgraph Language["Language"]
    GR["Grammar (EBNF)<br/>models and patches"]
  end
  subgraph Gate["Lean gates"]
    MG["Model gate<br/>structure, state machines,<br/>ranges, contracts"]
    PG["Platform gate<br/>security by design"]
    TG["Target gates<br/>target languages"]
  end
  subgraph MDA["Transformations (Rust and qed)"]
    LW["Lowering:<br/>model to platform model"]
    BV["Bounded view, procedures"]
  end
  subgraph Gen["Cartridges"]
    SV["Rust services, SQL,<br/>Compose, Kubernetes"]
    EM["Embedded C,<br/>no_std Rust"]
    HW["SystemVerilog"]
    WA["WebAssembly<br/>components"]
  end
  P --> GR
  A --> GR
  GR --> MG
  MG --> LW
  LW --> PG
  PG --> SV
  MG --> BV
  BV --> EM
  BV --> HW
  BV --> WA
  TG -.-> EM
  TG -.-> HW
  TG -.-> WA
```

| Layer | Where | What it guarantees |
| --- | --- | --- |
| Grammar | `model/grammar/qed/` (grammar modules), `crates/model/src/tuml` | one spelling per construct; a deterministic parser that never backtracks; every reading problem at once |
| Model gate | `lean/Qed/` | the model is well formed: rules with soundness proofs (no `sorry`) |
| Transformations | `crates/mda`, `model/transformations/` | the same model and profile always give the same platform model |
| Platform gate | `lean/` | security by design on the platform model: authentication on every operation, no secret in plain text, TLS, unique routes, keys |
| Target models and gates | `model/targets/*.tuml` | storage types, reserved words and refused constructs per target language |
| Cartridges | `crates/cartridges/` | byte-for-byte deterministic output, already formatted |
| Conformance | `crates/sim`, `qed conform` | the code behaves as the model on derived tests |

## Three loops

### Forward: from the model to the code

```mermaid
flowchart LR
  R["Request"] --> W["Patch"]
  W --> C{"qed check"}
  C -->|"problems and fixes"| W
  C -->|"passes"| D["qed diff:<br/>review page"]
  D --> G["qed gen PROFILE"]
  G --> O["Generated code"]
  O --> F["qed conform"]
```

A person writes the patch, or `qed change` asks an LLM for it and repairs
it with the gate's diagnostics until it passes. Machine-applicable fixes
(a misspelt name, a missing keyword) are applied by `qed fix` without
asking anyone.

### Backward: from the code to the model

```mermaid
flowchart LR
  E["Direct edit of<br/>generated code"] -->|"qed lift --model"| P1["Patch, or a refusal<br/>naming the element"]
  H["Hand-written<br/>C or Python"] -->|"qed translate"| P2["Model, binding,<br/>assumptions"]
  X["Existing project"] -->|"qed lift DIR"| P3["Concept map,<br/>impact, tests to run"]
  P1 --> G{"Lean gate"}
  P2 --> G
  G --> T["Derived tests on the<br/>original code"]
```

- [Edits of generated code](guide/existing-code.md#edits-of-generated-code-lifted-back)
  are lifted into a patch, checked by regenerating and by the gate.
- [Translation](guide/translation.md) reads a state machine in C or Python.
  It lifts what it can read, lists the rest as outside the model, and
  states every assumption. The tests derived from the model then run on the
  original code, and on the C and Rust generated from the model.
- The [structure lift](guide/existing-code.md) maps a whole project for an
  agent: the concepts an issue is about, and the impact of a change.

### Self: qed builds qed

qed's IR and metamodels are `.tuml` models, and the `self` cartridge
generates qed's own Rust and Lean types from them. CI checks that the
output reproduces itself byte for byte
([self-hosting](guide/self-hosting.md)).

## Seeing the model

The model is text; everything graphical is generated from it.

| View | Command or place | Shows |
| --- | --- | --- |
| Documentation page | `qed render`, VS Code *Show the model as a document* | every element as sentences, class and state diagrams (Mermaid) |
| Review page | `qed diff`, VS Code *Review the change*, a comment on each pull request that changes a model | the change as sentences, hazards, merged before/after diagrams, generated files affected |
| Terminal | `qed diff --format term` | the same change as coloured boxes |
| Editor | `qed lsp` (VS Code, Neovim, Helix) | errors as you type, the gate on save, completion from the grammar, quick fixes, hover, outline |
| Generated code to model | `qed trace` | the model line behind a compiler, MISRA or Verilator finding |

Diagrams are read-only projections today: a change is always a patch, so
it is checked by the gate and has a review page. Editing from the diagrams
is planned the same way, each gesture producing a patch ([roadmap](roadmap.md), step 25). See [Diagrams and
review](guide/review.md).

## qed as a harness

`qed change` is a complete loop around an LLM: it sends the request and the
model, applies the corrections that have only one plausible answer, checks
the patch with the grammar, the gate and (with `--profile`) the lowering
and every generator, and sends every problem back at once until a patch
passes or the rounds run out. The model is written only by a patch that
passes; the transcript records every round. Any LLM can be the source
through a command that reads the request as JSON
([The change loop](guide/change-loop.md)).

Under a coding agent, the same steps are MCP tools (`qed mcp`), and the
`qed guard` hook keeps the agent out of generated files
([Coding agents](guide/agents.md)).

## With or without AI

| Step | By hand | With an LLM |
| --- | --- | --- |
| Read the model | the `.tuml` file, `qed render` (documentation page with diagrams) | `context` tool, three levels of detail |
| Change it | write a patch, `qed apply` (the editor completes and fixes) | `qed change`, or the `apply` tool from an agent |
| Repair | `qed fix`, the hints in `qed check` | the same diagnostics, fed back automatically |
| Review | `qed diff`, the review page | the same page, in the pull request |
| Generate and check | `qed gen`, `qed conform` | the `generate` and `conform` tools |

No step needs an LLM, and none calls one unless asked (`qed change`).

## People and several agents

- **Patches address elements, not lines.** `Add:`, `Replace:` and
  `Remove` name classes, attributes, transitions and rules. Two patches on
  different elements apply in either order. Each is checked against the
  model as it stands when it is applied.
- **The model in Git always passes the gate.** A rejected patch changes
  nothing.
- **Generated code is out of reach.** The `qed guard` hook stops agents
  from editing `generated/`, or editing models as plain text. An edit made
  anyway is lifted back into a patch or refused.
- **Every change is reviewable.** The review page gives the change as
  sentences and diagrams, with hazards (a removed state, a widened range)
  and the generated files affected.
- **Sessions are recorded.** `qed change --transcript` records each round;
  `model/sessions/` replays them in CI.

## What works today

| Works today | Coming next |
| --- | --- |
| `.tuml` language: deterministic parser, canonical formatter, precise errors, descriptions; editor support generated from the language model | Python, TypeScript and Java services |
| Patches in the same language; grammars for constrained decoding; every reading problem at once, machine-applicable fixes (`qed fix`) | Compiler and MISRA findings mapped back to the model |
| Canonical IR JSON, identical in Rust and Lean, with a published [JSON Schema](reference/ir.v1.schema.json) | |
| Lean gate: structure, state machines, ranges, overflow, postconditions, contracts, queries; [proved sound](reference/diagnostics.md); concrete hints | |
| Diagrams, documentation pages and review diffs with hazards and impact | Visual model modification: diagram gestures turned into gated patches (roadmap step 25) |
| Lowering for `local` and `cloud`, checked by a Lean platform gate (security by design); transformations written in qed | |
| Self-hosting: qed regenerates its IR and eight other metamodels byte for byte | Behaviour of qed itself as models |
| Generated services: Rust (axum) with PostgreSQL, OIDC or token auth, OpenTelemetry; Docker Compose and Kubernetes; tested end to end | |
| Embedded C (MISRA C:2012 oriented) with ACSL contracts proved by Frama-C; `no_std` Rust (no heap, no `unsafe`, no panics) | |
| Hardware: synthesisable SystemVerilog, registers as wide as the ranges, rules as assertions, proved by k-induction | VHDL; combinational outputs and bit vectors |
| WebAssembly: a 16 KB component that imports nothing, WIT generated from the model | |
| The change loop (`qed change`) with any LLM; recorded sessions replayed in CI | LLM benchmark runs against other approaches |
| Tools for agents: MCP server, Claude Code plugin, Gemini CLI extension, `AGENTS.md`, the guard hook; language server and VS Code extension | |
| From code: structure lift of eight languages (ranking, outline, impact); edits of generated code lifted into patches; `qed conform` on edited C | Models recovered concept by concept |
| Translation of hand-written C and Python state machines to models, C and Rust, with conformance on the source | Calls to methods of `self`, local variables, `int` states |

[A change, step by step](guide/walkthrough.md) follows one change from request to checked code; [Extending qed](guide/extending.md) shows how targets, rules and domains are added; [packaging](packaging.md#determinism-and-supply-chain) lists what keeps outputs reproducible. The [roadmap](roadmap.md) has the plan step by step, and the
[benchmarks](benchmarks/summary.md) have the measured results.
