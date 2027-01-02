# The JSON contract (`qed.v1`)

Programs that build on qed (such as ink, editors and coding agents) call the
`qed` binary and read its result as JSON. `qed parse`, `qed check`,
`qed apply`, `qed plan`, `qed may`, `qed merge` and `qed ask` with `--format json` (or `--json`) print one object per run, in
one documented shape, whatever happened. The exit status is 0 when the run
passes and 1 when it does not (3 when `qed apply` is given a refusal, 4 when a change [needs an approval](../guide/ownership.md)). The [library](../guide/library.md) gives the
same object, byte for byte, as the `json` of its results.

```json
{
  "command": "check",
  "file": "shop.tuml",
  "format": "qed.v1",
  "passes": false,
  "problems": [
    {
      "element": "Order.nonNegativeTotal",
      "fixes": [],
      "hint": "compare values with \"is equal to\", …",
      "location": {"column": 6, "file": "shop.tuml", "line": 11},
      "message": "rule \"non negative total\" is not a true/false condition: …",
      "rule": "E.RuleType",
      "severity": "error"
    }
  ]
}
```

## Every result

| Key | Value |
| --- | --- |
| `format` | `"qed.v1"`, the version of this contract |
| `command` | `"parse"`, `"check"`, `"apply"`, `"plan"`, `"may"`, `"merge"`, `"ask"`, `"evaluate"`, `"ask-for"` or `"read-answer"` |
| `file` | the model file the command was given |
| `passes` | `true` when no problem is an error |
| `checked` | only in a result of the library without a gate: `false`, with `passes` false too, since nothing was checked |
| `problems` | every problem found, as below; empty when there is none |

## Every problem

| Key | Value |
| --- | --- |
| `rule` | the rule broken: a gate rule from the [diagnostics catalogue](diagnostics.md), or `Read` for a problem reading the text |
| `severity` | `"error"` or `"warning"` |
| `element` | the qualified name of the model element (`Order.Lifecycle.Shipped`), or `null` for a problem reading the text |
| `message` | what is wrong, in a sentence |
| `hint` | how to fix it, or `null` |
| `location` | `{"file", "line", "column"}` in the model or the patch, or `null` |
| `fixes` | edits that fix it: `{"title", "automatic", "edit": {"line", "column", "length", "text"}}`; `automatic` means `qed fix` and `qed apply --fix` apply it without asking |

## What each command adds

- `parse`: `model`, the canonical IR of the model ([IR reference](ir.md)), when
  the text reads as a model, a target model or a transformation. The gate
  is not run; `problems` holds only problems reading the text.
- `check`: the problems include the gate's, and with `--profile P` what P's
  generators refuse. When the model passes and has
  [preferences](../guide/preferences.md) and instances (its own or those
  of the models it uses), `evaluations`: one per instance and preference
  of its class, `{"class", "element", "instance", "preference", "weight",
  "result", "fix"}`, with `element` the preference's id in the IR (as in
  problems), `preference` its name as written (as in `conflicts with`), `result` one of `holds`, `fails`, `not applicable` and
  `unevaluated`, and `fix` the patch that applies the preference's fix to
  the model that writes the instance (or `null`).
