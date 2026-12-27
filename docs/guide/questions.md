# Questions

`qed ask` answers a question about a model, written in the same controlled
language as the model (roadmap step 55). It is deterministic and uses no
LLM: the same model and question always give the same answer. An answer
says what was found and why, and quotes the model's own sentences with the
lines they are on.

```text
$ qed ask model/domain/pump.tuml "Which rules read the remaining?"
Read as:
> Which rules read the remaining of a Pump?
Found 1.
- line 23:
  > Rule "never more than programmed" for a Pump:
  >   the delivered plus the remaining is at most 5000.
```

A reviewer who does not know the language asks instead of reading the whole
model; a coding agent reads a few lines instead of the model (the `ask` tool
of [`qed mcp`](agents.md)).

## About the objects a model writes

The examples ask this model ([Instances](instances.md)):

```tuml
Model School, version 1.

A Classroom has:
  - pupils: integer from 0 to 40
  - floor: measure in square metres with 2 decimals from 0 to 500

Rule "room for every pupil" for a Classroom:
  the floor is at least the pupils times 1.8 square metres.

The Classroom Studio has:
  - pupils: 40
  - floor: 78.00

The Classroom Attic has:
  - pupils: 12
  - floor: 24.50
```

| Question | Gives |
| --- | --- |
| `Which Classroom is such that the floor is less than 30 square metres?` | the objects that meet the condition, with the values it reads |
| `Which Classroom is there?` | every object of the class |
| `How many Classroom are there such that the pupils is greater than 20?` | how many, of how many |
| `Is it true that every Classroom is such that the pupils is at least 10?` | yes, or no with the objects for which it is not; `some` instead of `every`: no, or yes with those for which it is |
| `Is it true of Studio that the floor is at least 72 square metres?` | yes or no, with the values read |
| `Which Classroom breaks a rule?` | each object that breaks a rule, the rule and the values it reads; also `breaks the rule "room for every pupil"`, and `What breaks a rule?` for objects of every class |
| `Which rules does Studio break?` | the rules one object breaks |

```text
$ qed ask school.tuml "Which Classroom is such that the pupils is at most 20?"
Found 1 of 2.
- Attic.
  line 15:
  > - pupils: 12
```

A condition is a condition of the language, as a [rule](language.md) of the
class would have it: the model's own parser reads it, with its names, other
names, verbs and units.

The [Lean gate](../reference/diagnostics.md) evaluates it, with the evaluator that checks
the rules of instances and [preferences](preferences.md), so an answer means
exactly what the gate means. Decimals are compared exactly, never rounded.
What the evaluator has no value for (a value computed in rounds) is not
guessed: the answer ends with `Not evaluated: 2.`, and a question of truth
that depends on it is answered `Unknown`.

## About the model itself

| Question | Gives |
| --- | --- |
| `Which rules read the remaining of a Pump?` | the rules whose condition reads it, itself or `through` a derived value or an operation |
| `Which transitions set the rate of a Pump?` | the transitions with an effect on it |
| `Where is the rate of a Pump used?` | every sentence that names it. Also `Where is Occlusion used?` (a class, an enumeration, one of its values, a state, an actor, an object), `the operation …`, `the query …`, `the event tick of a Pump` and `the rule "…"` |
| `What refuses the event tick of a Pump?` | the states the event is not allowed in, those where every transition has a condition, and the parameters with a range |
| `Who may change a Project?` | the [actors](language.md) with the right, and those that have it as a kind of another; the action is `create`, `read`, `change`, `delete`, an event of the class, or `query the …` |
| `What may an Editor do?` | the actor's rights, then those it has as a kind of another |

```text
$ qed ask model/fixtures/workspaces.tuml "Who may change a Project?"
Found 3.
- Editor may.
  line 124:
  > An Editor may create, change and delete a Project of its team.
- Owner may, as a kind of Editor.
  line 105:
  > An Owner is an actor and a kind of Editor, held by:
  >   - the user of each member of the members of a Team such that the role of the member is equal to Owner
  >   - the user of a PersonalSpace
- Owner may.
  line 126:
  > An Owner may create, read, change and delete a Project of its space.
```

### Conditions on the model's elements

