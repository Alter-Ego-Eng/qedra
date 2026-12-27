# The change loop

`qed change` takes a change asked for in plain words and drives it to a model
that passes the gate. A **source** proposes a patch; qed checks it; every
problem goes back to the source at once; the source tries again. The model file
is rewritten only by a patch that passes.

```sh
qed change model/domain/pump.tuml \
  --request "While the pump is running, let the nurse give a bolus of up to 50." \
  --claude --transcript bolus.json --review bolus.md
```

`--review FILE.md` writes the [review page](review.md) of the accepted
change, with the request first as its rationale, labelled "Why (as
requested)": the why is the requester's words, the what is generated from
the patch.

Each round:

1. The source proposes a whole patch, written against the unchanged model.
2. qed corrects what has only one plausible correction: a misspelled name
   whose nearest name of the right kind is unique (`Runing` → `Running`,
   `the rat` → `the rate`). The corrected patch is the one checked; the
   corrections are recorded in the transcript and told to the source with
   any other feedback.
3. qed parses the patch with the patch grammar and applies it. A patch that
   does not follow the grammar, or names something the model does not have,
   is **invalid**: the source is told every problem at once, one line each,
   with its fixes. The parser resumes at the next `Add`, `Replace` or
   `Remove`; each operation that does not apply is skipped and reported; a
   name used where a skipped element was meant is not reported again.
4. The Lean gate checks the patched model. If it refuses it, the source gets
   the gate's report in Markdown: every error at once, each with its rule, the
   offending line quoted, and how to fix it.
5. A patch that passes ends the loop; the model is written in canonical form.

With `--profile P` (repeatable), a patch must also be accepted by the
profile's lowering, platform gate and generators: their refusals come back in
the same report as the gate's (`model/sessions/pump-patient`: a text the
embedded targets cannot store is refused in round 1).

After `--rounds N` refused proposals (3 by default, at most 20), qed stops,
the model is unchanged, and the exit status is 1.

The loop itself is a model: the state machine `Progress` of
[`model/self/process.tuml`](../../model/self/process.tuml), generated into
Rust (`qed_model::process`) and Lean (`Qed.Process`). `qed change` fires its
events as it goes (`propose`, `check` with the number of errors of the
grammar and the gates, `exhaust`, `run out`), so the round limit and the
decision to accept are the model's conditions, and `lean/Qed/Process.lean`
proves from the generated functions that a proposal counts one round and
never passes the limit, that a patch is accepted exactly when it has no
error, and that an accepted or abandoned run moves no more.

## Sources

| Source | What it is |
| --- | --- |
| `--patches FILE...` | Recorded patches, one per round. Replays a session deterministically: golden tests, benchmarks, or a person trying a sequence of fixes. |
| `--command CMD` | Any program, run once per round with `sh -c`: the request as JSON on standard input, the patch on standard output. A wrapper around an LLM provider's CLI, an agent, or a script. |
| `--claude [--llm-model ID] [--effort E]` | The Claude Messages API. Default model `claude-opus-5-5`, effort `high`. |

A source only ever produces patch text. It never edits the model file or
generated code, and it sees nothing but the model, the grammar and the change:
the [model is the whole context](../paper/notes.md).

### The command protocol

The JSON a command reads holds the `round` (1, 2, ...), the `change`, the
`model` (canonical `.tuml`), the `grammar` (EBNF, with the model's names as
vocabulary), the `schema` (the JSON Schema of [the same answer as
JSON](patches.md#a-patch-as-json), as text, for a service that takes only a schema), the `feedback` of the previous round, the `history` of earlier
rounds (`patch` and `feedback`), and the prompt qed would send to an LLM:
`system` and `messages` (user and assistant turns, alternating). The command
writes the patch; prose before the header and a Markdown fence around it are
removed, so a model's habit of answering "Here is the patch: ```...```" does no
harm. It may also write the patch as JSON, by the `schema`; the prompt asks for the
text form, so tell the LLM to answer with JSON when you use it. Empty output means the source has nothing more to propose.

`scripts/replay-llm.py` is a small example: it answers with recorded patches,
wrapped as an unconstrained model would.

### Claude

The Claude source needs credentials: `ANTHROPIC_API_KEY`, or a token from a
Console sign-in:

```sh
ant auth login
export ANTHROPIC_AUTH_TOKEN=$(ant auth print-credentials --access-token)
```

The instructions and the grammar are a cached system prompt, and each round
only appends to the conversation (the model's own reply goes back unchanged),
so repair rounds are mostly cache reads. qed prints the tokens of each round
and records them in the transcript. Thinking is adaptive; a reply that is
declined or cut short is an error, never a patch. `ANTHROPIC_BASE_URL` points
the source at a proxy. qed can be built without HTTPS:
`cargo build -p qedra --no-default-features`.

## Transcripts and recorded sessions

`--transcript FILE.json` records the session: the model, the change, the
source, whether a patch passed, and for each round the patch, the outcome
(`accepted`, `invalid`, `rejected`), the gate rules broken, the feedback, the
corrections qed made, and the tokens used. It contains no times, so a replayed session gives the same
bytes.

`model/sessions/` holds recorded sessions. `scripts/check-sessions.sh` replays
each one, through recorded patches and again through the command source, and
compares the transcript and the resulting model with the committed ones (CI
runs it; `QED_BLESS=1` records them). `pump-bolus` is a typical session:

| Round | Patch | Outcome |
| --- | --- | --- |
| 1 | `amount (integer between 1 and 50)` | invalid: `expected ")", found "between"` |
| 2 | no condition | rejected: `R.EffectRange` twice, the remaining may become negative and the delivered may pass 5000 |
| 3 | `if the remaining is greater than the amount ...` | rejected: `R.EffectRange`, the range analysis does not compare two values |
| 4 | `if the remaining is greater than 50 and the delivered is at most 4950` | accepted |

Round 3 shows a deliberate limit: the gate reasons with intervals and with
comparisons against numbers, which it can prove sound without heavy
machinery. The refusal asks for a condition that a reviewer can read and that
the gate can prove.
