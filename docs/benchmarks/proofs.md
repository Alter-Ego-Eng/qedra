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

## Results (2026-12-27)

Six models in C, two in SystemVerilog. Before: the contracts as they were
until 2026-12-26, which said that an object stays valid and that a refused
event changes nothing. After: the contracts of
[step 62a](../roadmap/62-proofs-that-say-enough.md), which say what each event
does.

| Faults that change the behaviour | Before: found by the proof | After: found by the proof | Before: found by nobody | After: found by nobody |
| --- | ---: | ---: | ---: | ---: |
| C, 463 | 90 (19%) | 445 (96%) | 21 | 0 |
| SystemVerilog, 306 | 28 (9%) | 306 (100%) | 278 | 0 |

Raw results: [`proofs.json`](results/proofs.json),
[`proofs-before.json`](results/proofs-before.json).

| Target | Kind of fault | Faults | No change | Found by the proof | Of these, by the tests too | Found only by the tests | Found by nobody |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C | condition weakened | 22 | 6 | 15 | 12 | 1 | 0 |
| C | condition strengthened | 15 | 3 | 12 | 9 | 0 | 0 |
| C | condition negated | 22 | 2 | 19 | 19 | 1 | 0 |
| C | condition dropped | 22 | 5 | 15 | 12 | 2 | 0 |
| C | bound moved by one | 80 | 11 | 69 | 64 | 0 | 0 |
| C | effect dropped | 51 | 0 | 45 | 45 | 6 | 0 |
| C | effect added | 96 | 0 | 93 | 92 | 3 | 0 |
| C | effect with another value | 71 | 7 | 60 | 59 | 4 | 0 |
| C | wrong next state | 106 | 0 | 106 | 106 | 0 | 0 |
| C | rule left out | 6 | 1 | 4 | 4 | 1 | 0 |
| C | refused answered as not allowed | 10 | 3 | 7 | 4 | 0 | 0 |
| C | **all** | 501 | 38 | 445 | 426 | 18 | 0 |
| SystemVerilog | condition weakened | 11 | 3 | 8 | — | — | 0 |
| SystemVerilog | condition strengthened | 6 | 1 | 5 | — | — | 0 |
| SystemVerilog | condition negated | 11 | 0 | 11 | — | — | 0 |
| SystemVerilog | condition dropped | 11 | 3 | 8 | — | — | 0 |
| SystemVerilog | bound moved by one | 40 | 5 | 35 | — | — | 0 |
| SystemVerilog | effect dropped | 33 | 0 | 33 | — | — | 0 |
| SystemVerilog | effect added | 67 | 0 | 67 | — | — | 0 |
| SystemVerilog | effect with another value | 40 | 0 | 40 | — | — | 0 |
| SystemVerilog | wrong next state | 96 | 0 | 96 | — | — | 0 |
| SystemVerilog | rule left out | 3 | 2 | 1 | — | — | 0 |
| SystemVerilog | refused answered as not allowed | 5 | 3 | 2 | — | — | 0 |
| SystemVerilog | **all** | 323 | 17 | 306 | — | — | 0 |

| Target | Model | Faults | No change | Found by the proof | Of these, by the tests too | Found only by the tests | Found by nobody |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C | pump | 238 | 12 | 226 | 219 | 0 | 0 |
| C | sampler | 85 | 3 | 69 | 65 | 13 | 0 |
| C | probe | 94 | 5 | 87 | 83 | 2 | 0 |
| C | rounds | 13 | 1 | 9 | 9 | 3 | 0 |
| C | basket | 23 | 1 | 22 | 22 | 0 | 0 |
| C | pool | 48 | 16 | 32 | 28 | 0 | 0 |
| C | **all** | 501 | 38 | 445 | 426 | 18 | 0 |
| SystemVerilog | pump | 238 | 13 | 225 | — | — | 0 |
| SystemVerilog | sampler | 85 | 4 | 81 | — | — | 0 |
| SystemVerilog | **all** | 323 | 17 | 306 | — | — | 0 |

