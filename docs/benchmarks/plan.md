# Benchmarks (plan)

Goal: measure how efficiently an LLM produces correct artifacts with qed,
compared with other ways of working, using published metrics where possible.

## Approaches compared

1. **Direct generation.** The LLM writes the final code from the same requirements.
2. **Agentic coding.** An LLM agent edits a code repository, with tests and
   compiler feedback.
3. **Spec-driven workflows.** Prose specifications followed by agent implementation.
4. **Other model-driven tools with an LLM.** A comparable DSL or model plus generator.
5. **qed**, in several variants:
   - with and without grammar-constrained decoding
   - with and without vocabulary-aware grammars
   - all diagnostics at once versus first error only

## Tasks

A versioned suite of requirement sets, each with hidden acceptance tests on the
generated artifact:
- software: shop, booking, inventory
- later, per domain pack: a Verilog counter or FIFO with formal properties, a
  SysML v2 subsystem, a PCB netlist

Change tasks (add a state, a rule, an entity) measure maintenance, not only first
generation.

## Metrics

| Metric | Why |
| --- | --- |
| Functional correctness (pass@1, pass@k on hidden tests) | Does it work |
| Syntax-error rate before checking | Value of the grammar |
| Round trips until accepted | Value of complete diagnostics |
| Input and output tokens, and cost | Efficiency; model tokens versus generated-code tokens |
| Wall-clock time | Practicality |
| Run-to-run determinism of artifacts | Trust |
| Size of the diff per change request | Reviewability |

## Public benchmarks (step 19)

Self-built suites risk fitting qed to its own tests. qed is therefore also measured on
well-known public benchmarks, in the role it can honestly claim in each:

| Benchmark | qed's role | What is compared |
| --- | --- | --- |
| SWE-bench Verified; Multi-SWE-bench (C, Rust, Java); a contamination-resistant variant (SWE-bench Pro, SWE-rebench) | the medium between an agent and the codebase: concept map, localisation, impact, tests to run | the same agent and LLM with and without qed's tools: resolve rate, tokens and cost per task |
| Multi-SWE-bench (C, C++, Rust, Java, Go, TypeScript, JavaScript); SWE-bench Multilingual; SWE-PolyBench | the medium, with a structure lifter per language (C and Rust first) | as above, per language |
| Localisation benchmarks (Loc-Bench) | the ranking alone | file and function recall at k against published localisers |
| Defects4J | deterministic repair templates | bugs fixed with no LLM, against template-based repair (PAR, TBar) |
| VerilogEval, RTLLM, CVDP | the generator: the LLM writes a small model, the gate checks it, the Verilog cartridge writes the RTL | RTL written directly by the same LLM: pass rate, repair rounds, tokens, area |

### The deterministic ceiling, before any LLM run

SWE-bench publishes, for every task, the issue text, the gold patch and the tests that must flip
(FAIL_TO_PASS) or keep passing (PASS_TO_PASS). That allows measuring, with no LLM and on public
data, what qed's deterministic tools would contribute:

1. **Localisation.** Rank the concepts of the lifted repository against the issue text with
   deterministic retrieval; report the share of tasks whose gold-patch files are in the top 1,
   5 and 10.
2. **Impact and test selection.** From the concepts the gold patch touches, compute the impact
   set over the concept graph; report recall of FAIL_TO_PASS and PASS_TO_PASS tests and the
   size of the selected set against the whole suite.
3. **Context size.** Tokens of qed's context for the task (concept map at the structure level,
   full text of the touched concepts) against the tokens of the files the gold patch touches,
   and of the whole repository.
4. **Fixability.** The share of gold patches that a fixed set of deterministic repair templates
   can express (later, with the templates).

Protocol against overfitting: rules and weights are tuned on a development split only, frozen
and versioned, then reported once on the held-out split, failures included. Each release
reports the same numbers, so the deterministic share is tracked over time. Repositories are
checked out on `aec` or in GitHub Actions, never on a laptop.

## Protocol

- Fixed model versions and fixed prompts, kept in the repository.
- Repeated runs with confidence intervals.
- Raw results published.
- Runs on GitHub Actions or the shared VM (`aec`), never on a laptop.

## Harness

`qed-bench` (`crates/bench`) runs a suite of change tasks
([`bench/suite.toml`](../../bench/suite.toml)) through `qed change`:

```sh
cargo build -p qedra -p qedra-bench
target/debug/qed-bench run bench/suite.toml --source replay --out results.json
target/debug/qed-bench run bench/suite.toml --source "command:my-llm-client" --runs 10 --out results.json
target/debug/qed-bench report results.json
```

Each task has hidden acceptance checks on the resulting model: the elements
and events it must have, the profiles it must generate (twice, to identical
files), or that the gate must refuse it. Per run, the harness records the
rounds, invalid rounds (grammar), gate rejections, rules broken, tokens, the
size of the accepted patch and of the model diff, the checks and
determinism; the report gives the pass rate with its 95% Wilson interval.

The `replay` source replays the recorded patches of `model/sessions/`: it
measures the harness and the gate, not a model, costs nothing, and its
results ([`results/replay.json`](results/replay.json)) are reproduced
byte for byte in CI. LLM runs use a `command:` source on the `bench`
workflow (run by hand: it spends API credit) or on `aec`.

| Suite | Source | Runs | Passed (95% CI) | Accepted | Mean rounds (accepted) | Invalid rounds | Gate rejections | Tokens in / out | Mean diff lines | Deterministic |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| changes-v1 | replay | 3 | 3/3 (44–100%) | 2/3 | 2.50 | 29% | 43% | 0 / 0 | 5.0 | 3/3 |

`qed-bench phrases` measures how qed answers phrases people write that the
language refuses (step 37e): each case of
[`bench/phrases/cases.toml`](../../bench/phrases/cases.toml) writes one
line of a model differently, and qed's rewrite, applied, must give back the
model's IR. It needs no LLM and reads only qed's own lexicon, so its
results ([`results/phrases.json`](results/phrases.json)) are the same
everywhere:

| Cases | Rewrite, same meaning | Rewrite, other meaning | Hint only | Nothing |
| --- | --- | --- | --- | --- |
| 25 | 22 | 0 | 0 | 3 |

Still to do: the other approaches (direct generation, agentic coding,
spec-driven) need their own runners and LLM runs; more tasks per domain.
Decided by the maintainer on 2026-12-31: the LLM runs wait until self-hosting
([step 56](../roadmap/56-self-hosting.md)) is complete and Alf, SysML, fUML,
IFML and OCL are fully integrated.

For qed, one run is one `qed change` session: its transcript
(`--transcript`) already records rounds, outcomes, the rules broken and the
tokens of each round (including cache reads), so the per-run metrics come from
transcripts without timing noise. Other LLM providers join through
`--command`.
