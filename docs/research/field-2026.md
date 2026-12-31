# The field at the end of 2026, and what it asks of qed

Read on 2027-01-01 to write [the plan for the years to come](../roadmap/long-term-plan.md). It adds to
[the evidence for qed's architecture](llm-model-driven-generation.md) and to
[lifting code into models](reverse-engineering.md); it does not repeat them.

How far each source was read is said in the tables: **abstract** means the abstract in the publisher's own
record, **summary** means a search result only. No source was read in full for this note, so a number given
here is the authors' own claim, not one checked against their data. Read a paper before citing it for more
than its abstract says.

## Seven findings

1. **Prose specifications do not bind the code.** Spec-driven development is the main rival of a model: a
   specification in Markdown, then an agent that writes the code. Its first measurements are in. Specifications
   are revised seldom, the code moves on without them ("spec decay"), and in 88,052 pull requests the
   specification artifacts did not reduce defects. Practitioners report more reliable agents, and more cost of
   planning and review.
2. **The open problem has a name: intent.** Whether the specification says what the person meant is now
   called the main obstacle to reliable generated code. A formalization that a checker accepts is often not
   the one that was meant: between 1 and 30 points of accepted statements were unfaithful in one study.
3. **Proofs written by LLMs depend on the automation under them.** With a specification given, LLMs prove
   82% of the tasks in Dafny, 44% in Verus and 27% in Lean in one benchmark; on aligned algorithms, 40% and
   25%. In repositories with their own definitions, provers trained on mathematics do badly.
4. **The modelling community is redefining what a model is for.** Not a blueprint drawn first, but what
   people and agents check a generated system against, recovered from the code where there is none.
5. **Research on LLMs and models is narrow and weakly measured.** Most of it generates models. Migration,
   language engineering and metamodels are marginal; 42% of the studies have no baseline and fewer than a
   quarter report cost.
6. **Trusted generators exist, in one domain each.** A verified compiler for Lustre, a verified C compiler,
   qualified commercial generators, translation validation. None of them is a framework for other domains.
7. **Agents are measured on long tasks, and the harness counts.** On long-horizon tasks, different agents
   around the same model differ by several points. A fixed interface between the model and the code is
   therefore worth measuring by itself.

## Specifications written in prose

| Source | Read | What it says | What it asks of qed |
| --- | --- | --- | --- |
| [Spec Decay in OpenSpec](https://arxiv.org/abs/2612.40537), Mehboob and Noller, 2026 | abstract | 257 repositories; scenarios linked to their tests, then followed through the history to find later code that contradicts the specification | The same measure on a qed project is zero by construction, if all code is generated. Measure it on projects with hand-written code beside the generated code (step 73) |
| [How Often and How Early Are Specifications Revised?](https://arxiv.org/abs/2612.42209), Stengg et al., 2026 | abstract | 29.7% of the specifications studied are in more than one commit; the tools differ in when a specification is revised | A model is revised with every change, since it is the only way to make one. Report the same figure for qed's own history |
| [Specification Artifacts … Do Not Reduce Defects](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.ESEM.2026.84), Hill, ESEM 2026 | summary | 88,052 pull requests in 119 repositories; the apparent benefit is explained by task difficulty | Do not claim fewer defects without a controlled comparison (step 68) |
| [Spec-Driven Development as Prescribed and as Practiced](https://arxiv.org/abs/2608.25202), Agarwal et al., 2026 | abstract | Interviews with 21 practitioners and a corpus of 470,795 specification files (SpecMine); specifications mix intent with implementation detail and are used selectively, mostly for new features | Read such files into requirements and a model (step 72); the corpus is material for it |
| [The EPIC Framework](https://arxiv.org/abs/2610.07534), Claudino et al., 2026 | abstract | 114 repositories scored against ISO/IEC/IEEE 29148; 40 practices in 10 dimensions of quality of a specification | Each practice that can be checked becomes a rule on requirements (step 78) |
| [Specification Before Generation](https://arxiv.org/abs/2609.23270), Dhuri, 2026 | abstract | Five models, 50 backend tasks on money, time, retries and access; a specification in the prompt cut the violations of the rules it names from 148 to 23; some checkers could be silenced by a word | These are the defect classes qed's kinds of values, units and rules exist for. Use the tasks as a public comparison (step 68) |

## Intent, and whether a formalization is the one meant

| Source | Read | What it says | What it asks of qed |
| --- | --- | --- | --- |
| [Intent Formalization: A Grand Challenge](https://arxiv.org/abs/2603.17150), Lahiri, 2026 | abstract | The gap between what is meant and what a program does decides whether generated code can be relied on; a spectrum from tests to full specifications to domain-specific languages from which correct code is generated; validating the specification is the open problem | qed is at the far end of that spectrum. Its weak point is the same: the model may not say what was meant (step 78) |
| [Beyond Compilation](https://arxiv.org/abs/2606.31002), Zhang et al., 2026 | abstract | Eight systems, 227 statements: the gap between "compiles" and "faithful" is 1.3 to 29.5 points; an agent compiled 87.2% and 57.7% were accepted | Passing the gate says nothing about intent. Report both figures in every benchmark |
| [Interactive Code Generation via Test-Driven User-Intent Formalization](https://arxiv.org/abs/2208.05950), Lahiri et al., 2022 | summary | Asking the person about one distinguishing test raised pass@1 from 48% to 70% | Ask the person the question that tells two readings of a request apart (step 78b) |

## Verified code written by LLMs

| Source | Read | What it says | What it asks of qed |
| --- | --- | --- | --- |
| [A benchmark for vericoding](https://arxiv.org/abs/2509.22908), Bursuc et al., 2025 | abstract | 12,504 specifications; 82% in Dafny, 44% in Verus, 27% in Lean with off-the-shelf models; a description in words does not help | In qed nobody proves anything when a model changes: the proofs are per rule and per generator. Keep it so for everything a decision procedure can do (step 81) |
| [AlgoVeri](https://arxiv.org/abs/2602.09464), Zhao et al., 2026 | abstract | 77 algorithms with the same contracts in three systems: 40.3% in Dafny, 24.7% in Verus, lower in Lean | Where a model needs a proof of its own (an operation with a contract), offer more than one prover behind one port (step 81c) |
| [VERINA](https://arxiv.org/abs/2505.23135), Ye et al., 2025 | abstract | 189 tasks in Lean: code, specification and proof, each measured alone and together | The same split for qed's benchmark: model, rules, proof obligations |
| [VeriSoftBench](https://arxiv.org/abs/2602.18307), Xin et al., 2026 | abstract | 500 obligations from 23 Lean repositories; success falls as the proof depends on more of the repository | qed's obligations are per element and depend on little. Offer qed's own proofs as tasks |
| [Goedel-Code-Prover](https://arxiv.org/abs/2603.19329), Li et al., 2026 | abstract | Verification goals decomposed into simpler ones before tactics are tried | Decomposition is what the `report` combinator already does for the gate |

## Models in the time of LLMs

| Source | Read | What it says | What it asks of qed |
| --- | --- | --- | --- |
| [Lost in Code Generation](https://arxiv.org/abs/2511.02475), Cito and Bork, 2025 | abstract | Models recovered from generated systems restore understanding and guide evolution; an agentic loop (checking and repair) and a human reflective loop (assumptions shown for inspection) | Both loops exist in qed for systems born in it. The recovered model is steps 72 and 73 |
| [Vibe-driven model-based engineering](https://arxiv.org/abs/2604.10645), Cabot, 2026 | abstract | Model-driven and LLM-driven development combined; models are getting too complex to write by hand, and new systems have intelligent components | Components that are learned, with contracts on their data and their results (step 77e) |
| [Is there a future for models in the LLM era?](https://arxiv.org/abs/2609.35281), Calamo et al., 2026 | abstract | Agents refactor the Java that rule-based generators produce from UML | In qed an improvement of generated code is a change of the generator, checked on every model (step 74) |
| [Model-based Maintenance and Evolution with GenAI](https://arxiv.org/abs/2407.07269), Marchezan et al., 2024 | abstract | Models are little used in maintenance for lack of tools and of visible benefit | The benefit has to be measured on changes, not on first versions (step 68c) |
| [LLMs in MDE: a systematic mapping study](https://research.chalmers.se/en/publication/553204), Zhang et al., 2026 | summary | 86 studies; most generate models; 42% without a baseline; cost reported in fewer than a quarter | Every qed result has a baseline and a cost |
| [Co-evolution of definitions and instances of textual DSLs](https://arxiv.org/abs/2602.11904), Zhang et al., 2026 | abstract | LLMs migrate instances well when few lines change (94% and more) and worse with size | Migration of models when qed's own language changes is deterministic and proved to keep meaning (step 66d) |

## Trusted generators, testing, workbenches, standards

| Source | Read | What it says | What it asks of qed |
| --- | --- | --- | --- |
| [A Formally Verified Compiler for Lustre](https://hal.science/hal-01512286), Bourke et al., PLDI 2017, and its 2023 extension to state machines | summary | A compiler from a dataflow language to C proved in Coq on top of CompCert | The reference for a verified generator. qed validates each run today; a proved generator is step 82 |
| [Eywa: Automating Model-Based Testing using LLMs](https://arxiv.org/abs/2312.06875), Mondal et al., NSDI 2026 | abstract | Models of protocols written by an LLM, tests by symbolic execution, 32 bugs found in DNS, BGP and SMTP implementations by differential testing | A model is worth having for the tests alone. Test systems qed did not generate (step 73d) |
| [Designing FSM Specifications from Requirements](https://arxiv.org/abs/2603.29140), Nguena Timo et al., 2026 | abstract | State machines from requirements, repaired with mutation and generated tests under an expert's eye | Mutants of a model as questions to the person (step 78b) |
| [MPS 2026.1](https://www.jetbrains.com/mps/whatsnew/2026-1/), JetBrains, 2026 | summary | A projectional workbench opened to agents through the Model Context Protocol | Workbenches are competitors for the agent's attention too. qed's server is `qed mcp`; keep it complete |
| [Langium AI](https://typefox.io/blog/langium-ai-the-fusion-of-dsls-and-llms/), TypeFox, 2025 | summary | Grammars for constrained output derived from the grammar of a language | The same as qed's exported grammars; a domain's own sentences need them too (step 75) |
| [SysML v2, KerML and the Systems Modeling API adopted](https://www.omg.org/news/releases/pr2025/07-21-25.htm), OMG, 2025 | summary | A textual notation and a standard API for model repositories; vendors implement the API | Read and write the textual notation and speak the API (steps 67 and 85) |
| [SWE-Bench Pro](https://arxiv.org/abs/2509.16941), Deng et al., 2025 | abstract | 1,865 long tasks in 41 repositories, some held out or private | A public measure of agents on existing code, with and without qed's tools (step 68d) |
| [Bidirectionalization For The Common People](https://arxiv.org/abs/2502.18954), Dončević et al., 2025 | abstract | Lenses as a library in a general language, with a framework that tests their laws | Lens laws as tests are what `qed lift` already runs |

## What was looked for and not found

- A controlled experiment on maintainability with and without specifications or models.
- A verified or validated generator newer than 2023 for dataflow languages.
- A current survey of tools for bidirectional transformation.
- Figures on the adoption of SysML v2, or a generator of code from it.

One search each: absence here is not evidence of absence.
