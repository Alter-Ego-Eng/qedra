# Faults and proofs: how much a proof asks for

"Every goal proved" says that code meets its contract. It does not say
whether the contract asks for enough. `qed-bench proofs` measures that: it makes
small mistakes in the generated code, one at a time, leaves the contracts as the
model gives them, and sees who finds each mistake.

```sh
cargo build -p qedra-bench
target/debug/qed-bench proofs --out docs/benchmarks/results/proofs.json
target/debug/qed-bench proofs --target c --model pump --sample 1   # a sample
target/debug/qed-bench proofs --report docs/benchmarks/results/proofs.json
```

It needs Frama-C (or Docker), Yosys, z3 and gcc (`scripts/install-tools.sh`).

## Faults

A fault is made in the [procedures](../guide/transformations.md) of the model,
before any target rewrites and prints them (`crates/sim/src/faults.rs`), so one list
serves the C and the SystemVerilog. Each place of each kind is tried:

| Kind | Fault |
| --- | --- |
| condition weakened, strengthened | `less than` read as `at most`, `at least` as `greater than`, …; one side of an `and` or an `or` left out |
| condition negated, dropped | the whole condition of a transition, a query or a case of an operation |
| bound moved by one | each number a condition compares with, and each end of an argument's range, one more and one less |
| effect dropped | a value not set, a list not changed, an operation not called |
| effect added | a value the transition does not name set, a list emptied |
| effect with another value | one more, subtracted for added, the next value of an enumeration, … |
| wrong next state | every other state of the machine |
| rule left out | of the check that every event ends with |
| refused answered as not allowed | in each state where the event is refused |

## Who finds a fault

- **The proof**: the proof that `scripts/check-frama-c.sh` or
  `scripts/check-formal.sh` runs is no longer complete. The code without a
  fault must first be proved with the same limits, or the run stops.
- **The tests** derived from the model (`qed conform`), for the C. No tests are derived
  for the circuit.
- **No change**: the fault changes nothing a caller can see. This is
  **proved, never assumed**: `crates/sim/src/equivalence.rs` writes the event
  twice in SMT-LIB, from the procedures and not from generated code, and z3
  shows that no object that keeps the ranges and the rules, and no
  argument, tells the two apart. (An example: `at most 100` read as `at most 101` in the
  second of two conditions tried in order, when the first already takes 101.) A
  test that found such a fault would stop the run.
- **Nobody**: a hole. The run fails.

@@RESULTS@@

## In CI

Every change tries a sample, moved by the run's number: up to four faults of each
kind in the circuits, and one of each kind in the pump's C. The workflow `proofs` tries all of them
each week, and on demand; it fails if one is found by nobody.

## What this does not measure

- Faults of a printer: the mistake is made before printing. The tests run
  the printed code, and a comparison of the targets with each other
  is [step 62c](../roadmap/62-proofs-that-say-enough.md).
- Two mistakes at once, and mistakes outside the list.
- `no_std` Rust, which has tests and no proofs (step 62d).
