# CLAUDE.md

## Project Overview

This repository uses **qed** (*Quod Erat Demonstrandum*)—a **trust-by-design, model-based development framework** designed as an alternative to prose-driven agentic specification workflows.

In **qed**, trust is earned through validated models and deterministic transformations rather than hoping natural-language specs or ad-hoc code edits stayed aligned.

Core architectural principles:
1. **Model-only LLM mutations:** The LLM never edits generated application code, infrastructure definitions, or deployment outputs directly. It only proposes **atomic model patches** against a **human-readable textual UML model** (HUTN / txtUML-inspired).
2. **Grammar-constrained patch syntax:** LLM patch outputs must conform to a strict **BNF grammar** so malformed syntax is prevented or rejected immediately.
3. **Formal verification gate:** A **Lean** checker validates structural well-formedness, state-machine soundness, and domain invariants before a patch is accepted (`qed` only once the gate passes).
4. **Textual + visual human review:** Textual UML serves as the canonical source in Git (clean diffs, LLM-friendly), paired with deterministic graphic diagram projections and before/after visual diffs for human review.
5. **Deterministic MDA lowering:** A **Rust** engine applies verified patches, runs **Model-Driven Architecture (MDA)** transformations from a **Platform-Independent Model (PIM)** to **Platform-Specific Models (PSM)** and deployment targets (**cloud** or **on-premises**), and bakes in **security by design**, **monitoring/observability**, and **scalability** deterministically.

---

## Repository Layout (Target Structure)

