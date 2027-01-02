# Paper notes

The paper draft is [`qed.tex`](qed.tex), with bibliography
[`references.bib`](references.bib). Build it with `make` in `docs/paper`
(pdflatex + bibtex through latexmk). The PDF is not committed. It goes to arXiv
once qed has good scores on known benchmarks.

Working notes for the paper on qed. Add to them as the work goes on; record
decisions with their date and reason.

## Working title

qed: verified models as the interface between LLMs and engineering artifacts.

## Claims to support (each needs evidence)

1. LLMs produce correct artifacts more reliably and more cheaply by editing a
   compact, grammar-constrained, verified model than by writing the artifacts
   directly. Benchmarks: correctness, tokens, round trips.
2. Returning all verifier diagnostics at once, structured with fix hints,
   reduces round trips. No published ablation exists, so this is a contribution.
3. A controlled natural language keeps models readable by non-developers without
   losing determinism. A user study is needed: protocol and materials in
   `docs/study/protocol.md` (2026-12-08), not yet run.
4. Deterministic generation plus self-hosting yields reproducible artifacts and a
   trustworthy toolchain. Fixed-point evidence.
5. One mechanism (profile + Lean rules + cartridge) carries over to other
   engineering domains. Case studies.
6. Reviews are visual and synthetic: people judge a change faster and more
   accurately from sentences and one merged coloured diagram than from a text
   diff. A review study is needed (time, defects found).
7. qed is faster than the alternatives during build: parse, gate and generate
   in less time than an LLM rewriting the code, or than template frameworks.
   Wall-clock benchmarks per step.
8. The generated code uses resources well: time, CPU, RAM, disk and bandwidth
   (binary size, allocations, latency, image size), compared with code an LLM
   writes directly and with other generators.
9. QA gives stronger safety guarantees by design: what the gate proves
   (ranges, overflow, reachability, contracts) holds for every generated
   target, which tests alone do not show. Mutation and fault-seeding evidence.
10. qed lifts every edit of generated code that some model could have
    produced, checked by the lens laws (no patch for consistent code;
    regenerating gives the edited code byte for byte), and says why it
    refuses the rest. No source found lifts *behavioural* code edits (guards,
    effects, ranges) into model patches (`docs/research/reverse-engineering.md`).
    Evidence: a lifting benchmark, scripted edits per cartridge.

The user's criterion over all of these (2026-12-08): qed must be a better
engineering experience than the state of the art.

## Related work

See [the bibliography](../research/llm-model-driven-generation.md). Gaps it found
that qed can fill:
- proof-assistant gating of LLM-edited engineering models
- an all-errors versus first-error ablation
- the token ratio of a model to its generated code
- patching versus regenerating a model
- an LLM-era comprehension study of a controlled natural language

## Decision log

