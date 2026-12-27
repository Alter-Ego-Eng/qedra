# Proofs that say enough (step 62)

Started on 2026-12-26, after comparing qed with recent work on verified code. A tool
that answers "every goal proved" says that the code meets its contract. It says nothing
of whether the contract asks for enough. qed must be able to answer that too.

**Status: 62a, 62b, 62c and 62e done (2026-12-27); 62d and 62f planned.**

## What was found

**The contracts of the generated C do not say what an event does.** They say that a
successful event leaves a valid object, and that a refused one changes nothing. What
success changes, and what it must leave alone, is said only where the model has an
`afterwards`. Tried on 2026-12-26 with three wrong versions of the pump's `start`, written
by hand in the generated C and given to Frama-C with the script's own options:

| Version of `start` | What is wrong | Frama-C |
| --- | --- | --- |
| as generated | nothing | 419 of 419 goals proved |
| also sets the rate to 7 | changes a value it must not touch | 421 of 421 proved |
| goes to Done, not to Running | the wrong state | 419 of 419 proved |
| sets no state | does nothing, and says it succeeded | 417 of 417 proved |

The generated code itself is not known to have such a fault: the tests derived from the
model compare every value and the state after every step (`qed conform`). But a proof
that accepts these three says less than a reader of "every goal proved" believes. The
SystemVerilog's assertions have not been tried in the same way.

Other gaps of the same kind:

- **One deliberate fault for each tool.** `check-frama-c.sh` and `check-formal.sh` each
  weaken one condition of the pump and expect the proof to fail. That shows that the proof
  is not empty for that condition of that model, and no more.
- **Each target is proved apart.** The C, the `no_std` Rust and the SystemVerilog come from
  one procedure model. Tests run them back to back; nothing proves that two of them agree.
- **The `no_std` Rust has tests, not proofs.** The C has both.
- **The gate's proofs were checked by the Lean that built them**, and by no other checker
  (62e, done).

## Steps

- **62a. Contracts that say what an event does.** First. For each event, on success: which
  transition fired (its state and condition before, its state after), each value set and to
  what, and each attribute that is not set equal to what it was. All of it is in the
  procedure model already. The same for the SystemVerilog assertions and, where they have
  contracts, the other targets. The three faults above must then fail their proof.
  **Done, 2026-12-26.** The transformation
  [`c-embedded.tuml`](../../model/transformations/c-embedded.tuml) makes the contracts
  from the procedures: for every event, whatever the object and the arguments, the
  answer; for the transition taken, its state, each value, each list's count and added
  values, and `*self == {\old(*self) \with …}` for all the rest. Sums, quantifiers and
  library operations have logic functions of the same name as their C function (metamodel
  session `self-c-logic`), so a value is written the same in the code and in a contract,
  and `rules_hold` is stated exactly even for rules on lists. What stays out is named in a
  comment before the function: what integrators' functions give, and values computed in
  rounds. A query's contract still says only how many values it writes, at most.
  **The SystemVerilog had the same hole, but for casts:** its assertions were ranges,
  rules, encodings, casts and the `afterwards`; the three faults passed them. It now
  asserts what the C's contracts say
  ([`verilog.tuml`](../../model/transformations/verilog.tuml), session
  `self-sv-conjunction`), queries included.
- **62b. Faults made on purpose, all of them.** A generator of faults over the procedure
  model, before printing, so that one list serves every target: a condition weakened,
  negated or dropped; an effect dropped, added, or with another value; a wrong next state; a
  bound moved by one; a rule left out. Every fault that changes what the model means must be
  refused by the proof. One that is not is either the same behaviour (and is listed with the
  reason) or a hole in a contract. The result is a number in the benchmarks: faults the
  proof finds, faults only the tests find, faults nobody finds. A sample on every change,
  all of them on a schedule.
  **Done, 2026-12-27** ([Faults and proofs](../benchmarks/proofs.md)): `qed-bench proofs`,
  with the faults in `crates/sim/src/faults.rs` and the proof that a fault changes nothing in
  `crates/sim/src/equivalence.rs` (z3, from the procedures alone; a first piece of 62c). In
  the C the proof finds 445 of the 463 faults that change the behaviour, 90 before 62a; in
  the SystemVerilog all 306. The other 18 are found by the derived tests, none by nobody.
  A sample runs in CI, all of them in the workflow `proofs`. Left: the `no_std` Rust's tests on
  the same faults; a query's contract that says which values it gives; a contract that
  says when a rule on a list is broken, in place of allowing it.
- **62c. The targets agree, proved.** The procedure model written directly as SMT-LIB, a
  small printer that shares nothing with the others; the SystemVerilog read by Yosys compared
  with it for one step from any state; the C the same way with a bounded checker. It finds
  faults of a printer that a proof of one target alone cannot.
  **Done, 2026-12-27** ([The C and the circuit do the same](../guide/agreement.md)):
  `qed agree`. The meaning of an event is `crates/sim/src/meaning.rs`, over whole numbers and over 32
  bits, back to back with the interpreter, and now also what `equivalence.rs` compares two versions of the
  procedures by. A fault in it alone shows as a difference of both targets; one it shares with
  `equivalence.rs` would make a deliberate fault look harmless in both, which the interpreter and the
  derived tests would show. It is Rust by hand, not a transformation: the
  engine and the grammar printer make both targets, so a judge made by them would share their faults.
  CBMC keeps a call of an undefined function as a function of its formula, whose
  definition is then the meaning, so the meaning is never translated to C. The same text
  can be put to the `no_std` Rust (62d): Kani is made of CBMC. No disagreement between
  the targets was found on the models tried; the search found a hole in the proof itself (two answers with one
  code, which the derived tests show) and one in `qed conform` (names that C reserves).
  Left: operations and sums over a list in the circuit, which that target refuses; a second solver in CI.
- **62d. Proofs for `no_std` Rust.** Kani first (harnesses and contracts made from the
  procedure model, no change to the code), Verus or Creusot if Kani's bounds are in the way.
  Integers, lists and states only, as for C.
- **62e. A second checker for the gate's proofs.** **Done (2026-12-26):**
  `scripts/check-proofs.sh`, run by `scripts/check-gate.sh` and so by CI. The theorem of
  every rule and those about the gate as a whole are exported with all they rest on (95 MB
  for the nine main ones), then replayed from nothing by Lean's kernel (`leanchecker
  --from-export`) and by nanoda. The exporter and both checkers come with the Lean 4.36.0
  toolchain (`leanexport`, `nanoda_bin`), so nothing is downloaded. nanoda reads our proofs;
  the whole script takes about 50 s of CPU. Both refuse a false theorem put into a compiled
  file without a check. Not used: `leanchecker` on several compiled modules at once, which
  ends in a segmentation fault here.
- **62f. Outside judges.** The generated C with its contracts run through other verifiers of
  SV-COMP; counterexamples written in its witness format, so that other tools replay them; C
  with published ACSL contracts as a test of `qed translate` and of what 62a writes.

## What must hold

- A document that says "proved" says what: the contract, and the share of faults it finds.
- The checks stay within minutes on every change; the long ones run on a schedule.

## Related

Step 56 (the audit of the gate's own rules), step 58 (faults of secure code), step 20
(conformance), step 8c (hardware).
