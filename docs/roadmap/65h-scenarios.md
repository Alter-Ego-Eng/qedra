# Scenarios: tests said in a model (step 65h)

**Status: accepted 2027-01-01; points 1 to 4 of the order of the work are done.**

A scenario says what happens to one object, step by step, in the words of its model. It is part of the
model as a rule is: added by a patch, checked by the gate, traced to a requirement, and turned into a test
for each target.

## How it reads

The change loop of qed (`model/self/process.tuml`), today tested by hand:

```text
Scenario "a second patch is accepted" for a Change, checking "QED-SRS-2 written only when accepted":
> The first patch has two errors; the next one has none.
  - given the limit is equal to 3
  - on propose, then it is Checking and the round is equal to 1
  - on check with 2 as the errors and 0 as the lacks, then it is Proposing
  - on propose
  - on check with 0 as the errors and 0 as the lacks, then it is Accepted and the round is equal to 2

Scenario "no more rounds than were given" for a Change, checking "QED-SRS-1 rounds within the limit":
  - given the limit is equal to 1
  - on propose
  - on check with 1 as the errors and 0 as the lacks
  - on propose, then it is refused
  - on exhaust, then it is Abandoned
```

- `given` sets attributes before the first step; the others have their initial values. What it gives must
  keep every rule of the class.
- `on EVENT` is written as in a state machine; each parameter has a value, by its name.
- `then` is followed by what must hold after the step: `it is STATE`, `it is refused`, or a condition of
  the language, joined by `and`. A step with no `then` must still be accepted: an event that is refused
  without `it is refused` breaks the scenario.
- `checking` names requirements. It may be left out; `qed check` then says nothing, and the coverage of
  step 65d lists the scenario as one that answers for no requirement.

## What the gate does

- Every name resolves, every value is in its range, and every parameter has one value.
- **The scenario comes true on the model**, run by the semantics in Lean, not by the simulator, which is
  held to it back to back. One that does not is an error, with the step, what was expected and what happens.

So a later change that contradicts an accepted scenario is refused, with its name: the same mechanism that
[step 78c](long-term-plan.md) needs for examples that a person has confirmed.

## What is made from it

A test in each target that runs state machines, beside the ones `qed conform` derives: first Rust (qed's
own process), then the embedded C. The expected results are the model's, so the test checks the code.

## The order of the work

1. The element in the metamodel, the grammar, the parser, the printer and the patches, in Rust and Lean.
2. The gate: names, ranges, and the scenario run by the semantics.
3. The change loop: its hand-written tests said as scenarios in `model/self/process.tuml`, and the Rust
   tests generated from them. This is the first family, and the first tests of qed that are derived.
4. The measure of step 65g before and after, and what was hard to say.
5. Only then the other families. Those of commands and of the language are not about a state machine: a
   table of examples (a text and what is read from it, files and what a command writes) is another form,
   to be designed from what step 4 shows: [examples](65k-examples.md), proposed.

## What was measured (point 4)

The tests of qed, by where they come from, before and after:

| | Before | After |
| --- | ---: | ---: |
| derived from a model | 0 | 8 |
| said in a model (recorded sessions) | 264 | 272 |
| coded by hand | 1,425 | 1,429 |

The new hand-written tests check scenarios themselves. One test of some 50 lines became eight scenarios, and a
short one stays. Few other tests of qed are about a state machine, so scenarios alone will not move these
figures: that is for the tables of point 5. What they change now is for the models of others, whose behaviour
is a state machine more often.

Hard to say, or not said:

- An event with a value outside its range: the gate refuses a scenario that gives one. It stays by hand.
- Several steps at once (`it refuses everything now`): each refused event is a line of its own.

Since then, `qed conform` runs the scenarios of a model on the generated C and Rust and on code bound to a
model (C, Python, Rust), and tells each by its name and its requirements. Where the code cannot be given the
values of `given` (private fields, bound code), the scenario is told as not run.

## What it does not say

- More than one object: an order and its customer. The simulator runs one object of a class whose values
  are bounded; scenarios start there.
- Time that passes: `after 5 s` is an event like the others, written as in the machine.
- Anything about how the system looks or how fast it answers.

## Questions of form, with the choice proposed

| Question | Proposed | Instead of |
| --- | --- | --- |
| The word | `Scenario`, as in the plan of step 43 | `Example`, `Test` |
| The form | the model's own lines, `- on propose, then …` | `Given`, `When`, `Then` sentences, which would say the same event in two ways |
| The object | `it` | its class again at each step |
| One that does not come true | an error of the gate | a warning, or a test that fails later |
