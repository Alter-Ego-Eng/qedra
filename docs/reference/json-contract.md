# The JSON contract (`qed.v1`)

Programs that build on qed (such as ink, editors and coding agents) call the
`qed` binary and read its result as JSON. `qed parse`, `qed check` and
`qed apply` with `--format json` (or `--json`) print one object per run, in
one documented shape, whatever happened. The exit status is 0 when the run
passes and 1 when it does not. The [library](../guide/library.md) gives the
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
| `command` | `"parse"`, `"check"`, `"apply"` or `"evaluate"` |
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
  the patch would leave it, and `model`, its canonical IR (as `qed parse
  --format json` gives it).
- `evaluate`: what [facts](../guide/evaluate.md) give on the rules.
  `misfits`, the facts that do not fit the model, each `{"object",
  "feature", "rule", "message"}`; `judgements`, one per object and rule or
  preference: `{"object", "className", "element", "name", "weight",
  "outcome", "findings", "reasons"}`, with the keys of the
  [library's results](library.md) in camel case. `problems` and `passes`
  are about the model: the exit status also tells of misfits and of rules
  that fail.

## Stability

Keys are sorted and the output is deterministic. Within `qed.v1`, keys are
only added, never removed or renamed, and the meaning of a key does not
change; anything else is a new version, `qed.v2`, announced in the
changelog. The IR inside `model` follows its own versioned schema
(`ir.v1.schema.json`).

A program needs two binaries: `qed`, and the Lean gate `qed-check`, which
`qed` finds through `$QED_CHECK`, next to itself, or on `PATH`. Pin both to
the same qed commit.
