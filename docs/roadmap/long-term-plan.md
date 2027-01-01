# The plan for the years to come (steps 66 to 90)

Written on 2027-01-01 at the maintainer's request: make qed a complete, generic tool for generating systems
from models, able to stand beside the coding frameworks of its time, with a plan for several years.

This page is a plan, not a promise. Nothing in it is started. The maintainer chooses what is done and when;
the [order agreed on 2026-12-31](#how-this-fits-what-is-already-agreed) comes first. A step gets a file of its
own, as steps 28 to 65 have, on the day it starts.

The research it rests on is in [the field at the end of 2026](../research/field-2026.md).

## What the three words mean

A goal that cannot be measured cannot be reached, so each word has its measures.

| Word | Meaning | Measured by |
| --- | --- | --- |
| **Complete** | From a requirement to a system that runs, is proved, deployed and operated, and back. Every kind of artifact (data, behaviour, interfaces, screens, tests, deployment, documentation, migrations) and every moment of a system's life (new, changed, migrated, retired) | The share of a real system's lines that are generated or under a contract (step 73); the kinds of change that `qed plan` can state before they are made |
| **Generic** | Any domain, any target language and platform, any modelling standard in and out, any agent and any LLM, or none | The number of generators kept outside qed that pass the conformance kit (step 70); the standards read and written with their conformance suites (step 67); the engineering domains with a working case (step 87) |
| **Competitive** | Chosen over an agent that edits code, over a prose specification, over a low-code platform, by somebody who has compared them | Public benchmarks with baselines and costs (step 68); the time from an existing repository to a first verified change (step 72); studies with people (step 68h) |

## Where qed stands

Stated as on 2027-01-01, from the repository.

- **Language.** A controlled natural language with one canonical spelling, patches in the same language,
  grammars exported for constrained output and tested in three engines.
- **Gate.** 150 rules in 16 families, each with its specification, checker and soundness proof in Lean 4;
  gates for platform models, target models, views, traces, grammars and the language itself.
- **Generation.** Fourteen generators (services in Rust, SQL, deployments, embedded C, hardware, `no_std`
  Rust, WebAssembly, Python servers and stores, typed packages in Python and TypeScript, web applications),
  most of them transformations written in qed's own language.
- **Round trip.** `qed lift` turns an edit of generated code into a patch under the lens laws, and reads
  OpenAPI contracts, design tokens and state machines in open-source code.
- **Change.** `qed change` (the loop), `qed plan` (what a change will do, before it is made), `qed ask`,
  review pages, merging by element.
- **Evidence without an LLM.** [Benchmarks at a glance](../benchmarks/summary.md): repair rounds, faults
  found by proofs, tokens of a model against its code, speed.
- **Self-hosting.** qed's metamodels, rule catalogue, language, processes and most generators are qed models;
  the parser, the lifter, the command line and the Lean gate are still written by hand
  ([step 56](56-self-hosting.md)).
- **Use.** Two downstream projects: a building-design tool and a web page of a service for houses.

What is missing for the three words: no result with an LLM against another approach; three languages for
services out of the six most used; no entry for an existing code base beyond a few idioms; behaviour limited
to state machines, rules, queries and operations without concurrency or time; proofs of the checkers but not
of the generators; one maintainer.

## What the field asks

Seven findings from [the research note](../research/field-2026.md), each with the steps that answer it.

| Finding | Answer |
| --- | --- |
| Prose specifications drift from the code and have not been shown to reduce defects | The model is the source, so nothing can drift from it: measure it (68e), and take in the specifications people already wrote (72d) |
| Whether a specification says what was meant is the open problem | Meaning checks: paraphrase, examples, the question that tells two readings apart (78) |
| LLMs prove little where automation is weak | No proof at the time of a change; provers behind one port for what a model needs of its own (81) |
| A model is what people and agents check a generated system against, recovered where there is none | A model from what exists (72), generated and written code side by side (73) |
| Research on LLMs and models has few baselines and seldom reports cost | Baselines and costs in every result; migration, language engineering and metamodels as contributions (66d, 75, 90) |
| Trusted generators exist in one domain each | Generators proved in a framework for many domains (82), with evidence for regulated work (83) |
| The harness around an LLM changes the result | The same agent with and without qed's tools (68d) |

## What stays as it is

These are qed's invariants. No step below may weaken one.

1. An LLM writes patches to models, never generated files.
2. Nothing is generated from a model the gate has not accepted.
3. The same model, profile and version of qed give the same bytes.
4. Every construct has one spelling; a person who is no developer can read a model.
5. A rule the gate reports has a specification and a soundness proof.
6. qed is made with qed, and regenerates itself byte for byte.
7. Everything works without an LLM, and with any of them.

## The four periods

Each period ends with a gate: a short list of measures the maintainer reads to decide whether to go on, to
stay, or to change the plan. Years are an order, not dates.

| Period | Name | What it reaches | Gate at its end |
| --- | --- | --- | --- |
| 2027 | Finish and prove | qed 1.0: self-hosted, the five languages in full, a language that stays, the first public comparison | 1.0 released; fixed point from models alone; five conformance suites pass; one comparison published with baselines and costs |
| 2028 | Generic | Generators kept by others, the main languages and platforms, a way in for existing systems, behaviour in full | Three generators kept outside qed pass the kit; a real repository reaches its first verified change in a day; two projects not ours use qed |
| 2029 | Trust at scale | A proved generator, evidence for regulated work, operations as models, models of 100,000 elements | The C generator proved for the bounded language; one qualification kit reviewed by an assessor; a model of 100,000 elements checked in a second |
| 2030 to 2031 | Domains and standing | Engineering domains with partners, a community that carries qed, long-term support | Three domains with a partner each; maintainers from more than one organisation; a 2.0 with long-term support |

## How this fits what is already agreed

The order agreed on 2026-12-31 is unchanged and comes before everything here:

1. Stored data and callers in `qed plan` ([step 64](64-plan.md), 64b then 64c), then a release.
2. Coverage of the harness, then tests from requirements ([step 65](65-tests-from-requirements.md), 65g, 65h).
3. Self-hosting completed ([step 56](56-self-hosting.md)).
4. Alf, fUML, OCL, SysML and IFML in full ([step 42](42-uml-and-omg-coverage.md)): first, for each, a short
   list of what is covered, what is missing and what is left out on purpose, for the maintainer's approval.
5. Only then the comparison with an LLM against other approaches (step 68). Nothing of it is prepared earlier.
6. Wider UML coverage waits for reports from the two downstream projects.

Steps 66 and 67 are how items 3 and 4 end; step 68 is item 5.

---

## 2027: finish and prove

### Step 66: version 1.0, a language that stays

Somebody who writes a model today must be able to read it, check it and generate from it in five years.

- **66a. Levels of stability.** Every construct of the language, every rule, every command and every format
  is marked `stable`, `preview` or `internal` in `model/self/language.tuml` and the rule catalogue. `qed check`
  says when a model uses a preview construct.
- **66b. The promise.** Written down: a stable construct keeps its meaning within a major version; a rule that
  becomes stricter is a warning for one minor version first; generated code of a stable generator changes only
  with a changelog entry marked as changing output.
- **66c. Releases on a calendar.** A minor version every six weeks, a patch version when a fix needs it, one
  version a year kept for two years. Every release is made by the release workflow alone.
- **66d. Models migrate when the language changes.** A change of qed's language ships with a transformation
  from the old form to the new. `qed migrate` applies it as a patch, and a Lean theorem states that the model
  before and after have the same meaning under the gate's semantics. No model is ever migrated by an LLM.
- **66e. A conformance suite of the language.** Models, patches and expected results (IR, diagnostics by
  rule) in a directory of their own, with no reference to qed's code, so that a second implementation could
  run it. qed's own tests are generated from it where they overlap.
- **66f. The list for 1.0.** Self-hosting done (item 3), the five languages (item 4), 66a to 66e, the guide
  and the reference complete for every stable construct, the security process published.

**Done when:** 1.0 is tagged after the maintainer's approval, and a model written for 1.0 passes the suite of
every later 1.x.
**Depends on:** steps 56 and 42. **Risk:** freezing too early; answered by the `preview` level.

### Step 67: exchange with the standards, both ways

qed's semantics are meant to stay within fUML and Alf, with OCL as reference for expressions. Step 42 covers
what qed can *say*; this step is what qed can *read and write*, so that a model is never locked in.

- **67a. Alf.** Read and print the Alf of every operation, guard and effect qed has; the Alf conformance
  examples that fall in qed's subset pass, and each one outside it is listed with its reason.
- **67b. fUML.** The execution of a model by qed's simulator compared, on generated tests, with a reference
  execution engine of fUML run in CI in a container.
- **67c. OCL.** Every rule and query printed as OCL and read back; evaluated by an independent OCL engine on
  generated instances, with the same results as qed's.
- **67d. UML as XMI.** Class and state models read from and written to the XMI of UML 2.5.1, tested with the
  files two widely used tools export. What qed cannot hold is reported element by element, never dropped.
- **67e. SysML v2.** The textual notation read and written for parts, attributes, states, requirements and
  constraints; the Systems Modeling API spoken as a client, so that a model can come from a repository and a
  result go back.
- **67f. IFML.** The interface models of [step 51](51-design-systems-and-interfaces.md) written as IFML, with
  the table of coverage kept against the specification's metamodel.
- **67g. One command.** `qed exchange FILE --to FORMAT`, with a report of what was kept, changed and refused.
  The round trip `qed → format → qed` gives the same IR for everything in the covered subset: a lens law per
  format, checked in CI.

**Done when:** five conformance suites run in CI, and each format has its round-trip law.
**Depends on:** step 42's lists approved. **Risk:** the standards are large; the lists of what is left out
on purpose keep the work bounded.

### Step 68: measured against the others

The comparison [step 16](../benchmarks/plan.md) planned, grown to what the field now measures. It starts
only after steps 56 and 42 are complete (maintainer's decision of 2026-12-31).

- **68a. The protocol first.** Hypotheses, tasks, measures, analysis and stopping rule written and dated
  before any run, in the repository. Every result has a baseline, a cost in tokens and money, and the run-to-run
  spread. Budget asked from the maintainer before each run.
- **68b. First versions.** The same requirements given to: an agent that writes code, the same agent under a
  spec-driven workflow, and the same agent through qed. Hidden acceptance tests. Measures: tests passed,
  rounds, tokens, defects of named classes (money, time, retries, access), and how often the result is not what
  was meant although every check passed.
- **68c. Fifty changes.** One system changed fifty times in a row by each approach. Measures per change:
  regressions, cost, time to review, and at the end the size of what a person must read to understand the
  system. This is where a model should win or lose.
- **68d. Existing code.** A public long-horizon benchmark of agents run with and without qed's tools
  (`context`, `lift`, `plan`, `conform`). One model, one agent, the tools as the only difference.
- **68e. Decay.** The measure of specification decay applied to the three approaches of 68c: how many
  statements of the specification, or of the model, does the code contradict after fifty changes.
- **68f. Small and local models.** The same tasks with open weights under qed's grammars: how small a model
  writes correct patches.
- **68g. A public table.** Results, raw data, scripts and the cost of reproducing them, on the documentation
  site; reruns on each minor release.
- **68h. People.** The review study of step 17 and a reading study with people who do not program, run with
  a protocol reviewed for ethics and with consent; time, accuracy and what they missed.

**Done when:** 68b and 68c are published with their protocol, whatever they show.
**Risk:** the result may not favour qed. That is a finding too; the plan of the following period is revised by it.

### Step 69: the paper

[The draft](../paper/qed.tex) grows with the evidence. In order: a technical report with the deterministic
results and the system (when 1.0 is out); the comparison (after 68); the round trip under lens laws; the
language and its reading study; the proved generator (after 82). One replication package per paper.

---

## 2028: generic

### Step 70: generators kept by others

A tool is generic when somebody else adds a target without asking.

- **70a. A generator is a model and a transformation.** The remaining generators written in Rust become
  transformations ([step 54](54-printers-from-grammars.md)); the largest, `rust-axum`, first.
- **70b. The kit.** `qed cartridge new`, a guide, and a conformance kit every generator must pass: the tests
  derived from each example model run on its output; determinism; the lens laws of `qed lift` for what it
  declares liftable; the security baseline of [step 58](58-secure-generated-code.md); a target model checked by
  the target gate; nothing printed that the bounded view does not allow.
- **70c. Kept outside.** A generator lives in its own repository and is named in a profile by a version and a
  digest ([step 52](52-crates-and-plugins.md)). The example outside qed today becomes the template.
- **70d. A sandbox.** A generator from elsewhere runs as a WebAssembly component with no access but the model
  it is given and the files it returns.

**Done when:** three generators kept by people outside the project pass the kit.

### Step 71: the main languages and platforms

Chosen by use, each a transformation, each passing the kit of step 70 and the end-to-end test of a service.

| Family | In order |
| --- | --- |
| Services | Python (FastAPI), TypeScript (Fastify), Java (Spring), C# (ASP.NET), Go, Kotlin |
| Data | SQLite, MySQL, a document store, an event log; migrations for each ([step 64](64-plan.md), 64c) |
| Interfaces | OpenAPI (done), AsyncAPI, gRPC, GraphQL, MCP tools (done) ([step 39](39-service-exposure-and-authentication.md)) |
| Screens | Web (step 51), then one mobile target from the same interface model |
| Deployment | Compose and Kubernetes (done), a serverless platform, infrastructure as code |
| Embedded | C and `no_std` Rust (done), Ada with SPARK contracts, structured text for controllers (IEC 61131-3), a real-time operating system |
| Hardware | SystemVerilog (done), VHDL |

- **71a.** The table of what each generator supports, generated from the target models, on the site.
- **71b.** The same model on two targets of a family must agree: `qed agree`, today for C and hardware,
  for every pair of service generators, on tests derived from the model.

**Done when:** the six service languages pass the same end-to-end test from the same model.
**Risk:** breadth without depth; each family starts only when the one before passes its test.

### Step 72: a model from what exists

Most systems are not new. The way in must cost a day, not a rewrite.

- **72a. From data.** A database schema, with its keys and constraints, read into classes and rules; from
  its rows, ranges and kinds of values proposed with the evidence for each.
- **72b. From interfaces.** OpenAPI is read today; AsyncAPI, Protobuf and GraphQL schemas follow.
- **72c. From code.** The idioms `qed lift` reads (state machines, data classes, validations) for the six
  service languages. Each element of the recovered model names the lines it came from; what was not understood
  is listed, never guessed.
- **72d. From prose.** A requirements document or the files of a spec-driven workflow read into requirements
  ([step 26](../guide/requirements.md)) and a draft model. An LLM proposes; the gate and the person decide; every
  sentence of the source is linked to what it became or marked as not used.
- **72e. From behaviour.** Where the code is not readable, a state machine learned by running the system
  (active automata learning), then compared back to back with it.
- **72f. The recovered model is checked against the system.** Tests derived from the model run on the
  existing system; each failure is either a fault of the model or a finding about the system.
- **72g. One day.** A guide and a command, `qed adopt`, that goes from a repository to a model with a report
  of how much of the system it covers.

**Done when:** a repository that qed has never seen reaches its first verified change within a working day,
shown on three public repositories chosen before the attempt.

### Step 73: generated and written code side by side

No real system is generated whole. What is written by hand must live beside what is generated, under contracts.

- **73a. The seam.** A port in the model: an operation with a contract whose body is code
  ([step 50](50-open-customisation.md)). The generator writes the interface, the checks of the contract at
  the border, and the tests of it.
- **73b. One part at a time.** A system is taken over part by part: a model for one part, the rest behind
  ports, with a report of how much is generated, how much is under a contract, and how much is neither.
- **73c. Drift.** `qed conform` for services, as for embedded C today: whether the running system still
  behaves as the model, in CI, with the shortest test where it does not.
- **73d. Tests for systems qed did not generate.** From a model alone: tests, monitors and a differential
  test against a second implementation. A model is useful before anything is generated from it.

**Done when:** one downstream project reports the three shares of 73b for a real system.

### Step 74: generators that improve

Today an improvement of generated code is thrown away at the next generation.

- **74a. An edit that is no change of the model.** When `qed lift` finds that an edit changes how something
  is written and not what it means, it proposes a change of the transformation instead, shown as its effect
  on every example model.
- **74b. Passes.** Optimisations as transformations of the platform model, each compared back to back with
  the unoptimised output on tests derived from the model.
- **74c. Costs first.** The cost in time and memory computed from the model
  ([step 47](47-performance.md)), then measured; a pass is kept when the measure agrees.
- **74d. An LLM may propose a pass.** Never its output: the pass is a transformation, reviewed and tested
  like any other.

**Done when:** an improvement found in one generated service reaches all of them by one reviewed change.

### Step 75: a domain's own sentences

A nurse, a surveyor and a controls engineer do not speak of classes and attributes.

- **75a. Sentences defined in a pack.** A domain pack declares sentences (`The pump delivers …`), their
  meaning by translation into the core language, and their printer. The gate checks the core; diagnostics are
  said in the domain's sentence.
- **75b. No ambiguity by construction.** The language gate checks that a pack's sentences keep the grammar
  deterministic with one bounded look-ahead, and that no sentence of two packs reads in two ways.
- **75c. Everything else follows.** Exported grammars, completion, the editor support and the review pages
  are generated for the pack's sentences as for the core.
- **75d. Other human languages.** The same model read and printed in Italian, German or French, with the IR
  unchanged: a lexicon per language, checked for one spelling per meaning.
  Each language is connected to the structure of the sentences (`model/self/sentences.tuml`), never to the
  English text: English is one way of writing that structure, and becomes the first language, not the one the
  others pass through.
  - First, what is English in the shared layer (articles, plurals, the words of a name) moves into the
    lexicon of English; a lexicon of Italian also holds gender and agreement.
  - For each language, printing a model and reading it back gives the identical IR.
  - A check lists the sentences a language cannot say yet; they are shown in English and marked, never left
    out.
  - Diagnostics are said in the language of the text, at the sentence that was written.
  - Names have a label per language, and generated code keeps one identifier. Descriptions stay in the
    language they were written in.

**Done when:** two packs written by people of the domain, and one model read in two human languages with
identical IR.

### Step 76: a registry

- **76a.** Packs, generators, profiles and catalogues published with a version, a digest, a signature and
  the result of their conformance kit.
- **76b.** A project names what it uses in a lock file; `qed plan` shows what an upgrade changes in the
  generated code before it is taken.
- **76c.** Rules of the house: who may publish under a name, how a faulty version is withdrawn, how a
  vulnerability is reported ([step 53](53-name-and-community.md)).

**Done when:** a project builds from the registry alone, reproducibly, on a machine without network access
to anything else.

### Step 77: behaviour in full

What the action language cannot say today, added without leaving fUML and Alf.

- **77a. Concurrency and time.** Active objects, signals, timers and deadlines
  ([step 41](41-concurrency-safety.md)); the gate proves the absence of data races and of deadlock for the
  bounded cases, and says which cases it cannot decide.
- **77b. Processes and decisions.** Long-running processes with waiting, compensation and human tasks, and
  decision tables, read from and written to BPMN and DMN.
- **77c. Systems in several parts.** Events between services, delivery at least once with idempotent
  handlers, sagas; the gate checks that every handler is idempotent or says why not.
- **77d. Data.** Queries in full ([step 44](44-complex-queries.md)), natural keys
  ([step 45](45-natural-keys-and-integrity.md)), migrations with their way back
  ([step 40](40-refactoring-and-reversibility.md)), reports and aggregates.
- **77e. Learned components.** A component whose behaviour is learned is a port with a contract on its
  inputs, its outputs, the data it was evaluated on and the threshold it must reach; the generator writes the
  checks and the fallback when the contract is not met.
- **77f. Numbers.** Approximate numbers with stated rounding ([step 48](48-approximate-numbers.md)),
  mathematical expressions ([step 57](57-mathematical-expressions.md)), units everywhere.

**Done when:** three systems chosen beforehand, which today need hand-written behaviour, are modelled whole.
**Risk:** the language grows past what a person reads easily; every construct is tested in the reading study.

### Step 78: does the model say what was meant

The gate proves that a model is consistent, not that it is the right one. This is the weakest point of every
approach that formalizes, qed included.

- **78a. Said back.** After every change, what it means in plain sentences and in examples: three situations
  that are now allowed and three that are now refused, generated from the model.
- **78b. The question that tells two readings apart.** From a request, the nearest models that differ in
  behaviour (mutants that pass the gate); the person is asked the one example on which they differ.
- **78c. Accepted examples are kept.** What the person confirms becomes a scenario of the requirement and a
  test ([step 65](65-tests-from-requirements.md)); a later change that contradicts it is refused with the name
  of who accepted it and when.
- **78d. Requirements that can be checked.** Rules on requirements themselves: one behaviour each, a way to
  verify it, no word that leaves a choice open. Reported as warnings, with the sentence to rewrite.
- **78e. Measured.** In every benchmark of step 68, two figures: accepted by the gate, and what was meant.

**Done when:** in step 68b, the share of results that pass every check and are not what was meant is
reported, and 78a to 78c lower it in a controlled comparison.

### Step 79: people at the model

- **79a.** Diagrams that can be edited, each edit a patch ([step 15](../roadmap.md)); the text stays the source.
- **79b.** A model explorer on the web and in the editor, with the simulator: press an event, see the state.
- **79c.** Everything a person reads meets the accessibility rules the generated web applications meet.
- **79d.** A course: a first model in an hour, a first pack in a day, a first generator in a week.

### Step 80: agents

- **80a. Small models.** qed's recorded sessions and models generated from the grammar, with their patches
  and diagnostics, as a public dataset; a small open model trained on it, measured in 68f.
- **80b. Protocols.** The MCP server complete for every command; the agent files kept current for the
  agents in use; whatever protocol agents use among themselves, as it settles.
- **80c. Many at once.** Agents working on one model without losing a change
  ([step 61](61-many-contributors.md)), with a plan of who touches what.
- **80d. Cost.** The context an agent needs for a change computed as a slice of the model; a budget per
  change, reported.
- **80e. Hostile text.** Descriptions, names and imported documents can never become instructions or code;
  tested with a corpus of injections on every path that reaches an LLM or a generated file.
- **80f. Without one.** Every command works with no LLM, and CI never calls one.

---

## 2029: trust at scale

### Step 81: proofs that scale

- **81a. Completeness.** For every rule, the converse of soundness where it holds: the checker reports
  whenever the specification fails. Where it does not hold, the gap is stated as a theorem too.
- **81b. Obligations of a model.** What a model needs proved of its own (a contract of an operation, a
  postcondition) goes first to decision procedures: intervals, linear arithmetic, bit vectors.
- **81c. Provers behind one port.** What they cannot decide goes to a port: a solver, Lean's automation, or
  a proof proposed by an LLM. Only Lean's kernel accepts; a timeout is an honest "not proved", never a pass.
- **81d. Proofs that travel.** A generated artifact carries what was proved of it and by what, so that a
  third party checks it without qed ([step 62](62-proofs-that-say-enough.md)).
- **81e. Properties over time.** Safety and liveness of state machines and of several machines together,
  by model checking, with a counterexample printed as a scenario in the model's words.

**Done when:** every rule has its completeness theorem or its stated gap, and qed's own proofs are published
as tasks for provers.

### Step 82: a generator proved, not only checked

Today each run is validated: proofs and tests on the generated C and hardware. A proved generator needs no run.

- **82a.** The meaning of the transformation language in Lean, agreed back to back with the engine
  (`qed-check --interpret` extended to every construct).
- **82b.** The meaning of the bounded target: a subset of C with a published formal semantics, chosen so
  that a verified compiler takes it further.
- **82c.** The theorem: for every bounded model the gate accepts, the C the transformation prints refines
  the model. First for the state machine and ranges, then rules, then operations.
- **82d.** For every other generator, validation of each run stays, and its strength is measured as in
  [faults and proofs](../benchmarks/proofs.md).
- **82e.** The fixed point with proofs: the proved generator generates the generator.

**Done when:** 82c holds for the bounded language with no axiom beyond Lean's own.
**Risk:** the largest research step of the plan; it is cut so that each part is a result alone.

### Step 83: evidence for regulated work

- **83a.** Packs for the standards of functional safety (general, road vehicles, medical software, railways,
  airborne software with its supplement on models), each mapping its objectives to what qed proves, tests or
  leaves to people.
- **83b.** The report an assessor reads: requirements to model to proof to test to code, generated, with
  nothing claimed that is not checked.
- **83c.** A qualification kit for qed as a tool: its requirements (which are a model), its tests (which are
  generated), its known limits, and the procedure to repeat them on the user's machine.
- **83d.** A record of every change made by an LLM: the request, the patch, the gate's answer, who approved.
  The sessions already hold it; it becomes a report.

**Done when:** one kit has been read by an independent assessor, and their findings are in the repository.
**Depends on:** a partner in a regulated domain; without one this step waits.

### Step 84: supply chain, security, privacy

- **84a.** A bill of materials for every generated system; provenance that states the model, the profile and
  the version of qed; builds that anybody can repeat bit for bit.
- **84b.** Vulnerabilities fixed by regenerating ([step 46](46-vulnerability-fixes.md)); secure defaults
  that a profile cannot weaken ([step 58](58-secure-generated-code.md)).
- **84c.** From the kinds of values marked as personal data: where each is stored, sent and shown, how long
  it is kept, and how it is erased, as a generated report and as generated code.
- **84d.** qed's own releases signed and reproducible, with an independent review of the gate's kernel.

### Step 85: operations as models

- **85a.** Service levels as elements of the model; monitors generated from rules; a breach reported with
  the element of the model it concerns ([step 30](30-operations.md), [step 33](33-quality-attributes.md)).
- **85b.** Cost and capacity computed from the model and the profile, then compared with what is measured.
- **85c.** An incident traced back: from a log line to the transition, the rule and the requirement.
- **85d.** A repository of models with versions and an API, for teams that do not keep models in Git, and
  for the tools of systems engineering that speak the standard API.

### Step 86: scale

- **86a.** Incremental parsing, checking and generation: after a patch, only what depends on it is done again.
- **86b.** A model of 100,000 elements checked in a second and regenerated in ten, measured in CI by work
  counters, not by the clock.
- **86c.** Hundreds of models in one repository, with the dependencies between them and one plan across them.

---

## 2030 to 2031: domains and standing

### Step 87: engineering domains, each with a partner

One mechanism for every domain: a profile, rules proved in Lean, generators, and the domain's own file format
read and edited without loss ([step 43](43-engineering-profiles.md), [step 49](49-ink-working-case.md)).

| Domain | Its format | First case |
| --- | --- | --- |
| Buildings | IFC (read and edited today) | Energy and daylight of a house, changed in words |
| Systems | SysML v2 | Requirements allocated to software and hardware, generated on both |
| Automation | IEC 61131-3 | A controller generated as structured text and proved against its interlocks |
| Electronics | Netlists and schematics | Pin-level rules proved, a board description generated |
| Medical devices | The model itself, with step 83 | The infusion pump of the examples, with its evidence |
| Finance and public rules | Decision tables | Rules of a regulation as a model, with every decision explained |

A domain starts only with a partner who has a real case and reads the results.

**Done when:** three domains each have a partner and a case in use.

### Step 88: hardware in depth

Beyond state machines: bit vectors, datapaths, pipelines, standard bus interfaces and clock domains, guided by
[the census of what the hardware language can express](../benchmarks/verilog-eval.md) (8% of a public set of
problems today). Proofs by induction as now; equivalence with the C of the same model as now.

### Step 89: standing

- **89a.** Maintainers from more than one organisation; decisions recorded as they are now, in the open.
- **89b.** A home that outlives its founder: a foundation or a neutral organisation, decided when there are
  three organisations using qed.
- **89c.** Taking part in the standards qed implements, with its conformance suites offered to them.
- **89d.** Version 2.0 with long-term support, and the migration from 1.x by step 66d.
- **89e.** A way to pay for the work that does not close the source.

### Step 90: a research programme

One paper and one public dataset a year, each with its replication package: the comparison; the round trip;
the language and its readers; the proved generator; a domain. Open questions offered to others: qed's proofs
as tasks for provers (81), its sessions as data for small models (80a), its conformance suites (66e, 67).

---

## Against whom, and how

| Others | What they do better today | What qed must reach | What qed has that they do not |
| --- | --- | --- | --- |
| Agents that edit code | Any language, any repository, no setup | A way in within a day (72), the main languages (71) | Nothing unchecked reaches the code; a change is a few lines |
| Spec-driven workflows | Start from prose in minutes, in any agent | Take their files in (72d); meaning checks (78) | The specification cannot decay: it is the source |
| Low-code platforms | Screens and data in an afternoon, hosting included | Web and mobile from one model (71), a hosted trial | Open source, plain text in Git, proofs, no lock-in (67) |
| Modelling tools and workbenches | Graphical editing, full standards, large models | Editable diagrams (79a), exchange (67), scale (86) | A language people read, an LLM that writes it, a gate with proofs |
| Qualified generators of one domain | Certified for their domain | Evidence for assessors (83), a proved generator (82) | Many domains from one mechanism |
| Languages with verification built in | Any program, proved | Obligations of a model discharged without the user writing a proof (81) | No proof to write at all for what the model language covers |

## Risks to the whole plan

| Risk | Sign | Answer |
| --- | --- | --- |
| LLMs become good enough at editing large code bases that a model seems unnecessary | Step 68c shows no advantage after fifty changes | The value moves to proof and evidence (81 to 84), where fluency does not help |
| One maintainer | Steps slip by quarters | Periods are an order, not dates; steps 70 and 76 exist to let others carry weight |
| The language grows until nobody reads it | The reading study worsens between versions | Every construct passes the study; domain sentences (75) take the growth |
| Breadth without users | Generators nobody asked for | A family or a domain starts only with somebody who uses it |
| A proof that never finishes | 82c stalls | It is cut into results that stand alone; validation of each run remains |
| Standards move | A conformance suite changes | The lists of what is left out on purpose, and exchange by round-trip law |

## What qed will not become

- A tool in which an LLM writes the final code and a model is drawn afterwards for comfort.
- A language with two spellings for one meaning, or a parser that guesses.
- A platform that hosts what it generates and cannot be left.
- A general programming language: what the bounded action language cannot say goes behind a port with a
  contract.

## How this page is kept

When a step starts, it gets its own file and its row in [the roadmap](../roadmap.md). At the end of each
period the gate is read, the result is written here with its date, and the next period is revised. A step
that is dropped stays on the page with the reason.
