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
   If the project has a policy of [who may change what](ownership.md), and it asks for
   somebody's approval, the loop ends with exit status 4: what is needed is
   told, the patch is printed, and the model is unchanged unless the policy says
   otherwise. A grammar is not a permission, whatever wrote the patch.

With `--profile P` (repeatable), a patch must also be accepted by the
profile's lowering, platform gate and generators: their refusals come back in
the same report as the gate's (`model/sessions/pump-patient`: a text the
embedded targets cannot store is refused in round 1).

6. An answer that [says no](#saying-no) ends the loop too: the reason is
   printed, the model is unchanged.

After `--rounds N` refused proposals (3 by default, at most 20), qed stops,
the model is unchanged, and the exit status is 1.

The loop itself is a model: the state machine `Progress` of
[`model/self/process.tuml`](../../model/self/process.tuml), generated into
Rust (`qed_model::process`) and Lean (`Qed.Process`). `qed change` fires its
events as it goes (`propose`, `check` with the number of errors of the
grammar and the gates and of approvals that lack, `refuse`, `exhaust`, `run out`), so the round limit and the
decision to accept are the model's conditions, and `lean/Qed/Process.lean`
proves from the generated functions that a proposal counts one round and
never passes the limit, that a patch is accepted exactly when it has no
error and lacks no approval, that one that only lacks an approval waits, that a refusal ends the run without accepting it,
and that an accepted, waiting, refused or abandoned run moves no more.

## Saying no

Not every request can be met by a patch: it may contradict what the model
must keep, need what the language cannot say, or not say enough to choose. A
source that can only write patches would then write a wrong one. It may answer
instead (step 63b):

```tpatch
This cannot be done to Pump, because:
> A volume that is never refused contradicts the maximum of 500 ml. May the
> pump refuse a volume that does not fit, or is the maximum to be raised?
```

The reason is free text on `>` lines, for the person who asked. The names
after `to` are optional, joined by `and`, and must be elements of the model;
without them the sentence is `This cannot be done, because:`. A refusal
without a reason, or that names what the model does not have, is an invalid
round like any other.

A refusal is an answer, not an error. The loop ends in that round, with

- the refusal on standard output, and the model file unchanged;
- the exit status **3** (0: a patch passed; 1: none did);
- in the transcript, the round's outcome `refused`, and `refusal` with its
  `elements` and `reason`; replayed, it gives the same again
  (`model/sessions/pump-refused`: a patch the gate refuses, then the reason
  why no patch will do).

## Free text first

A model that must write a patch from its first word cannot reason about it.
So an answer may begin with free text, then has a line with only

```text
Answer to qed:
```

and after it one patch or one refusal, and nothing else. The first such line
ends the free text (spaces around it do not matter; the same words inside a
longer line are free text). What stands before is dropped, drafts included.
qed's prompts ask for this form, and `qed grammar patch --free-text` exports
it for [engines that constrain what is
written](../reference/grammar.md#free-text-first), from the same definition.

An answer without that line is still found: it starts at the header of the
patch or refusal and ends at its Markdown fence. qed never chooses between two
answers: two patches, or a patch and a refusal, are an invalid round, which
says where the second one begins.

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
writes the answer, a patch or [a refusal](#saying-no), after [free text if it
likes](#free-text-first); a Markdown fence around it is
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
declined by the API or cut short is an error, never a patch
(an answer that [says no](#saying-no) is neither). `ANTHROPIC_BASE_URL` points
the source at a proxy. qed can be built without HTTPS:
`cargo build -p qedra --no-default-features`.

## Transcripts and recorded sessions

`--transcript FILE.json` records the session: the model, the change, the
source, whether a patch passed, and for each round the patch, the outcome
(`accepted`, `awaiting`, `invalid`, `rejected`, `refused`), the gate rules broken, the feedback, the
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
