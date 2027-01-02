# Requirements and traceability

Standards for safety-critical software (IEC 62304 for medical devices,
DO-178C for avionics, ISO 26262 for cars) ask for the same chain: every
requirement traced to the design that meets it, the design to the code, and
the code to the tests that exercise it, kept consistent as things change. In
qed the requirements are written in the model, so the chain is part of what
the gate checks, the review shows and the generators keep.

## Writing requirements

A requirement has a name (the label people use), its words (the
description), what it refines, and the model elements that meet it. The
infusion pump (`model/domain/pump.tuml`) has two system requirements and
four software requirements that refine them:

```tuml
Model Pump, version 1.

A Pump has:
  - remaining: integer from 0 to 5000, initially 0
  - delivered: integer from 0 to 5000, initially 0

Rule "never more than programmed" for a Pump:
  the delivered plus the remaining is at most 5000.

State machine Therapy for a Pump:
  - states: Running (initial), Done (final)
  - on tick with dose (integer from 1 to 100), Running becomes Running if the remaining is greater than 100 and the delivered is at most 4900, then set the remaining to the remaining minus the dose and set the delivered to the delivered plus the dose
  - on tick with dose (integer from 1 to 100), Running becomes Done if the remaining is at most 100 and the delivered is at most 4900, then set the delivered to the delivered plus the remaining and set the remaining to 0

Requirement "SYS-1 safe delivery".
> The pump delivers the programmed volume at the programmed rate, and
> never more (system requirement).

Requirement "SRS-1 never more than programmed" for a Pump, refining "SYS-1 safe delivery":
> What has been delivered and what remains never add up to more than was
> programmed, whatever doses the motor reports (IEC 62304 software
> requirement).
  - Rule "never more than programmed"
  - on tick, Running becomes Running
  - on tick, Running becomes Done
  - the delivered
  - the remaining
```

The syntax is in the [language guide](language.md#requirements).

## What the gate checks

| Rule | Checks |
| --- | --- |
| `RQ.Element` | every element a requirement names exists |
| `RQ.Order` | a requirement refines only requirements written before it: refinement has no cycles |
| `RQ.Unique`, `RQ.Name` | names are unique and safe to print in comments and reports |
| `RQ.Unmet` (warning) | some element meets the requirement, or some requirement details it |

Each rule is a Lean checker proved sound against its specification
(`lean/Qed/Gate/Requirements.lean`). `RQ.Unmet` is a warning, so a
requirement can be written before the model meets it; a project that wants
full coverage before a release treats the warning as an error.

A patch that removes or renames something a requirement names is refused,
with the requirement and the element:

```text
$ qed apply model/domain/pump.tuml remove-rule.tpatch
qed: the patch cannot be applied; model/domain/pump.tuml is unchanged
model/domain/pump.tuml:58:11: error: requirement "SRS-1 never more than programmed" names an element that does not exist: Pump has no rule "never more than programmed" (if a change removed it, remove it from the requirement or name what meets the requirement now)
```

A project can ask that somebody approve every change of what a requirement traces to:
[who may change what](ownership.md).

## The chain, end to end

| From | To | How |
| --- | --- | --- |
| system requirement | software requirement | `refining`, checked by `RQ.Order`; the documentation page lists what details each one |
| requirement | model elements | the items, checked by `RQ.Element` |
| model element | generated code | every generated branch is commented with its element's identifier; `qed trace` maps a line of code back |
| generated code | requirement | `qed trace` names the requirements the element meets |
| requirement | tests | `qed conform` reports, per requirement, how many of its transitions the tests fired |
| change | requirements | the review page lists the requirements to check again |

From a line of generated C to its requirement:

```text
$ qed trace model/domain/pump.tuml generated/embedded/pump/c-embedded/pump.c:176
model/domain/pump.tuml:31:3: Pump.Therapy[Running->Running on tick]: - on tick with dose (integer from 1 to 100), Running becomes Running if … (meets "SRS-1 never more than programmed")
```

What the conformance tests exercised of each requirement (the generated C
against the model, 664 tests):

```text
$ qed conform generated/embedded/pump --model model/domain/pump.tuml
Pump: 664 tests, 37810 steps, 14/14 transitions fired
Pump: the C behaves as the model on every step
requirement "SYS-1 safe delivery": through the 2 requirement(s) that detail it
requirement "SYS-2 alarms": through the 2 requirement(s) that detail it
requirement "SRS-1 never more than programmed": 2/2 of its transitions fired; checked after every step
requirement "SRS-2 rate within limits": 2/2 of its transitions fired; checked after every step
requirement "SRS-3 stop on alarm": 3/3 of its transitions fired; checked after every step
requirement "SRS-4 service after repeated alarms": 2/2 of its transitions fired; checked after every step
```

"Checked after every step" means that the requirement names rules,
attributes or queries: conformance compares every value and checks every
rule after every step of every test.

A change to a rule that meets a requirement puts the requirement on the
review page, next to the hazards:

```text
**Requirements to check again:**

- **SRS-1 never more than programmed**: Rule "never more than programmed"
```

The documentation page (`qed render`) has a section per requirement and a
traceability table (requirement, what it refines, what meets it).

## Scenarios that answer for a requirement

A [scenario](language.md#scenarios) is an example of the requirement in steps,
and names it with `checking`. The gate runs it on the model, so a change that
contradicts it is refused. `qed conform` runs it on the code, beside the tests
it derives, and reports it by name and by requirement. For this cooler:

```tuml
Model Cooler, version 1.

A Fan has:
  - speed: integer from 0 to 9, initially 0

State machine Life for a Fan:
  - states: Off (initial), On
  - on press with step (integer from 1 to 5), Off becomes On, then set the speed to the step
  - after 30 seconds, On becomes Off

Requirement "R-1 rest".
> A fan nobody touches stops.

Scenario "it goes off by itself" for a Fan, checking "R-1 rest":
  - on press with 2 as the step, then it is On and the speed is equal to 2
  - after 30 seconds, then it is Off
```

the C that waits a millisecond too long is found, and by which requirement:

```text
Fan: scenario "it goes off by itself", checking "R-1 rest": does not come true on the C, which differs after:
  init
  press 2
  time_passes 30000
  model: ok 0 2
  C:     refused 1 2
  (each line: outcome, state index, then every value in the order of the class)
requirement "R-1 rest": 1 did not, or was not run
```

The model gives the whole expected line, so every value is compared, and not
only those the scenario names. A scenario that starts from `given` values runs
on the generated C; on the generated Rust, whose fields are private, and on
code of your own it is reported as not run.

[Examples](language.md#examples) answer for a requirement the same way. `qed
conform` calls the function of the generated C with the values of each:

```text
examples of fault margin, checking "SRS-2 faults are seen early": come true on the C (3 examples)
examples of median: not run: the integrator provides the operation: name the C that does with --library
```

With `--library median.c`, the file that defines `probe_median`, the examples of
`median` run on that code: they are the contract's tests for whoever writes it.

## Limits

- Requirements are written in the model. Importing them from ReqIF, DOORS
  or Jira is not built yet.
- qed checks that the links exist and are consistent, not that the elements
  named actually meet the requirement's words: that stays a review
  question, which the review page and the conformance figures help answer.
- Coverage counts transitions fired and rules checked; it is not a
  structural code-coverage measure such as MC/DC.