- `apply`: `applied`, whether the model file was rewritten (never with
  `--dry-run`); `corrections`, what `--fix` corrected in the patch
  (`{"title", "line", "column"}`); with `--dry-run`, `text`, the model as
  the patch would leave it, `model`, its canonical IR (as `qed parse
  --format json` gives it), and `patch`, the patch with
  [what it was written against](../guide/patches.md#what-a-patch-was-written-against);
  `conflicts`, what the patch would undo of the changes made since it was
  written, each also a problem: `{"rule", "element", "property", "sentence",
  "base", "ours", "theirs", "dependents", "changes", "candidates"}`, with `ours` the
  patch's side and `theirs` the model's of now (`null`: not there).
  Given [an answer that says no](../guide/patches.md#saying-no) instead of a
  patch: `refusal`, `{"elements", "reason"}`, `applied` and `passes` false,
  one problem of rule `Read` that says what it is, and the exit status 3.
- `merge` ([Merging models](../guide/merging.md)): `text`, the merged model, with
  both sides of each conflict between marks (not with `--out`); `conflicts`, as for `apply`,
  with `ours` and `theirs` the two sides as given, and `candidates` what `--take` can take that
  passes the gate; `surprising`, what merges and deserves a look, in the same shape;
  `notes`, what was followed or found alike, in sentences. `apply` has `notes` too when
  others have changed the model since the patch was written, and both changes are kept.
  With several patches, `apply` gives `patches`, those applied, and `held`, the others:
  `{"patch", "with", "problems", "conflicts"}`, `with` the patches it does not hold with.
- `may` ([Who may change what](../guide/ownership.md)): `accepted`, and `decision`, `null`
  when there is no policy before the change: `accepted`; `change`, the digest
  that approvals carry; `proposers`; `lacks`, what is still needed, each `{"area",
  "need", "approvals", "given", "candidates", "personsOnly", "touches",
  "sentence"}`, with `need` `null` for a change of the policy itself, `touches` the
  changes it is about (`{"model", "element", "sentence", "because"}`, `because` why
  an element that the area does not name touches it, or `null`); `met`, the same for what is
  given; `ignored`, the approvals that do not count, `{"account", "sentence"}`.
  Each of `lacks` is also a problem, of rule `W.Approval`, so `passes` is `false`
  while one is there. With one state only, just the problems of the policy.
  `apply` has `accepted` and `decision` too in a project with a policy; there
  `W.Approval` is among the problems only when the policy refuses the change.
- `plan` ([What a change will do](../guide/plan.md)): `summary`, the sentences for a person;
  `corrections`, what `--fix` corrected; and `plan`, by its [schema](plan.v1.schema.json), the same
  object that `--out` keeps: `format` (`"qed.plan.v1"`), `file`, `name`, `change` (the digest that
  approvals carry), `ruling` (`Accepted`, `Refused`, `NotRead`, `Conflicts`, `Declined`,
  `NotJudged`), `problems`, `patches` or `state`, `models` (those that are written), `changes`, each with
  its `hazards` (`stake`, `consequence`, `property`, `old`, `new`, `sentence`), `profiles` with every
  file that differs, `requirements`, `checks` (what to run again), `decision`, `unknown`, and `origin`,
  what it was made from. The `problems` of the contract are those of the plan and of the policy; a
  missing approval is in the `decision` only, and the exit status is then 4.
  `apply` of a kept plan has `applied`, `accepted` and `decision`, and a problem of rule `Read` for
  everything that has changed since.
- `diff`: a refusal only (a model or a patch that does not read). What
  changes has [an object of its own](../guide/review.md#for-tools).
- `evaluate`: what [facts](../guide/evaluate.md) give on the rules.
  `misfits`, the facts that do not fit the model, each `{"object",
  "feature", "rule", "message"}`; `judgements`, one per object and rule or
  preference: `{"object", "className", "element", "name", "weight",
  "outcome", "findings", "reasons"}`, with the keys of the
  [library's results](library.md) in camel case. `problems` and `passes`
  are about the model: the exit status also tells of misfits and of rules
  that fail.
- `ask-for`: the `misfits` of the facts, the `inquiries` and the `others`, as
  [`Inquired`](../guide/evaluate.md#questions-to-a-person) holds them.
- `read-answer`: the `fact` as a JSON text, and how it was `said`; or the
  `refusal`.
- `ask`: `question`, the [question](../guide/questions.md) in its canonical
  form; `corrections`, what was corrected in it, in words; and `answer`, by
  its [schema](answer.v1.schema.json): `verdict` (`Yes`, `No`, `Unknown` or
  `null`), `found` and `total`, `findings` (each an object with one key, its
  kind: `{"Sentence": {"quotes": [{"model", "line", "text"}]}}`; `model` is
  `null` for the model asked), `leftOut`, `unevaluated`, `hidden` (the
  attributes whose values are personal data and not shown) and `question`
  (the canonical form, only when it was not asked so). A refused question
  has no `answer` and one problem, of rule `Read`, whose `location` has the
  file `"question"` and whose `hint` gives the nearest forms.

## Stability

Keys are sorted and the output is deterministic. Within `qed.v1`, keys are
only added, never removed or renamed, and the meaning of a key does not
change; anything else is a new version, `qed.v2`, announced in the
changelog. The IR inside `model` follows its own versioned schema
(`ir.v1.schema.json`).

A program needs two binaries: `qed`, and the Lean gate `qed-check`, which
`qed` finds through `$QED_CHECK`, next to itself, or on `PATH`. Pin both to
the same qed commit.
