# The C and the circuit do the same, proved

One model gives [embedded C](embedded.md) and a [circuit](hardware.md). `qed agree`
proves that both do what the model says, and so that they do the same as
each other:

```sh
qed gen embedded --model model/domain/pump.tuml
qed gen hardware --model model/domain/pump.tuml
qed agree generated/embedded/pump generated/hardware/pump --model model/domain/pump.tuml
```

It needs CBMC, gcc, Yosys and z3 (`scripts/install-tools.sh`). The code may be as
generated or edited: only what it does counts. A difference is shown as a
case, here for a pump whose C casts the remaining volume to 8 bits:

```text
Pump: C: NOT proved (550750 steps of the solver, 28 MB)
  tick: differs
    from state Running, rate 7, remaining 2089, delivered 2888, alarm AirInLine, alarm_count 8
    with dose 32
    the model gives remaining 2057
    the code gives remaining 9
```

The [proofs with Frama-C](embedded.md#proofs-of-the-c-with-frama-c) and
the [formal check of the circuit](hardware.md#formal-proofs) are about one target each, and
the printer that writes the code writes the contracts too. A mistake of the
printer that is in both passes them. This proof reads no contract.

## How it works

1. **The meaning.** `crates/sim/src/meaning.rs` writes each event as SMT-LIB,
   straight from the [procedures](transformations.md) of the model: from any object and
   any arguments, the answer (done, out of range, not allowed, refused, rule
   broken), the object after, and what each query gives.
2. **The C.** CBMC reads the C and writes what a function does as a
   formula: every loop unrolled, integers, casts and enumerations as a
   compiler with 32-bit `int` has them. The question put to it is one C function that
   calls the generated one on an object and arguments nothing is known of.
3. **The circuit.** Yosys reads the SystemVerilog as it does to synthesise it, and writes
   one clock cycle as a formula over the registers before and after.
4. **The question.** z3 is asked for an object that the model allows, and
   arguments, from which the code gives another answer or another object than the
   meaning. "There is none" is the proof.

Where the class has lists, each question is asked once for every number of
values the lists can hold, and once for every other number, so nothing is left out.

`--keep FOLDER` writes every question as an SMT-LIB file, for another solver or
for a reviewer; the meaning is in it, with the names of the model.

## What is proved

For every class with a state machine, **from any object the model allows** (its
state and values are declared ones, its ranges and rules hold) and any arguments:

| | The C | The circuit |
| --- | --- | --- |
| Start | `pump_init` gives the initial object, whatever was there | a cycle with `rst` gives the initial registers and the status `OK`, whatever was there |
| Each event | the answer returned, the state and every value after | the state and every register after the cycle, and the status register |
| Nothing | — | with `PUMP_EV_NONE`, or a code of no event, every register stays, the status too |
| Queries | the answer, how many values, which, in the list's order; the object unchanged | each bit of the mask, and the `_out_of_range` output, in the same cycle |
| Rules | `pump_rules_hold` is true exactly of an object the model allows | — |
| Defined | no undefined behaviour that CBMC checks (an access outside an array, a signed overflow, …), and every loop ends | — |
| Misuse | a null pointer is answered `INVALID_ARGUMENT` | — |
| Codes | no two answers, states or values of an enumeration have one code | the same, and no two events |

**So the two agree on every run.** Both start in the same object. An event
leaves an object the model allows (what it leaves is what the model says, which keeps the ranges and
the rules or changes nothing), so the next event starts in one. The meaning
gives one answer and one object for an object and arguments; both targets give that
one. By induction, after any number of events, the same events with
the same arguments give the same answers, the same state and the same values.

A proof can be empty. For each transition the solver is also asked for a run of the
**code** that takes it, and must find one. And the meaning itself is checked: that none of its
calculations leaves 32 bits, and, in `crates/sim/tests/meaning.rs`, that it
gives what the model's interpreter gives, on thousands of objects and
arguments, at and around the ends of every range.

## What is assumed

- **The tools.** That CBMC reads C, Yosys reads SystemVerilog and z3
  decides, rightly. None is qualified; `--keep` lets a second solver
  check z3.
- **The compiler and the synthesis.** That they do to the code what CBMC
  and Yosys do. The C is read with 32-bit `int`, pointers and `long`
  (ILP32), little-endian, as on 32-bit microcontrollers;
  `QED_C_DATA_MODEL=LP64` reads it as on a 64-bit machine.
- **The caller.** One thread; an object made by `init` and changed only by
  its functions; arguments of an enumeration are among its
  values. For the circuit, one reset, then inputs steady at the clock's edge.
- **What comes before.** The parser, the bounded view and the
  transformation to procedures are shared by the targets and by the
  meaning: a fault there is in all three. The interpreter and the
  Lean gate look at those.

## What is not claimed

- **Registers and members that stand for nothing.** An object the model does not
  allow, a state with an undeclared code, `readings[5]` while the count is 3:
  the two may hold different bits there, and are compared only on what the model
  sees. No run from the start reaches the first two.
- **Integrators' functions.** Each is a function nothing is known of:
  equal arguments give equal results. What is proved is that the C calls it
  with the right arguments and does the right thing with whatever it gives.
  One that keeps a memory between calls is outside this. The circuit has none.
- **Time**, power, area, and what an interrupt sees in the middle of a call.
- Models that a target refuses. The probe calls a library, so only its C is
  compared with the model.
- The `no_std` Rust, which has [tests](embedded.md#checks) and no proof yet.

## When there is no answer

A question that the solver does not settle within `--work N` steps of its own
is reported as `no answer`, and the command fails: it is never counted as proved.
The steps are z3's own count, the same on every machine. Sums over
long lists cost the most ([measured](../benchmarks/proofs.md#the-targets-agree)).

## Checks

`scripts/check-agreement.sh` runs all this in CI, on the
pump, the badge and the governor (`model/fixtures/governor.tuml`: values below zero, lists of truth
values, names the languages reserve, two machines) for both targets, and the probe and the pool,
which only the C accepts;
`--all` adds the sampler for both, and four more models for the C, each week in the workflow `proofs`. It ends with a self-test: seventeen slips of a printer,
made in the text of the code (a cast too narrow, two states with one code, a register that never
loads, …), must each be refused, with a case.
`qed-bench agreement` makes hundreds
([Faults and proofs](../benchmarks/proofs.md#the-targets-agree)).
