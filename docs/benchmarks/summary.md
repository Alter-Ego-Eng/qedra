# Benchmarks at a glance

Every number here is produced by a script in this repository, and the raw
results are in [`results/`](results/). None of these runs uses an LLM: they
measure what qed does deterministically, which bounds what an agent using
qed can gain. Where rules were tuned, they were tuned on a development
split only; the held-out split is reported as measured. Runs on code
downloaded from public repositories execute it only in a disposable
sandbox ([translation](translate.md#sandbox)). LLM runs against other
approaches are planned ([plan](plan.md)).

## Speed

[Speed](speed.md), release build on a shared, slow laptop, median:

| Step | Time |
| --- | ---: |
| Parse or format a model | 2 to 6 ms |
| `qed check` (Lean gate included): shop, pump, qed's metamodel | 13.7, 19.5, 37.4 ms |
| `qed gen` embedded, hardware, wasm (pump) | 24.0, 29.3, 22.2 ms |
| `qed gen` local, cloud (shop) | 35.4, 30.8 ms |
| `qed lift` of a codebase, median per task (SWE-bench Verified; Multi-SWE-bench Rust) | 875 ms; 68 ms |

The gate binary is 6 MB and starts in milliseconds: it has its own JSON
module instead of Lean's, which took 70 ms to start.

## Repairs: one pass, concrete hints

[Fault injection](faults.md), 640 models with 1 to 5 injected reading
faults, and gate faults at every site of the domain models:

| Measure | Result |
| --- | --- |
| Faults shown in the first report | 98 to 100%, no noise |
| Rounds a perfect repairer needs, 5 faults: one problem shown at a time / all at once / after `qed fix` | 5.00 / 1.04 / 0.01 |
| Models `qed fix` restores alone | 99%; never a different valid model |
| Gate faults repaired by applying the hints as written | 37 of 37 in one round, with no warning left; 0 with generic hints |

## Proofs that ask for enough

[Faults and proofs](proofs.md): every small mistake of a fixed list made in the
generated code of the models, the contracts left as the model gives them.
Of those that change the behaviour:

| Measure | C, 463 faults | SystemVerilog, 306 faults |
| --- | ---: | ---: |
| Found by the proof | 445 (96%) | 306 (100%) |
| Found only by the tests derived from the model | 18 | — |
| Found by nobody | 0 | 0 |
| Found by the proof before the contracts said what events do | 90 (19%) | 28 (9%) |

## Tokens

Bytes / 4, as in the SWE-bench measure below. The C and the SystemVerilog
include the contracts and assertions that their proofs check.

| Model | Model | Generated |
| --- | ---: | ---: |
| shop (`model/domain/shop.tuml`) | 268 | 11,314 (`local`), 12,612 (`cloud`) |
| pump (`model/domain/pump.tuml`) | 800 | 13,860 (C and `no_std` Rust), 10,651 (SystemVerilog), 9,089 (WebAssembly) |
| qed's metamodels (`model/self/`) | 9,742 | 41,711 (Rust and Lean) |

An LLM working through qed reads and writes the model column: a patch is
a few lines. An agent working on the code reads and writes the other.

For agents working on existing code, [the deterministic
ceiling](swe-ceiling.md) on SWE-bench Verified (404 held-out tasks):

| Measure | Result |
| --- | --- |
| A file of the fix ranked first / in the top 5 / in the top 10 | 49% / 78% / 86% |
| Context: the whole files the fix touches / their outline / the concepts it changes (median tokens) | 8,518 / 1,132 / 589 |
| Tests that must flip, reached by the impact of the fix / share of all tests selected (median) | 78% / 8% |

Multi-SWE-bench (Rust, C, C++, Go, Java, TypeScript, JavaScript) is in the
same page.

## Resources of the generated code

[Resources](resources.md), per embedded model:

| Model | Least bits | Least bytes | C state (Cortex-M4) | Rust state | Flip-flops | C `.text` M4 | Rust `.text` M4 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| pump | 46 | 9 | 10 | 10 | 49 | 984 | 992 |
| sampler | 120 | 25 | 26 | 26 | 113 | 842 | 846 |
| probe | 111 | 20 | 20 | 22 | — | 778 | 614 |

The circuit holds the fewest bits plus 3 (the status of the last event).
The pump's WebAssembly component is about 16 KB and imports nothing.

## Translation of open-source code

[Translation](translate.md): 357 open-source files (Python and C) with a
state-machine idiom, chosen before qed ran on them; development split
(92 files) for tuning, held-out split (265) reported as measured.

| Held-out split | First round | Second round |
| --- | ---: | ---: |
| Python files that lift and pass the gate | 1 of 154 | 10 of 154 |
| … accepted: source, generated C and generated Rust agree on every derived test | 1 | 3 |
| … could not be imported in the sandbox (a module not installed, or a sibling module not fetched) | 0 | 7 |
| C files that lift | 0 of 111 | 0 of 111 |

Most real files mix the state machine with code the lifter does not read
yet (calls to methods of `self`, local variables, loops, `None`); the
refusal of each file lists every reason.

## Hardware: what the language can express

[VerilogEval v2 census](verilog-eval.md), 156 spec-to-RTL problems:
12 (8%) need nothing beyond today's hardware language; 58 (37%) with
combinational outputs; 96 (62%) with bit vectors as well.

## Change loop

[Recorded sessions](plan.md) replayed through `qed change`: 3 of 3 tasks
passed, deterministically, at no cost. Runs with an LLM against direct
generation, agentic coding and spec-driven workflows are planned.
