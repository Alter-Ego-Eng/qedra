# Embedded targets

qed is meant first for engineering where safety comes first: firmware,
hardware, systems. The `embedded` profile turns a model into C11 for a
microcontroller, written with MISRA C:2012 in mind. There is no database, no
network and no heap. The example is an infusion pump controller,
`model/domain/pump.tuml`.

```sh
qed check model/domain/pump.tuml
qed gen embedded --model model/domain/pump.tuml
# writes generated/embedded/pump/c-embedded/pump.h and pump.c
#    and generated/embedded/pump/rust-no-std/ (Cargo.toml, src/lib.rs)
```

The profile has two cartridges: `c-embedded` for C11 and `rust-no-std` for a
`#![no_std]` Rust crate ([below](#no_std-rust)). Both come from the same model
and the same proofs.

## Ranges make the model precise

Every integer of an embedded model has a range, and every value has an
initial value:

```tuml
Model Pump, version 1.

An Alarm is one of: None, Occlusion, AirInLine.

A Pump has:
  - rate: integer from 0 to 1200, initially 0
  - remaining: integer from 0 to 5000, initially 0
  - delivered: integer from 0 to 5000, initially 0
  - alarm: Alarm, initially None
  - alarm count: integer from 0 to 9, initially 0

Rule "never more than programmed" for a Pump:
  the delivered plus the remaining is at most 5000.

State machine Therapy for a Pump:
  - states: Idle (initial), Programmed, Running, Done
  - on program with new rate (integer from 1 to 1200) and volume (integer from 1 to 5000), Idle becomes Programmed, then set the rate to the new rate and set the remaining to the volume and set the delivered to 0
  - on start, Programmed becomes Running
  - on tick with dose (integer from 1 to 100), Running becomes Running if the remaining is greater than 100 and the delivered is at most 4900, then set the remaining to the remaining minus the dose and set the delivered to the delivered plus the dose
  - on tick with dose (integer from 1 to 100), Running becomes Done if the remaining is at most 100 and the delivered is at most 4900, then set the delivered to the delivered plus the remaining and set the remaining to 0
```

## The gate proves the ranges hold

For every `set ... to ...` of a ranged attribute, the gate computes the
interval of the value from the ranges of what it reads. It narrows those
ranges by the comparisons with a number in the transition's `if` condition
(joined with `and`), then checks that the interval lies within the
attribute's range. It also checks that every intermediate result fits 32-bit
integers. Since initial values are checked too, the ranges are invariants:
no sequence of events can take a value out of its range.

The first draft of the pump had `if the remaining is greater than 100` only,
and the gate refused it:

```text
model/domain/pump.tuml:31:3: error[R.EffectRange] Pump.Therapy[Running->Running on tick]:
  the delivered may become anything from 1 to 5100, outside its range (from 0 to 5000)
  hint: add a condition such as "if the ... is less than ...", or narrow the range of a parameter
```

The rule "never more than programmed" says that the delivered volume plus the
remaining one is at most 5000. But the interval analysis does not use rules
(they relate two values; intervals hold one at a time), so it cannot show that
`the delivered plus the dose` stays within 5000. Writing the condition
explicitly, `and the delivered is at most 4900`, makes the reasoning visible
to the reviewer and to the gate alike.

The rules (`R.RangeType`, `R.RangeEmpty`, `R.InitialType`, `R.InitialRange`,
`R.EffectRange`, `R.Overflow`) are listed in
[Diagnostics](../reference/diagnostics.md). Their soundness is proved in
`lean/Qed/Gate/Ranges.lean`, against an evaluator of expressions: interval
arithmetic (including multiplication of signed intervals) and the facts drawn
from a true condition are proved correct.

## The generated C

For each class, `pump.h` declares:

- a structure with fixed-width types chosen from the ranges: `uint8_t` for
  `0..9`, `uint16_t` for `0..5000`, `int8_t` for `negative 40 to 100`, and so on,
  its members ordered by alignment, widest first (model order within a
  width), so it has no padding between them;
- `pump_init`, which sets the initial values;
- `pump_rules_hold`, which checks the ranges and rules;
- one function per event, returning a status: `PUMP_OK`, `PUMP_OUT_OF_RANGE`,
  `PUMP_NOT_ALLOWED`, `PUMP_REFUSED`, `PUMP_RULE_BROKEN` or
  `PUMP_INVALID_ARGUMENT`.

```c
pump_t pump;
if (pump_init(&pump) == PUMP_OK && pump_program(&pump, 600, 250) == PUMP_OK) {
    (void)pump_start(&pump);
}
```

An event works on a copy of the object. Its effects read the values from before
the event, the rules are checked on the copy, and the object changes only if
they hold. Each branch carries the id of the transition it implements, for
traceability from requirement to code:

```c
if ((self->therapy == PUMP_THERAPY_RUNNING)
    && (((int32_t)self->remaining > 100) && ((int32_t)self->delivered <= 4900))) {
    /* Pump.Therapy[Running->Running on tick] */
    const int32_t remaining_value = (int32_t)self->remaining - dose;
    next.remaining = (uint16_t)remaining_value;
```

Every calculation is done in `int32_t`, which the gate proved cannot overflow,
and cast back to the storage type, which the gate proved lossless.

What the cartridge cannot generate safely, it refuses with the element at
fault: an integer without a range, a value without an initial value, a
decimal (use an integer in tenths or hundredths), text, references,
associations and class hierarchies.

## no_std Rust

The `rust-no-std` cartridge generates a crate with no heap, no `unsafe`
(`#![forbid(unsafe_code)]`) and no panics:

- each class is a `Copy` struct whose fields are private, with the smallest
  integer type that holds each range (`u8`, `u16`, `i8`, `i16`, `i32`). Its
  values change only through its events, so the ranges and rules always hold;
- `new()` returns the initial values; each event is a method returning
  `Result<(), Refusal>` (`OutOfRange`, `NotAllowed`, `Refused`, `RuleBroken`),
  which leaves the object unchanged when refused;
- calculations are in `i32`, which the gate proves cannot overflow, and
  results go back to their type through `TryFrom`, which the gate proves cannot
  fail (a failure would be refused as a broken rule, never a panic).

```rust
pub fn tick(&mut self, dose: i32) -> Result<(), Refusal> {
    if !(1..=100).contains(&dose) {
        return Err(Refusal::OutOfRange);
    }
    let remaining = i32::from(self.remaining);
    let delivered = i32::from(self.delivered);
    let mut next = *self;
    if self.therapy == PumpTherapy::Running && remaining > 100 && delivered <= 4900 {
        // Pump.Therapy[Running->Running on tick]
        next.remaining = fit(remaining - dose)?;
        next.delivered = fit(delivered + dose)?;
        next.therapy = PumpTherapy::Running;
    } else if ...
    self.commit(next)
}
```

The same crate is the core of [WebAssembly components](wasm.md).

## Bounded lists

A list with a maximum (`list of at most 8 integer from 0 to 1000`) is stored
without a heap: an array of 8 elements and a count. `model/domain/sampler.tuml`
keeps a window of sensor readings:

```tuml
Model Window, version 1.

A Window has:
  - readings: list of at most 4 integer from 0 to 1000
  - total: integer from 0 to 4000, initially 0

Rule "the total is the sum" for a Window:
  the total is equal to the sum of the readings.

State machine Filling for a Window:
  - states: Open (initial)
  - on sample with value (integer from 0 to 1000), Open becomes Open if the number of the readings is less than 4, then set the total to the sum of the readings plus the value and add the value to the readings
  - on reset, Open becomes Open, then set the total to 0 and clear the readings
```

The gate proves that `add` never exceeds the maximum (`R.ListFull`: the
condition `if the number of the readings is less than 4` shows there is
room), that the sum fits 32 bits (`R.Aggregate`) and that every added value is
within the elements' range.

- In C, the structure holds `uint16_t readings[4]` and `uint8_t
  readings_count`. Sums and quantifiers (`there is a ... such that`, `for each
  ...`) become static functions with one bounded loop each; identical ones
  are written once. The C target model asks for this rewrite
  (`Emulated: quantifiers as loops`, [targets](targets.md)), which also
  states the parameters each function takes. Adding checks the room before writing (the gate proved it
  is there), so no write can leave the array.
- In `no_std` Rust, the field is a `List<u16, 4>`: an array and a length,
  generated into the crate with only the operations the model uses;
  `readings()` returns a slice; quantifiers are `self.readings.ints().any(|reading| ...)`.
  Two lists are equal when their values are, whatever was cleared before.
- `the first of the readings` and `the last of the readings` are read only
  where the gate proved the list is not empty (`R.ListEnd`). The code does
  not rely on that proof alone: C reads `readings[0]` or `readings[readings_count
  - 1U]` only when the count is between 1 and the capacity, and Rust matches
  on the slice; otherwise both give the lowest value of the range. Frama-C
  proves every read stays in the array. The probe
  (`model/domain/probe.tuml`) records its drift across a window this way.

Texts are not stored on embedded targets yet.

A query of a list ([queries](language.md#queries)) needs no storage of its
own. In `no_std` Rust it is a method giving an iterator,
`sampler.high_readings(500)?.collect()`, refused (`Refusal::OutOfRange`)
when a parameter is outside its range. In C it is a function that writes
the matching values, in their order, to an array of the list's capacity
that the caller provides, and their number to a count:
`sampler_high_readings(&s, 500, found, &count)`. Its ACSL contract says
what it writes and that the count is at most the capacity, and the
conformance tests call every query after every step. Finders (`each Order`)
select stored objects, which fixed-size targets do not have: they are
refused.

## Bridges to libraries

An operation (`Operation median with values (list of at most 5 integer from
0 to 4095) gives integer from 0 to 4095 or refuses.`, see the language
guide) is code qed does not generate: the integrator binds it to a library.
`model/domain/probe.tuml` filters samples with a DSP median and converts the
result with the board's calibration.

- In C, the binding is the linker. The header declares one function per
  operation, documented with its contract:
  `bool probe_median(const int32_t values[], uint32_t values_count, int32_t *result);`
  (`false` when it refuses) and `int32_t probe_celsius(int32_t raw);`. A list
  is copied into an `int32_t` array first.
- In `no_std` Rust, the crate declares a `Library` trait with one method per
  operation (`fn median(&self, values: impl Iterator<Item = i32>) -> Option<i32>`),
  and every event that calls one takes `library: &impl Library`. Tests and
  boards provide different libraries.

Library operations (an operation with cases, proved by the gate) are
generated: a `static` function in C and a private function in Rust, emitted
only if the model calls them. The probe classifies a reading as faulty near
the ends of the ADC's range with one. Their results are not checked again.

Values cross the boundary as 32-bit integers. The gate proved the arguments
meet the preconditions; the generated code checks the result against the
postcondition, since the library is not proved: a result outside it is
`RULE_BROKEN` and a refusal `REFUSED`, and the object is unchanged in both
cases. Hardware and WebAssembly components refuse operations, for the reasons
in their target models.

## Checks

`scripts/check-embedded.sh`, run in CI (`scripts/install-tools.sh` installs
the tools on a Debian or Ubuntu machine):

- the C compiles with `gcc -std=c11 -Wall -Wextra -Wpedantic -Wconversion
  -Wsign-conversion -Wshadow -Wcast-qual -Wstrict-prototypes
  -Wmissing-prototypes -Wundef -Werror`;
- hand-written test programs (`crates/cartridges/c-embedded/tests/c/pump_test.c`,
  `sampler_test.c`, `probe_test.c`) check the behaviour against the model:
  ranges, refusals, rollback, the whole infusion and the alarm limit; the
  sampler's window, sums and quantifiers; the probe's libraries meeting,
  refusing and breaking their contracts;
- the MISRA C:2012 checker of cppcheck reports nothing beyond the deviations
  below;
- gcc's static analyzer (`-fanalyzer`) reports nothing on the C, and the
  test programs run without a finding of the address and undefined
  behaviour sanitizers;
- the Rust crate is rustfmt-clean and `clippy::pedantic`-clean, and passes
  lints that leave it no way to panic: no `unwrap`, no unchecked index, no
  silent cast (`strict_lints` in `scripts/lib-tools.sh`). It also passes a
  hand-written test (`crates/cartridges/rust-no-std/tests/rust/pump.rs`: the
  same scenarios, plus a 100,000-event random walk checking that the rules
  hold after every event and that refused events change nothing), and builds
  for a bare-metal Cortex-M4F (`thumbv7em-none-eabihf`).

### Proofs of the C with Frama-C

The C carries ACSL contracts, and `scripts/check-frama-c.sh` (in CI) proves
them with Frama-C's WP plug-in and the Alt-Ergo prover. Frama-C comes from
`PATH`, or else from the official Docker image `framac/frama-c:33.0`. The
proofs are about the C itself, independently of the gate:

- **What an event does.** For every event, whatever the object and the
  arguments, the contract says which answer it gives: `OUT_OF_RANGE` when an
  argument is outside its range; the transition that applies, by its state
  and its condition (and none of the conditions tried before it);
  `REFUSED` where every transition from the state has a condition and none
  holds; `NOT_ALLOWED` in every other state. Of the transition it says all it
  leaves: the state, each value set and to what, of a list how many values
  it holds and those added, and that **everything else is as it was**
  (`*self == {\old(*self) \with …}` names the members that may change).
  An event that does not succeed leaves the object as it was.
- **`pump_init`** gives each value its initial value, in the initial state.
- **Sums and quantifiers are stated too.** Each function with a loop has
  a logic definition of the same name (`/*@ predicate sampler_exists_1 …`,
  `/*@ logic integer sampler_readings_sum …`); its contract says that it
  computes that, its loop invariant shows it, and the contracts of events
  use it. So has a library operation (`probe_classify`).
- **A predicate per class**, `pump_valid`, states the ranges and the rules
  that are plain arithmetic: every event keeps a valid object valid. The
  rules that read a list in a loop have a predicate of their own
  (`sampler_rules`).
- **`pump_rules_hold` is right.** It returns true exactly when the
  predicates hold.
- **No event ever fails its own rule check** (`\result != PUMP_RULE_BROKEN`)
  when every rule is plain arithmetic and the event calls no integrator's
  function. This is the gate's proof done again, by another tool, on the
  generated C.
- **No run-time error:** no signed overflow, no unsigned wrap, no narrowing
  cast that loses a value, no access outside an array. Every loop has an
  invariant, a frame and a variant, so it terminates.

```c
/*@ …
    ensures (self != \null && ((dose < 1) || (dose > 100))) ==> \result == PUMP_OUT_OF_RANGE;
    ensures (self != \null && \result == PUMP_OK && \old(self->therapy == PUMP_THERAPY_RUNNING) && \old(((int32_t)self->remaining > 100) && ((int32_t)self->delivered <= 4900))) ==> (self->therapy == PUMP_THERAPY_RUNNING
        && self->remaining == \old((int32_t)self->remaining - dose)
        && self->delivered == \old((int32_t)self->delivered + dose));
    ensures (… the same …) ==> *self == {\old(*self) \with .therapy = self->therapy, .remaining = self->remaining, .delivered = self->delivered};
    … */
pump_status_t pump_tick(pump_t *self, int32_t dose)
```

**What the proofs do not say.** A comment before the function names each of
these in the generated C:

- **what an integrator's function gives**: the contract says only that the
  value it sets is in its range;
- **values computed in rounds** (`starting at …, the x becomes …`): their
  function's contract gives their bounds, not their value;
- a list emptied after values were added to it in the same transition.

Two more things have no comment:

- where a rule reads a list, or the event calls an integrator's function,
  the contract lets the event answer `RULE_BROKEN` instead of `OK`: that it
  never does is the gate's proof, not this one;
- a query's contract says that it writes at most as many values as the list
  can hold, and not which.

The tests derived from the model and its [scenarios](language.md#scenarios)
(`qed conform`) compare all of these with the model after every step, and `qed
agree` proves them, with another tool that reads no contract: whatever an
integrator's function gives, the rounds, the lists and the queries ([The C and
the circuit do the same](agreement.md)).

**How much the contracts ask for is measured**, not claimed: `qed-bench
proofs` makes every small mistake of a fixed list in the code, one at a time
(a condition weakened, an effect dropped or added, a wrong next state, a
bound moved by one, …), and counts those the proof finds, those only
the tests find, and those nobody finds
([Faults and proofs](../benchmarks/proofs.md)).

Library operations get their contract as ACSL `requires` and `ensures`, and
WP proves their bodies meet it. An integrator's function gets `requires` and
`assigns` only: its result is still checked at run time.

Every model of the script proves in full: some 2,300 goals for seven
models, in about five minutes on the project's 32-core machine. The six
models proved before the contracts said what events do went from 1,734 goals
to 1,939. A self-test
loosens a guard, so that a tick can take the remaining volume below zero, and
the proof must then fail.

### MISRA C:2012 deviations

| Rule | Category | Reason |
| --- | --- | --- |
| 8.7 | advisory | The functions are the API of a library, called by the application, so they have external linkage. |

The deviations are lines of `scripts/accepted-findings.tsv`, with their
reasons, which the checks read: a finding that is not there fails them.

cppcheck checks a subset of MISRA C. A certified project still needs a
qualified checker and its own deviation records; qed's part is to make the
generated code regular enough that this is routine.

### Tracing findings to the model

Generated code is not edited, so a finding in it (a compiler warning, a
MISRA report, a failed test at a line) is fixed in the model. Each function
and branch of the generated C, Rust and SystemVerilog names its model
element in a comment, and `qed trace` follows it back:

```sh
cppcheck --addon=misra generated/embedded/pump/c-embedded/pump.c 2>&1 \
  | qed trace model/domain/pump.tuml
```

```text
generated/embedded/pump/c-embedded/pump.c:257:9: warning: …
  = model: model/domain/pump.tuml:38:3: Pump.Therapy[Running->Alarmed on occlusion]: - on occlusion, Running becomes Alarmed if the alarm count is less than 9, then …
```

A place is traced to the most specific element named on its line or above
it; a line inside a function whose documentation lists its transitions is
traced to the state machine. Safety standards ask for this traceability
from code to requirement (DO-178C, ISO 26262 part 6).

The whole trace of a generated directory is a model too
([`model/self/trace.tuml`](../../model/self/trace.tuml)): `qed trace MODEL
--dir DIR` prints, for each file, its spans of lines and the element each
comes from, with the element's line in the model. qed's transformations keep
the model's ids through the bounded view and procedures, so this one trace
covers every step from the model to the code. The Lean trace gate
(`qed-check --trace TRACE.json IR.json`, `Qed.TraceGate.trace_gate_sound`)
checks that it can be relied on: every element named is an element of the
model, and each line has at most one (rules `X.Model`, `X.Element`,
`X.Lines`, `X.Order`). `scripts/check-gate.sh` runs it on every generated
directory.

`qed trace MODEL --coverage FILES` measures it. The share of code lines that
trace to an element within a class (a transition, an attribute, a rule, a
state machine), not only to the class:

| Generated file | pump | sampler | probe |
| --- | ---: | ---: | ---: |
| C (`.c`) | 97% | 100% | 81% |
| no_std Rust | 87% | 55% | 50% |
| SystemVerilog (`.sv`) | 91% | 86% | — |

What is left in the Rust is mostly the shared list type and conversions
(`List`, `fit`), which come from no model element. The WASM component
wrappers and the service cartridges (`rust-axum`, SQL, Compose) do not
name elements yet.