| Date | Decision | Why |
| --- | --- | --- |
| 2026-12-07 | Rust parses `.tuml`; Lean receives IR JSON | One grammar; Lean focuses on semantics |
| 2026-12-07 | Proofs from day one; no Mathlib | Trust; build time |
| 2026-12-07 | Self-hosting from day one (seed, then fixed point) | Trust in the toolchain; dogfooding |
| 2026-12-07 | Controlled natural language for models, NRL-inspired, one canonical spelling | Readability for non-developers; determinism |
| 2026-12-07 | No mixing of `and`/`or` without parentheses | Unambiguous for humans |
| 2026-12-07 | Externally tagged unions in the IR JSON | Matches Lean's derived instances; no custom code |
| 2026-12-07 | Cartridges as Rust crates in an explicit registry | Determinism; auditability |
| 2026-12-07 | Any engineering domain through profile packs | Product scope |
| 2026-12-07 | S1 fixed point reached: the generated IR regenerates itself byte for byte | Self-hosting evidence |
| 2026-12-07 | Name: `qed` is taken on crates.io (compile-time assertions); proposed package `qed-cli`, binary `qed`, libraries `qed-*` | Availability |
| 2026-12-07 | Gate = spec (`Prop`) + checker reporting every violation + soundness theorem, per rule family, through one `report` combinator | One lemma reduces each proof to a per-element lemma; all problems in one pass |
| 2026-12-07 | Typing as an inductive relation `HasType`; `infer` proved sound against it | The spec says what typing means instead of repeating the checker |
| 2026-12-07 | Suppress the reachability cascade while `SM.Initial` fails; soundness still proved | Root causes first (AutoVerus, FeedbackEval); fewer tokens for the LLM |
| 2026-12-07 | Messages quote the model's own sentences and words, not IR names | Same text works for non-developers and for LLM repair |
| 2026-12-07 | First self-hosted metamodel change: `Diagnostic.hint` added in `qed.tuml`, regenerated by `qed gen self` | Dogfooding evidence |
| 2026-12-07 | Patches reuse the model's declarations; `Add` merges into existing elements; `Replace` in place; `Remove` with items written as in the model | No second language to learn (LLM or person); smallest grammar |
| 2026-12-07 | Apply on the syntax tree, then resolve the whole model and run the gate; write only on success | A patch can never leave a dangling reference or a rejected model on disk |
| 2026-12-07 | Not-found errors list the existing targets | One repair round instead of a guess-and-check loop |
| 2026-12-07 | One grammar definition in Rust, exported as EBNF/GBNF/Lark; vocabulary mode restricts removal and replacement targets | Research: identifiers in scope matter more than the CFG alone (Wang et al.; Agrawal et al.) |
| 2026-12-07 | Markdown presentation is layout in the lexer (not a text pre-pass, not the generators); strict errors for markers inside words or unbalanced; free heading titles rejected | LLMs write Markdown naturally; positions stay exact; nothing can leak into names; `qed fmt` must never drop content a person wrote |
| 2026-12-07 | Gate rule `S.Identifier` | Defence in depth: IR from other tools cannot carry markup into generated names |
| 2026-12-07 | Descriptions on every element as `>` lines, verbatim Markdown, a black box for the gate and generators (comments, SQL `COMMENT`, tooltips) through escaping helpers | UML comments; being readable by people is a goal; free text must never inject code into targets |
| 2026-12-07 | `qed context --detail structure\|summary\|full` | The model (plus requirements and platform settings later) is the whole LLM context; fewer tokens when descriptions are not needed |
| 2026-12-07 | Review diffs are element by element (keyed by IR identifier), shown in the language itself, with Mermaid class/state diagrams before and after; projections are read-only and deterministic; model text is escaped for Mermaid and Markdown | People review models, not generated code; a diff in the reader's own words; a diagram must never be broken or injectable |
| 2026-12-07 | Diagnostics keep model-level element IDs from Lean; the harness adds source locations from a source map computed on the syntax tree (into the patch for patched elements), with text/JSON/Markdown formats | Lean stays independent of concrete syntax; repair needs the exact place; the Markdown form quotes the offending sentence |
| 2026-12-07 | Generated domain logic is a pure module (`model.rs`: types, rules, one method per event), separate from storage and HTTP | Reviewers read it next to the model; it is unit-testable; the same translation serves qed's own crates (self-hosting) |
| 2026-12-07 | Cartridges emit rustfmt-clean code by reproducing rustfmt's layout rules, instead of running rustfmt | Output must not depend on the installed rustfmt version (determinism); a test checks it against rustfmt |
| 2026-12-07 | Rules are checked after effects, inside the transaction that stores the change; refusals name the model element (rule id, transition id) | Diagnostics at run time point to the model, as the gate's do at design time |
| 2026-12-07 | The PSM is a self-hosted metamodel (`psm.tuml`); lowering is Rust, but its result is checked by a Lean platform gate (auth, secrets, TLS, keys, routes, replicas) | Security by design must be verified on the output, not trusted from the transformation; a profile cannot weaken it silently |
| 2026-12-07 | Objects with a state machine get event operations and no delete | A life cycle ends in a final state; deleting would bypass it |
| 2026-12-07 | qed is stricter than UML on conflicting transitions (UML 2.5.1 §14.2.3.9.3 leaves the choice open) | Generated code must not depend on an arbitrary choice |
| 2026-12-07 | Priority on safety-critical engineering (embedded, hardware, systems) over more web stacks | qed's audience; the value of a proved gate is highest where failures are dangerous |
| 2026-12-07 | Integer ranges in the language (`from 0 to 1200`, `initially 0`), proved by the gate: effects stay in range under the condition's facts; no 32-bit overflow | Fixed-width types and MISRA need bounds; proving them on the model removes a class of run-time faults before code exists |
| 2026-12-07 | Range analysis is intervals plus facts from `and`-joined comparisons with numbers; rules (relational) are not used | Simple, decidable and proved sound without Mathlib; a refusal asks the modeller to state the needed condition, which reviewers then see |
| 2026-12-07 | Embedded C: every calculation in `int32_t`, named before the cast back (MISRA 10.8), single exit, final `else`, transactional copy, ids in comments | Regular code that a MISRA checker accepts with one documented advisory deviation; traceability from requirement to code |
| 2026-12-07 | One model, two safety-critical targets: C firmware and SystemVerilog RTL from the same proved model; registers sized from ranges; rules become SVA assertions; package names qualified (Yosys lacks imports) | Shows the profile/cartridge split on very different targets; the gate's proofs justify truncation in both; assertions carry the model's properties into simulation and formal tools |
| 2026-12-07 | After hardware, favour Rust targets (WebAssembly components, `no_std`) over Python/TypeScript/Java; keep axum for microservices | The user's focus: mission-critical, resource-friendly, fast Rust; axum's tower ecosystem suits microservices |
| 2026-12-07 | Agent integration as MCP server + one instructions source (skill, AGENTS.md, GEMINI.md) + a guard hook, no RAG; qed's own repository uses it, pinned | Agents differ in plugins but share MCP and instruction files: one server and one text keep their behaviour identical. The guard turns "never edit generated code / models as text" from advice into a refused action with the right tool named. Deterministic context (`qed context`, vocabulary grammars) replaces retrieval. Dogfooding finds rough edges first; a pinned copy keeps the agent's tools working while qed itself is mid-change |
| 2026-12-07 | Editor support generated from a language metamodel (`model/self/language.tuml`): the words and their roles are computed from the grammar, checked by a Lean language gate (canonical spelling, openers capitalised, type words = IR built-in types), and printed as TextMate grammar and editor settings | Syntax colouring and editor settings cannot drift from the parser; the gate ties the surface language to the IR, so a new built-in type without a word (or a word without a type) fails CI. Quick fixes come from the parser's expected sets and the model's names, so an editor proposes only valid text and new terms |
| 2026-12-07 | Action-language evolutions: (1) bounded collections and text with stated maximum sizes, folds in Lean, proved like ranges; (2) bridges: external operations with typed contracts, bound per target to libraries (serde), every call checked against the contract; (3) library models: action-language operations proved against their contracts, read through their contracts only | Extends what models can say (iteration, aggregation, text, I/O, formats) without turning the action language into general code: every construct stays one readable sentence, bounded, with a Lean semantics and gate rules; external code enters only through contracts the gate checks at each call, and proved library code is read as contracts, keeping the context small |
| 2026-12-07 | Step 11.1 choices: `contains` only for texts (no list membership); quantifiers name their element (`there is a reading of the readings such that …`), read like a parameter, never shadowing an attribute or parameter; list effects read the state from before the event, like `set`; adding is proved never to overflow the maximum from the transition's condition (`R.ListFull`) rather than checked at run time; the new rules live in their own gate module (`Lists`), sum bounds are count × element bounds | Membership on lists made verb agreement and ambiguity awkward in the CNL; naming the element keeps every quantifier one readable sentence and reuses the parameter machinery for typing and bounds; proving room for `add` keeps fixed-size targets free of run-time overflow handling, the same discipline as ranges |
| 2026-12-08 | Step 11.2 choices: lists are stored without a heap on fixed-size targets (C: array + count, helpers as static functions, one bounded loop each, deduplicated by text; no_std: a generated `List<T, N>` with only the operations used, equality on the live values); services store them as SQL arrays with `cardinality` checks and validate sizes, element ranges and text lengths with the rules; `R.ListFull` counts every `add` of one transition; a list without a maximum is a separate target construct, so a target can accept bounded lists and still refuse unbounded ones | Keeps the step-11.1 proof meaningful on every target: the gate proves room, the C code still checks it once (defence in depth, MISRA-friendly); generating only used operations keeps the generated crates clippy-pedantic clean without `allow`s; a construct per kind of list keeps target models declarative instead of hard-coding the rule in cartridges |
| 2026-12-08 | Step 11b choices: an operation is declared with its contract only (`Operation median with values (list of at most 5 integer from 0 to 4095) gives integer from 0 to 4095 or refuses.`); parameter ranges are preconditions, the result range the postcondition; calls are effects (`set the X to the result of NAME with (...) [or refuse]`), never values, so the expression language and its proofs are unchanged; values cross the boundary as 32-bit integers; C binds by the linker (one declared function per operation), no_std Rust by a `Library` trait passed to the event; generated code checks each result against the contract and turns a refusal into the event's refusal; targets that cannot bind yet (SystemVerilog, WIT, services) refuse the model with a reason | The gate proves the model's side (`B.Pre`, `B.Post` for every implementation meeting the contract, proved in Lean), and the run-time check covers the unproved library, so a faulty library cannot break a proved invariant: it is reported as a broken rule and the object is unchanged; keeping calls out of expressions avoids effects inside conditions, which fUML/Alf also keep apart |
| 2026-12-08 | Step 11c choices: a library operation's body is a list of guarded cases (`- VALUE if CONDITION`, `- VALUE otherwise`), a decision table rather than statements; `L.Meets` proves each case's value within the contract by interval bounds narrowed by its own condition and by the negation of the earlier ones (new `refineFalse`, proved sound); `body_meets` is partial correctness (whenever the body decides, it meets the contract), with coverage (`L.Cover`, last case `otherwise`) checked syntactically; bodies see only single-value parameters; generated code calls library operations without run-time checks; LLM context shows only contracts below the full level | Cases keep bodies readable to non-developers and give the prover the path condition of each value for free; negated guards were needed for the most natural tables (clamps, limits), which plain guard narrowing cannot prove; proving totality of evaluation for well-typed expressions is left for later and recorded as such rather than claimed; reading contracts only keeps the context small, which is the point of a library |
| 2026-12-07 | Completion sets from the parser's own probes at the furthest token (as parser combinators report "expected"), not from a separate grammar walk; recovery at column-1 declaration starts | Exact by construction for a non-backtracking parser, one source of truth; the same sets can enrich LLM repair feedback |
| 2026-12-07 | Tools for agents: MCP server + one instructions source (skill, AGENTS.md, GEMINI.md) + plugin/extension packaging with hooks; no RAG | MCP is the interface all agents share; hooks make the patch-only rule enforceable; retrieval would make the context nondeterministic, while models are small and can be sliced deterministically |
| 2026-12-07 | Formal proofs of the generated RTL: invariants (ranges, rules, encodings) by k-induction, lossless casts asserted where each value is computed, covers per transition; yosys-smtbmc directly rather than SymbiYosys, plus a mutation self-test | The gate's proofs about the model are re-proved on the design; the cast checks catch wraps that the transactional rollback would hide from register invariants; no extra tool beyond Yosys and a solver; the mutation guards against vacuous proofs |
| 2026-12-07 | The pump's invariants are 1-inductive | The design keeps them by construction (transactional update), so induction needs no strengthening; a benchmark idea: proof time and inductiveness across models |
| 2026-12-07 | Step 9, the change loop: every round re-applies a whole patch to the unchanged model (not cumulative edits); feedback is the gate's Markdown report with all errors; transcripts without times; recorded sessions replayed through two sources | A source cannot drift the model through partial edits; one round per repair; sessions are golden tests and benchmark inputs |
| 2026-12-07 | Claude source: system prompt = instructions + vocabulary grammar (cached), first user turn = model + change, later turns append the reply unchanged and the feedback | Append-only history keeps the prompt cache and the thinking blocks valid; the repair cost is mostly cache reads, which the benchmark can measure per round |
| 2026-12-07 | The pump bolus session needs 4 rounds; round 3 is refused because the range analysis does not use relational guards | A realistic cost of keeping the gate simple and sound; benchmark: how often LLMs hit it, and whether a hint naming constant bounds removes the round |
| 2026-12-07 | 8e, second increment: the bounded view as a generated metamodel (data) with hand-written logic, as AndroMDA split metafacades; refusals stated in target models; `T.Refuses` makes `choose_total` cover every stored integer. Generating the new metamodel revealed a latent bug in the `self` cartridge (Lean keywords `class`, `attribute` unescaped), fixed with a Lean target model whose reserved words were found by compiling each candidate | Self-hosting finds its own bugs; target models now cover qed's own generator |
| 2026-12-07 | 8e, first increment: target conventions as CNL target models checked by a Lean gate; type choice proved sound and total for 32-bit ranges; cartridges read them, outputs byte-identical. The gate caught a design error at once (WIT type names are also keywords: uniqueness had to be per namespace) | Mapping data proved once for all models instead of trusted per cartridge; regression test is output identity |
| 2026-12-07 | Next (8e): scaffold cartridges from metamodels, as AndroMDA did: metafacades become the bounded view modelled in `.tuml`; namespace properties and mapping files become CNL target models; templates are not adopted (printing stays in Rust) | Proofs of mapping rules once for all models (type holds range, names injective), readable target conventions for safety reviewers, new targets (Ada/SPARK, VHDL) mostly as data; template languages drift into unverified code |
| 2026-12-07 | One `no_std` Rust core for microcontrollers and WebAssembly; the component wrapper is `no_std` too, so it imports nothing (`std` pulled in WASI CLI, I/O and clock imports) | Capability safety by construction: a host grants nothing; one proved core, several deployments; 16 KB instead of 56 KB |
| 2026-12-07 | Cartridges refuse what they cannot generate safely (unranged integers, missing initial values, decimals on embedded) with the element at fault | Better a diagnostic at generation than undefined behaviour on the target |
| 2026-12-08 | Order after step 11: one-pass report and deterministic fixes (13) before visual review (12), then impact and risk (14), interactive views (15), measured comparison (16); release after 12 and 13 | 13 yields the first measured result without an LLM budget (fault injection); the user wants releases with many features |
| 2026-12-08 | Review shows the patch's own operations as prose first, then one merged coloured diagram (three colours); risk as named hazards with counts, never a coloured risk matrix or single score; impact by typed rules, not graph distance | Störrle 2013 (prose beats diff trees), Ohst 2003 (merged diagram), Cox 2008 and Stamatis (matrices and RPNs mislead), Lehnert 2013 (typed rules: precision and recall above 80%; distance: under 20%) |
| 2026-12-08 | Fixes carry rustc-style applicability; only the single plausible fix is applied without asking, and the source is told what was corrected | Unknown names are 43–51% of build errors, about three quarters of them typos (Seo 2014, DeepDelta); applying only unambiguous fixes keeps the change deterministic and reviewable |
| 2026-12-08 | Concrete hints for range rules computed in Rust from the model, after the Lean verdict; not applied automatically | The exact condition saves a repair round; a guard changes behaviour, so a person or the LLM decides |
| 2026-12-08 | Renames and moves found from the change set (same line but for the name, or same line in another owner), followers folded | Patches only add, replace and remove; reviewers read one rename, not a removal, an addition and N edits |
| 2026-12-08 | Step 18, from code to model, before proving the generated code and the LLM benchmark: models recovered from existing projects, edits of generated code lifted into patches. Deterministic tools discover and check; the LLM only proposes patches (abstraction, names) and is a fallback in lifting; a lift is accepted only under the lens laws and the gate; recovered elements carry their evidence and are checked against the code on a ladder | Adoption needs a way in from existing code, and agents and developers edit code anyway. Literature: LLM extraction good but verifier acceptance overstates fidelity (42.3%, VerusEval); LLM regeneration kept 23% of behaviour (AgentModernize); round-trip tools never lift method bodies |
| 2026-12-08 | The gate uses its own JSON module (core library only), with codecs generated by the `self` cartridge | `Lean.Data.Json` imports much of the Lean library: 124 MB, ~70 ms start per call; now 6 MB, `qed check` 3–10× faster |
| 2026-12-08 | Reverse engineering is deterministic: no LLM on the default path, an LLM only as an optional, explicit extra for opaque zones | People and LLMs are the expensive resources; a deterministic lift is reproducible, fast and checkable by lens laws |
| 2026-12-08 | Precision per concept (structure, contract, behaviour, executable); libraries stay abstract; a model is an assembly of loosely coupled concepts | A large codebase and a small self-contained component need different depths; the model must never become a burden |
| 2026-12-08 | Ports instead of the generation gap: separation by files, composition through typed interfaces checked against the model's contracts, a boundary that moves per concept | AndroMDA's subclassing is coherent but needs inheritance (absent in C, Rust, SV), checks signatures only and never moves |
| 2026-12-08 | Concurrent model and code evolution as a three-way merge of patches on element identities; disjoint footprints commute | The foundation for people and agents, or several agents, working at once (patch theory: Darcs, Pijul, Mimram and Di Giusto) |
| 2026-12-08 | Two action languages: the model action language (what the system does) and the metamodel action language (patches and queries over the model), sharing one expression sublanguage | Self-hosting makes the second the first applied one level up |
| 2026-12-08 | Public benchmarks in qed's honest role (agent medium on SWE-bench, generator on VerilogEval), after measuring the deterministic ceiling offline with a frozen protocol | Self-built benchmarks risk overfitting; LLM runs cost money; the deterministic share is worth reporting on its own |
| 2026-12-09 | A module is a model file: `Model Orders, version 1, uses Catalog and the library Stripe.`; elements known only in code are `A Basket is defined in code.` and `Operation place order is defined in code.`; a patch adding a class or operation of the same id makes them precise | The user chose it ("option 1"); an assembly of loosely coupled models mirrors the code's modules, keeps each model small enough to read, and lets precision grow element by element without renaming what refers to it |
| 2026-12-09 | Ports are bridges: an operation defined in code is made a port by a patch giving it a contract; no subclassing of generated code | The contract mechanism (step 11b) already separates generated from hand-written code by files and checks results at run time; AndroMDA's generation gap needed inheritance, a port needs only the interface |
| 2026-12-09 | Rust and C lifted by token scans, not compilers: Cargo targets from `Cargo.toml`; C names resolved in one global namespace, a `.c` definition before a header declaration; tests of a crate without a library, or using `cargo_bin`, depend on the binary's `main`; `Type::f` also depends on `Type` | Fast and dependency-free like the Python scan; the binary rule is the only sound static answer when tests run a process; rules chosen from what Rust and Cargo mean, then checked on the development fifth |
| 2026-12-09 | C++ lifted by the same token scan; a header declaration and its definition joined by qualified name; unbalanced `#if` branches read as alternatives (the last); tests named by a program run (scripts, test executables) counted apart, reached when the change reaches a `main`, reported per depth | Keeps the lift compiler-free and fast; joining by qualified name is what the linker does; reporting program tests apart keeps a coarse rule from inflating the test-level recall |
| 2026-12-09 | Coherence warnings are findings, not doubts: each (`R.Never`, `SM.Never`, `SM.Stuck`, `SM.Progress`) has a theorem that what it reports is true; only `R.InitialRule` refuses (a new object breaking a rule is never meant) | The user asked to invest in model-level validation without noise; a warning a person learns to ignore is worse than none, and the converse of `SM.Exclusive` (sound when silent) is sound when it speaks. Experiment: seed such defects in models and count how many reach generated code or tests otherwise |
| 2026-12-09 | Go, Java and TypeScript lifted by the same token scan; Go packages and Java packages are modules shared by their files (imports kept per concept), TypeScript files are modules (imports kept on the module); JavaScript tests named by their titles | Each language's unit of naming decides where imports live: keeping them per concept in a per-file module made one committed Babel bundle cost 13 GB; the title is the only name runners give a JavaScript test |
| 2026-12-10 | Edits of generated code are lifted by search over model changes, checked by regeneration, not by an inverse printer per cartridge | Inverse printers would double the generator code and drift from it. The forward printers are the specification of the lens, so a candidate model is kept only if regeneration reproduces every edited region; PutGet then holds by construction and GetPut trivially. Candidates are local (numbers, one off, names in the model's spelling, comparison words, description phrases) and ranked by the words the code line shares with the model line; partial edits are accepted, and their propagation to code from the same elements is reported. Edits outside that space are refused with their element, and the result is still gated. Laws tested on every model and profile (204 edits) |
| 2026-12-10 | The C cartridge writes ACSL contracts and Frama-C WP proves them on the generated C, as a second, independent proof beside the Lean gate | Translation validation of the generator. The proof is done on the artefact that ships, by a tool qualified in practice for DO-178C and ISO 26262 work, and it adds run-time-error freedom on the actual C types. A class predicate is complete only when every rule is plain arithmetic, so `never RULE_BROKEN` is claimed only then. Found while writing it: an ACSL quantifier without parentheses swallowed the later conjuncts, a specification bug the prover exposed. Also, WP proves a loosened guard (`delivered <= 4990`) safe because the class rule already implies the guard, while the Lean gate, which checks effects against ranges without the rules, rejects it. The gate is stricter than needed there; an experiment can measure how often rules make guards redundant |
| 2026-12-10 | Conformance by back-to-back testing against an interpreter of the model, with tests derived from the model only: boundary values of parameters and of the model's constants, breadth-first search, branch-distance search toward unfired transitions (Korel 1990; McMinn 2004), seeded random walks; integrator functions become test inputs | The model is the oracle, so no expected output is written by hand. Breadth-first search alone fired 12 of 14 pump transitions: the out-of-service transition needs nine alarms (28 events). Branch distance on the guard reached it at once, and its counterexample is the shortest known. Measured with condition mutants (`<` to `<=`) of the generated C: pump 8/8, sampler 2/2, probe 9/11 killed, the two survivors provably equivalent. Experiment: compare the kill rate with a test suite written by hand (`tests/c/*_test.c`) and with random testing alone |
| 2026-12-10 | Before any LLM run on VerilogEval, a census of what qed's hardware language can express, from Yosys netlists of the references (cells and whole-word wiring), not from the prompts | Separates the language's reach from the LLM's skill: today 12/156 (8%) are in reach, so a pass-rate comparison now would measure the language, not the approach. Combinational outputs (+46) and bit vectors (+68) are the constructs that matter; asynchronous resets add 16. The census is the experiment design: rerun it after each language step and report pass rates only within reach |
| 2026-12-10 | Two ranking rules, tuned on the development split of all eight languages at once and kept only if no language lost a task at any k: capitalised stems named in the text, and half weight for examples/docs/benchmarks/scripts | Held out: TypeScript top 5 from 46% to 63%, Java from 71% to 77%, others equal or better. A lower-case stem variant was better on TypeScript but cost C, Go and Rust a task each, so the cross-language no-loss criterion rejected it: a guard against fitting one benchmark. Also found: Yosys 0.33's `fsm_extract` finds no FSM in the 36 VerilogEval references that have one (one-bit states, asynchronous resets), so RTL behaviour recovery needs its own analysis or black-box learning |
| 2026-12-10 | Automata learning (18d) deferred to foreign code; not built for code generated from a model | For generated or edited code, the model gives the full mapper and the interpreter observes every value, so back-to-back testing (`qed conform`) already decides conformance and returns the shortest counterexample. A Mealy machine learned over the model's abstract alphabet would observe less (outcomes only), and would only bound what `conform` checks exactly. Learning pays off where no model exists. That needs a mapper from the code's interface (the idiom catalogue), and on RTL Yosys's `fsm_extract` provided none (0 of 36 VerilogEval FSM references). Next experiment: L# over a netlist simulator for the VerilogEval FSMs, with the recovered machine checked against the reference by the testbench |
| 2026-12-11 | Translation between languages goes through the model: lift, gate, generate, with `conform` on the source and on the target; per-language facts (typing, absence, integer overflow, errors, idioms, emulations) are data in language models, not code paths | The user asked for trusted translation that stays generic. Trust comes from the same model-derived tests agreeing on source, model and target, not from the translator. Lifting makes the implicit explicit: what the source leaves open (ranges, initial values, outcomes) is proposed from evidence and marked as an assumption, then checked; a gate refusal on a lifted model is a finding about the source (an unguarded C counter wraps). Choices (the user's three kinds) land by level: splitting a reused variable by live range is a domain fact, so it goes into the model as named attributes; idioms (a native construct or library call for several lines) and emulations (a missing feature written out) are platform facts in the target's language model, chosen deterministically by the generator, so the PIM stays apart from the PSM. Experiment: on open-source state-machine code, the share lifted, the assumptions per element, and source and target kill rates under the same mutants |
| 2026-12-11 | Invest in model transformations and validation before translation: every step between metamodels becomes a validated model transformation; a procedure metamodel (fUML action level) is written once from the bounded view and printed by the C, Rust and SystemVerilog cartridges; idioms and emulations are rewrites between procedures | The user asked for it, for cartridges and for a sounder structure. The three fixed-size cartridges (4,600 lines) each re-derive the meaning of an event in the same order (ranges, state, first guard, new values, room, calls, rules, commit); a change of meaning is made three times and can drift from the interpreter and the Lean semantics. Validation by meaning, back to back with `qed-sim` on every model, is translation validation one level before the code; byte-identical generated output is the refactoring's regression check. Translation then is the same chain run backwards from a lifter into procedures |
| 2026-12-11 | Model transformations are written in qed: a controlled natural language over metamodels (mappings `Make a C from a D:`, derived attributes, lookups by id, comprehensions, `there is a C within ...`), parsed deterministically and interpreted by Rust guided by the metamodels; the first, from the bounded view to procedures, ships, with the hand-written Rust kept as a test oracle | The user asked that qed be mostly written in qed, with a pseudo-natural action language parsed and interpreted without ambiguity. This is the metamodel action language (2026-12-08) made real for transformations. Generic metamodel operations (navigation that flattens over lists, containment closure as in EMF's `eAllContents`, lookup by id) keep the language small. Found while writing it: a class name can be defined by two source metamodels (`Range` in Bounded and Qed), so a mapping's source may be qualified (`a Range of Qed`); Lean derives no `DecidableEq` for nested inductives, so the `self` cartridge now omits it there; every parameter of the domain models has a range, so two mutants of the `read` rule survived until a fixture with unranged parameters was added (a corpus blind spot that a mutation test exposes and a passing test hides). Also found: the gate does not see `the forced is equal to true` and `... equal to false` as exclusive (`SM.Exclusive` warns) |
| 2026-12-11 | Validate the procedure transformation by an independent Lean definition plus equality, and prove that definition refines the transitions, instead of proving the qed-written transformation directly | Proving the transformation language's interpreter correct would need a semantics of the whole language in Lean, which is large; writing the one transformation a third time in Lean (about 100 lines) and requiring equality on every model gives a checked link from what qed runs to what is proved (translation validation per run, as in CompCert's validated passes). The refinement proof then is short (a few dozen lines) because both semantics share how a branch is taken and differ only in reading values, and lowering preserves meaning by induction. Limits stated: the gate compares with derived `==`, not proven lawful for the nested `Value` type; rewrites and decimals are outside the proof. Experiment: count mutants of the transformation caught by each of the five checks (oracle, `qed-sim`, gate, proof, fixture) |
| 2026-12-11 | Lift hand-written C by symbolic execution of each `case` (paths become transitions, assignments substituted so effects read the values before the event), with a binding as a self-hosted model, and accept a translation only when derived tests agree on source, model and target | Translation must be trusted without trusting the lifter; conformance on the source checks the lift, conformance on the target checks the generator. Found: the first hand-written example had a real defect (the starting function did not reset a field), refuted by the tests through the lifter's own "starts zeroed" assumption, which is the intended role of assumptions; transitions are identified by (source, target, event), so differing paths between the same states need conditional effects, a gap in the language, refused for now at the `if` where the paths part. Experiment (20e): the share of open-source switch-on-state code lifted, the assumptions per element, the defects found by conformance |
| 2026-12-11 | OCL 2.4 is qed's semantic reference and exchange format, not a second authoring language: conditions, values and transformation terms are a strict two-valued subset of OCL (no `null`, no `invalid`); `qed export --ocl` / `qed import --ocl` cover rules, ranges, guards and contracts, and import refuses the rest with the reason | The user chose it: one language for people and LLMs keeps the grammar, the gate and the review in one place, while OCL gives a standard meaning to cite and a format other tools read. Two-valued holds by construction: qed has no division and no partial operation, the gate proves ranges (so OCL's unbounded integers give the same values), optional values are tested only by `has a`/`has no` (`->notEmpty()`/`->isEmpty()`), and in transformations the cases where OCL yields `invalid` (`->first()` of an empty sequence, `any` without a match, navigation from nothing) stop the run with an error instead of producing a value; the interpreter was changed accordingly. Guards have no OCL context of their own, so a transition is exported as a postcondition of its event's operation, `(state@pre and guard@pre and not earlier rivals@pre) implies (state and attribute = effect@pre)`: the event's complete contract, which postconditions (step 23) extend |
| 2026-12-11 | Postconditions (`afterwards …`, `the X before the event`) are proved by the gate, not assumed: `Qed.Post` substitutes the effects (a weakest precondition, `wp_sound`) and proves the result with a small sound prover (linear forms with merged coefficients, intervals narrowed by the guard, literal and reflexive comparisons, the guard's conjuncts); what it cannot prove is refused (`P.Unproved`) | Safety-critical users need stated properties to be facts, and an unproved postcondition copied into ACSL or SVA would only move the failure to Frama-C or the formal check. The prover is incomplete by design but sound (no `sorry`), and the same postcondition is then re-proved of the generated code by Frama-C (C) and k-induction (SystemVerilog): three independent checks of one sentence. `afterwards` is not a reserved word (the metamodel has an attribute of that name; it is only recognised after a comma); `before` is |
| 2026-12-11 | Step 21c: branches carry their content as language-independent values (`Value`: constants, fields, earlier values, names, operators, aggregates, quantifiers), made by the procedure transformation written in qed; the transformation engine dispatches a mapping to an abstract class on the source object's kind (closest source class wins, ties are errors), as ATL rules do; services, which have no procedures yet, lower expressions with the same mapping written in Rust (the oracle), so there is one translator per language | Printers that read the model's transitions still decided which expression to print where; with values in the procedure, what an event does is decided once, checked three ways (the oracle on every model, `qed-sim` back to back with the machine on its own evaluator, ten kinds of wrong content caught), and the printers' unchanged output is the regression check. Dispatch on kinds keeps the transformation one mapping per kind, readable, instead of a condition per kind. Rewrites between procedures (21d) and queries (24) now have values to work on |
| 2026-12-11 | Queries (step 24) are model elements in the controlled language (`Query … : each Order such that …`, `the distinct X of each Order`, `each reading of the readings such that …`), with OCL's `select`/`collect`/`asOrderedSet` as their meaning; each target answers in its own idiom (SQL `WHERE` for services' finders, iterators for lists, a C function filling the caller's array under an ACSL contract) or refuses with the reason (finders on fixed-size targets, SystemVerilog) | AndroMDA put finder queries in OCL inside UML; here they are written like rules, so the gate types them with the same checker (`Q.Type` reuses `HasType`) and the review shows them as sentences. Lists are bounded, so a list query needs no allocation on `no_std` (an iterator) and in C (the caller's array of the list's capacity). The conformance tests now call every query after every step with boundary arguments; before that, the mutation test of `qed-sim` found the query's C untested (2 of 5 mutants killed, then 5 of 5). Adding query lines to the benchmark models moved the fault benchmark's samples and exposed fix gaps in old and new lines; closing them left every figure equal or better, and the gate benchmark's one new silent fault (a narrowed query parameter) now has a hazard saying what changed |
| 2026-12-11 | Step 21d starts with an emulation: target models state the rewrites they need (`Emulated: lists unrolled`); a list of at most N becomes N values and a count, and sums, quantifiers, additions, rules and queries are rewritten over the positions before printing. Hardware gains bounded lists and queries | The hardware target refused every list, so the sampler could not become a circuit. Unrolling is what SystemVerilog lacks (no loop over data of varying length in one cycle), a platform fact, so it belongs to the target model, and a rewrite between procedures lets the printer only spell counts, positions and choices. It is validated as the transformation is: `qed-sim` runs the unrolled procedures and rules back to back with the model on every model with lists, and four wrong unrollings (reading positions beyond the count, one position too few, unconditional stores, no count stored) are each caught. A position beyond the count has no value in the interpreter, so an unguarded read cannot pass by luck. The rewrite is Rust, not the transformation language, which has no positions or arithmetic yet: a limit to lift. The transformation language gained `nothing`, for attributes a transformation leaves to later rewrites. Experiment: cells and flip-flops of unrolled lists against a RAM with a sequential scan, which costs cycles instead of area |
| 2026-12-11 | Quantifiers as loops is the C target's rewrite, not a C printer habit: a `Loop` value states the fold, the list, the condition and the names the function takes (arguments first, then enclosing elements); Rust targets ask for no such rewrite | An idiom and an emulation differ by language, not by kind: iterators are Rust's own, loops in functions are C's emulation of a missing quantifier. Stating it in the target model keeps the decision in data. The captured names were the one semantic choice left in the C printer (which names a helper must receive, and in which order); moving them into the rewrite makes it testable alone, and the simulator now runs the C procedures with loops back to back with the model. Output stays byte for byte, the refactoring's check |
| 2026-12-11 | Step 23b: postconditions over changed lists. `wp_sound` had to become an implication (whatever the postcondition gives after the event, its reading before gives the same) rather than an equality: `count + 1` before the event is defined even when the list after it is unknown. The weaker statement suffices, since a postcondition only has to be true where it has a value. The fixture that showed `P.Unsupported` for a changed list now uses a quantifier, still unsupported. |
| 2026-12-11 | Step 20b: a language fact is one sentence from a fixed table (`unsigned overflow wraps`), not free text, so the gate can check facts against each other (`T.Overflow`: "cannot happen" iff unbounded storage) and tools can read them. Types gained other spellings because the lifter met `unsigned char` and `int`: the width of `int` is a platform fact, written once in the C language model ("taken as 32 bits") instead of in the lifter. Facts nobody reads yet (ownership, equality, text) were left out rather than written speculatively. |
| 2026-12-11 | Step 20c, splitting: reaching definitions alone split a flag the charger sets and clears in two phases (two ranges that never meet) into two attributes. A split must be evidence of two meanings, so ranges are joined when the values they are given share one, and booleans never split. Since joining is always sound, the heuristic affects only what the reviewer sees, never correctness; conformance on the source checks the reads either way (a wrong read is caught). |
| 2026-12-11 | Step 20c, catalogues: idioms are a fixed vocabulary in target models, like refusals and emulations, so the gate can check that one construct has one form (`T.Idiom`: iterators exclude loops and unrolling) and code reads them as data. The Rust printer had written iterators unconditionally; it now does so because the Rust model says so, and the meaning is written next to the idiom where a reviewer sees it. Profile switches to turn an idiom off were left for when a target has an emulation to fall back on. |
| 2026-12-11 | Step 20d, Python: the C lifter became a back end shared by language front ends; the Python front end lowers to the same statements. Tests of the state are decided state by state (partial evaluation) instead of recognising each Python spelling of a dispatch: one rule covers `if`/`elif`, guard clauses, `in` and `match`. Ranges are proposed from the values the code gives and compares because that is the only evidence most Python offers; the gate and conformance at and beyond the bounds make the proposal safe to be wrong. The generated Rust is now run back to back too, closing the gap left by 20a. Experiment idea: on open-source Python state machines (20e), measure how many ranges the evidence gives and how many need an added assert. |
| 2026-12-11 | Step 20e: what `qed translate` cannot read stays outside the model, listed with its reason, instead of refusing the file; an event function it cannot read is set aside and the model describes the object under its other events | Every development file was first refused for code around the state machine (other classes, helpers, `__init__` parameters), not for the machine. A partial model is honest only if it says what it leaves out and if the gate still refuses what is incomplete: when the set-aside event is the one that moves the object, `SM.Reachable` refuses the model |
| 2026-12-11 | Step 20e: `A Light has no attributes.` as a class form | State machines known by their states alone are common in real code; the language could not say so without an invented attribute |
| 2026-12-11 | Step 20e: the translation benchmark runs lift-only outside a sandbox; conformance, which executes the downloaded code, waits for a disposable runner | Running unread third-party code on a workstation or a shared VM is not acceptable, whatever the benchmark gains |
| 2026-12-12 | Step 27c: time in state machines are lowered (counter attribute, `time passes` event, first applicable delay) before the gate and the generators, never given their own semantics in Lean or in a cartridge | One lowering keeps every target and the gate in agreement, the conformance tests already cover it (441 tests on the alarm), and the application chooses its clock (interrupt, periodic task, hardware input). The cost was one new proved exclusivity pattern (`not (A or B)` against `A`), which the first-applicable form needs and which models written by hand use too |
| 2026-12-12 | Step 27e: `the largest of the readings` of an empty list is the lowest value of the elements' range (the smallest, the highest), stored in the IR as `empty` | Every expression must mean something in every state for the gate, the simulator and the generated code to agree; the end of the range is the identity of max over the range, so it never wins against a held value, needs no hidden branch in generated code, and stays within the range the gate already knows. OCL leaves max() of an empty collection undefined. The gate made the consequence visible on the first example: `largest minus smallest` is negative for an empty list |
| 2026-12-12 | Step 28 (navigation) moved ahead of the rest of step 27 by the maintainer's decision; 28a reads attributes of contained objects (`the source of the transition`), typed by the gate, unknown to its range analysis | The self-hosting work that removes hand-written code (qed's queries, structural checks generated from rules) needs it; the gate's semantics stays about one object, so navigation is typed, not evaluated, until the population semantics of 28d. A generated check keeps the hand-written message of its catalogue entry, because those messages are what makes repairs work (gate benchmark) |
| 2026-12-12 | The first checks of the Lean gate come from rules of qed's own metamodel: the self cartridge emits a decidable proposition per rule; the hand-written checker keeps the message and gets soundness from `require` | Proofs by construction (decidability, not per-rule tactics) keep the generator simple and the trust anchor small. Measured: identical gate fixtures and gate benchmark. A reference reads as an identifier (as in the generated IR), so the rules compare identifiers rather than follow references |
| 2026-12-12 | `R.InitialRule` blocked metamodel rules (`there is a state of the states …`): solved by treating a `one or more` list as undecided in a new object, and declaring the metamodel's never-empty lists so, not by a metamodel mode of the gate | The multiplicity is true of every model qed reads, so the metamodel says more, and the gate keeps one semantics for all models; a mode would have been a second gate. Eight checks of the gates now come from rules, with identical gate benchmark results |
| 2026-12-12 | Step 29 planned: "accept many, store one" — variants, quantifier shortcuts, pronouns with a fixed referent rule and compact comparisons are read into the same IR, while files, `qed fmt` and reviews keep one canonical form, itself chosen to be the friendliest unambiguous one | Natural phrasing lowers the effort of people and LLMs (fewer refused patches, fewer repair tokens); one stored form keeps diffs clean and the meaning visible. Determinism is kept by listing every variant in the language model, checked by the Lean language gate (listed once, made of words of the language, no shared prefix: one word of lookahead). Experiment: first-time acceptance of naturally phrased patches in the fault and gate benchmarks |
| 2026-12-13 | Step 29 revised: keep the wording that was written instead of storing one canonical form; canonical form becomes an option (`qed fmt --canonical`, a CI setting), shorter preferred forms become hints, and reviews mark rewordings "meaning unchanged" by comparing the IR | Authors, people and LLMs, recognise their own text when they return to it. Meaning, determinism and verification depend on the IR only, never on spelling, so one stored spelling was not needed; the only obstacle was that `qed apply` reprinted the whole file, which splicing removes. Experiment: compare repair rounds and reviewer time with and without forced canonical form |
| 2026-12-13 | Step 30 planned: operations (DevOps, SysOps, FinOps) as models at every level: deployment and component models in the controlled language with typed stereotypes and annotations, an operations gate in Lean (exposure, secrets, data residency, service levels, budgets against price-table models), transformations PIM to platform to deployment, cartridges (Terraform, Helm, OpenTelemetry, packages), lifting and drift as patches, cost differences in reviews | Operations files are where hand edits and drift are most common and least reviewed; one model with a gate gives them the same trust as the code. qed writes plans and descriptors, never applies them. Experiments: round trip of public Helm charts and Terraform modules; seeded misconfigurations caught by the gate; cost estimates against billed costs |
| 2026-12-13 | Step 30 extended: qed runs operations too (CI/CD, canary and blue-green releases as guarded state machines, applying plans, monitoring and drift, security patching), the model being the only store of information and the only interface for people and LLMs | Maintaining infrastructure is part of DevOps and SysOps; if qed stopped at descriptors, the running system would again drift from the model. Trust is extended to actions: every action is a gated model change with a reviewed plan, and an action policy in the model says what runs unattended, what needs approval and what is never automated. Experiments: rollouts on a local cluster with injected failures (rollback taken), advisories turned into gated patches |
| 2026-12-13 | Step 31 before step 30: more natural language under one reading. Pairs (`no two … have the same …`) and kind tests with relative clauses close the last hand-written checks; metonymy only as a closed, type-decided list; right-associated subordinates with one per clause; explicit relative pronouns; contractions and discourse markers as meaningless variants; `either … or` as exactly one; modality with meaning (`should` a warning, `will` a requirement); passive only for effects; dative shift accepted with the first verbs that take a recipient, decided by types (object recipient, value theme) | Natural phrasing lowers the effort of reading and writing models, but every addition must keep one reading: each is listed with its long form in the language model and kept as written. Experiment: readability of rules written in the long and natural forms |
| 2026-12-13 | Step 32, modularity: models that import models, the metamodel in packages with one generated module and one JSON Schema per package, expression kinds as plug-ins, files under about 1000 lines, changelog fragments | Several teams and agents must work at once without editing the same files; a new expression kind touched 25 files (31a). Measure: files touched per feature and merge conflicts before and after |
| 2026-12-13 | Step 33, quality attributes inspected by qed: each quality a goal in the model with a measure, proved, measured or declared unknown; a rule family per attribute, hints with fixes as patches, trade-offs ranked by priorities in the profile. Cycles between models avoided by forward declarations | Quality is usually judged by reviews and scores without a source; in qed it can be a checked part of the model. Experiment: hints accepted by maintainers per family |
| 2026-12-13 | Step 34: the PIM-to-PSM lowering written as a qed transformation (`lowering.tuml`), kept back to back with the Rust as oracle on every model of the repository, refusals compared by membership (the Rust stops at its first reason, the transformation reports all) | The lowering is the core of MDA and was the largest piece of qed logic outside the language; writing it showed the few constructs a real transformation needs (joins of texts, naming conventions, conditional values, recursion, labelled mappings, `for each`, refusals checked on the output re-read as the target) and none needed general arithmetic. Experiment: count the words of the transformation against the Rust lines, and seed faults in either to see which one the agreement test catches |
| 2026-12-13 | Steps 36 and 37 planned: use cases with actors as roles (rights inherited along actor generalization, lowered to authorization per operation and checked by the platform gate); declared synonyms (`also called`), and natural-language analysis (WordNet, VerbNet) only as a fallback proposing rewrites that parse and type-check, never a second parser | The gate proves what the parser produced, outputs must not depend on a probable reading, and grammar-constrained patches keep LLM output valid and cheap; a fallback keeps the gain (fewer failed sentences, duplicates found) without the risk. Declared synonyms revise step 29: they keep a canonical name. Experiments: wrong rewrites on a seeded set (must be zero), repairs saved by hints, rights wrongly granted caught by the platform gate |
| 2026-12-13 | Step 35d, first part: library operations are values, called only from operations written after them, and expanded into their cases by the model lowering before the gate. In the Lean IR, an expression holding a list of expressions is encoded as a mutual inductive with its own list type, because Lean 4 does not derive decidable equality for a nested `Array Expr` | Ordering calls by declaration gives termination for free, without a measure, and expansion makes the gate prove the caller against what the callee really gives (stronger than its contract), with no new gate rule. The cost is code size: the expansion is repeated at each call. Experiment: count gate proofs that pass with expansion but fail with contracts only |
| 2026-12-13 | Step 35b: recursion only through a named decreasing parameter, proved by the linear arithmetic the postcondition gate already had; a self-call is known to the gate by its contract (a field of the environment any function may fill, constrained by `Fits`), so `L.Meets` is the inductive step and needs no new proof machinery | Termination and contracts by induction without a theorem prover in the loop: the measure is a parameter, the decrease a linear fact. Interval contracts must be inductive, which rejects growing recursions (sums, factorials) honestly rather than proving them with a weaker claim. Experiment: share of recursive functions in a corpus (e.g. embedded libraries) whose result ranges are inductive |
| 2026-12-13 | Step 35c, first part: loops as values with a stated maximum number of rounds, bounded by running the loop on intervals round by round (exact per-round intervals, values that stop kept apart) instead of asking for a loop invariant | No invariant to write: the interval run both bounds the result and shows the maximum is never reached (no value left to step). Costs one interval step per round, so the maximum is capped (10000). Proof: induction on the rounds, the bound of the step reused under the entered bounds. Experiment: how many loops of an embedded corpus have interval-exact rounds (counters, remainders, digit sums) versus needing relational invariants |

- 2026-12-12 (translation, step 20e second round): a lifted model leaves out the states that no transition read reaches. Reason: when events are set aside, the states only they reach made the gate refuse (`SM.Reachable`, 6 of 7 lifted files), though the part read is sound: the derived tests start from the initial state and drive only the events read, so the code is never in those states while tested. The report lists them as outside the model. Calls whose value is unused and that do not reach `self` are assumptions (the call does not change the object) that conformance checks, not refusals: the same rule as everything else the lift assumes.

- 2026-12-12 (visual model modification, roadmap step 25, requested by the maintainer): diagram edits produce patches, never text edits, and layout lives in a sidecar file outside the model. Reason: one change path (grammar, gate, review page) for people typing, people drawing and agents; the model's diffs stay about meaning, not positions. Experiment: time and errors for a domain expert making the same change by diagram, by text, and by asking an agent.

- 2026-12-12 (requirements traceability, roadmap step 26, approved by the maintainer): requirements are written in the model, not imported first; refinement must point backwards in the file (`RQ.Order`), which makes cycles impossible without a graph search; an unmet requirement is a warning, not an error, so requirements can be written before the design; a patch that removes an element a requirement names is refused rather than silently dropping the link. Reason: the trace chain requirement → model → code → test is then kept by the same gate and review as the model itself. Experiment: seed changes that break a requirement's intent (weaken a rule that meets it) and measure whether reviewers catch them more often with the "Requirements to check again" list than with the hazards alone.

## Experiments to run

- token counts: the `.tuml` model versus the generated code, per cartridge
- syntax errors with and without constrained decoding (open-weights and hosted)
- round trips: all diagnostics versus first only; with and without hints; with and without cascade suppression; JSON versus Markdown with quoted source lines
- plain versus Markdown-decorated output from unconstrained LLMs: syntax errors, repair rounds, tokens
- vocabulary-aware patch grammar versus free grammar: rate of out-of-vocabulary removal/replacement targets
- gate latency per round (`qed check` wall time) versus model size
- completeness of the gate: prove or test that each checker reports whenever its specification fails (property tests on random IR)
- patch versus full regeneration on change tasks
- end to end: from the model alone, count the lines of the model vs the generated service and deployment, and the behaviours checked by the end-to-end test that the model implies
- platform gate: seed security defects into PSMs written by an LLM directly (no lowering) and count what the gate catches
- context detail levels: success rate and tokens with `structure`, `summary` and `full` contexts on the same tasks
- non-developer reading study: answer questions from the `.tuml` model and diagrams
- range proofs: on embedded models written by an LLM, how often the gate's `R.EffectRange`/`R.Overflow` catch real overflow defects, and how many repair rounds the hint needs
- WebAssembly: component size and call latency versus a hand-written component; capability surface (imports) of LLM-written components versus qed's
- hardware: area (cells, flip-flops) of qed's RTL versus RTL written directly by an LLM from the same requirements; assertion violations found by simulation in LLM-written RTL that the gate rules out by construction
- embedded: MISRA findings and compiler warnings in qed's C versus C written directly by an LLM from the same requirements
- fault injection (step 13, first results 2026-12-08, `docs/benchmarks/faults.md`): with five reading faults, an oracle repairer needs 5.0 rounds with the first problem only, 1.44 with all at once, 1.02 after `qed fix`; `qed fix` restores 88% of single-fault models, no wrong fix (a declaration-typo guard removed 1%); per-item recovery and names-despite-syntax raised first-report coverage from 38% to 85%. To do: gate faults; mutation operators over the example models (misspelled names, missing cases, overflowing effects, unreachable states, swapped bounds); share repaired by `qed fix` alone; rounds a perfect repairer needs with every problem at once versus the first only; tokens of the feedback
- review study: time and accuracy to spot a seeded defect in a qed review page versus a code diff of the generated artifacts
- concrete gate hints (2026-12-08): in the recorded session `pump-bolus`, round 3 failed because the proposer guarded `the remaining is greater than the amount`, a relation the interval analysis does not use; the generic hint ("add a condition such as …") allowed it. The concrete hint now computed from the model ("if the remaining is at least 50") would have made round 3 pass. Measured (`qed-bench gate`, 34 sites): a literal repairer fixes 33 in one round with concrete hints, 2 with generic hints; the miss was a sum of two attributes. 2026-12-08: the stricter count (no warning left) showed that every guard repair, though accepted by the gate, left two transitions that could both fire: `SM.Deterministic` only refused an unguarded transition with an unguarded rival. The gate now warns (`SM.Exclusive`, sound, outside the spec so that it never refuses a correct model it cannot analyse) and hints the opposite of a part of the rival's condition; all 34 repaired in one round without warnings. A metric that only asks "does the verifier accept it?" overstates repair quality: measure the repaired model against the original. Also: 2026-12-08: the gate now narrows a calculation bounded by a condition as a whole (sound, `known` in `Ranges.lean`), and the hint proposes that condition: 34 of 34
- deterministic ceiling on SWE-bench Verified (step 19; first results 2026-12-08 in `docs/benchmarks/swe-ceiling.md`: top-5 file 71%, FAIL_TO_PASS reached 77% with 6.8% of tests selected, outline a seventh of the gold files' tokens, held-out split, untuned): localisation top-k from the concept graph, impact-set recall of FAIL_TO_PASS and PASS_TO_PASS tests and its size, context tokens against files touched; development split for tuning, held-out split reported once
- agent ablation on SWE-bench: the same agent and LLM with and without qed's tools (resolve rate, tokens); VerilogEval through qed against direct RTL (needs an LLM budget)
- translation benchmark, conformance round (step 20e, first run 2026-12-12, `translate-bench` workflow): the one held-out file that passes the gate is accepted (source, generated C and generated Rust agree on 312 tests). Lesson: the first two runs failed for reasons outside the file (a module missing in the sandbox; qed's own Python driver not registering the imported module, which `@dataclass` needs). Running on real code found a harness defect the fixtures never showed; a benchmark must sort "could not run" apart from "differs" or it charges the harness's faults to the translation. To do: the share of held-out files lifted after the idiom grows on the development split
- lens law in CI: `lift(gen(M)) = M` for every model in the repository, per cartridge
- coherence warnings on the gate-fault benchmark (2026-12-09): `SM.Never` showed that 4 of the 6 "repaired" reversed comparisons and 2 of the 3 moved bounds were repaired into transitions that never happen (two literal hints, each right alone, contradicting each other). Second instance of the lesson of 2026-12-08: a verifier's acceptance overstates repair quality; each new sound warning lowers the measured repair rate toward the truth. Hints are now checked against the warnings they would cause (the `SM.Exclusive` hint skips parts that contradict the transition's own condition).
- 2026-12-12 (self-hosting, approved order: diagnostics catalogue first): every rule the gates report is a value of an enumeration of `model/self/diagnostics.tuml`, and the Lean gates take the generated value, not text. Reason: rule names were free strings in 20 Lean files, the Rust harness and the reference, and two gates had already taken `T.Unique` for different things (found while building the catalogue). Generic mechanism: every enumeration of a self model gets its values, names and descriptions, so models of lists are read as data. Experiment idea: count, over the history, the commits that touched a rule name in more than one place.
- 2026-12-12 (language expressiveness, roadmap step 27, order approved by the maintainer): conditional values are written only in parentheses, `(A if C, B if D, otherwise E)`. Reason: the transition already uses `if` for its guard and `and` between effects; parentheses keep the parser LL(1) without backtracking and give one canonical spelling. The gate narrows each case's bounds by its condition (literal comparisons, as guards do; facts about whole calculations would make `bound` and `refine` mutually recursive), which is what makes saturating arithmetic provable. Experiment idea: count how many guarded transition pairs in the domain models collapse into one transition with a conditional value, and whether LLM patch success changes.
- 2026-12-12 (conditional values in Rust): printed as `core::hint::select_unpredictable(C, A, B)`, an idiom of the Rust target model, not as `if … else`. Reason: generated Rust must be rustfmt-clean, and rustfmt lays out `if` expressions longer than 50 columns, and every `else if`, over several lines whose indentation the expression printer does not know; a call follows the same rule as other expressions. Both values are computed, without a branch (constant time, which suits embedded targets); this is safe because the gate checks every arithmetic term of every case for 32-bit overflow under the unnarrowed bounds. Known limit, shared with every long expression: a line over 100 columns, or call arguments over 60, is not wrapped as rustfmt would.
- 2026-12-12 (self-hosting): the Lean target gate's lists of every idiom, outcome and rewrite are now the generated `Idiom.all`, `Outcome.all`, `Rewrite.all` (the list of constructs keeps its own order, which orders its diagnostics).
- 2026-12-12 (derived values, step 27b): the IR keeps `DerivedRef` and every consumer reads an expanded copy (JSON substitution on both sides, Rust and Lean), rather than teaching each gate rule and each generator about derived values. Reason: one substitution makes every existing proof (ranges, overflow, postconditions, refinement) apply unchanged, while the canonical text still says `the room`. Order rule (each value uses only earlier ones) instead of cycle detection: one pass, a message that says where to move the line, and the same check in Lean. Cost: a derived value is computed at each use in generated code (no shared function yet); an experiment can measure code size against a version that emits one function per derived value.
- 2026-12-12 (tolerant reading, planned 27d, from the maintainer's question): accept filler words, `it`/`its` (only the object of the rule or machine, never the last noun) and a missing `is` where the parser stays LL(1); store and print only the canonical form and report each normalisation, as spelling fixes are reported. Reason: natural phrasing for people and LLMs without a second meaning in the stored model; each tolerance gets a test that it yields the same IR as the canonical text.
- 2026-12-12 (tolerant reading, 27d, done): implemented as automatic fixes, not as grammar alternatives. Reason: the grammar stays LL(1) and has one spelling per construct; the reader is lenient and the store is strict, with every rewrite reported. Each rewrite is accepted only when the line then reads *and* its names resolve (multi-word names make `the level at most 90` parse as a name `level at most`, so syntax alone cannot decide). This exposed a bug in the existing Burke-Fisher repair: a single syntactic repair was applied automatically even when it left a name error on the line, giving `the level at most contains 90`. The fault benchmark did not move, so no recorded fault had hit it; experiment idea: a benchmark of paraphrased conditions (the guide's table, plus LLM paraphrases) measuring how many are read without a round trip.

- 2026-12-13, moves between models (step 32b). Splitting a model is a patch
  (`Move A, B to M.`), not a text edit: the tool checks that the composed
  model declares the same elements before and after, and that both models
  pass the gate. Moving shared types first (`Types`) turned a would-be cycle
  into a layering (Expressions, Types ← Machines ← Qed). Experiment idea:
  measure tokens an agent needs to change one package versus the whole
  metamodel (409 lines before, 254 for `qed.tuml` after).
- 2026-12-13 (maintainer's rule): qed's algorithms never rely on the canonical wording or order of a model text. Text edits (patch splicing, moves, review rewordings, fmt) cut the text at the lines the parser read each declaration on and pair declarations by identity (kind, name, context); equivalence is decided on the IR (through its print), not on matching written blocks to printed ones by index. Found because index pairing rewrote a whole model in canonical order when a single blank line was missing between two declarations.
- 2026-12-13, schemas in packages (step 32c): the IR's JSON Schema is one file per package, joined by `$ref`, with ids that mirror the paths so that references resolve both on disk and by id. Package membership comes from the metamodel (the generated `DECLARED` of each module), not from a hand-kept table. The one-file form stays as `qed schema`, for tools that do not follow references; a test joins the files back and compares them with it.
- 2026-12-13, sums over a list (step 35c): `(the sum, for each item of the items, of VALUE)` reuses the bound of `the sum of` (count interval times element interval) with the body bounded under the element's range, so the soundness proof is the old one plus a lemma that evaluating each element keeps the length. In C the helper's contract states what the caller already knows (count, element range, fields and parameters read), which keeps WP local; the first try without it left the loop invariant and the stored conversions unproved. A rule that calls a sum must test the element ranges first, which the short-circuit `holds && …` of the generated check provides.
- 2026-12-13, operations of a class (step 35d): `Operation spare for a Pool …` reuses the library operation machinery: the body is typed in the class's context (`classCtx`) instead of a context of parameters only, and calls keep being expanded before the gate, so no new proof was needed. What changed is who may call: the parser and `L.Call` both check that the caller is of the operation's class, since an expanded body reads the attributes of whatever object the caller is about. Interval reasoning shows its limit here: `the slots minus the reserved` cannot be proved non-negative from the rule `the reserved is at most the slots`, because intervals do not relate two attributes; relational domains (octagons, difference bounds) are the experiment this suggests. Expanding calls also made nested conditional values common, which broke the hand-written rustfmt layout of no_std Rust; long choices now become functions with an `if` chain, which also reads like the model's cases.
- 2026-12-14, queries that follow associations (step 35d): recursion over stored objects is written as reachability (`each Part reachable through the components`), not as a query that calls itself. Reason: reachability over a finite set of objects ends without a measure (each object is taken once), its meaning is OCL's `closure` and SQL's `WITH RECURSIVE … UNION`, and the gate only has to check that every object reached is of the class (`Q.Through`). Queries are now resolved after associations; the services find the column or join table that stores the links through the platform model's `source` of each column, so no layout rule is repeated in the cartridge. Experiment idea: the same query written by an LLM as Rust or SQL by hand, counting circle bugs (`UNION ALL`, missing visited sets).
- 2026-12-14, operations of a class that call themselves (end of step 35d): no new proof was needed. The gate's contract-and-measure induction is stated over any environment that fits the operation's context, and the context of an operation of a class already holds the attributes' ranges; a recursive call changes the parameters only, so the attributes stay within theirs. The refusal had been a placeholder until the services could pass the object, which they now do by generating a method (`self.weeks(n - 1)`).
- 2026-12-14, qed's own logic in its language (step 35e, first part): rules of the metamodels now generate Rust checks as well as Lean propositions, compared on every fixture. Writing the first rule that had a Rust oracle ("inheritance has no circles") found a gap at once: the parser refused circles of superclasses but the gate did not, so IR produced by another tool passed it; the Rust check also reported classes that only inherit from a circle, which the rule's wording made visible as wrong. Lesson for the paper: stating a check once, in the model's language, surfaces the disagreements between hand-written copies. Experiment idea: count, for each rule moved into the metamodel, the differences found between the Rust and Lean versions before the move.
- 2026-12-14, walks written in the metamodel (step 35e, second part): recursion over the IR is structural, not by a measure. Two constructs suffice for the walks of `qed_model::expr`: a case that tests the kind of the decreasing object (narrowing it, as Alf's `instanceof` followed by a cast), and `the parts of the e`, the objects of its class it holds directly. The gate checks only syntax for termination (each call passes an attribute read under a kind test, or an element of the parts); the real termination proof is left to Lean's kernel on the generated `def` (`termination_by structural`), which also forced the generated Lean to expand `the parts of` per kind with a mutual helper over `ExprList` instead of a list of children. Decision: in Rust a boolean walk whose cases give `true`/`false` is printed as one condition (`matches!(…) || …`), because clippy rejects the `if … { return true }` chain. Experiment idea: replace each hand-written walk and count lines of Rust removed against lines of model added.
- 2026-12-14, roadmap step 40 (refactoring and reversibility): every patch gets an anti-patch and every migration of stored state its anti-migration, both derived from the same model difference, so that undo is a property of the tool rather than a discipline. Refactorings are model operations with preconditions checked by the gate (Opdyke, Roberts) and, for pure renamings and moves, equivalence proved up to renaming. Experiment idea: measure tokens and failure rates of agents applying a named refactoring through the `refactor` tool against writing the equivalent patch by hand.
- 2026-12-14, roadmap step 41 (concurrency safety): model metadata is grouped into UML profiles that are themselves qed models (stereotypes, the element kinds they extend, typed tags, rules), applied per model, so the core language does not grow a keyword per concern; native UML is used first (isReadOnly, BehavioralFeature.concurrency, fork/join), MARTE names followed for embedded. Idempotence is a gate property (a second firing changes nothing) rather than a code convention. Experiment idea: count lost updates and double effects found by generated concurrency tests in services with and without the profile.
- 2026-12-14, roadmap step 42 (UML and OMG coverage): user interfaces are written as state charts per use case rather than AndroMDA's activity graphs, because interfaces are reactive (waiting, cancelling, nesting); IFML gives the vocabulary, the domain model gives default views and validated forms. Full state machines (PSSM semantics) come first as the common ground of UIs, concurrency (step 41) and SysML v2. For the safety-critical audience, SACM assurance cases built from the gate's proofs and the other checks are the strongest argument.
- 2026-12-14, roadmap step 43 (engineering profiles): engineering concerns (caching, resilience, memory, data structures, security, privacy, …) are profiles written as qed models with their own controlled-language sentences, resolved by one configuration chain (element, class, package, model, target profile, default; nearest wins). The burden on specifications stays low because every concern has a default, and security defaults can only be strengthened locally, or weakened with a stated reason that the review flags. Experiment idea: measure how many sentences a realistic service needs beyond the domain model to reach the same generated system as a hand-configured one.
- 2026-12-14, naming conventions in the metamodel (end of step 35e): four text constructs were enough to write snake case, plural and kebab case; the character fold binds the character and its position, so neighbours are read by position (`the character (the i minus 1) of the name`) instead of by a cursor. The gate proves length contracts by interval bounds (a concatenation is at most the number of characters times the longest piece); the bound is loose where a slice drops a character (plural promises 203 characters for 200 + 2). The conventions name the code that generates them, so self-hosting reaches a fixed point through a bootstrap: the committed generated code builds the generator that reproduces it. Experiment idea: measure how much of `qed_model` can move into the metamodel with these constructs (character-level parsing of names, the printer of names).
- 2026-12-14, query orderings (step 27): texts are ordered by their bytes on every target (`COLLATE "C"` in SQL, `String`'s order in Rust), and equal keys keep the query's own order (by id). Reason: an answer must not depend on a database's language settings, so that services, OCL and tests agree; the end-to-end check writes `Zeta` before `bolt` to catch a collation change. OCL exports highest first as `sortedBy` on the negated key, because `->reverse()` after a stable sort turns equal keys round; for texts it refuses rather than export a different order. Fixed-size targets refuse an ordering (sorting needs room for the answers).
- 2026-12-14, qed's processes as state machines (step 27): the self cartridge lowers a machine to an enumeration of its states and an attribute holding the current one, so every existing piece (structure, JSON, schema, Lean structure and codecs) serves it unchanged, and generates only the events. Writing the change loop as a model, the gate refused `set the round to the round plus 1` under `the round is less than the limit`: the range analysis does not relate two attributes, so the model says `and the round is at most 19`. Experiment idea: count such relational guards across qed's own models as a measure of what relational range analysis would remove.
- 2026-12-14, qed's own requirements (step 27): evidence is cited by requirement label in the proofs and tests that back it, and a test checks both directions (every software requirement cited, every citation written). Reason: the model already links requirements to elements; the label citations link them to evidence without a new construct, and survive renames only through the test that fails.

## 2026-12-15: natural keys and a default order

Decision of the maintainer: qed enforces natural (business) keys by default,
stated in the model with their priority, rather than generated identifiers,
and every answer has a default order, the model's natural order (the
primary key), so no target returns rows in an order the database chooses.
Reason: integrity (unique constraints and foreign keys, all indexed) and
determinism across targets. Experiment idea: count, on the benchmark
models, the constraints and indexes qed proposes against those a person
adds by hand, and the queries each index serves. Roadmap steps 44, 45, 46.

## 2026-12-16: performance computed first, measured second

Decision of the maintainer: qed analyses performance from what the model
states (bounds, keys, queries, measures of recursion) before measuring it,
and proposes fixes as patches. A fix never changes the model's meaning:
data structure choices live in the profile, and an algorithm rewrite is
offered only with a Lean proof that it keeps the result. Experiment idea:
on the benchmark models, compare the computed worst cases with measured
times at the bounds, and count the lookups and queries the proposed fixes
change. Roadmap step 47.

## 2026-12-17: generated Rust laid out by rustfmt's rules, not by rustfmt

Generated services must be rustfmt-clean, and generation must not run
tools (determinism, no dependency on the installed rustfmt). Long
expressions were printed on one line, so five fixtures were not clean.
Decision: the expression printer builds a small tree, and a port of the
parts of rustfmt's algorithm the generators need (shapes, binary operator
lists, chains with `chain_width`, call arguments with overflow, `if`
expressions, the right-hand side of `let`) lays it out. Two checks keep it
honest: every model that generates services is run through rustfmt, and
so are random expressions of every kind (5,000 agreed when written; 400
run in each test). Experiment idea: the share of generated lines rustfmt
would change, before and after, across rustfmt versions.

## 2026-12-17: the gate's semantics over a population

Values of other objects were unknown to the gate (`eval` gave none), so an
effect copying another object's number was refused as unbounded. Decision:
the environment carries a population (the objects at each far end, the far
ends of other objects, their attribute values) and `Val` gains object
references; `Fits` adds that every object keeps its integer attributes in
their declared ranges. That assumption is exactly what the gate proves
class by class (initial values and effects stay in range), so it is the
induction step of a population-level argument rather than a new axiom.
Events copy the population unchanged into the state after them, which
proves postconditions about other objects. A value of another object is
narrowed by a condition as a whole, like a calculation. Experiment idea:
count, over the benchmark models extended with associations, the effects
accepted only thanks to this, and check none fails at run time in the
end-to-end tests.

## 2026-12-18: sums over the objects of an association, conditions only

`(the sum, for each order of the orders, of the total of the order)` reuses
the wording of a sum over a list attribute; the resolver picks the
association when the name is a far end (IR `LinkedSum`). Unlike a sum over a
list attribute, it may add decimals: the shop's credit limit is a decimal,
and a customer-level credit rule is the case people write. Decision: such a
sum, like the number of the objects, has no range, because an end holding a
list has no maximum the population is known to respect; conditions compare
it, effects cannot store it. Giving it a range needs the population
invariant to include multiplicities (`list of at most N` on an end), which
services would then have to enforce on insert. Experiment idea: how often
models in the benchmarks would store such an aggregate rather than compare
it.

## 2026-12-18: rules through several associations, checked by walking back

A rule of a delivery that reads `the open of the country of the customer`
must hold again when the country closes or the customer moves. Decision:
the handler of each object on the path walks the associations back, one
lookup by foreign key per association (countries to customers to
deliveries), rather than a single SQL join, so the generated code stays the
same shape as for one association and reuses the indexed lookups. The
objects the rule reads beyond the changed one are locked in the order of
the path, the order every handler locks them in, so handlers wait rather
than deadlock. Experiment idea: the cost of a country change against the
number of deliveries, walked back versus a join.

## 2026-12-18: approximate numbers are stated, not represented (step 48)

Money, measures and computed values are approximate in different ways. A
model should say which one a number is (places and rounding, currency, unit
and resolution, uncertainty), not how it is stored. Decision: binary
floating point is never a model type, only a representation a profile may
choose, under gate checks (no equality, no NaN or infinity within the ranges,
bounded accumulated error). Every rounding is written where it happens, so
it can be reviewed. Experiment idea: count the floats used for money and the
unit mix-ups in reverse-engineered projects (step 26), and check whether the
dimension check catches seeded unit faults that tests miss.

## 2026-12-18: objects of one class locked in the order of their ids

A delivery's rule that reads its origin and its border reads two countries.
Two deliveries that cross in opposite directions would lock them in
opposite orders and deadlock. Decision: a handler locks together all the
objects of one class it needs, sorted by id, as soon as the objects they
are reached from are loaded. An event's rule objects are loaded with the
event's, since an event changes only its own object. Total ordering across
classes and depths is not attempted. What remains, chiefly a rule of a
class reading an object of the same class reached from one another, is
left to the database's deadlock detection and answered `409 busy`, so a
client retries rather than getting a 500. Experiment idea: how often the
busy answer occurs under a concurrent load generated from the model, with
and without the sorted locks.

## 2026-12-18: optional values in services, as the self cartridge reads them

A comparison that reads an optional value holds only when the value is
given, so `not (the age is at least 18)` holds for a contact with no age.
This is the reading the self cartridge already generates for qed's own
rules (`is_some_and`). Decision: services read optional values the same way,
for values of the object, of objects reached through ends that may be
empty, and for those objects themselves (`the assignee is present`). Two
optional values are not compared to each other, because which reading
people expect is unclear (both absent: equal or not?). SQL finders keep
refusing optional values, because SQL's three-valued logic makes `NOT` of
an unknown comparison unknown rather than true, which would answer a
different query than the services' methods. Experiment idea: where the
gate's own semantics of absent values (strict: an expression reading an
absent value has no value) and this reading differ, and whether to align
the gate on it.

### 2026-12-18: instances hold what is written, and rules are evaluated on them

Instances (step 38a) were asked first by a design project built on qed
(step 49), whose scene is a set of objects of its classes. Decisions:
the IR keeps only the values written, in the order of the class, so text
and JSON round-trip exactly and a patch that adds one value changes one
line; initial values, empty lists and absent optionals are the gate's
reading, not stored copies. A link may be written at either end, and the
gate reads the union, since a person writes a house's rooms on the house
and an opening's room on the opening. Rules are evaluated on instances by
a two-valued evaluator over the links; a rule it cannot evaluate yet is a
warning, never a pass, so the gate theorem (`InstanceGate.sound`) says
exactly that every rule evaluated to true. Experiment idea: the share of
rules of the benchmark models the evaluator covers, and the repair rounds
an LLM needs to fix broken instances with the gate's diagnostics compared
with a JSON Schema validator's.

### 2026-12-18: measures are integers with a unit, checked apart from their type

A measure (`measure in square metres`) is an integer in the IR with an
optional unit beside it, not a new primitive type. Every cartridge,
range analysis and proof that knows integers keeps working unchanged, and
the dimension check is one more gate family (`Qed.UnitGate`) over the same
expressions. A unit is a vector of base-quantity powers with an exact
rational size, so `millimetres times millimetres` equals `square
millimetres` by computation, not by name, and the catalogue of names is
itself a qed model of instances (`model/units/units.tuml`). Numbers written
in a model are unit-polymorphic: `the width is at least 900` reads 900
millimetres. Plane angle is kept as a base quantity, and degrees as its
unit, so that an angle never meets a count and no irrational factor
(radians) is needed. What the analysis does not follow is of unknown unit
and accepted, so the theorem says exactly what is checked. Experiment idea:
inject unit faults (the Mars Climate Orbiter kind: a sum or comparison
across units) into the benchmark models and measure how many the gate
catches and how many repair rounds an LLM needs with the U.* diagnostics.

### 2026-12-18: preferences are evaluated, not proved

A preference (`Preference "generous bedrooms" for a Room:`) is a weighted,
sourced condition kept apart from `Rule`: the gate proves rules and the
services enforce them, while a preference may be broken and two may
contradict each other. The gate proves only that a preference is well
formed (a boolean condition on its class, units that agree, a weight,
a source, conflicts that name preferences, a fix of the right type and
range); whether it holds is an evaluation on instances by the same Lean
evaluator that checks the rules of instances, reported as holds, fails,
not applicable or unevaluated. Scoring and search are left to the program
that uses the model (ink): qed supplies the facts, not the judgement. A
catalogue is a model that uses the model of its classes, so pattern
languages become packs, versioned and reviewed like any model. A fix is
data (assignments), not a template: qed turns it into an ordinary patch of
the model that writes the instance, which goes through the gate like any
other change. Experiment idea: give an LLM a design and a catalogue and
measure how many failing preferences it repairs, with and without the
fixes as patches, and how often its repairs break a rule.

### 2026-12-18: decimals are a resolution, lowered to fixed point

A measure with decimals (`measure in metres with 2 decimals`) is not a new
number type: the canonical model keeps what people wrote (`2.40`), and a
lowering pass, run before the gate, the evaluator and every generator,
makes the resolution the unit (a hundredth of a metre) and every number
beside it a count of that resolution. The integer range analysis, the
unit check and the fixed-size targets (C, Rust no_std, SystemVerilog) are
reused unchanged, and no floating point enters generated code. Where the
lowering cannot place a number it leaves it a decimal, which the unit
check refuses beside a measure: a value is never silently read at the
wrong scale. This also closed an older gap: `900.5` beside millimetres
used to pass. Experiment idea: count, on models written by an LLM, how
often resolutions are exceeded and whether the diagnostics repair them in
one round.

### 2026-12-18: conversions are exact, and the gate checks their factor

`the width in millimetres` is kept in the IR as a conversion with its
factor (10, from hundredths of a metre), not as a multiplication: the
reader sees what was meant, and the unit check can verify it. The resolver
computes the factor from the unit catalogue and the resolution; the Lean
unit gate checks it again (same dimension, factor equal to the ratio of
the sizes), and every other part of the gate reads the conversion as the
value times the factor, with proofs extended by one case each. Only
conversions to a unit as fine or finer are allowed, so a conversion is
always a multiplication by a whole number: no rounding mode has to be
chosen, stated or proved. A coarser conversion is refused with the advice
to compare in the finer unit, which is always possible. Alternatives
rejected: implicit conversion in comparisons (silent, and the factor
would be invisible in the model), and rational factors with a stated
rounding (needed only for coarser conversions, which no user has asked
for yet). Experiment idea: whether LLM-written models pick the finer unit
after one refusal.

### 2026-12-18: verbs are words for navigation, not new meaning

An association may declare a reading (`- the house stands on the parcel`),
and the language then reads `the parcel that the house stands on` and
`for each space that the house contains, …`. The parser stays independent
of any model: a relative clause runs to the first word that may follow a
value (`is`, `such`, `,` …), which a declared verb may therefore not use,
and the resolver splits the words into subject and verb against the
readings in scope. The clause resolves to the navigation and the
quantifiers over association ends the gate already proves, so the Lean
gate is untouched; the readings are kept on the association, and `qed fmt`
keeps the verbs as written. Rejected: verbs inferred from the
association's name (ink's `Planted` reads badly as "plants"), and a
parser that knows the model's verbs (patches, used models and the
editor would all need the vocabulary before parsing). Experiment idea:
whether LLM-written rules use declared verbs unprompted once they are in
the context, and whether that lowers repair rounds.

### 2026-12-18: VerbNet frames for verb synonyms and for hints, never for meaning

Proposed by the maintainer: an unknown verb that fits the same VerbNet
frame as a declared one could read as it; a phrase outside the grammar
could be fitted, word class by word class, to a frame to propose a valid
sentence; the grammar could take VerbNet's frames. Decision: all three,
as proposals the author confirms (roadmap 37f-h). A VerbNet class groups
verbs by syntactic behaviour (Levin classes), not meaning: `give`, `lend`
and `sell` share frames, as do `increase` and `decrease`; so a candidate
synonym must also share a WordNet synset (or be a direct hypernym or
troponym) and not be an antonym, and even then it is written into the text
as a rewrite, never resolved silently. Frames in the grammar stay a small
closed set of shapes (transitive, prepositional, passive, three
participants for association classes), so the parser stays independent of
the model. Experiment idea: on naturally phrased rules, how often frame
fitting finds the intended sentence, and how often a frame-only synonym
(without WordNet) would have changed the meaning.


### 2026-12-19: word data for hints, a written list for meaning

The passive needs irregular participles (`held`), which WordNet lists only
as forms of a verb, without saying which form is the participle; and a
model must read the same on every machine. So the participles the
language accepts come from a short list written in qed, and the word table
built from WordNet and VerbNet (installed, not committed) only adds hints
to refusals: a verb that shares a VerbNet class and a WordNet sense with a
declared one is named as what the author may mean. Experiment: how often
such a hint is right on refused clauses from LLM patches, and whether a
patch repaired from it passes on the next turn.

### 2026-12-19: no checks from VerbNet's role restrictions

VerbNet asks most Agents to be animate or organizations (332 and 178 of
its restrictions). In engineering models, machines act: pumps control
valves, sensors report readings. Checking a reading's subject against
`+animate` through WordNet would flag most correct models, so restrictions
are not used as checks; roles for models are to be defined in qed's own
verb lexicon (37i). Measure, if revisited: the share of readings in the
domain models whose subject fails VerbNet's restriction.

### 2026-12-19: the name stays qed for now

`qed` is taken on crates.io and crowded in formal methods on GitHub, so a
distinctive project name was screened (three rounds, USPTO and TMview).
The maintainer keeps qed while nothing is paid for; Qedra (an unregistered
namesake exists, qedra.ai) and Tumli (clear) are kept for later. Details
in roadmap step 53.

### 2026-12-19: published as Qedra, qed stays the command

The maintainer chose Qedra for package names and the public face (crates
`qedra-*`, editor and agent extensions, release archives, site title),
with qed kept as the nickname, the command, the MCP server and the library
names in code. Cargo's dependency renaming (`qed-model = { package =
"qedra-model", … }`) and `[lib] name = "qed_model"` keep every import and
path unchanged, so the rename touched manifests and documentation only.

### 2026-12-19: automata learning with the model as mapper and oracle

`qed conform --learn` runs L* (Rivest–Schapire counterexamples, batched
queries, a prefix-tree cache) on hand-written code through its binding.
The lifted model supplies both parts that took most of the effort in the
industrial cases (Philips, Océ): the input abstraction (each parameter's
range ends and the values around each constant its guards compare it with)
and the equivalence oracle (a product search of hypothesis and model gives
the shortest distinguishing word). When the hypothesis equals the model,
the final table is a W-method suite, so the verdict is "complete for
implementations with at most n (+k) states", never "proved". Observations
are the outcome and the bound state, not field values: black-box enough to
be independent of the lifted logic, while `void` events stay observable.
Keypad fixture: 6 states, 898 queries, about a second; a mutant that blocks
one try late is caught with the shortest word (three wrong codes).
Kettle fixture (counters of water, temperature and warm minutes unrolled):
1905 states over 13 inputs, 824,665 queries, 32.5 million steps, 968 runs
of the driver, 10.5 minutes and 1.1 GB with a debug build of qed; the
learned machine equals the model's. Counters dominate the cost, which
supports keeping them as integer attributes in models. Experiment idea:
compare model-supplied inputs with Tomte-style automatic abstraction
refinement on the same sources.

### 2026-12-19: independent crate names, vendoring at packaging time

Crates useful outside Qedra get their own names (`tuml`, `tuml-ocl`,
`tuml-review`; later `serde-tuml`, `mealy-learn`, `verb-lexicon`), the
toolchain stays `qedra-*`. Files a crate includes from elsewhere in the
repository (self models, the generated IR) are copied in only right before
packaging, so the repository keeps a single source and the fixed point is
untouched; CI packages every crate and builds each from its tarball on
every push. The declared minimum Rust was wrong (1.85, while let-chains
need 1.88): it is now checked with exactly that toolchain.

### 2026-12-19: the self cartridge's types come from target models

The types the self cartridge writes (`bool`/`Bool`, `i64`/`Int`, `Vec<…>`/
`Array …`, `Option<…>`, `Box<…>`) moved from its Rust code into the Rust
and Lean target models, as a `Values are written:` table checked by the
target gate (`T.Values`: one spelling per kind; `{}` exactly in the forms
that hold another value). The fixed point held unchanged, which is the
test that the tables say what the code said. A step towards a self
cartridge that only prints: what it writes is data, what remains is the
mapping (a class to a struct, an enumeration to an enum) and the printers.
Borrowed parameters (`&str`) stay in the cartridge: they are a calling
convention, not a type of value.

### 2026-12-19: the self cartridge's mapping as a transformation

The mapping from a metamodel to data structures (enumerations as choices,
classes as records, abstract classes as unions of their kinds with the
class's fields first, boxing of a union's own single values, the form from
the multiplicity) moved from the self cartridge's Rust into a transformation
written in qed, `model/transformations/structure.tuml` (37 lines), to a
new metamodel, `model/self/structure.tuml`. The Rust declarations and the
Lean types and JSON codecs are printed from its result. No oracle was
needed beyond the fixed point: `generated/self/` stayed byte for byte the
same, which is the test that the 37 lines say what about 150 lines of the
cartridge said. What still reads the classes directly: the walks over
unions (`children`), the Lean declaration order, the rules, queries,
operations and machines, which are behaviour rather than structure.

### 2026-12-19: rules across two models, and words the gates needed

The last hand-written checks of the language and trace gates each needed a
word the language lacked: the words of a text (`L.Canonical`), the next
element of a list (`X.Order`), and a value from outside the object (`X.Model`
and `X.Element` compare a trace with the model it traces). We added the
words rather than keeping the checks in Lean, so that every rule of qed's
own models is a sentence a reviewer reads. Two decisions:

- **Parameters on rules, for the self cartridge only.** A rule `for a Trace
  with source (Model)` is not an invariant of a stored object: it has no
  meaning until someone supplies the model. Domain targets (services,
  fixed-size code, the simulator, OCL) refuse it with that reason instead of
  guessing a meaning. The alternative, a class holding both the trace and
  the model, would have put a container in the metamodel that exists only
  for the check.
- **Identifiers compare with texts.** `the element of the span is equal to
  the name of the source` was refused because one side is an identifier.
  Every target stores an identifier as a text, so the distinction protected
  nothing; refusing it made a plain sentence unwritable. Equality, and `is
  one of`, now accept a text against an identifier (`Alike` in
  `Gate/Expressions/Context.lean`); ordering comparisons are unchanged.

`is one of` with a single value keeps its old meaning (`is equal to`) when
that value is one; only a list makes it collect. The resolver tries the
single value first and keeps no trace of that attempt, so no model that
parsed before changes meaning.

### 2026-12-19: conventions, not parentheses, keep conditions deterministic

A grammar ambiguity check found that `for each x of the l, A or B` has two
parse trees in the written grammar. We keep the sentence as people write it
rather than require parentheses after a quantifier: a fixed convention (the
condition after `for each …,` or `such that` runs to the end of the
condition around it) keeps parsing deterministic, and `qed fmt` prints
parentheses only where the other reading is meant. Requiring them would
make the pseudo natural language harder to write and less natural to read,
for no gain in determinism. The same goes for `set … to the result of …`,
always the call. Such conventions are stated in `model/grammar/tuml.ebnf`
next to the rule they settle.

### 2026-12-19: the fUML and Alf subset is stated construct by construct

"qed's semantics stay a subset of fUML and Alf" was an intention. It is now
a table (`docs/reference/fuml-alf.md`) with one row per construct of fUML
(structure, execution model, actions, activities), PSSM and Alf (units,
statements, expressions): covered with the sentence that says it, partly,
planned with its step, or outside by design with the reason. Most reasons
outside are one: every model is checked by the gate and generated for
fixed-size targets, so loops are bounded, effects read the state from
before the event, and nothing is unbounded. Alf's abstract syntax is a qed
metamodel (`model/self/alf.tuml`), so the export to come is a
transformation the gate checks, not a printer that decides. Writing it
found a gap in self-hosting: rules of abstract classes and of their kinds
pass the gate but do not compile in the generated Lean and Rust.

### 2026-12-19: printers from grammars (step 54)

Should cartridges print through generative grammars instead of hand-written
Rust? For syntax, yes: a printed file that is a derivation of the target's
grammar is in the language by construction, the mapping from a platform
metamodel to grammar rules can be checked by the gate like a
transformation, and the same grammar serves lifting. Layout stays a
deterministic document algebra (Wadler), tested against each target's
formatter; decisions stay in transformations. Precedents: SDF3 (parser and
pretty-printer from one definition), Xtext's serializer, OMG MOFM2T. The
Alf export is the first case, because no hand-written printer exists to
replace; WIT and SQL DDL follow back to back with their printers. Gains are
to be measured (Rust removed, refusals moved from compile time to
generation time, time to add a target), not assumed.

### 2026-12-20: layout by pinned formatter libraries; G4 grammars only parse

Step 54 leaves layout out of grammars. Where a formatter exists as a
library pinned in `Cargo.lock` (`prettyplease` for Rust, Topiary for
tree-sitter languages), it lays out what the grammar printer writes.
Installed formatters stay out of generation, as decided on 2026-12-07,
because their output changes with their version; they stay checks in CI.
Traces are then computed from the formatted text by tokens, not lines.
ANTLR and its G4 format are for parsing only (no unparser, grammars full of
parser actions and predicates): tree-sitter and grammars-v4 serve lifting
and independent checks of generated output, and may seed a printing
grammar, which stays qed's own. Open: adopting `prettyplease` would change
the style of all generated Rust away from rustfmt's.

### 2026-12-20: generated code is a fixed point of its users' formatter

The maintainer left the choice of formatter to the implementer. The
criterion chosen: a user who runs their usual formatter over a project sees
no change in generated files. Otherwise the formatter rewrites them, format
checks fail in the user's CI, and `qed lift` mistakes the formatter's
changes for hand edits. `prettyplease` fails it for Rust (its style is not
rustfmt's), so Rust keeps qed's own rustfmt-compatible layout, tested
against rustfmt on every model. Grammar properties (no undefined,
unreachable or useless rule; LL(1) where claimed; no ambiguity) join qed's
checks (step 54f), with Englib's Lean-proved certificates for the parts qed
should not prove itself.

Agreed with Englib the same day: qed computes the LL(1) sets and finds
ambiguity witnesses; Englib's `englib-check` verifies the certificates
(`cfg-ll1`, which proves the grammar unambiguous; `cfg-ambiguous`, two
derivations of one text), so qed never proves its own grammar claims.
A search that finds no witness is reported as a search, not a proof.

### 2026-12-20: where qed's time goes, measured

Asked whether JSON certificates and grammar work made qed slow, we measured
before changing anything (release build, callgrind). Parsing, formatting,
grammar export and generation take 0 to 30 ms. `qed check` took 170 ms
even on an empty model: 99.9% of it was parsing the 6.5 MB WordNet/VerbNet
word table into maps on every run, for hints. The table's lines are sorted
by the build script, so lookups now binary-search its text: an empty model
checks in 20 ms, the shop model in 30 ms (from 190 ms). The JSON hand-off
to the Lean gate costs about a millisecond; the gate itself takes 10 to
20 ms on domain models and 140 ms on qed's own metamodel with its
packages. Englib measured its checker at under 5 ms to start and 20 to
40 ms for a grammar certificate, so certificates are not a cost worth
moving in-process. Lesson: measure first; the suspect (serialisation) was
not the cause.

### 2026-12-20: speed over smart hints; one grammar for reading and writing

The maintainer's rule: hints must never cost speed. The full word table
(WordNet senses, hypernyms, antonyms) is now off unless `QED_LEXICON`
names it, and is fetched only on demand. Of VerbNet, qed used one fact,
whether a verb takes an object, and of WordNet's verb data the irregular
forms: both are compiled in as a 70 KB sorted table searched in place (no
parsing at start), with the sources' notices. Hints from word senses
(duplicate names such as `Customer` and `Client`, verbs of one meaning)
need the table; hints from qed's own lexicon and from the compiled-in
verbs do not.

Step 54g, added the same day: parsers generated as Rust code from the
grammar model, so that reading a language and writing it cannot drift.
For `.tuml` the generated parser replaces the hand-written one only if it
is as fast and reads every model the same; for generated code, lifting
becomes the inverse of the printing mapping rather than a search over
regenerations (step 18c).

### 2026-12-20: the Alf export refuses what it cannot write, and says so

`qed export --alf` (step 54c) is a transformation written in qed, from
qed's metamodel to Alf's, and a printing grammar. Decisions:

- **Refuse, never approximate.** A construct with no faithful Alf form yet
  (a negative literal, a sum, association navigation, a timed transition)
  is refused with the element it is on, and roadmap 54c keeps the list.
  Exporting the structure and leaving the behaviour empty, as the first
  cut did, was an approximation: a reader of the Alf could not tell. The
  tests count the models that export, as a ratchet.
- **qed's semantics, not a reading of it.** The behaviour follows the
  Lean semantics (`fire` in `lean/Qed/Refinement.lean`): the first
  transition whose source and guard hold fires, every value is computed
  from the state before the transition, a refusing call leaves the object
  unchanged. Postconditions are left out because the gate proves them,
  so they never refuse an event.
- **Clauses as kinds of statement.** Alf's abstract syntax holds an if
  statement's clauses in a class of their own. The generated Lean cannot
  yet declare mutually recursive inductives, so in Alf's metamodel the
  clauses are kinds of `Statement`, written only inside their statement.
  An experiment: the cost of mutual recursion in the self cartridge
  against such encodings, over the self models.
- **The transformation language's limits show.** Folding a list (a
  conjunction of conditions, a nesting) is the one thing several gaps
  need; mapping with no items (`Make a ThisExpression from an AttrRef.`)
  was the one addition made for Alf so far.

## 2026-12-21: mappings with conditions, from ATL and QVT

- **A value may choose the target class.** Alf has no negative literals,
  so the same qed `IntLit` becomes a natural literal or a negation
  depending on its value. Choosing a mapping by the source's class alone
  could not say that. We added a condition to mappings (`… when the value
  of the int lit is less than 0:`), as ATL's rule filters and QVT
  Relations' `when` clauses do, rather than a case expression that makes
  different classes. A mapping stays one class made from one shape of
  source, and the condition only narrows which objects it applies to.
  Mappings whose condition fails are left out before the closest is
  chosen, so a tie between two mappings that both hold is still an error.
  Negation (`negative X`) is the first arithmetic in the transformation
  language; a fold is still the next gap.

### 2026-12-21: layout in the printing grammar, as ISO EBNF special sequences

Decision: a printing grammar states its layout with ISO 14977's special
sequences (`? newline ?`, `? indent ?`, `? dedent ?`, `? glue ?`), a kind
of term of the grammar metamodel, rather than with layout rules in the
printer or a separate formatter description. Reasons: the printer's
default rules were Alf's (a line after `{`, `;` and `}`, no space before
`(` after a value) and printed SQL wrongly (`REFERENCES "customer"
("id")` needs that space); special sequences are standard EBNF, mean
nothing to a parser, so the checking form simply leaves them out and the
grammar gate is unchanged; and the layout sits next to the syntax it lays
out, as Xtext's formatter does not (it is code). First use: the
`sql-postgres` cartridge, whose grammar wrote the same bytes as the Rust
printer on all 40 schemas on the first run that type-checked. Open: the
indentation step (two spaces; WIT's is four) and text wrapped to a width
(WIT's documentation comments) are not marks yet. Experiment idea: count
the lines of each hand-written printer replaced against the lines of its
grammar and transformation.

**2026-12-21 — Width as two marks (step 54d, slice 4).** C and
SystemVerilog print from their grammars with fixed layout marks alone
(SystemVerilog needed one more, `? flush ?`, for compiler directives at
the left margin; the whole package and modules matched the Rust printer
on the first run that compiled). Rust is different: rustfmt decides by
width, with a width per construct (60 for call arguments and chains, 50
for `if … else` on one line) and by trying layouts in order (the last
argument overflowing, then one per line). Decision: two marks, a group
with its own width (Oppen's and Wadler's group, capped) and an ordered
choice of layouts (the first that fits, as in Bernardy's pretty printer),
rather than rustfmt's algorithm in code. Reason: both are data a grammar
can state, and the existing port (`rust_layout.rs`) is the oracle to
compare against before rustfmt itself. Experiment idea: how many of
rustfmt's rules the two marks express, counted against the port.

**2026-12-21 — Solvers: z3 releases for proofs, HiGHS only as an adviser.**
The SystemVerilog proofs (`scripts/check-formal.sh`) use a pinned z3
release build (5.4.1, `scripts/install-z3.sh`), never Ubuntu's 4.8, which
took 20 to 30 minutes in CI and once lost the runner (out of memory). HiGHS
(LP and MIP) was considered. It cannot replace an SMT solver: yosys-smtbmc
speaks SMT-LIB to z3, Yices, Boolector or Bitwuzla, and a floating-point
optimum is no proof, so the Lean gate and the SMT proofs stay the trust
anchors. It is pertinent where qed must *choose* rather than *prove*: the
cheapest deployment that meets the budget and service levels from price
tables (step 30: instance types, replica counts), the structure of each
list and key under the budgets of step 47, and fixed-point formats sharing
an error budget across a computation (step 48). There it would advise:
its choice is written into the model as a patch, which the gate checks and
generation then reads, so generation stays deterministic and free of the
solver. Open: the `highs` crate builds the C++ library (slower builds), so
a separate process or a feature flag; single thread and a pinned version
for reproducible advice. Experiment idea: cost of the deployments chosen
by HiGHS against those written by hand, on the same service levels.

**2026-12-21 — Which of rustfmt's context rules matter, measured.** The
port of rustfmt (`rust_layout.rs`) has four rules that depend on what is
already written, not only on width. Switching each off in turn over the 86
embedded and local outputs (377 Rust files): two change nothing (an
operand snuggled onto the previous line, a lone argument broken once), the
short root taking its field changes 2 lines, one-line pairs after a prefix
wider than a tab 9 places in 6 files, all in the `rust-axum` service and
none in the `no_std` crate. Decision: the printing grammars express the
two that occur, and the other two stay in the port, tested against rustfmt
on random expressions, until a model reaches them. Experiment idea: the
same count on larger models (the benchmark suite) to see whether the
unreached rules ever matter.

**2026-12-23 — The transformation language made unambiguous without
changing it.** The transformation grammar had real ambiguities: a value
ending in an optional part (`each x of each y of L such that …`, `the part
of the part of L before …`, `a Y from a Z from L, and …`) could give the
next words to the inner or the outer value. The plan was to change the
language (parentheses required around nested open values). Instead, the
plain BNF now states the parser's existing reading, the innermost value
takes the suffix: groups of continuing words are listed in
`lookahead.tuml`, empty parts are removed, and each rule is refined by the
words that may follow it, so a value followed by a word of its group never
ends where it could have gone on. Result: LALR(1) without conflict (5055
states, 907 productions), with a `cfg-lr1` certificate for Englib (proved once a released checker knows the kind), and every
transformation of the repository reads with the automaton. Only the comma
needed a print change (a value ending in a `from` list is parenthesised
before a comma), touching 2 lines of the 7 transformations. Rejected: an
"inner wins" rewrite with negated alternatives (21889 conflicts, not LR(1)
even canonically). Groups matter for size: one group per word is also
conflict-free but gives 19742 states and 48 s instead of 5055 and 8 s.
Experiment idea: apply the same refinement to the model grammar's 7
LALR(1) conflicts (which need 2 or 3 words of lookahead, not ambiguity).

**2026-12-23 — Lookahead of two or three words, removed by rewriting.**
After the transformation grammar, the model, patch and Alf grammars still
had LALR(1) conflicts (7, 9, 1), none an ambiguity: `add the rate to the
count` beside `2 to the power of the bits`, `and the same name` beside `and
the name is`, `is one of A, B` before a comma that ends a case, `the e is a
Binary` beside a comparison. Changing the language was not needed: qed now
rewrites the plain BNF so that one word decides, keeping the language. Two
rewritings, each kept only when the automaton has fewer conflicts: the words
after a rule are copied into its end along the path to the optional part
(`S w` becomes `S⟨w⟩`, the rest of the production carried, since the
deciding word may sit inside the next rule), and an optional part is written
in place where the automaton would decide it absent before reading on. A
copy may first raise the count (3 to 21 for the comma) and is judged after
the in-place step. Result: no conflict (model 1192 productions, 3677
states, 4.7 s), and every model and patch of the repository still reads.
Englib checks the certificates in under 2 s each. Experiment idea: the
same rewriting as a step toward generated parsers (54g), with the rewritten
automaton as the parser.

**2026-12-23 — Grammar modules with declared joins (step 57, part one).**
Before formulas are added, the model grammar was cut into ten modules, each
in its own file, each naming the rules of other modules it refers to. The
joins are the contract between sublanguages: a formula module will be
joined to `values` alone, and the check (an undeclared reference is an
error) keeps it from reaching into sentences. Cutting along the existing
rule order kept every export byte for byte; the joins measured 54 for
models, 72 for patches. Two findings the check made visible: `instances`
reaches into `machines` (a preference's fix is an effect), and the patch
operations' joins depend on the model's names (a model without
requirements brings no `requirement_rest`), so a module's joins are what it
may refer to, and a test requires each general grammar to use them all.

**2026-12-23 — Formulas beside words (step 57, part two).** A value is
written in words or as a formula, and the symbol after the first factor
decides which, so the parser still never backtracks and the grammar stays
LR(1) (no conflict; one catalogue entry, `value`). Decisions: (1) words
and formulas are never mixed in one value, but each may hold the other in
parentheses, and inside a formula arithmetic is printed in its notation;
only a whole value carries the `Formula` mark, so `(a plus 1)²` and
`(a + 1)²` read to the same IR and `qed fmt` never changes the IR. (2) The
canonical spelling is Unicode (`·`, `−`, `²`, `√(`, `|x|`, `⌊ ⌋`), the
user's choice; ASCII is accepted and rewritten, except `*`, which Markdown
layout already takes. (3) The full notation is typed, unit-checked and
range-checked by the gate now (Lean proofs cover the new constructors and
the bound of a floor by a whole number), while lowering is partial: what
an integer target can compute exactly is expanded before the gate (whole
powers up to 16, `|x|`, `min`, `max`, floors and ceilings by a literal) and
the rest is refused with the reason until decimals (step 48). Experiment
idea for step 57.5: tokens and patch accuracy of the same models written
in words and in formulas.

**2026-12-24 — Measuring self-hosting (steps 56g, 56h).** qed's own parts
became a model of instances (`model/self/architecture.tuml`), checked
against the repository: every source file must belong to a part (the
longest path wins, so a file can be a port inside a hand-written crate),
and each crate's dependencies must be those the model lists. The first
check found one file nobody had classified (the gate's root module). Ports
are counted apart from generated code, the maintainer's choice: a contract
checks code, it does not produce it. First measure: 22% generated or
written in qed, 1% ports, 10% trusted base, 67% hand-written; the measure
had grown from 85,600 to 93,400 hand-written lines in three days, which is
why it is now in every CI summary. The bootstrap uses the parent commit as
stage N-1 (the only release cannot read today's models): it generates the
IR from the current models, qed is rebuilt on that, and the rebuilt qed
must reproduce every committed output, as compilers compare stages 2 and
3. It forbids using a new language feature in qed's own models in the
commit that adds it. Experiment idea: plot the measure over the history.

**2026-12-24 — qed's grammar as a model (step 56, part of 56a).** The
grammar rules that were Rust expressions (11 modules, 1,500 lines) are now
EBNF files read by the reader that already read the targets' printing
grammars, with one metamodel change: a grammar module names its joins
(`uses`). The acceptance test was strict and cheap: every export (four
grammars, four formats), the grammar checks, the exports with a model's
names and the six Englib certificates byte for byte as before. Two rules
were computed from Rust tables (phrases accepted as comparisons, time
units); rather than copy the tables, the files name them with ISO special
sequences that the loader writes out, so each fact keeps one source; a
test checks the one place where the grammar now restates the lexer (the
functions of formulas). Comments moved with their rules, those inside a
rule placed before the alternative they describe. The hand-kept
`tuml.ebnf` reference went away: it had already drifted (its list of
reserved words was older than the language model's).

- 2026-12-24, step 56a, the canonical printer of the model language from a
  grammar. Decision: a sentence metamodel (`model/self/sentences.tuml`)
  between the IR and the printing grammar, made by a transformation, as
  for SQL, rather than a printing grammar over the IR itself. The IR is
  shaped for checking (ids, multiplicities as numbers, ranges as counts);
  the canonical form chooses words from it (`list of at most 4`, `a` or
  `an`, `0.6` for 60 hundredths, the single `and` before libraries). A
  grammar over the IR would hide those choices in lexical classes; the
  transformation states them in qed, and the grammar keeps only layout
  and keywords. The migration runs back to back: the new printer covers
  a growing part of the model, refuses the rest by name, and a test
  compares it with the hand printer on every model of the repository
  and of the documentation (about 100 models). What the transformation
  language lacked came out at once: the article of a name, a count as a
  decimal, and `with` as a word that ends a name. Experiment idea:
  count, per declaration kind, the lines of transformation and grammar
  against the lines of the Rust they replace.

- 2026-12-24, step 56a, expressions printed from the IR itself. Decision:
  the sentences carry the IR's expressions unchanged (they use the
  Expressions package, and the engine copies an object whose class both
  metamodels declare alike), and the printing grammar writes them in
  layers of precedence, as the Alf grammar writes Alf's. Declarations
  needed a sentence layer because the canonical form chooses words; an
  expression's printing is structural, and its choices are lexical (the
  words of a name, `negative 3`) or local (a number with its unit when
  the factor is 1), which word classes hold. Result: about 200 lines of
  grammar print 278 of the 286 values in the corpus byte for byte, with
  no change to the 580-line Rust printer they mirror. The work found a
  bug in the harness: `qed change` ignored the models a patch's `Use`
  adds, which `qed apply` read.

- 2026-12-24, step 56a, coverage reached. The generated printer
  (transformation `tuml.tuml`, 260 lines; printing grammar
  `tuml.print.ebnf`, 530 lines; sentence metamodel, 320 lines; about 120
  lines of word classes in Rust) prints every model of the corpus byte
  for byte as the 3,200-line hand-written printer, at three levels of
  detail. Six increments, each refusing by name what it did not write
  yet, kept a byte-for-byte test green throughout. What the languages
  lacked came out on the way: an article, a decimal, `with` and `by` in
  names, copying objects of a shared package, and a bug in `qed change`.

- 2026-12-24, step 56a, the cost of a printer made of models. Printing
  `qed.tuml` (385 lines) takes 1.4M instructions with the hand-written
  printer and about 25M with the generated one (transformation 15M,
  printing grammar 8.5M, the IR to JSON 2M), after a first pass of
  tuning took a third off (indexes by id, one walk for all refusals,
  memoised grammar lookups). What is left is spread thin: an interpreter
  reading JSON objects by field name. Measured in instructions
  (callgrind), since wall-clock time on a shared machine varies.

- 2026-12-24, step 56a, decision: compile the printer before the switch
  (the user's choice over switching at 17 times the cost, or keeping
  both). The printing grammar compiles first: what the interpreter
  decides as it goes (which attribute a part prints and its type, whether
  a rule reads the object, which kinds a part can start with) the
  compiler decides once. The one thing typing needed that JSON did not:
  the kind of a union a value is known to be, from the rule's class or a
  `#Kind` earlier in the sequence, since kinds give one attribute
  different types (`article` is a text in some declarations, optional in
  others). Byte for byte with the interpreter on the first run; 2.4M
  instructions per print of `qed.tuml` against 8.4M.

- 2026-12-24, step 56a, the transformation compiled. Static types were
  the obvious design and the wrong one: the language is dynamically
  typed (a value is a list or one item, a join's result depends on its
  parts at run time, a mapping is chosen by the class of its first
  source). So the compiled code keeps the interpreter's values and drops
  only what made it slow: JSON objects become references into the typed
  input, a field read by name becomes a `match` written once, scopes
  become Rust variables. Equal to the interpreter on the corpus on the
  first run; then one change, boxing made objects inside values (every
  value had been the size of the largest sentence), took a further 40%.
  Totals per print of `qed.tuml`: interpreted 25M instructions, compiled
  3.8M, hand-written 1.5M.


- 2026-12-24, step 56a, the hand-written printer deleted. Once every
  public printing function ran from the models and matched the hand
  printer on the corpus, the hand printer was the only thing left to
  keep in step, so it went (some 2,000 lines). What replaces it as a
  second opinion: the interpreted transformation and grammar (an
  independent engine reading the same models) kept equal to the compiled
  ones, the canonical files of the repository, and a consistency check
  that every part printed alone is written as it is in the print of its
  model. The last is weaker than a second implementation of the parts,
  and was chosen knowingly: two implementations of one printer are what
  the step set out to remove.

- 2026-12-24, step 56a, transformations printed from a grammar, without a
  sentences model. Decision: the printing grammar reads the transformation
  IR itself, since what is written follows the IR closely; the two
  computed choices of the hand-written printer that seemed to need a
  model (a list written `a, b and c`, and parentheses decided by where a
  value ends) became grammar instead. Repetitions now give items back to
  what follows them, as a regular expression does, and an object must be
  printed whole; `items+=END` says where a list ends, so that an
  alternative printing part of a list fails before a later one is chosen.
  Reason: a printing grammar that can write lists and nested values the
  way people write them keeps the decisions in one readable place; a
  sentences model per language would copy every kind of term. Experiment
  idea: count the alternatives tried per token, interpreted, to see what
  giving items back costs on large models.
- 2026-12-24, step 56a, the transformation printer deleted. The compiled
  printer needed one change to agree with the interpreter on lists taken
  whole: a cursor's high bit marks a list as taken from, since a fixed
  array of cursors cannot otherwise tell "untouched" from "at 0". Evidence
  that the grammar is complete: every test that held a transformation's
  canonical text (the transform crate's procedures and values, the
  lowering oracle, the documentation) passed unchanged against it.
- 2026-12-24, step 56a, patches written from a grammar. Decision: the
  patch metamodel (`model/self/patches.tuml`) holds a patch as it is
  written, its declarations as text already printed by the model's
  grammar, rather than declarations as syntax trees. Reason: the tools
  that write patches start from printed models (they compare canonical
  texts block by block), and a syntax tree of a declaration cannot be
  printed without resolving it in its model. What was hand-written in
  three places (the head, the operation words, the indentation) is now
  one grammar.
- 2026-12-24, a Firestore store cartridge (`python-firestore`). Decisions:
  composition, not associations, decides the document tree (a class
  composed in another is its subcollection), since composition already
  means "a part lives and dies with its whole", which is what a
  subcollection path says; associations with one end to one object become
  paths checked to exist in the write's transaction. A query that reads
  another document is answered from copies the repositories keep in step
  in the same transaction, and a write that would rewrite more copies than
  one transaction holds is refused rather than split, so the copies are
  never stale: correctness over availability, as everywhere in qed. What
  Firestore cannot answer with the model's meaning (`or`, optional values,
  inequalities on two fields, an order other than the inequality's field)
  is refused when generating, with the reason, never approximated. Keys,
  immutability and roles are profile settings because the language has no
  words for them yet; each is recorded as a language change to make (steps
  36, 41, 45). Clients may read under rules made from roles but never
  write, because only the server checks the contracts and keeps copies in
  step. Experiment idea: count the writes per update that copies cost on a
  real model (fan-out), against the reads a join-free query saves.
- 2026-12-24, text formats. A downstream engineering application exposes
  248 tools whose texts have shapes (workspace paths, run ids such as
  `H-01`, steel grades). Decision: a format is a readable pattern in words
  (`an uppercase letter then "-" then 2 digits`), declared once by name and
  named by `written as`, not a regular expression in quotes. Reasons: a
  reviewer who does not read regular expressions can check it; the pattern
  is regular by construction (no back references, no look-around), so the
  gate can compute its shortest and longest texts and refuse a format that
  contradicts the length (`R.Format`), and every target matches it in
  linear time; one function writes it in the regular-expression subset
  Python, Rust, PostgreSQL and JSON Schema read alike. Alternatives
  rejected: a quoted regex (unreadable, dialects differ, ReDoS), a fixed
  library of formats (`email`, `uuid`; too closed for engineering ids).
  Lengths gain `at least` and `exactly`, and lists `at least N and at most
  M`, refusing the spellings that duplicate `one or more` and `optional`
  so that each construct keeps one canonical spelling. The SQL checks are
  added from the IR by the cartridge, as the transformation language cannot
  compute a regex; moving them into the PSM is open. Experiment idea:
  count, on the downstream tool set, the invalid inputs refused at the
  boundary before and after formats.
- 2026-12-24, commands as a model (step 56d). The command line's usage,
  the guide's table of commands and the MCP server's tool schemas were
  three hand-kept copies, and had drifted: six flags the parser read were
  in no help, one flag the help named was read by nothing, a summary sat
  under the wrong command, and the agents' table missed two tools.
  Decision: one model of instances (`model/self/commands.tuml`), its
  classes generated into Rust types by the self cartridge, its instances
  compiled in and decoded into those types, as the unit catalogue and the
  verb lexicon are read. Everything that is text is generated from it
  (help, tool list, both tables); the parsing of arguments stays
  hand-written, since slice patterns in Rust are shorter and clearer than
  any parser generated from the model, and tests compare the parser's
  source with the model both ways (commands in the dispatching `match`,
  flag literals per source file) instead. Alternatives rejected:
  generating the parser (a large change of a part that works, for little
  gain), and Rust constants generated from instances by the self cartridge
  (it generates types, not data; decoding the instances needs no new
  generator and keeps one path for every catalogue). The MCP tools are
  kept byte for byte by a test against the list as served before. Shared
  flags are one instance each (`--format` with the same choices),
  so a flag's spelling and value are stated once. Experiment idea: count,
  over the history, the commits that touched two of the three former
  copies to keep them in step.
- 2026-12-24, step 56e, interpreters as ports. Decisions: (1) the
  simulator, the procedure interpreter and the transformation engine stay
  hand-written, and their contract is a self model
  (`model/self/interpreters.tuml`) in which a call is an object (a
  `Firing`, a `Run`) and the rules of its class are the preconditions and
  postconditions. Reason: a bridge's contract is ranged parameters, but an
  interpreter takes a model and an object, which no range describes;
  recording the call reuses what self models already have (rules
  generated as Rust checks and Lean propositions) instead of a new
  construct. A contract is checked only when its preconditions hold, as
  Hoare triples are read. (2) The record is also the input of the Lean
  semantics (`qed-check --interpret` runs `Qed.Refinement.fire` and
  `perform`), so the back-to-back test and the boundary check share one
  format, generated from the contract on both sides. (3) The engine leaves
  the trusted base rather than being rewritten in qed: an interpreter
  needs unbounded recursion the action language leaves out, a stage-0
  interpreter would move the trust without removing it, and nothing the
  engine gives is believed unchecked (its run against the contract, its
  outputs against one oracle per transformation, the strongest the
  procedure gate proved sound). Experiment idea: seed faults in the
  interpreters (mutants of `fire`, `perform` and the engine's evaluation)
  and count how many the contract checks catch alone, how many only the
  back-to-back comparison with Lean catches, and how many neither.
  Result: the first back-to-back run (30 classes, 24,072 steps) found the
  trusted side wrong, not the ports: `Qed.Refinement` read both sides of
  `and`/`or` (an empty-list guard failed where C's `||` holds) and gave no
  meaning to `Repeat`/`Accumulate`. Both fixed; now 0 differences. A port
  checked against the semantics checks the semantics too, which argues
  for running every trusted definition against an independent executable
  one.
- 2026-12-24, step 56b, decision: patches are read by a parser compiled
  from the grammar that prints them, with the model language's parts
  (declarations, names, items) read by the model's own parser. Reasons:
  the head and operations of a patch are a small, regular language whose
  printing grammar already says everything a reader needs except where a
  part of the model language ends, and that is exactly what the model's
  parser knows; reading those parts with it, from the same tokens, gives
  the same extents, positions and errors by construction, so the two
  parsers can be compared on every input, errors included. The
  annotations a reader needs are classes of words (`TUML_DECLARATION`,
  `TUML_MODEL`), which print as they are, rather than new marks in the
  grammar metamodel; a word assigned (`what="operation"`) says which word
  a value is. Layout marks are read as spacing, since the hand-written
  parser reads tokens whatever the lines (indentation as an end marker
  was considered and dropped: it would refuse patches that read today).
  Decisions look at most two words ahead and are never undone, and
  alternatives that begin alike are read once (the `a, b and c` lists);
  the grammar check refuses what this cannot decide. Alternatives
  rejected: a backtracking reader of the grammar (no bound, errors at the
  wrong place), indentation-delimited declarations (a second notion of
  where a declaration ends). Result: no difference on 141 patches of the
  repository and 61 malformed ones (patches, positions, errors and what
  was expected). Not adopted (decision of the same day): reading all of
  them ten times costs 297.8M instructions by hand, 300.7M compiled
  without texts and 317.3M with them, and the rule was "at least as
  fast". The gap is the object the compiled parser builds before the
  patching's own; reading straight into the patching's syntax is the
  next increment. Two lessons: the shared parts dominate (the lexer and
  the declarations are nearly all of the work), so a generated reader of the head can only win
  by doing less, not by deciding faster; and remembering which word a
  test found, so that reading it does not try it again, is free since
  a second try never changes what was expected there.
- 2026-12-24, times. Python services on Firestore and MCP, and Rust
  services, need the times documents are created and changed, until now
  plain texts that nothing checked. Decision: two built-in types, `moment`
  (an instant in UTC) and `date` (a day of the calendar), one word each,
  compared only with `is before` and `is after` (operators `Earlier` and
  `Later` in the IR) and `is equal to`; numbers keep `is less than`. On the
  wire and in the canonical JSON a moment is ISO 8601 with a `Z` and a date
  `YYYY-MM-DD`; Firestore stores a moment as a timestamp and a date as its
  text, PostgreSQL as `timestamptz` and `date`, Rust services as `chrono`
  types (added to the service's dependencies only when used), and
  fixed-size targets refuse both with the reason. Reasons: UML, fUML, Alf
  and OCL have no time type, SysML v2 only an ISO 8601 string, so qed
  stays within their semantics by making times values that only compare
  and order; `time` was taken by measures and timed transitions, `date and
  time` would put `and` inside a type, and a separate comparison word keeps
  one spelling per comparison, checked by the gate's typing rules. Left
  open: "now" (`initially the moment of creation`), literals of times,
  durations and `latest first`. Experiment idea: count the review findings
  on models whose timestamps were texts against the same models with
  moments.
- 2026-12-25, step 56b, decision: the parser compiled from the patch
  grammar is adopted (`qed apply`, recovery, completion); the
  hand-written reader of a patch's head and operations is kept for the
  tests only, as the oracle of the back-to-back test. Reasons: it now
  reads straight into the syntax the patching applies (the parts of each
  object are made by the reader, values go to slots, and the Patches
  metamodel is made only when the texts are asked for), reads punctuation
  as tokens, and does not try again the first word of a declaration a
  test found starting. Result, reading every patch of the repository ten
  times (callgrind, release, less finding the files): 493.3M
  instructions by hand, 483.7M compiled (-2.0%; it was +0.7% with the
  conversion), 510.7M with the texts. The gain is not in deciding faster
  but in not doing twice what a test already did, which a generated
  reader can do systematically because it knows where each test was
  made. Recovery resumes at the words the grammar's operations begin
  with: `Change:` and `Use` now too, which the hand-written list had
  missed. Kept as an oracle rather than replaced by recorded
  expectations, because the corpus grows with every patch written
  (sessions, docs) and an oracle compares each new one without
  re-blessing.
- 2026-12-25, step 56b, decision: transformations are read from their
  printing grammar for their structure only; the values and conditions
  are left to the hand-written parser, named in the grammar (`? parsed
  term, condition, primary ?`, a new attribute of `PrintingGrammar`).
  Reasons: as printed, a condition begins with a value whose end only
  the words after it tell (`the x of the y is …`, `… followed by …`),
  the conditions reach themselves before reading a word (`all`, `any`,
  `compare`), the printing grammar distinguishes values by where they
  end (`open`, `closed`, `operand`, `primary`) and by tests that read
  nothing (`TUML_TRUE`), and a parenthesis opens a value or a group of
  conditions, which only its `otherwise` tells: no decision within two
  words, never undone, reads that. Writing a second, reading grammar of
  values would be the hand-written parser's precedence levels again.
  Result: on the 23 transformations of the repository (models, docs,
  Rust sources), the same transformation; on 48 malformed ones, 10
  known differences: messages where the hand-written parser says more
  than the grammar's words (`":" and the reason`), one optional part the
  parser enters on two words and the grammar on one (a label), and parts
  out of the grammar's order (derived, refusals, mappings), which the
  hand-written parser accepts and `qed fmt` reorders. Not adopted: not
  the same diagnostics, and 0.27% more instructions (1,427.1M by hand,
  1,430.9M compiled, reading them all ten times). Experiment idea: a
  printing grammar of values written for reading (precedence as rules)
  and checked to print the same, to measure what the ambiguity of the
  printed form costs.
- 2026-12-25, decimal ranges and excluded bounds. Engineering services
  check ratios (utilisations, stiffness factors) that are neither counts
  nor measures. Decision: plain decimals take ranges, and a bound may be
  excluded, written with the comparisons conditions already use: `from A
  to B` (both in), `greater than A and at most B`, `at least A and less
  than B`, `greater than A and less than B`; `at least A and at most B` is
  refused for `from A to B`, one meaning, one text. Bounds stay exact
  integers in the IR with the decimals written (`decimals`), never
  floating point. Integers keep whole, inclusive ranges, so the gate's
  integer proofs are unchanged (the integer interval of a range is its
  hull); a decimal effect is checked by an interval with open or closed
  exact ends, not proved, since the evaluator has no decimals. Not taken:
  interval notation (unreadable for the language's readers), `with N
  decimals` on plain decimals (it would either duplicate measures'
  fixed-point lowering or give one phrase two meanings). Every service
  target checks the bounds, PostgreSQL included (`CHECK`). Experiment
  idea: count the out-of-range values the database's `CHECK` stops in a
  service whose code was edited by hand against one generated with them.
- 2026-12-25, step 56f, range rules generated. The gate's rules of
  ranges, lengths and list sizes moved into `types.tuml`: two rules and
  three operations, the operations where a rule speaks of a pair (a type
  and a range) that is no single object of the metamodel. Decision: the
  gate's proposition is the generated function's result (`bounds t r =
  true`), so checkers and soundness proofs did not change, and the
  hand-written propositions were deleted only after the gate gave the same
  diagnostics byte for byte on every fixture and model (126 outputs).
  Lesson: a 64-bit parameter of a metamodel operation still needs a range
  (B.Contract), written as the IR's whole 64-bit range; the measure moved
  little (10 hand-written Lean lines), since what remains of the gate is
  inference (units, intervals) the model language does not state.
  Experiment idea: count, across the gate's rules, which are statable as
  rules, as operations, or not at all, and track the share per release.
- 2026-12-25, decimal ranges with one bound. A downstream engineering
  service checks utilisations (at least 0, and above 1 a failing check,
  not invalid data) and physical quantities with a single physical bound.
  Decision: a decimal's range may have one bound, written with the words
  of the two-sided forms alone (`at least 0`, `greater than 0`, `at most
  100`, `less than 1`); integers and measures keep both bounds, because
  fixed-size targets choose a width from them and the gate's integer
  proofs speak of closed integer intervals (R.RangeBound refuses `integer
  at least 0` with both bounds as the fix). IR: `Range` keeps its two
  integers and gains `unbounded` (the side with no bound), the bound
  written standing for both, rather than optional bounds, which would
  have touched every integer consumer (fixed-size cartridges, the
  embedded transformations, the integer proofs) for a decimal-only
  feature. The gate's decimal interval gains ends beyond every number
  (a product with a missing end is decided by signs, zero times it being
  zero); intervals of integers read such a range as none, as a decimal
  without a range. Experiment idea: among the checks of an engineering
  code (Eurocode, ASME), count the quantities with one physical bound
  against those with two, to weigh the two spellings.
- 2026-12-25, contained objects and unions. A record holding a record
  (a project's settings, an optional pin point) and a value of one of
  several shapes (an elevation that is `auto`, `none` or a list of
  heights). Decision: no new declaration words; a contained object is an
  attribute typed by a class without `reference to` (UML's composite
  property of multiplicity 1 or 0..1), a union an abstract class with kinds
  (UML's complete, disjoint generalization set), as qed's own metamodel
  already writes its IR. One new condition, the kind test (`the elevation
  is a ListedElevation`, Alf's `instanceof`, OCL's `oclIsKindOf`), and
  flow narrowing: an attribute of one kind is readable only where a test
  shows the kind (right of `and`, right of `or` after a negated test, the
  branches of a conditional value), else E.KindRead. S.Containment: every
  class contained exactly once is makeable (no cycle of required
  containment). Not enforced: a class contained in one class only, which
  qed's own metamodel breaks (`Expr` in many classes) and value semantics
  makes unnecessary. PostgreSQL stores a contained object as `jsonb`, not
  prefixed columns, so that one tagged JSON shape crosses every target
  (serde, Firestore maps, pydantic). Experiment idea: count, in models
  written by an LLM from the same prose, the rules that read a variant's
  field without a guard, with and without E.KindRead in the loop.
- 2026-12-25, objects owned by exactly one of two owners. A load carried
  by a floor or a wall; downstream, a project owned by a team or by a
  user's personal space, written until now as an id and a kind tag with a
  hand-written rule and no referential check. Decision: UML's `{xor}`
  constraint between the two associations, written where the class is
  declared (`A Project belongs to a Team or a PersonalSpace and has:`),
  rather than a reference typed by an abstract `Owner` with two kinds.
  Reasons: the owners stay independent classes (no invented superclass
  using up the single generalization); every store already has optional
  association ends as foreign keys or checked reference fields, so the
  construct adds one check where a reference to a union would add a new
  kind of reference to every layer; and PostgreSQL could not give a union
  reference one foreign key anyway. The cost, measured on the downstream
  queries: "every project a user can see" is two Firestore queries
  merged instead of one `in` over a single field. No new condition:
  which owner holds the object is `the team is present`, the test every
  optional end has. Gate: S.Owners, I.Owner (`Gate/Owners.lean`, sound).
  Experiment idea: in models an LLM writes from the same prose, count the
  hand-written rules tying an id to a kind tag with and without the
  sentence in the language reference, and the referential checks lost.
- 2026-12-25, an owner's objects, newest first. The downstream's first
  query over exclusive owners (`each Project such that the team is equal
  to the wanted, ordered by the updated, highest first`) needed no new
  construct: a parameter's type could already name a class, the resolver
  read `the team` as the end, and the gate typed the comparison. Only the
  targets lacked it. Decision: the meaning is OCL's (an absent end is equal
  to no object, differs from every one); PostgreSQL tests the nullable
  foreign key before comparing, which keeps SQL's third truth value out of
  the `WHERE` clause and still lets the key's index serve it (`COALESCE`
  would not); Firestore filters the reference field by the owner's path and
  declares the composite index, and refuses `!=` on a reference that may be
  absent rather than answer differently from the model. Observation: the
  gap between "the language can say it" and "every target answers it as
  the model means" was entirely in the cartridges; the gate needed no rule.
  Experiment idea: count, across the shipped fixtures, the queries the gate
  accepts that some store refuses, as a measure of that gap.
- 2026-12-25, step 54d, the C printer retired. The transformation
  `c-embedded.tuml` had written every function the printer wrote for a
  day; retiring the printer needed one more check than "the same bytes":
  that the printer never refused a model the transformation wrote (a
  refusal lost would let unsafe C through), and that its fallback for
  what the transformation does not write was never taken. Both were
  measured by running the two inside the cartridge over the whole
  workspace's tests (128 outputs): no difference, no lost refusal, no
  fallback. Decision: the oracle is not kept as code, as SQL's and WIT's
  are (some 3,000 lines would stay to be maintained), but as what it
  wrote: a digest per model text of the header and source, compared on
  every model whose text has not changed since. Reason: the oracle's
  value is the equality at the moment of retirement; after it, a
  changed model has no oracle either way, and the committed outputs and
  the compiled, Frama-C-proved C check it. SystemVerilog started on the
  same path with its package; its modules unroll lists into one register
  per position, which a transformation cannot say without a range of
  integers. Experiment idea: count the decisions per cartridge that need
  such a range (unrolling, bit widths, positions) against those a
  derived attribute over the bounded view states, to size the extension.
- 2026-12-25, where a name ends, as grammar data (step 56b, models).
  A multi-word name (`alarm count`, `The total flow of a Pump`) has no
  end mark: the hand-written parser stops it at words of the language
  and at phrases coded in Rust (`followed by`, `in` and a unit, `that`,
  `of`). Decision: the grammar states the phrases that end every name
  (`? names end before "followed" "by", "in" TUML_UNIT, "that" ?`, an
  attribute of `PrintingGrammar`), and the compiler adds each name's
  follow, computed from the grammar (two atoms of what its rule reads
  next), so `of` ends a derived value's name only before `a`/`an`, and
  nothing else in the Rust names a word. Reason: a follow set is what
  the grammar already knows, and a global list keeps the few phrases
  that are not a follow (a unit after `in`) visible in the model. The
  compiled model reader gives the same syntax and IR on all 392 models
  of the repository; not adopted, since it recovers per declaration
  where the hand-written one recovers per attribute (9 of 15 differences
  on 67 malformed models) and costs 8.9% more instructions (objects
  handed over by value, then made into the syntax tree). Lesson: the
  name-end problem is solved by data, recovery granularity is now the
  gap. Experiment idea: count, on LLM-written malformed models, how many
  errors a per-attribute recovery reports that a per-declaration one
  hides, to weigh adopting with that loss.
- 2026-12-25, the projects a user can see. The downstream's third query
  (the projects of a user's personal space and of every team they are a
  member of) also needed no new construct: `there is a member of the
  members of the team such that …` (a quantifier over another object's
  list) or-ed with `the user of the space is equal to the wanted`, which
  the gate already typed. A membership test against a list gathered from
  other objects was considered and dropped as a second spelling. Firestore
  has no joins and no `or` across fields, so the cartridge plans it: each
  branch apart, lookups (a collection group for the members, their
  parents' paths), `in` in chunks of 30, merged by path and sorted in
  memory, which trades composite indexes for reading every answer before
  the first is returned. Observation: the plan is derived from the shape
  of the condition alone (navigation, quantifier over a contained list),
  so its cost can be stated in the guide in terms of the model's
  multiplicities. Experiment idea: give an LLM the same request with and
  without qed, and count the reads of its hand-written plan against the
  generated one on the emulator.
- 2026-12-25, security of generated code planned (step 58, asked by the
  maintainer). Decision: static tools per language are the floor, and the
  model carries what they cannot know (which values are sensitive, which
  inputs have no bound), so that leaving a secret out of a log is a
  property of the generator and not a finding of a linter. Observation
  that started 58a: the ruff checks of the Python packages had always been
  skipped in CI, because no runner had ruff, and the job was green (the
  MCP server's checks were in no workflow at all); a skipped check must
  fail where it is expected. First measure: ruff's
  security rules and `gcc -fanalyzer` report nothing on the committed
  outputs. Experiment idea: the same requests given to an LLM with and
  without qed, both outputs run through the same scanners and the same
  hostile tests with a canary, counting findings and leaks per target.
- 2026-12-25, step 36, actors and rights (decision). Who may do what is
  now in the model: actors (UML's, with generalization written `is an
  actor and a kind of X`, not the class's `is a kind of X`, so that one
  sentence has one reading without knowing every actor first), holders
  (where the caller's identity is found: a text attribute, a membership
  in a composed list with a condition, every caller, or the credentials)
  and rights (actions or queries on a class, through an association end).
  The roadmap had kept data-driven permissions out; memberships were
  taken in because the downstream application's teams are data, and
  writing them in the model is what lets the gate check them and the
  store enforce them in the same transaction as the write. Rights only
  add, so no conflict resolution is needed. Targets that cannot check
  rights refuse the model (secure by default) rather than ignore it.
  Experiment idea: seed authorization faults (a right dropped, a holder
  condition inverted) in a hand-written Firestore store and in the
  generated one, and compare how many the emulator suite of each finds.
- 2026-12-25, a reviewed access check. The first generated checks of rights
  passed the gate, the linters, strict types and their own tests, and read
  `caller=None` as a trusted server. An unauthenticated user's identity is
  `None` in most frameworks, so the store failed open. Three more findings of
  the same reading: a right to create given to every caller let anyone make a
  space in another's name; values copied from a referenced document escaped
  its right to read; refusals repeated the caller's identity. All were fixed in
  the generator before release. Lesson: a check derived from the model is as
  good as its defaults, and defaults belong to the generator, where one review
  serves every system. Experiment idea: ask an LLM for the same access control
  by hand, several times, and count which of the four faults each has.
- 2026-12-25, two faults of trust found by a downstream project and by a
  reading of our own output. (1) A model's description was pasted into a
  Python docstring unescaped: three quotes ended it and the rest ran as code
  on import. The rule existed (one module is the only sanctioned way to emit
  a description) but nothing enforced it on a new cartridge; a hostile-text
  test per cartridge now does. (2) The Lean gate decoded a model and dropped
  the fields it did not know, so a gate built before a feature reported as
  checked a model that used it; the downstream project met it as a right the
  current gate refuses. The gate now compares what it read with what it
  understood, and `qed` refuses a gate without that check. Lesson: "the gate
  passed" is a claim about a pair of versions; a checker must fail on what it
  does not understand, or its proof covers less than its answer says. Design
  note: rights on parts follow containment to the nearest end of the name,
  with no path in the sentence.
- 2026-12-25, rights met a real matrix. A downstream project wrote its five
  roles in 117 lines, one sentence per actor, object and owner, checked and
  generated without help. Three findings. Ends are written, not inferred
  (`of its team`), because an inferred end grants access when an association
  is added. Additive rights cannot say "only as oneself", which every
  authored object needs, so the store imposes it wherever an attribute names
  a holder. Rights are per object: a reviewer who may only accept or reject
  a hypothesis still needs server code, which argues for rights on events of
  a state machine in stores (the acceptance is an event). Experiment idea:
  the same matrix as prose to an LLM writing Firestore rules by hand; count
  the grants that differ from the intended table.
- 2026-12-25, who did it is not a field to fill in. A downstream project's
  audit trail (who accepted a hypothesis) was a plain text that any caller
  could set to any name; the generated code was correct and the record
  worthless. `, the caller who creates it` states provenance where the
  attribute is declared; the store derives the value, the refusal and the
  immutability from it. Spelling chosen with the downstream project before
  building, with three questions that fixed its semantics (does it change,
  may it be left out, must the server give it). Experiment idea: ask an LLM
  to add an audit trail to a store and test whether a caller can sign as
  someone else.
- 2026-12-25, testing that text stays text. Two injections through a model
  had passed review, linters and types (a Python docstring, a Rust raw
  string around SQL that was itself escaped correctly: the hole was between
  two languages). The test that now covers every target needs no list of
  attacks per language: generate from a harmless and a hostile version of
  one model, take out comments and strings, and the code must be equal. It
  is a noninterference property: free text must not influence code. Only a
  small lexer per language is trusted. Experiment idea: apply the same test
  to hand-written and LLM-written template generators, and count holes.
- 2026-12-25, pages before projections. Asked for its concrete cases, the
  downstream project that had listed "projections" needed pages: whole
  objects were small, histories were long. `in pages of at most 50` states a
  bound callers count on; the generator derives the cursor (the key and the
  path, so ties neither skip nor repeat), its validation, the extra row that
  tells whether more follow, and the indexes. For a query merged from
  several, the first n + 1 of each branch contain the first n + 1 of the
  whole, so the cost of a page no longer grows with the data. Lesson for the
  method: ask for the screen, not for the feature. Experiment idea: have an
  LLM write cursor pagination over the same merged query, and test ties at
  every page size.
- 2026-12-25, a stand-in must be stricter than the real thing. The in-memory
  Firestore used for quick tests ignored a filter operator it did not know;
  the test failed for that reason, and only reading why showed a fault in
  the generated order of ties (Firestore orders by the field an inequality
  filters), which the stand-in would have hidden. It now refuses operators it
  lacks. Same lesson as the gate's: a checker that passes over what it does
  not know is worse than one that stops.
- **The hardware generator as a model transformation** (2026-12-25). The
  SystemVerilog generator went from 1,900 lines of Rust to 500 lines of
  controlled natural language and 240 of Rust, in six slices, each compared
  byte for byte with the Rust it replaced on every model at hand. What the
  language lacked and gained: numbers from one to another, the first line of
  a text. What it still lacks shows in the text: no function with a
  parameter, so an expression on the registers and the same on the next
  values are written twice, and an escaped name is spelled out where it is
  used. Refusals written as sentences are checked on every object, so all
  are reported; code that builds as it goes stops at the first.
- 2026-12-26, a default that is named, not silent. Asked whether the tool
  could know that a name needs a sensible maximum length, we rejected both
  easy answers: a silent default (the model means more than it says) and a
  guess from the attribute's name (a `name` may be a ship's). A kind is
  written in the model (`email address`), brings its length, format and
  protection mark, and is overridden with the words the language already
  had. The IR records which parts the value states itself, and the proved
  gate checks the others against the kind, so the expansion is not trusted.
  Two concepts became one: a text format is a kind that says only its
  pattern. Experiment idea: give LLMs the same requirements with and without
  the catalogue, and count missing limits, formats and marks.
- 2026-12-26, from a process to a library. Taking the `qed` command apart
  into a library showed what the process had hidden: a sentence of 500
  operators overflowed the stack, a value nested in powers was printed in
  every way there is, and 40 derived values, each twice the one before it
  (one kilobyte of text), asked for more memory than exists. A process that
  dies says little; a library takes its host with it. The growth of a model
  is now computed before it is written out, by the same walk with sizes in
  place of values. The bindings are generated from a model of the interface
  by one transformation and one printing grammar per file, with no Rust
  written for the generation but the list of the files; what a grammar lacks
  is writing one list twice, so the model of the interface repeats it.
- 2026-12-26, a generated parser earns its place by its errors, not by
  what it accepts. The parser compiled from the printing grammar read
  every model right for a day before it could replace the hand-written
  one: what it lacked was how to call a part, what a choice expects, where
  to resume. All three turned out to be data of the grammar: a phrase
  before a part, the last alternative of a choice, and the `-` that begins
  an item. To compare errors we broke 82,000 texts in one word each and
  asked for an order, not for equality: an error is as good when it is at
  the same place or further (what comes before is then a prefix the
  grammar has), names all the other names and offers all it offers. Eight
  kinds of difference remained, each the hand-written parser's fault, and
  the same test showed the hand-written completion offering declarations
  in the middle of a line. Experiment idea: the same order on the errors
  of a parser an LLM writes from the grammar.
- 2026-12-26, what a type protects. Personal data as a type that is not a text
  was meant to make a leak into a log an error of types. It does not: loggers
  and f-strings take any object, so mypy accepts them. What it catches is every
  use as a text (an argument, a concatenation, a join); what protects the rest is
  that the value prints as a mark. Measured by a file of 23 wrong uses that the
  checker must report, one line each, beside the lines it is known to accept.
  The same generator, two transformations of 540 lines in all, writes the types of
  a user's model and those of qed's own IR, which keep all 61 IR files of the
  repository byte for byte: the self-application is the test with the most cases,
  and it found faults (a reference to a class of another model, a class named
  as one of Python's) that the examples written for the purpose had not.
- 2026-12-26, merging what a model says. A three-way merge by element and
  property, with the rules read from the metamodel (what has an identity, what
  is a list, what is a value), does 233 of the 305 merges that Git stops on, in
  656 cases made of changes recorded in this repository, and asks about none
  that Git merges. The other half of the claim, that Git accepts what the gate
  refuses, was not seen once: qed's own models hold few rules that two changes
  can break together, and pairs whose patches do not apply to one text were left
  out. The made example (one side narrows a range, the other adds an effect that
  leaves it) shows it can happen, not how often. Experiment idea: the same
  measure on domain models with ranges and state machines, with changes written
  by agents who do not see each other.
- 2026-12-26, a sound gate that said nothing. Every rule of the gate had a
  soundness theorem and `sorry` failed the build, yet the gate accepted wrong
  models. The theorems were true and empty: decimals had no value in the
  semantics, so "every value is in range" held of no value; an equality derived
  for a nested type is opaque in Lean, so a theorem that two procedures are the
  same said only that an unknown function returned true. Neither shows in the
  list of axioms. What found them was asking more of the same proofs: that two
  evaluators written for two purposes agree, and that a machine which steps from
  a valid state reaches a valid one. The second failed on an attribute set
  twice, on a list emptied below its minimum and on a text added to a list, each
  accepted for months and each covered by its own theorem about another
  question. A proof status per rule, compared by a program with the theorem's
  form, and a search for opaque functions in what a theorem concludes, now keep
  it so; that search found a third case the day it was written. Experiment idea:
  measure, on other verified checkers, how many theorems survive the question
  "which definitions in the conclusion can the kernel unfold?".
- 2026-12-26, a proof that accepts wrong code. Three wrong versions of an event of
  the pump (another value changed, the wrong state, no effect at all) keep "every goal
  proved" under Frama-C, because the generated contracts state validity and refusal,
  and not what success does. The existing self-test, one weakened guard, could not
  show it. The lesson for the comparison: report with every proof the share of
  deliberate faults it finds, by kind, beside what tests derived from the same model find.
  Generated contracts are the easy case, since the model says the whole effect.
- 2026-12-26, one absent value, two meanings. Building an evaluator of rules on
  facts showed that `the kind is not equal to Choice`, of an object without a
  kind, holds for the gate (nothing is not Choice) and fails in the generated
  services (a comparison holds only of a value that is given). Making the gate
  follow the services refused a model of qed itself, whose rule relies on the
  other reading. Neither proofs nor back-to-back tests had seen it: each side was
  compared with a reference of its own. A third implementation, compared with
  both the documentation and the gate, did. Decided the same
  day for the documented meaning, which qed's generated rules follow too: the gate
  was the only one that did not.
- 2026-12-26, what a second language costs. The types of a model's data were
  made for Python in two steps, so that another language would need only the
  second. TypeScript was the test. The first step changed by one attribute
  (whether a whole number may be beyond what a double holds), which Python had
  not needed; the second is 2 transformations and a grammar, of about the
  length of Python's. What did not shrink is the text that is the same for every
  model: twice Python's, because TypeScript's types are gone when a program
  runs and its library has no exact decimal, no JSON reader that keeps large
  numbers and no moment finer than a millisecond. For the library, whose
  interface is a model, the second language took four grammars, no change of the
  model or its transformation, and some 350 lines by hand for threads, stopping
  and errors. 93 cases of JSON hold the two
  languages to each other; writing them for the second found a fault in the
  first: eleven characters that Python's reader accepted and would write as a
  billion digits. Experiment idea: a third language with
  another object model (Java), to see whether the first step holds.
- 2026-12-27, a review that was silent. The review of a change is what a person
  trusts when they do not read the model. It listed kinds of elements by hand, and four
  kinds added to the language since (rights, actors, preferences, the readings of
  associations) were in no list: a patch that let everybody delete a project was shown as "No changes."
  No test could fail, since each test names what it expects. The merge, written later,
  reads from the metamodel what an element has, so the two compared on every pair of models of
  the sessions gave a test that names nothing: what the metamodel says differs must be told. Experiment idea: seed one change
  per property of the metamodel and measure how many a review tool, or an LLM asked to summarise a
  diff, tells.
- 2026-12-27, a proof measured by what it refuses. The same list of small mistakes,
  made in the procedures before any printer, goes into the C and the SystemVerilog,
  under contracts generated from the unchanged model. Before the contracts said what an
  event does, Frama-C proved 81% of the C that behaves otherwise (373 of 463 faults
  passed, all with "every goal proved"), and the formal check of the circuits
  passed 278 of 306. After, 18 of 463 and none. The cost was 205 goals more on
  1,734 and longer contracts, not weaker models. Three lessons. (1) The tests derived from
  the model found most of what the old proof missed, but not 21 faults, on objects far
  from the start; the proof now finds 19 that they miss: neither replaces the other. (2) Faults that change nothing
  (38 of 501) must be proved to, by something that shares no code with the generator, or the score
  is a guess. (3) A mutant found by nobody was a real hole in our own tests: a
  rule missing from the generated check cannot show, because events never break
  rules. Technique worth a line: an ACSL logic function may have the name of the C
  function it specifies, so one translation of expressions serves the code and its
  contract, and `*self == {\old(*self) \with ...}` states the whole frame in one line, lists
  included, where an equation for each element kept timed out. Experiment idea: the same faults under
  contracts an LLM writes for the same C, scored the same way.
- 2026-12-27, a grammar for decoding is another artefact than a grammar for reading. The
  patch grammar, exported as written, was right on paper and checked with a Lark parser in CI.
  In the engines that constrain an LLM: one refused every patch at `version 1.` (its
  lexer never goes back); two took up to 7 s for one token, because spaces between words were
  optional and a name of n letters had 2^(n-1) readings, all tried for each token of the
  vocabulary; and names could hold the words of the language. Requiring the space and spelling
  "any word but these 33" letter by letter cut the mean cost of a token by 20 (llama.cpp) and 3
  (XGrammar), and texts with a space dropped that pass the grammar and not the parser from 163 of 188 to
  4. It also showed a hole in the normative grammar, since a name that may hold
  `of the` had covered a missing production: a check that only asks "is every valid text
  accepted" cannot see such a hole while the grammar is too wide; narrowing it does. No LLM was
  needed for any of this. Experiment idea: with a real tokenizer and a model, how much
  probability each version of the grammar takes from the token the model prefers.
- 2026-12-27, one meaning, two readers. The generated C and the generated SystemVerilog are proved to do
  the same without comparing them with each other: each is compared with one meaning of the model, written as
  SMT-LIB from the procedures by code that shares neither the transformation engine nor the
  printers. CBMC keeps a call of an undefined function whose name starts with
  `__CPROVER_uninterpreted_` as a function of its formula; replacing that declaration by the meaning's
  definition puts the same text beside the formula of the C and beside the one Yosys writes, and nothing
  is translated twice. Four lessons. (1) The first version was wrong and looked right: it accepted a C in which two
  answers had one code, since it decoded codes by name. Only running the tests derived from the model on every
  mistake the proof accepted showed it. A judge needs a second judge, also when it is a proof.
  (2) Written over 64 bits, "to be safe", the meaning of a sum over eight values was not settled in minutes; over 32
  bits, as the code calculates, with the absence of overflow proved apart, it takes seconds: the solver
  sees the same additions. (3) The choice of the solver's steps mattered more than the solver's time limit. (4) On 673
  faults in the C and 495 in the circuit, the proof and an independent one on the procedures agree on every
  one that both settle (four are not), the 61 that change nothing included. (5) Of 24 mistakes made everywhere, as a
  wrong printer would, 9 pass the proof of their own target, whose contracts come from the same printer. Experiment idea: the same meaning beside the formula of C an LLM wrote for the
  model, to say where it differs, not only that a test fails.
- 2026-12-27, agreement is not correctness, a second time. The transformation that writes the `no_std` Rust
  gave the printer's bytes on every model at hand at its first complete run (114 of 114, then 122, then 581 distinct crates
  of the tests). The model written to break it found, in both, nothing the other had not: compiling what it
  gave found three kinds of model whose crate had never compiled and three lints. Two generators that
  agree on a corpus share its blind spots; the corpus has to grow by what is hard to name, order and nest,
  and its outputs be compiled, not compared. The transformation was right sooner than the printer because
  it asks about values (does this read the object?) where the printer searched its own text for `self.`.
- 2026-12-27, two meanings of "one after the other". UML runs what states do on the way as steps in time;
  qed's effects read the object as it was before the event, which is what makes ranges, postconditions and
  circuits checkable at once. Substitution joins them: each value is written in terms of those before
  it, and Lean proves that the flat machine so made does what the nested one means, on every event
  (`flat_fires`). What had to be refused for the proof to go through is short and says something to a
  person: in one event, nothing reads a list that was changed, nor the result of a call. Writing OMG's own
  tests in the language found the one place where our reading of a sentence was not theirs: a
  transition from an inner state to the state around it (Transition 011-C), which PSSM neither leaves nor enters
  again. Of 104 cases 15 could be written; the rest is a list of what is missing, by how many cases need
  it, which is a better order for a roadmap than a table of features.

## 2026-12-27: one grammar prints, reads and edits a format

A printing grammar (step 54b) says how an object is written, layout included; read by
an interpreter, the same grammar gives the object back (step 50). Editing without loss
then needs no third description of the format, and no tree that keeps every
space (as concrete syntax trees and lenses do): a changed record is printed anew, read
back with the place of each value, and only the text of the changed values is moved to
the places they have in the old record, which was read the same way. The result is read
again and compared with the record meant; if it differs (a value that was absent has no
place of its own), the smallest choice of the grammar that holds the value is moved, and
at last the whole record. Correctness rests on the reading back, not on the choice of
place, so the method is short and a wrong guess costs only layout. Records of kinds the
metamodel does not describe are kept as text, with the references in them found by the
class of words that names records: enough to refuse the removal of what they use, and
to say that nothing is known of what a change does to them.

Experiment to do: on exchange files of several programs, the share of edits that move
values alone, a choice, or the whole record.

## 2026-12-28: what a second program says of an edit

The edits of buildings in IFC files (step 50) copy what is shared before they change it, by a rule that
knows nothing of the kinds of records: whatever else refers to a record makes it shared. The rule is short and right in every
file tried, and yet a first version was wrong in one kind: a placement copied once for a wall, its hole
and its door satisfied it, and broke a rule of the older version of the format that is stated as
an inverse (a placement places one thing), which no record shows. The package measured its own result
and found it as asked. Only a validator that shares no code objected, and it objected to our
hand-made test file as well. A record that was written back with two attributes too many passed for the same
reason in the opposite direction: the judge looked at the files after the edits, not at those after their
undoing. Lessons: a check of the result by the code that made it finds wrong sizes, not wrong forms; and what
the judge does not look at is where the next fault is.

## 2026-12-28, later: a report that is true and leaves things out

The judge of the edits of IFC files (previous note) found nothing wrong with a wall that moved away from its floors and its
beams. All it was told was true; it never asked what it was not told. The first user saw it in the first drawing.
The promise "what an edit makes wrong is changed or listed" has two halves, and a check of the list
tests one. The other needs a definition of *what could be wrong* that comes from outside the list: here, a body
with a face in the place that changed which does not run along the way of the change. It is short, needs no kinds of
things, and written twice, over the numbers of the file in the package and over triangles in the judge, it can be compared: the program of
before left out every thing that was touched; now, in 170 edits of holes and 29 moves of walls, none of 195 is, and 233 are
told: bounds that are too wide, and rooms that changed besides those named.

To carry over to qed's own reports (the review of a patch, the lift of an edit): for each, say what would make a
report incomplete, and compute that by another way than the report.

## 2026-12-28, later: qed's own tests are a product of qed

Decision (the maintainer): by the self-hosting principle qed generates its own tests as far as possible, ideally
all. What its models state (requirements, rules, state machines, contracts) gives tests with their expected results
computed from the model; what they do not state is said as a test in the model, in the controlled language, with a
trace to what it checks. Reason: a test written by hand in the host language is, like hand-written code, a place
where intent and check can drift apart, and the models are already the one place that people and the gate read.
Experiment to run: count qed's tests as the code is counted, by kind (generated, said in a model, by hand), and
see whether the hand-written part shrinks as the language of tests grows (65g to 65i).

Added the same day: code coverage is measured and kept from falling (65j), for qed's own code and for the code it
generates. Reason: coverage shows where tests do not look, which tells whether tests are missing or code is not needed;
a floor that only goes up keeps the answer true as qed changes. It is a signal read with the list of unreached code, not a
target, and it is paired with a check that tests can fail (mutation), since a test that checks nothing covers a line for nothing.

## 2027-01-01: the paper against the field of 2026, and a plan for several years

Asked by the maintainer: a roadmap for several years that makes qed complete, generic and competitive, and a
better paper. Written: [the plan for the years to come](../roadmap/long-term-plan.md) (steps 66 to 90) and
[the field at the end of 2026](../research/field-2026.md).

Decisions, each with its reason:

- **The rival named in the introduction is spec-driven development**, no longer only "agents that edit code".
  Reason: it is what people now choose instead of a model, and its first independent measurements (decay,
  rare revision, no fewer defects) are the strongest argument for a source that the code is computed from.
- **The paper says what qed does not do.** A paragraph of three measures not in its favour (translation of
  open-source files, OMG's state machine tests, the hardware census) and a limitations section led by intent:
  the gate proves consistency, not that the model is the one meant. Reason: the literature on formalization
  measures exactly this gap, and a reviewer will ask.
- **Generators are called validated, not verified.** The checkers are proved; the generators are checked on
  each run. Reason: the verified Lustre compiler is the standard a reader will hold the word to. A proved
  generator for the bounded language is step 82.
- **No result with an LLM is claimed.** The evaluation is the deterministic results; the comparison is a
  protocol in outline, to be written and dated before any run. It stays after self-hosting and the five
  languages (decision of 2026-12-31).
- **Every source new to the bibliography carries how far it was read.** Abstracts only, from the publishers'
  own records; one from a search summary. Reason: a number from an abstract is the authors' claim. Each
  must be read in full before submission, and the `note` fields removed then.
- **The plan has gates, not dates.** Four periods, each ended by measures the maintainer reads. Reason: one
  maintainer, and results of step 68 that may change what follows.

New claims to support, beside the ten above:

11. The code generated from a model cannot contradict it, where code written under a prose specification
    does. Evidence: the decay measure applied to the three arms after fifty changes (step 68e).
12. A change through qed is more often what was meant, not only accepted. Evidence: the two figures of
    step 78e; this claim may fail.
13. A new target is added by people outside the project without changing qed. Evidence: generators kept
    elsewhere that pass the kit (step 70).

Experiment ideas added:

- qed's own history as data: how many commits change a model and its generated files together, against the
  29.7% of specifications in more than one commit reported for spec-driven repositories.
- the public tasks on money, time, retries and access as a first comparison: which of their named rules can
  a qed model violate at all?
- qed's soundness proofs offered as tasks to provers trained on mathematics: a repository-scale set with
  few dependencies per obligation.
- the cost in context of teaching the language (grammar, examples) against the saving of a small model:
  the break-even size of a system.

## 2027-01-01: the tests of a self-hosted generator, measured by origin (step 65g)

The self-hosting measure counted lines and set tests apart, which hid that none of qed's own tests is generated.
They are now counted as cases by where they come from: derived from a model, said in one (recorded
sessions), or coded by hand, with a reason for each group. The first figures are 0, 264 and 1,425. Nothing
refuses a growing number of coded tests: more tests are good, and a limit would reward writing fewer. What
is refused is a test that no group accounts for. Experiment: the three figures before and after step 65h,
beside the coverage that each origin reaches alone.

## 2027-01-01: scenarios are run by the gate, not only turned into tests (step 65h)

- A scenario must come true on the model before any test is made from it, run by the semantics that the
  procedures are proved to refine. So a test made from one can fail only because of the code, and an
  accepted example refuses a later change that contradicts it.
- Refused is told apart from wrong: a value outside its range or a broken rule is an error of the
  scenario, never a refusal. Otherwise a badly written example would pass for the wrong reason.
- The semantics gives a fixed value to expressions that fixed-size targets refuse. A scenario that would
  read one is refused (`Scenarios.covered`), since it could come true by that value.
- Left out: several objects, texts, and operations called in a condition.

## 2027-01-01: other human languages connect to the sentences, not to English (step 75d)

English is one way of writing the structure of the sentences. A second language written as a translation into
English would lose what English does not mark (gender, agreement), would point errors at a text nobody
wrote, and would put two translations between a text and its model. What is shared, for maintenance, is the
structure, the model, the gate and the generators. Experiment: the lines a second language adds, and how
many sentences must change in the shared layer before it can be added.

## 2027-01-01: examples are run by the meaning of the model (step 65k)

- The gate decides whether a text is of a kind by a matcher proved to say exactly what the meaning of the
  pattern states, both ways (`FormatGate.isOne_iff`): `is not one` needs completeness, not only soundness.
  The matcher follows the ends a repetition can leave, one of each, so its work is bounded by the length of
  the text; a repetition without a most needs no more rounds than its least and one for each character.
- What the gate cannot run it says, as a warning, and does not count as passed: an operation somebody
  else provides, and cases that read a list or an object. Experiment: how many examples of real models fall
  there.
- No name for a group of examples: they are of one operation or kind, replaced and removed whole.

## 2027-01-02: an uncertain measurement is a fact between two ends (step 48, point 5)

- The limits belong to the value a program gives, and not to the attribute: two readings of one height have
  their own. So nothing in a model changes, and a rule is written once for exact and for measured values.
- A rule has three answers because the evaluator already decides only what no value within the bounds would
  change; a measurement narrows the bounds that an unknown value has from its attribute's range.
- A standard deviation is refused as a limit: nothing is certain beyond it. Who gives the fact chooses the
  multiple and says so in its source.
- Each value is taken by itself, so what two readings share (one tape, one offset) is not seen: an answer may be
  undecided when it need not be, and never wrong. Experiment: how often that happens on real buildings.

## 2027-01-02: what a person means by "about" (step 55)

- `about 12` is a number between 11 and 13: one unit of the last digit that is not a zero, so `about 1200` is
  within 100. The maintainer's reason: people use the word, so a reasonable reading should exist. It is said
  back to the person, who can put it right.
- The two mistakes are not equal: a range too wide leaves a rule undecided and the value is asked for again; one
  too narrow decides it wrongly. So where two readings are possible the wider is taken.
- The questions are the undecided results turned round, without a second analysis of the rules. Experiment: how
  many answers an interview needs in this order, against the order of the model.

## 2027-01-02: a check that could not fail (step 56c)

- The tests of rustfmt-clean Rust ran `rustfmt --check` on standard input, which exits 0 whatever it finds. They
  had passed since they were written, and 280 distinct files of 294 services were not clean. They were found only by
  comparing two generators: the new one differed from the old, and neither was what rustfmt writes.
- So a check is itself tested with a case it must refuse. Experiment: how many checks of a project still pass
  when what they check is broken on purpose.
