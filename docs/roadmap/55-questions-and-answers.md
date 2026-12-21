# Questions and answers in controlled language (step 55)

Asked by the maintainer on 2026-12-21, to follow the Alf plan of step 54
(54c, then 54d). Ask a model a question in the same controlled language as
the model, and get the answer back in that language, printed through a
grammar as step 54 prints Alf:

```text
$ qed ask model/fixtures/gate/quantities.tuml "Which classrooms break a rule?"
Studio breaks the rule "room for every pupil": the floor is 71.99 square
metres, and the rule needs at least 72.
```

## Why

- **The parts exist.** Queries are already sentences of the language
  (`each Order such that the total is at least the minimum`). The
  gate evaluates rules on instances (step 38). Step 54 prints from
  grammars. A question needs a small grammar of its own; an answer needs a
  printing grammar.
- **One engine for two levels.** A model is an instance of
  `model/self/qed.tuml`. So a question about the model ("Which rules read
  the floor?") is a query over the metamodel, and a question about
  instances ("Which classrooms have fewer than 2 square metres per
  pupil?") is a query over the domain model. Self-hosting makes them the
  same question.
- **People and agents.** A reviewer who is not a developer asks instead of
  reading the whole model. A coding agent reads a two-line answer instead
  of `qed context --detail full`, deterministically and without an LLM.
  That is a benchmark ablation of its own: tokens and accuracy with and
  without `ask` (`docs/benchmarks/plan.md`).
- **Answers give their reason.** An answer names the rule, the values and
  the element, which a chat answer cannot be relied on to do.

## Design rules

1. **Controlled, not open, language.** Questions have a small, canonical
   set of forms. A close variant is corrected and its canonical form
   echoed, as patches do with misspelled names, and editors complete
   questions from the grammar (`qed lsp`, the `complete` tool). Anything
   else is refused with the nearest form. Open natural language would lose
   what makes an answer trustworthy.
2. **The model speaks for itself.** An answer quotes the model's own
   sentences by their source positions, never a paraphrase and never a
   re-print in canonical wording (no reliance on canonical wording). Only
   the frame of the answer ("Studio breaks the rule …") comes from the
   answer grammar.
3. **Every answer reads back.** The answer printer's output is parsed
   again with the answer grammar, as the Alf export is read back with
   Alf's grammar. The answer grammar passes the grammar gate (54a), and
   its mapping from an answer metamodel is checked like a transformation.
4. **Simulation is not a query.** "What happens when …" runs the
   interpreter with the gate's semantics (`lean/Qed/Refinement.lean`,
   `qed-sim`), not a second evaluator.
5. **Deterministic.** The same model, instances and question always give
   the same answer, byte for byte.

## Steps

- **55a. Questions over instances.** `Which CLASS … such that …`, `How
  many …`, `Is it true that …`, `Which … break a rule?`, compiled to the
  query IR and evaluated by the existing evaluator. A question metamodel
  (`model/self/questions.tuml`), an answer metamodel, and a printing
  grammar for answers. Command: `qed ask MODEL "QUESTION"`. MCP tool:
  `ask`. Answers as text or JSON.
- **55b. Questions about the model.** `Which rules read the floor?`,
  `Which transitions set the rate?`, `What refuses the event tick?`,
  `Where is the floor used?`: queries over the model as an instance of
  `qed.tuml`. They share the traces of step 21e and the impact analysis of
  `qed lift`.
- **55c. What happens when.** `What happens when a Pump in Running
  receives tick with dose 5?`: one step of the interpreter, answered with
  the transition taken, the writes and the new state, or the refusal and
  its reason.
- **55d. Why and why not.** `Why does Studio break the rule …?`, `Why is
  the transition … never taken?`: the evaluation trace of a rule, or the
  gate's diagnostic (reachability, unsatisfiable guards), as sentences.
- **55e. Measured.** The benchmark ablation above, offline first, on the
  replayed sessions.

## Open questions

- How far may a question's phrasing vary before it is refused? Start
  strict and widen it from the corrections people actually need, as
  tolerant reading did (27d).
- Should questions over many instances page their answers, or summarise
  them ("12 classrooms, the first three: …")?
