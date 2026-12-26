# Architecture

```mermaid
flowchart LR
  A[Person or LLM] -->|.tuml model or patch| P[Rust parser]
  P -->|IR JSON| L[Lean gate]
  L -->|all diagnostics| A
  L -->|qed| R[Review: diagrams and diff]
  R --> M[MDA: PIM to PSM, profile]
  M --> C[Cartridges]
  C --> G[generated/]
```

| Layer | Where | Role |
| --- | --- | --- |
| Model language | `model/grammar/qed/` (grammar modules), `crates/model/src/tuml` | Deterministic parser and canonical printer |
| IR | `model/self/qed.tuml`, `generated/self/` | The one data structure every tool shares |
| Verification gate | `lean/` | Specifications, decidable checks, soundness proofs |
| Core | `crates/core` | What the commands do, [as a library](library.md) on texts in memory |
| Harness | `crates/harness` | The `qed` command, a client of the core, and the change loop |
| Bindings | `bindings/`, `generated/self/python` | The library in other languages, generated from `model/self/library.tuml` |
| MDA | `crates/mda`, `profiles/` | Platform-independent to platform-specific model; security, observability and scaling |
| Cartridges | `crates/cartridge-api`, `crates/cartridges/*` | Deterministic generators, one per language, stack or domain: `self`, `sql-postgres`, `rust-axum`, `deploy-compose`, `deploy-k8s`, `c-embedded`, `verilog`, `rust-no-std`, `wasm-component`. Cartridges read the conventions of their language (storage types, reserved words, statuses) from [target models](targets.md), checked by the Lean target gate. Cartridges for fixed-size targets share the bounded view of a model (`qed_cartridge_api::bounded`): the same checks and refusals for C and SystemVerilog Shared Rust generation (names, expressions, rustfmt layout) lives in `qed_cartridge_api::rust`, used by `self` and `rust-axum` alike |
| Adapters | `crates/adapters` | Where patches come from: recorded files, commands, the Claude API (`PatchSource`) |

**Determinism.** Given the same model, profile and generator version, every step
produces the same bytes. Ordered maps, canonical JSON, no clocks and no
randomness make this hold.
