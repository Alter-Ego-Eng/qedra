# Extending qed

qed is built to take new targets, new rules and new engineering domains
without changing what exists. Each extension point is small, has the same
shape as the ones already there, and comes with the checks that keep it
deterministic.

```mermaid
flowchart LR
  M["Model (.tuml)"] --> G["Lean gate:<br/>Spec, check, sound"]
  G --> L["Lowering and<br/>transformations"]
  L --> P["Profile<br/>(profiles/*.toml)"]
  P --> C["Cartridges<br/>(crates/cartridges/)"]
  T["Target model<br/>(model/targets/*.tuml)"] --> C
  T --> TG["Target gate"]
  C --> O["Artifacts"]
```

| To add | Where | Checked by |
| --- | --- | --- |
| A gate rule | `lean/Qed/Gate/*.lean` | its soundness theorem; golden diagnostics (`scripts/check-gate.sh`) |
| A target language | `model/targets/NAME.tuml` | the target gate (`lean/Qed/TargetGate.lean`) |
| A generator | `crates/cartridges/LANG-STACK/`, registered in `crates/codegen` | `qed gen PROFILE --check` on committed outputs; the target's compilers and linters in CI |
| A profile | `profiles/NAME.toml` | the cartridges it lists, and the platform gate when it has a platform model |
| A transformation | `model/transformations/*.tuml` | `qed fmt --check`, `qed check`, and the tests of `qed-transform` |
| A generator outside qed, in qed | your own repository, named by your profile ([A cartridge of your own](own-cartridge.md)) | `qed cartridge-test`, and `qed gen --profile-file … --check` |
| A generator outside qed, in code | your own repository ([Command cartridges](commands.md)) | `qed command-test` |
| A domain | a profile, rules and cartridges together (below) | all of the above |

## A gate rule

Every rule file of the gate has the same three parts: the property
(`Spec`), a decidable checker that reports diagnostics (`check`), and a
theorem that an empty report means the property holds (`sound`). From
`lean/Qed/Gate/StateMachine.lean`:

```lean
def Spec (m : Model) : Prop :=
  (∀ sm ∈ machines m, sm.initial ∈ stateIds sm)
  ∧ (∀ p ∈ smTransitions m, EndpointsOk p.1 p.2)
  ∧ (∀ p ∈ smStates m, Reachable p.1 p.2.id)
  ∧ (∀ p ∈ smTransitions m, NoExitFromFinal p.1 p.2)
  ∧ (∀ p ∈ smTransitions m, Deterministic p.1 p.2)

def reachable (p : StateMachine × State) : Option Diagnostic :=
  if p.1.initial ∉ stateIds p.1 then none
  else if p.2.id ∈ reachableIds p.1 then none
  else some (err p.2.id "SM.Reachable"
    s!"state {p.2.name} cannot be reached from the initial state"
    s!"add a transition that ends in {p.2.name}, or remove the state")

theorem sound (m : Model) (h : check m = []) : Spec m := ...
```

A diagnostic names the element by its qualified identifier, a stable rule
identifier and a fix. qed maps it to the line of the model or of the
patch. A rule silent while another is the root cause (here, a missing
initial state) keeps reports short. The rule is a value of the catalogue
(`model/self/diagnostics.tuml`, changed by a patch), whose description says
how it is proved (`Proof: sound.`); a theorem of the rule's name in
`lean/Qed/Proofs/` states it. `scripts/check-proofs.sh` fails when the
theorem is missing, says less than the catalogue claims, or uses `sorry`,
so a rule cannot be added without its proof. Warnings (`SM.Stuck`, `SM.Never`) are
sound findings kept outside the specification, so that they never refuse a
correct model the analysis cannot decide. Add the rule to the table in
[Diagnostics](../reference/diagnostics.md) and a golden case under
`model/fixtures/gate/`.

## A target language

A target model describes what a generator may rely on in a language: its
storage types with their ranges, its reserved words and how they are
escaped, how errors are reported, and the constructs it refuses. From
`model/targets/c.tuml`:

```text
Target C, version 1.

Language:
  - typing is static
  - pointers may be null
  - unsigned overflow wraps
  - signed overflow is undefined
  - errors are status codes

Integers are stored in the first type that holds their range:
  - "uint8_t": unsigned 8 bits, from 0 to 255, also written "unsigned char"
  - "uint16_t": unsigned 16 bits, from 0 to 65535, also written "unsigned short", "unsigned short int"
  ...
```

The target gate checks such a model: each type's range is exactly what
its bits hold, some type holds every 32-bit integer, escaped words are not
themselves reserved, and each outcome has one status. It proves that the
type chosen for a range holds every value of it (`choose_sound`). Cartridges read it through
`cartridge-api/src/targets.rs` and never hard-code these tables. The same
models serve `qed translate`, which reads hand-written C and Python with
them ([Target models](targets.md)).

## A generator (cartridge)

A cartridge is a Rust crate implementing one trait
(`crates/cartridge-api/src/lib.rs`):

```rust
pub trait Cartridge {
    fn id(&self) -> &'static str;                 // e.g. "c-embedded"
    fn version(&self) -> &'static str;
    fn profiles(&self) -> &'static [&'static str]; // e.g. ["embedded"]
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError>;
}
```

`generate` must be a pure function of its input. It writes into an
in-memory `Emitter`, which orders files by path and refuses duplicates. A
cartridge reads no clock, file or network. What it cannot generate, it
refuses with the model element, so that `qed check --profile` reports it
with the gate's problems. Add the crate to the registry
(`crates/codegen/src/lib.rs`) and to a profile, commit its output for the
example models, and add `qed gen PROFILE --check` to CI.

Fixed-size targets share the bounded view (`cartridge-api/src/bounded.rs`)
and the language-independent procedures of each event, made by a
transformation written in qed. A new embedded or hardware target only
prints them. Generators for Rust share `cartridge-api/src/rust.rs`.

## A profile

A profile names the cartridges of a deployment target and, for services,
a platform model with its non-functional policy. `profiles/embedded.toml`:

```toml
name = "embedded"
cartridges = ["c-embedded", "rust-no-std"]
```

`qed gen embedded --model MODEL` then runs both cartridges.

## A transformation

Transformations between metamodels are written in qed's own language and
interpreted ([Model transformations](transformations.md)). The first one
gives each event its procedures. It is the one qed runs, with the
hand-written Rust version kept only as a test oracle.

## A domain

An engineering domain is a pack of the above: a UML profile in the same
language, Lean rules for it (clock domains, deadlines, load limits), and
cartridges for its artifacts. Embedded firmware, digital hardware,
services and WebAssembly components are built this way today; systems
models, electronics and civil engineering are planned
([Engineering domains](domains.md)).
