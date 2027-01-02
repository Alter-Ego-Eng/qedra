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

## Done (2026-12-26)

55a, 55b and 55c, in the crate `crates/ask` (`qed_ask::ask`, a function of
texts and an evaluator, without files or processes), `qed_core::asking::ask`
over the library's workspace, the command `qed ask`,
the tool `ask` of `qed mcp` and the guide page [Questions](../guide/questions.md).

- **Questions** are `model/self/questions.tuml` and
  `model/grammar/question.print.ebnf`; **answers** `model/self/answers.tuml`
  and `model/grammar/answer.print.ebnf`. The self cartridge compiles each
  grammar into a printer and a parser. The parser's compiler learnt to look
  four words ahead, to test a class of one word past the next word, and to
  say what it expected where the words stop fitting. The forms a refusal
  offers are the grammar's alternatives.
- **Evaluator.** No new one. A condition becomes a preference on its class
  and is evaluated by the gate (`qed-check --evaluate`); so do the rules for
  `breaks a rule`. For a class of the metamodel, the model is written as
  instances of `qed.tuml` and the same evaluator reads them. The simulator
  was not used for conditions: it runs fixed-size models only. The
  transformation engine was not used: its conditions are another language
  (it has no arithmetic but `minus`, nor units), and questions are written
  in the model's. `What happens when` is one call of `Sim::fire`.
- **The evaluator widened.** Decimals (exact), `is a KIND`, text tests and
  `no two … have the same …` on instances were `I.Unevaluated` before.
- **References.** `Where is … used?`, `Which rules read …?` and `Which
  transitions set …?` walk the model by the metamodel's own references
  (attributes of kind `Ref`), so a new reference is followed without a
  change. By hand, in Rust: a transformation names the attributes it reads
  and cannot range over those of a metamodel. The findings of refusals and
  rights are made in Rust too (`crates/ask/src/about.rs`, some 200 lines of
  selection over the IR); they could be a transformation from `Qed` to
  `Answers`, at the cost of running the engine on the whole model for each
  question.
- **Quotes** are the lines of the model from the element's position to the
  end of its sentence, without its description.
- **Personal data** may decide an answer and is never shown; **secrets** are
  not read by any question. An answer travels further than the model's file.
- **Measured** offline, in bytes (`crates/ask/tests/asking.rs`), an answer
  against `qed context --detail full`:

  | Model | Question | Answer | Model in full |
  | --- | --- | --- | --- |
  | `pump.tuml` | `Which rules read the remaining of a Pump?` | 126 | 4783 |
  | `pump.tuml` | `What refuses the event tick of a Pump?` | 870 | 4783 |
  | `shop.tuml` | `Where is the total of an Order used?` | 629 | 2295 |
  | `workspaces.tuml` | `Who may change a Project?` | 446 | 6581 |
  | `machines.tuml` | `Which rules read the source of a Transition?` | 998 | 5804 |

  Between 2.6% and 27% of the model, on small models: an answer grows with
  what is asked, not with the model. Whether an agent then answers as well
  as with the model in full is 55e, not measured.

Left:

- `Where … used` for a parameter, and the names of the model in the
  completion of a question (`--complete` gives the words and kinds of names).
- `What happens when` on models the fixed-size view does not take (links,
  decimals without a range), and lists as given values.
- Values computed in rounds, divisions and calls that stay unevaluated on
  instances.
- 55d and 55e.

## Open questions

- How far may a question's phrasing vary before it is refused? Start
  strict and widen it from the corrections people actually need, as
  tolerant reading did (27d).
- Should questions over many instances page their answers, or summarise
  them ("12 classrooms, the first three: …")? For now the first 20 are
  listed and the rest counted (`--limit`).

## Questions asked of a person (planned 2027-01-01, after step 65k)

The other direction, asked for by ink: from a model and an instance that is not
complete, the list of values it still lacks, each as a question in the controlled
language with its type, unit and range, and a closed form that reads the answer
back: a number, a unit, `about`, `unknown`. The parts exist (the undecided
results of `qed evaluate` name what is missing, and the IR has the types), the
wording and the reading do not. It serves any form or interview, by a person or
by a small language model.

**Done 2027-01-02**: `qed ask-for` and `qed read-answer`, `inquire` and `answer` of the library
([guide](../guide/evaluate.md#questions-to-a-person)). `about` is read, as the maintainer asked, as a range of
one unit around the value: one of the last digit that is not a zero. Not done: questions for lists and links,
symbols of units (`kg`), several answers in one sentence, the wording as a printing grammar.
