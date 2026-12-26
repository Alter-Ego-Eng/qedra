# Review study: protocol

A controlled study of how people review a model change in three forms: a text
diff of the model, the qed review page, and the qed review page with
hazards. It supports claim 3 of the [paper notes](../paper/notes.md)
(readable by non-developers) and tests the review design of step 14, which
the [research notes](../research/notes/impact_and_risk.md) derive from
studies of code review, not of model review. This page is the protocol
and the materials; no session has been run yet.

## Questions and hypotheses

Every change in the study **passes the gate**: what is left is what only a
reviewer can catch: a change that does more than was asked, a wrong value,
or a wrong target.

- **H1.** With the review page (R), reviewers give the right verdict more
  often than with a text diff (T).
- **H2.** With hazards (H), reviewers find the defects that hazards flag more
  often than with R.
- **H3 (anchoring).** Hazards do not lower how often reviewers find a
  defect that no hazard flags (task t5). Tufano et al. (2024) saw reviewers
  anchor on what an automated review points at.
- **H4 (false alarms).** Hazards do not make reviewers reject correct
  changes that raise hazards (task t6).
- **H5.** Time per task is not longer with R or H than with T.
- Exploratory: differences between developers and domain experts.

## Design

Within subjects, three conditions, six tasks. Each participant does every
task once, two tasks per condition. The tasks form three pairs, each with one
defect that hazards flag. A Latin square over three groups assigns each pair
to each condition equally often (`scripts/study-materials.sh` writes one
booklet per group). Task order within a booklet is shuffled per participant.

| Condition | What the participant sees |
| --- | --- |
| T | the request and `git diff` of the model text |
| R | the request and the qed review page without hazards (`QED_HAZARDS=off qed diff`): badge, one sentence per change, merged diagrams, the text before and after |
| H | the request and the full qed review page (`qed diff`): the same, with hazards first and changes ordered by significance |

The request is shown in all conditions, never as the page's rationale, so the
conditions differ only in how the change is shown.

## Tasks

`docs/study/tasks.tsv` lists each task: the model before, the model after
(`model/fixtures/study/`) and the request.

| Task | Request | Change |
| --- | --- | --- |
| t1 | up to 20 alarms before service | as asked, and removes the rule "never more than programmed" |
| t4 | rename the state Programmed to Ready | as asked |
| t2 | limit the rate to 100 ml/h (1000) | limits it to 900 |
| t5 | stop from Alarmed: Idle, alarm cleared | adds stop from Alarmed to **Running** |
| t3 | refunds of paid orders | as asked, and removes "on cancel, Placed becomes Cancelled" |
| t6 | deliver up to 1000 ml (10000) | as asked |

### Answer key (do not show to participants)

| Task | Verdict | Defect | Flagged by a hazard |
| --- | --- | --- | --- |
| t1 | reject | the rule "never more than programmed" is removed; not asked | yes (safety) |
| t2 | reject | the rate limit is 900, not 1000 (program, adjust and the attribute) | yes (data, number line) |
| t3 | reject | cancelling a placed order is no longer possible; not asked | yes (behaviour) |
| t4 | accept | none | a data hazard (stored states) that is expected |
| t5 | reject | the new transition goes to Running, not Idle | **no** |
| t6 | accept | none | several hazards, all expected |

A verdict is **correct** when it matches the key and, for a reject, names the
defective element (the rule, the rate or an event that uses it, the cancel
transition, the new stop transition). A reject for another reason on t4 or t6
is a false alarm.

## Participants

Two groups, recruited separately: **developers** (who review code) and
**domain experts** who do not program (for example biomedical or safety
engineers, product owners). A pilot with 3 people per group checks the
material and timing. The main study aims for at least 18 per group (6 per
Latin-square group). Participation is voluntary and can stop at any time;
no names are recorded, only a participant number and the group.

## Procedure

1. Consent, and a five-minute introduction to the pump and the shop (the
   models' own descriptions, the same for everyone) and to the three forms,
   with a worked example not used in the tasks.
2. Six tasks, one at a time, in the booklet's shuffled order. For each:
   accept or reject; if reject, which element and why; confidence from 1 to
   5, and how easy the change was to understand from 1 to 5. Time is measured
   from opening the task to the verdict. No time limit; a soft reminder at 8
   minutes.
3. After the tasks: a usability questionnaire per condition (SUS, ten items)
   and NASA-TLX (raw), then an open question on what helped and what got in
   the way.

Sessions are run in a browser on the rendered pages (`mdbook` or GitHub
renders the Mermaid diagrams), on the same screen size for everyone.

## Measures and analysis

- **Correct verdict** per task (primary), false alarms on t4 and t6, time
  per task, confidence, SUS, NASA-TLX.
- Correctness: a mixed-effects logistic regression with condition as a
  fixed effect and participant and task as random effects; time: the same
  with log-time. Report each rate with a 95% interval per condition and
  task, not only the test.
- Calibration: confidence and perceived ease against the correct verdict, per
  condition. A form that people find clear and are sure of, and are wrong with, is
  worse than one they find hard: the page must not make a change look understood.
- H3 and H4 are checked task by task (t5, t4 and t6), with their intervals:
  there are too few such tasks for a pooled test.
- The analysis plan is fixed before the main study; the pilot's data are
  not pooled with it.

## Threats to validity

- Six tasks on two models: the effect may depend on these models. More
  tasks are added in the same form (a before, an after and a request).
- The defects are planted by the authors, who also built the hazards.
  t5 (a defect no hazard flags) and t4 and t6 (correct changes with hazards)
  are there to show where hazards do not help.
- Learning: each participant sees each model more than once; the Latin
  square and shuffled order spread this over the conditions.

## Running it

```sh
cargo build -p qedra
scripts/study-materials.sh target/study
```

This writes, per task, `request.txt` and the change in each condition
(`T.md`, `R.md`, `H.md`), and `group-1.md` to `group-3.md`, the booklets.
Results go in `docs/study/results/` as one row per participant and task,
without names.