- `model/domain/` — Canonical domain PIMs (`.tuml`). `model/self/qed.tuml` — qed's own metamodel (source of the generated IR), with its packages (`expressions.tuml`, `types.tuml`, `machines.tuml`; packages name each other's classes by forward declaration, never in a cycle; declarations move between models with a `Move … to M.` patch); `psm.tuml`, `target.tuml`, `bounded.tuml` (the bounded view of fixed-size cartridges; `qed view`), `language.tuml` (the words of the language and their roles; `qed language`, editor support generated from it), `diagnostics.tuml` (the catalogue of every rule the gates report; the Lean gates name rules through it, `qed rules`), `profile.tuml` (target profiles as a model, `qed profile NAME`) likewise; `process.tuml` (qed's processes as state machines: the change loop that `qed change` drives); `interpreters.tuml` (the contracts of the simulator, the procedure interpreter and the transformation engine, which are ports: their calls checked by the generated rules, back to back with Lean by `qed-check --interpret`). A new self model is created by a patch applied to a file that does not exist yet.
- `model/targets/` — Target models (`Target C, version 1.`): storage types, reserved words, statuses and refused constructs per target language (C, Rust, SystemVerilog, WIT, Lean; Python as a source language, read by `qed translate`), checked by `lean/Qed/TargetGate.lean` and read by cartridges via `cartridge-api/src/targets.rs`. Never hard-code such tables in a cartridge.
- `model/units/units.tuml` — the unit catalogue (a model of instances): the names `measure in UNIT` may use, with dimensions and exact sizes, read by `crates/model/src/units.rs`; units are checked by `lean/Qed/Gate/Units.lean`.
- `model/kinds/kinds.tuml` — the catalogue of kinds of text (step 59: `email address`, `person name`), declared in the language itself (`An EmailAddress is text of at most 254 characters written as …, personal data.`), read by `crates/model/src/kinds.rs`; a kind a model names is copied into its IR (`shipped`), checked by R.Kind (`lean/Qed/Gate/Formats.lean`). A change to a kind changes every model that names it: a breaking changelog entry.
- `model/lexicon/verbs.tuml` — qed's own verb lexicon (a model of instances, step 37i): classes of verbs as models use them, with frames, and the irregular past participles the passive reads; compiled in and read by `crates/model/src/lexicon.rs`, with the verbs compiled in from VerbNet and WordNet (`crates/model/data/verbs.tsv`, `scripts/build-verbs.py`: verbs that take an object, irregular forms), and the full WordNet/VerbNet table that `scripts/fetch-lexicon.sh` builds only when `QED_LEXICON` names it (off by default; hints only, never committed). Change it through patches.
- `model/grammar/`, `model/patches/`, `model/fixtures/` (canonical IR JSON shared by Rust and Lean tests), `model/review/` (Mermaid diagrams and visual diffs).
- `lean/` — Lake project: `Qed/Spec` (Props), `Qed/Check` (decidable checkers), `Qed/Sound` (soundness proofs), `Main.lean` (`qed-check`). No Mathlib; `sorry` fails the build.
- `crates/` — Rust workspace:
  - `model/` — Shared IR (includes `generated/self/rust/ir.rs`), canonical JSON, `.tuml` parser/printer, patch parser and apply.
  - `harness/` — `qed` CLI: loop orchestration, Lean invocation, diagram/diff export.
  - `mda/` — PIM-to-PSM lowering and cross-cutting passes (security, observability, scaling): runs `model/transformations/lowering.tuml`; `oracle.rs` is the same lowering in Rust, kept back to back by `tests/oracle.rs`.
  - `codegen/` — Explicit cartridge registry and artifact writer.
  - `cartridge-api/` — `Cartridge` trait and deterministic in-memory `Emitter`.
  - `cartridges/<lang>-<stack>/` — One crate per generator (`self`, `sql-postgres`, `rust-axum`, `deploy-compose`, `deploy-k8s`, `c-embedded`, `verilog`, `rust-no-std`, `wasm-component`, `python-mcp`, `python-firestore`, `python-types`, `typescript-types`; later: `python-fastapi`, `typescript-fastify`, `java-spring`). Fixed-size targets share `cartridge-api/src/bounded.rs`. Shared Rust generation: `cartridge-api/src/rust.rs`.
  - `bench/` — `qed-bench`: runs `bench/suite.toml` through `qed change`, with hidden acceptance checks; results in `docs/benchmarks/results/`.
  - `adapters/` — `PatchSource` trait: recorded patches, commands (JSON on stdin), the Claude Messages API (feature `claude`).
- `profiles/` — `local.toml`, `cloud.toml`, `embedded.toml`, `hardware.toml`, `wasm.toml` (no platform model), `mcp.toml` (Python MCP servers; `[mcp]` settings), `firestore.toml` (Python Firestore stores; `[firestore]` settings), `types.toml` (typed Python packages of a model's data; `[types]` settings), `self.toml`.
- `generated/self/` — qed's own IR (Rust, Lean, Python types, JSON Schema), committed; `generated/<profile>/<service>/<cartridge>/` — domain outputs (`qed gen local|cloud --model FILE`). Never hand-edit.
- `editors/vscode/` — VS Code extension: a thin client of `qed lsp` (`crates/harness/src/lsp.rs`); `syntaxes/tuml.tmLanguage.json` is generated by `qed language --format textmate`.
- `integrations/` — qed for coding agents: `instructions.md` (the one source; `qed agent-files` renders the skill, `AGENTS.md`, `GEMINI.md`), the Claude Code plugin (`claude-code/`, marketplace in `.claude-plugin/`), the Gemini CLI extension (`gemini/`). Server: `qed mcp` (`crates/harness/src/mcp.rs`); hook: `qed guard`.
- `docs/` — Markdown documentation for people and LLM agents.

---

## Core Invariants & Rules for Claude Code

- **Use qed's own tools here:** the `qed` MCP server (`.mcp.json`) and the guard hook (`.claude/settings.json`) run a pinned copy (`scripts/pin-qed.sh`; re-pin after the checks pass). Change `model/self/` and `model/domain/` through patches (`apply` tool or `qed apply`), never as text; target models, sessions and fixtures are exempt.
- **Never hand-edit `generated/`:** Fix behavior, structure, state transitions, or invariants in the textual UML model (via valid BNF patches), Lean rules, MDA transformations, or Rust codegen—never in generated outputs.
- **Keep PIM separate from PSM/infrastructure:** Domain entities, associations, state machines, and typed model actions live in the PIM. Cloud vs. on-prem topology, security/auth boundaries, metrics/tracing/logging, and scaling/queuing belong in target profiles and MDA transformation passes.
- **Models are written in controlled natural language:** `.tuml` is an NRL-inspired business-rule language a non-developer can read (`model/grammar/qed/`, one EBNF file per module). Every construct has one canonical spelling (`qed fmt`); `and`/`or` are never mixed without parentheses; the parser (`crates/model/src/tuml`) is hand-written, deterministic and never backtracks. Its semantics are meant to stay a subset of OMG fUML/Alf.
- **Keep the UML action language bounded:** Executable UML behavior (guards, effects/actions, queries) must remain within the typed, side-effect-controlled model expression subset rather than becoming arbitrary unverified code.
- **Preserve determinism:** Given the same textual model, Lean check result, target profile, and Rust generator version, model lowering and artifact generation must be deterministic.
- **Self-hosting:** qed's IR types are generated from `model/self/qed.tuml` by the `self` cartridge. Change the metamodel, then regenerate; `qed gen --profile self` must reproduce `generated/self/` byte for byte (fixed point). Generated Rust must already be rustfmt-clean.
- **Rust and Lean must agree on the IR:** canonical IR JSON (sorted keys, `null` for absent, externally tagged unions, qualified-name IDs) decodes and re-encodes to identical bytes on both sides.
- **Translate Lean failures cleanly:** When Lean rejects a patch, return structured, model-referenced diagnostics (element ID, rule violated, reason) to drive fast repair rather than dumping raw proof noise.

---

## Common Workflows & Commands

Heavy runs go to GitHub Actions (`.github/workflows/ci.yml`) or `aec`; run locally with `nice`.

- **Rust:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- **Lean gate (specs, checkers, proofs):** `cd lean && lake build`; run `lean/.lake/build/bin/qed-check IR.json`.
- **Rust/Lean IR agreement:** `cargo build -p qedra && scripts/check-ir-agreement.sh`.
- **Models:** `target/debug/qed parse FILE.tuml` (IR JSON), `target/debug/qed fmt [--check] FILE.tuml...`.
- **Canonical IR:** `target/debug/qed ir fmt FILE`, `target/debug/qed ir check-fmt FILES...`.
- **Cartridges:** `target/debug/qed cartridges`; `target/debug/qed gen local --model model/domain/shop.tuml [--check]`.
- **Embedded C:** `target/debug/qed gen embedded --model model/domain/pump.tuml [--check]`; `scripts/check-embedded.sh` (gcc strict warnings, C behaviour test, cppcheck MISRA; no_std Rust tests, clippy pedantic, Cortex-M build).
- **Types in Python:** `target/debug/qed gen types --model model/fixtures/contacts.tuml [--check]`; `scripts/check-python-types.sh` (ruff, mypy, bandit, wrong uses, JSON, qed's own `generated/self/python`).
- **qed as a library for Node.js:** `bindings/node/build.sh`; `scripts/check-node-binding.sh` (heavy: CI or `aec`).
- **Types in TypeScript:** the same command; `scripts/check-typescript-types.sh` (tsc strict on every model, wrong uses, prettier, JSON shared with Python, `generated/self/typescript`); needs node (`scripts/fetch-node.sh DIR` where there is none).
- **The C and the hardware agree:** `target/debug/qed agree DIR... --model MODEL`; `scripts/check-agreement.sh [--all]` (CBMC, Yosys, z3; heavy: CI or `aec`).
- **IFC** (`components/ifc`, edits of a building in its own file, a package beside qed): `scripts/check-ifc.sh [python] [outside]` (heavy: CI or `aec`; `outside` judges the edits with IfcOpenShell). Nothing of the IFC schema or its documentation is copied into the repository.
- **The view in 3D** (`components/scene`, a package of its own, on three.js, that qed never depends on): `scripts/check-scene.sh` (heavy: CI or `aec`).
- **Web applications:** `target/debug/qed gen web`; `scripts/check-web-app.sh` (a real browser; heavy: CI or `aec`).
- **Cartridges kept outside qed, and files read and edited without loss** (`crates/records`, a package of its own; the example is `examples/exchange`): `scripts/check-exchange.sh`.
- **Conformance:** `target/debug/qed conform DIR --model MODEL` runs tests derived from the model on embedded C (gcc).
- **Frama-C:** `scripts/check-frama-c.sh` proves the ACSL contracts of the generated C (WP, Alt-Ergo; Docker image `framac/frama-c:33.0` when `frama-c` is not installed). Tools for all checks: `scripts/install-tools.sh`.
- **Hardware:** `target/debug/qed gen hardware --model model/domain/pump.tuml [--check]`; `scripts/check-hardware.sh` (Verilator lint and simulation, Yosys synthesis); `scripts/check-formal.sh` (proofs: Yosys, yosys-smtbmc, z3; base case, k-induction, covers, a mutation self-test).
- **WebAssembly:** `target/debug/qed gen wasm --model model/domain/pump.tuml [--check]`; `scripts/check-wasm.sh` (heavy: wasmtime host; CI or `aec`).
- **Change loop:** `target/debug/qed change MODEL.tuml --request TEXT (--patches FILE... | --command CMD | --claude)`; `scripts/check-sessions.sh` replays `model/sessions/` (`QED_BLESS=1` records). Never call the Claude API in tests or CI.
- **Generated services (heavy, CI or `aec`):** `scripts/check-generated-services.sh` (compile + clippy), `scripts/e2e-local.sh` (Docker Compose end to end).

---

## Documentation, Research and Community

- Every feature ships with tests and documentation: update the user guide (`docs/guide/`), the reference and the tutorial where relevant, and add a ```` ```tuml ```` example (checked by `crates/model/tests/docs.rs`).
- Research: own notes and references go in `docs/research/`, with links to open-access sources. **Never commit downloaded papers or third-party documents** (`downloads/` and `*.pdf` are git-ignored).
- Paper: record design decisions, with date and reason, and experiment ideas in `docs/paper/notes.md`.
- Benchmarks compare qed with other approaches (`docs/benchmarks/plan.md`); run them on GitHub Actions or `aec`, never locally at full size.
- Record each change as a changelog fragment, `changes/unreleased/<added|changed|fixed|…>/DATE-slug.md` (one list item; `scripts/changelog.py --check`), never by editing `CHANGELOG.md`, so parallel branches do not conflict. Roadmap steps have their own files in `docs/roadmap/`.

---

## Working Style Expectations

- Name the exact **qed** layer touched by a change: **BNF patch grammar**, **textual UML model/patch**, **Lean verification gate**, **MDA transformation**, **cartridge/codegen**, **self-hosting metamodel**, or **harness loop**.
- Build in small, verifiable increments and keep textual UML syntax, BNF grammar, Lean AST/importer, visual diagram exporter, and Rust model types aligned.