**What only the tests find in the C**, 18 faults, each for a reason the
[guide](../guide/embedded.md#proofs-of-the-c-with-frama-c) names:

- ten in the sampler make every such event break a rule on a list (the total no
  longer the sum), so it answers `RULE_BROKEN` and changes nothing. The
  contract allows that answer where a rule reads a list;
- three change which values the sampler's query gives: a query's contract states only
  how many it can give;
- two in the probe leave out the call of an integrator's function, whose
  result no contract can name;
- three in the rounds model are of a value or a rule computed in rounds.

**What the proof finds and the tests do not**, 19 faults, are those that show only on
objects or arguments the derived tests do not reach (a bound of 4,900 after dozens of
events). The two find about as many (445 and 444) and complement
each other: without either, some faults of the list would pass.

**What looking for faults found.** No test and no proof saw a rule left out of the
generated `counter_rules_hold`: events never break a rule, so nothing
showed that one was missing, and that rule is computed in rounds, which no
contract states. `qed conform` now also calls the function on
objects no event makes.

**One fault that changes nothing is still refused** by Frama-C: the basket's
rule left out follows from the ranges (8 items of at most 50 weigh at most 400), a
proof over a sum that it does not find. A proof that fails says that
something may be wrong, not that it is.

## In CI

Every change proves that the targets agree on five models, and tries a sample of the pump's faults and slips.
It also tries a sample against the contracts, moved by the run's number: up to four faults of each
kind in the circuits, and one of each kind in the pump's C. The workflow `proofs` tries all of them
each week, and on demand; it fails if one is found by nobody.

## The targets agree

`qed agree` ([guide](../guide/agreement.md), step 62c) proves that the C and the circuit
do what the model says, and so the same as each other. Measured on 2026-12-27, in the solver's own
steps (z3's `rlimit-count`: the same on every machine) and its memory:

| Model | The meaning: millions of steps | The C: millions of steps | MB | The circuit: millions of steps | MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| pump | 0.06 | 0.83 | 28 | 0.92 | 27 |
| badge | 0.00 | 0.03 | 27 | 0.05 | 26 |
| governor, latch | 1.25 | 388.84 | 36 | 213.44 | 32 |
| sampler | 1.08 | 335.62 | 49 | 293.59 | 73 |
| probe | 0.07 | 2.89 | 29 | — | — |
| pool | 0.01 | 0.32 | 27 | — | — |
| basket | 0.72 | 8.16 | 33 | — | — |
| ends | 0.01 | 2.26 | 30 | — | — |
| locker | 0.02 | 2.03 | 30 | — | — |
| rounds | 2.30 | 66.92 | 130 | — | — |

Everything was answered: no question reached the bound of 4,000 million steps. All ten models take about 14
minutes of processor time; the five of every change, with the self-test and the meaning's own
tests, about 8. Nearly all of it is sums, products and pairs of elements of a list.

`qed-bench agreement` measures what that proof finds:

```sh
cargo build -p qedra-bench
target/debug/qed-bench agreement --model pump --sample 3     # a sample
target/debug/qed-bench agreement --part faults --out faults.json
target/debug/qed-bench agreement --report docs/benchmarks/results/agreement.json
```

**Faults of the model's procedures**, the list above and the governor's
(`model/fixtures/governor.tuml`). The proof must refuse those that change the behaviour and accept
the others; which are which is known from another proof, on the procedures alone (`equivalence.rs`).
The two agree on every one that both settle (four add one to a truth value, which the
other proof does not read):

| Target | Model | Faults | Refused | Accepted | The other proof: another behaviour | the same | not settled |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C | pump | 238 | 226 | 12 | 226 | 12 | 0 |
| C | sampler | 85 | 82 | 3 | 82 | 3 | 0 |
| C | probe | 94 | 89 | 5 | 89 | 5 | 0 |
| C | basket | 23 | 22 | 1 | 22 | 1 | 0 |
| C | pool | 48 | 32 | 16 | 32 | 16 | 0 |
| C | rounds | 13 | 12 | 1 | 12 | 1 | 0 |
| C | governor | 172 | 170 | 2 | 168 | 2 | 2 |
| C | **all** | 673 | 633 | 40 | 631 | 40 | 2 |
| SystemVerilog | pump | 238 | 225 | 13 | 225 | 13 | 0 |
| SystemVerilog | sampler | 85 | 81 | 4 | 81 | 4 | 0 |
| SystemVerilog | governor | 172 | 168 | 4 | 166 | 4 | 2 |
| SystemVerilog | **all** | 495 | 474 | 21 | 472 | 21 | 2 |

Among them are the 18 faults of the C that Frama-C's proof accepts.

**Slips of a printer**: mistakes made at one place of the printed text, after everything the
model and the transformations decide: all those of the pump and of the probe's C, a sample of the governor's. "Not read": gcc, CBMC or Yosys refuses the text. "Accepted" is proved
to do the same (`status = PUMP_NOT_ALLOWED;` left out where it already is). On the C, the tests derived from the model
judge each one again: they show none of those accepted, and miss 160 of the 746 refused.

| Target | Kind of slip | Tried | Not read | Refused | Accepted | Refused, and no test shows it |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| C | another constant | 182 | 0 | 141 | 41 | 21 |
| C | branch never taken | 114 | 0 | 108 | 6 | 24 |
| C | line left out | 238 | 44 | 150 | 44 | 32 |
| C | narrower cast | 95 | 0 | 57 | 38 | 30 |
| C | narrower storage | 14 | 0 | 14 | 0 | 2 |
| C | number off by one | 103 | 0 | 74 | 29 | 21 |
| C | operands swapped | 5 | 0 | 5 | 0 | 0 |
| C | operator mistaken | 172 | 0 | 157 | 15 | 27 |
| C | sign lost | 47 | 0 | 8 | 39 | 3 |
| C | two values with one code | 32 | 0 | 32 | 0 | 0 |
| C | **all** | 1002 | 44 | 746 | 212 | 160 |
| SystemVerilog | another constant | 96 | 0 | 92 | 4 | — |
| SystemVerilog | branch never taken | 45 | 0 | 39 | 6 | — |
| SystemVerilog | line left out | 128 | 11 | 85 | 32 | — |
| SystemVerilog | narrower cast | 23 | 0 | 18 | 5 | — |
| SystemVerilog | narrower storage | 20 | 1 | 19 | 0 | — |
| SystemVerilog | number off by one | 48 | 0 | 32 | 16 | — |
| SystemVerilog | operands swapped | 2 | 0 | 2 | 0 | — |
| SystemVerilog | operator mistaken | 108 | 15 | 65 | 28 | — |
| SystemVerilog | sign lost | 39 | 0 | 1 | 38 | — |
| SystemVerilog | two values with one code | 38 | 0 | 38 | 0 | — |
| SystemVerilog | **all** | 547 | 27 | 391 | 129 | — |

**What a wrong printer writes everywhere**, in the code and in its contracts
alike (the pump). Here the proof of one target alone, Frama-C's or the formal check of the circuit, has the
same mistake in what it is asked to prove:

| Target | Everywhere in the text | The proof of the target alone | The agreement |
| --- | --- | --- | --- |
| C | `(uint8_t)` written for `(uint16_t)` | refused | refused |
| C | `(int8_t)` written for `(int32_t)` | refused | refused |
| C | `(uint16_t)` written for `(int32_t)` | accepted | accepted |
| C | `<` written for `<=` | refused | refused |
| C | `<=` written for `<` | refused | refused |
| C | `>` written for `>=` | accepted | refused |
| C | `>=` written for `>` | accepted | refused |
| C | `+` written for `-` | refused | refused |
| C | `-` written for `+` | refused | refused |
| C | `\|\|` written for `&&` | refused | refused |
| C | `_NOT_ALLOWED` written for `_REFUSED` | accepted | refused |
| C | `_REFUSED` written for `_NOT_ALLOWED` | accepted | refused |
| SystemVerilog | `(32'(` written for `$signed(32'(` | accepted | accepted |
| SystemVerilog | `logic [31:0]` written for `logic signed [31:0]` | accepted | accepted |
| SystemVerilog | `< 32'sd` written for `<= 32'sd` | refused | refused |
| SystemVerilog | `<= 32'sd` written for `< 32'sd` | refused | refused |
| SystemVerilog | `>` written for `>=` | accepted | refused |
| SystemVerilog | `>=` written for `>` | accepted | refused |
| SystemVerilog | `+` written for `-` | refused | refused |
| SystemVerilog | `-` written for `+` | refused | refused |
| SystemVerilog | `\|\|` written for `&&` | refused | refused |
| SystemVerilog | `_NOT_ALLOWED` written for `_REFUSED` | accepted | refused |
| SystemVerilog | `_REFUSED` written for `_NOT_ALLOWED` | accepted | refused |
| SystemVerilog | `alarm <= alarm_d;` left out | accepted | refused |

9 of the 24 pass the proof of their own target, "every goal proved", and are refused here. The 3 that both accept change nothing: the pump has no value below zero.

Raw results: [`agreement.json`](results/agreement.json).

**What the comparison found in ourselves.** The first version of the proof accepted a C in which two
answers had one code (`PUMP_OUT_OF_RANGE = 1`, the code of `PUMP_INVALID_ARGUMENT`): it read codes by their names.
The derived tests showed three such slips; it now asks that no two names have one code. The
governor showed that `qed conform` did not compile its driver for names that C reserves.
No disagreement between the C and the SystemVerilog was found.

## What this does not measure

- Faults of the parser, of the bounded view and of the transformation to procedures, which the targets and
  their judges share; the Lean gate and the interpreter look at those.
- Two mistakes at once, and mistakes outside the list.
- `no_std` Rust, which has tests and no proofs (step 62d).