A model is an instance of qed's own metamodel
([`model/self/qed.tuml`](../../model/self/qed.tuml)). So the questions with a
condition also ask about the model's elements: name a class of the metamodel
(`Class`, `Attribute`, `Transition`, `State`, `Invariant` for a rule,
`Query`, `Right`, `Requirement`) instead of one of the model.

```text
$ qed ask model/domain/pump.tuml "Which Transition is such that the guard is absent?"
$ qed ask model/domain/pump.tuml "How many State are there such that the final is equal to true?"
$ qed ask model/fixtures/patients.tuml "Which Attribute is such that the sensitivity is equal to Secret?"
```

The model is written as instances of the metamodel and the same evaluator
reads them: one engine for both levels. A class the model declares itself
comes first.

## What happens when

`What happens when a Pump in Running with the remaining 500 receives tick
with the dose 5?` runs one step of the model's
[interpreter](self-hosting.md), the one conformance tests are derived from:
the transition taken and what it sets, or why the event is refused.

```text
$ qed ask model/domain/pump.tuml "What happens when a Pump in Running with the remaining 3 receives tick with the dose 5?"
- from Running to Done.
  line 33:
  > - on tick with dose (integer from 1 to 100), Running becomes Done if …
- the remaining becomes 0.
- the delivered becomes 3.
```

Attributes not given have their initial value. An object no rule allows, a
missing argument, and an event that calls an operation the model leaves to a
library are refused with the reason. The interpreter runs the models of the
[embedded targets](embedded.md): numbers with ranges, no links between
objects.

## Almost right, and not at all

A question that is almost right is corrected and said again as it was read
(`Read as:`): a misspelt name, a class in the plural or in small letters, an
attribute without its class when only one has it, a joining word left out
(`is`, `there`), a missing question mark. A correction never changes what is
asked: `Which rules ignore the rate?` is not read as another verb. When more
than one reading is possible, or none, the question is refused with what was
expected and the nearest forms:

```text
$ qed ask model/domain/home.tuml "Which room has a big area?"
error: expected "breaks" or "is", found "has"
  Which Room has a big area?
             ^
ask, for example:
  Which CLASS breaks a rule?
  Which rules read the NAME of a CLASS?
  Which transitions set the NAME of a CLASS?
```

`qed ask MODEL` without a question lists the forms, and `qed ask MODEL
"Which rules " --complete` what may come next.

## Long answers

An answer lists at most 20 findings and says how many are left out (`And 480
more.`); `--limit N` changes it.

## Personal data and secrets

Answers end in logs, chats and the context of agents, which the model's file
does not. So the value of an attribute marked `personal data` (or of a
[kind](kinds-of-text.md) that is) may decide an answer, but is never shown:
the answer names it (`Values not shown: email.`). A question that reads a
`secret` is refused, whatever it asks: a yes or a no would tell the secret,
a guess at a time.

Whoever may ask questions with conditions on personal data can learn it from
the answers, as they can from the model's file: `qed ask` protects the
answer, not the model.

## For programs

`qed ask MODEL "QUESTION" --format json` prints the
[JSON contract](../reference/json-contract.md), with the canonical question,
the corrections and the answer; the answer's schema is
[`answer.v1.schema.json`](../reference/answer.v1.schema.json). In Rust, the
[library](library.md#questions)'s `ask` gives the same as data on
texts held in memory, as in Python and JavaScript; under it, `qed_ask::ask` takes any evaluator.

A question is at most 2000 characters on one line and may come from
anywhere: it only ever selects sentences of the model, and runs nothing.

## Made from models

The forms of questions are a metamodel,
[`model/self/questions.tuml`](../../model/self/questions.tuml), and a
grammar, [`question.print.ebnf`](../../model/grammar/question.print.ebnf);
answers likewise ([`answers.tuml`](../../model/self/answers.tuml),
[`answer.print.ebnf`](../../model/grammar/answer.print.ebnf)). The self
cartridge compiles each grammar into a printer and a parser, so a question's
canonical form, its reader, its errors, the forms offered and the completion
come from one text, and every answer reads back as the same answer (a test
checks it on a table of questions over the repository's models,
`crates/ask/tests/questions.txt`).
