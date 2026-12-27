# Diagrams and review

People review models, not generated code. qed projects every model into a
documentation page with diagrams, and every change into a review page that
shows exactly what changed, in the words of the language. Both are Markdown
with [Mermaid](https://mermaid.js.org) diagrams, which GitHub, GitLab and
most Markdown viewers render directly.

Projections are read-only and deterministic: the same model always gives the
same page, byte for byte, so committed pages can be checked in CI.

## The documentation page

```sh
qed render shop.tuml > shop.md
```

The page holds:
- the model's description;
- a class diagram: enumerations with their values, classes with their value
  attributes, inheritance, containment and references, and associations with
  their multiplicities;
- a section per enumeration, class and association, with every description
  in full, the attributes and rules;
- a state diagram for each state machine, with the description of each state
  inside it, and the list of transitions.

In the class diagram, an element's description is its tooltip. In the
section text, a description's headings nest under the page's own headings: a
`## Scope` in a class description becomes a `####` heading inside that class's
section.

Examples: [the shop](https://github.com/Alter-Ego-Eng/qedra/blob/main/model/review/shop.md),
[a model with descriptions](https://github.com/Alter-Ego-Eng/qedra/blob/main/model/review/described.md),
and [qed's own metamodel](https://github.com/Alter-Ego-Eng/qedra/blob/main/model/review/qed.md).

## The review page

```sh
qed diff shop.tuml shop-after.tuml > review.md
qed diff shop.tuml --patch refunds.tpatch > review.md   # without applying it
qed apply shop.tuml refunds.tpatch --review review.md
```

To see at once what a change will do to the models, the generated files, the approvals and the
requirements, with a summary in a few sentences, use [`qed plan`](plan.md).

`qed diff` compares two models, `.tuml` or IR JSON, element by element. An
element is a class, an attribute, a rule, a state, a transition, and so on.
Elements are matched by identifier, so moving text around is not a change.
A patch only adds, replaces and removes, so qed finds **renames and moves**
itself. Renames are found as [a merge](merging.md) finds them: a removed and an
added element of the same kind, in the same place, that say the same once
the name is set aside, or for one with parts (a class, an enumeration), that share
at least half of them. A removed and an added element with the same name and the same
line in two declarations are one move. What changed only because it mentions the
renamed element (the transitions of a renamed state, a rule using a renamed
attribute, in any class) is folded under the rename. `qed apply --review` writes the
review page of the patch it applies, but only when the patch passes the
gate.

The page puts prose first: reviewers made two to three times fewer errors
reading changes as sentences than as a diff tree (Störrle 2013; see
[the notes](https://github.com/Alter-Ego-Eng/qedra/blob/main/docs/research/notes/model_diff_visualisation.md)).
It has:
- a badge counting each kind of change, such as `+4 ~1 ⇄1 -1`
  (`+` added, `~` changed, `⇄` renamed, `↷` moved, `-` removed);
- one sentence per change, with a coloured icon: "🟦 rename the state
  Programmed of Pump to Ready (2 elements that mention it follow)", "🟨
  change the attribute rate of Pump: "1200" becomes "1500"";
- for each class, enumeration or association that changed, a `diff` block in
  the language itself, with the unchanged head line as context:

  ```diff
    An Order has:
  +   - refunded amount: decimal
    State machine Lifecycle for an Order:
  +   - state Refunded (final)
  -   - on cancel, Placed becomes Cancelled
  ```

- one merged class diagram: the model after the change with what it removed,
  added elements in green, changed ones in amber, those with only renamed or
  moved members in blue, removed ones in red with a dashed border; the
  diagrams before and after are folded beneath it;
- the state diagram before and after for every state machine the change
  touches. Each state that gains, loses or changes a transition is
  highlighted.

A change of description counts as a change of its element, so a review shows
documentation changes too.

[Example: the refunds patch](review-example.md) (this book draws the Mermaid
diagrams in the browser, as GitHub does).

### Meaning unchanged

The review compares meanings, not texts. A declaration worded or laid out
differently but meaning the same is listed under the title as **Meaning
unchanged** (worded differently), so it needs no second look; when nothing
else changed, the page says "No change of meaning". The terminal review
prints the same line, and `--json` lists those declarations as `reworded`.

## Hazards

Before the list of changes, the review names what a reviewer must check:
each **hazard** is a sentence with a category, found by a typed rule for its
kind of change and kind of element (as change impact analyses type them,
Briand 2006, Lehnert 2013), and counted per category. There is no risk score
and no coloured matrix: those mis-rank changes (Cox 2008), and a word with
each icon keeps the meaning when colour is lost.

| Category | Found when the change |
| --- | --- |
| 🛡 safety | removes or changes a rule; removes or changes the condition of a transition or of a case of an operation; removes the range of an attribute; gives or changes a right, or who an actor is |
| 🗄 data | removes a class, an attribute, a state or an enumeration value; changes a type, a multiplicity or a length; narrows a range; adds an attribute without an initial value, or a rule stored objects may break; renames a state or a value |
| 🔌 interface | renames or moves an attribute (API field and column); renames a class; takes a right away; changes an event's parameters or an operation's contract |
| ⚙ behaviour | removes a transition (the event is no longer accepted there, or no longer leads to that state); sends an event to another state; changes what a transition does; widens a range; changes an initial value |
| 📦 resources | makes a value need more bytes on fixed-size targets |

A hazard says what changed when it can be computed, not only what to check.
When one comparison of a condition changed, it says whether the condition
is reversed, weaker (more values pass) or stronger, with both texts; a
transition replaced by one from the same state on the same event is a change
of target:

```text
🛡 safety: changes the condition of the transition on tick from Running to Running of Pump: weaker: "the remaining is greater than 99" instead of "the remaining is greater than 100" lets more values through
⚙ behaviour: Pump: on pause, Running now becomes Idle instead of Paused
```

Hazards come first, the most serious category first; every change is still
listed after them, so nothing is hidden. The changes are listed **most
significant first, related changes together**: changes that mention one
another (a new state and the transition into it, an attribute and the rule
or effect that uses it) form one group, groups are ordered by their most
serious hazard, and changes without a hazard come last. A changed range is drawn on a number
line, before above after, on one scale:

```text
🗄 data: narrows the range of the rate of Pump: stored values outside it need converting, and events with them are refused
    before ┃━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┃ 0 to 1200
    after  ┃━━━━━━━━━━━━━━━━━━━━━━━━━━━━┃·········· 0 to 900
```

`QED_HAZARDS=off` leaves the hazards out (and lists changes in change-set
order): an ablation for the [review study](../study/protocol.md) and for
benchmarks, like `QED_HINTS=generic` for gate hints.

## Impact on generated code

`qed diff OLD NEW --impact` generates every profile that takes the model,
before and after the change, and compares the files: per profile and
cartridge, the files added, changed and removed and the lines added and
removed, and the profiles that refuse the model after the change (or start
taking it). Generation is deterministic, so this is the exact impact, not a
prediction. `--profile P` (repeatable) limits it to some profiles. Changed
**interface files** are named after the table: a component's WIT world, a C
header, a database schema, a service's HTTP API; whatever depends on them
must follow.

```text
| Profile | Cartridge | Files added | Files changed | Files removed | Lines + | Lines − |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| local | rust-axum | 0 | 4 | 0 | 72 | 12 |
| local | sql-postgres | 0 | 1 | 0 | 2 | 1 |

Interfaces changed (what depends on them must follow): `local/rust-axum/schema.sql`, `local/rust-axum/src/api.rs`, `local/sql-postgres/schema.sql`.
```

## Rationale

`--because TEXT` puts the requester's reason first, labelled "Why (as
requested)". qed writes what changed from the patch itself and never writes
the why: rationale reconstructed afterwards is mostly wrong (about 0.28
precision in the study the research notes cite), and descriptions that
disagree with the change get rejected. The change loop keeps the request with
the session.

## In a terminal

`qed diff OLD NEW --format term` prints the badge and the sentences, then a
box per changed class with its members: changed ones marked and coloured,
the words removed struck in red and those written in green, in place; runs
of unchanged members folded. Colours are used on a terminal unless
`NO_COLOR` is set (`--color always|never` decides); without them, a changed
line reads as `wdiff` marks it, `[-removed-]{+written+}`.

```text
Pump, version 1  ~1 ⇄1 -1
  ~ change the attribute rate of Pump: "1200" becomes "1500"
  ⇄ rename the state Programmed of Pump to Ready (2 elements that mention it follow)
  - remove the transition "on pause, Running becomes Paused" from Pump

╭─ Pump ───────────────────────────────────────────────────────────────╮
│   A Pump has:                                                        │
│ ~ rate: integer from 0 to [-1200,-] {+1500,+} initially 0            │
│   ⋯ 5 unchanged                                                      │
│   State machine Therapy for a Pump:                                  │
│   ⋯ 1 unchanged                                                      │
│ ⇄ Ready (was Programmed)                                             │
│   ⋯ 5 unchanged                                                      │
│ · on program with new rate (integer from 1 to 1200) and volume (int… │
│ · on start, Ready becomes Running                                    │
│   ⋯ 11 unchanged                                                     │
│ - on pause, Running becomes Paused                                   │
╰──────────────────────────────────────────────────────────────────────╯
```

## For tools

`qed diff OLD NEW --format json` (or `--json`) prints one object:
`changes` (for each change, whether it is an addition, change, rename, move
or removal, the element kind, its sentence, its identifier, owner and text
before and after, and the elements folded under it), `hazards` (category,
element, sentence), `impact` (with `--impact` or `--profile`) and
`because`. A model or a patch that does not read gives an object of
[the JSON contract](../reference/json-contract.md), with its problems.

A program that tells a person what changed in its own words uses the
[library](library.md#what-a-change-does): there a change also says what differs,
from what to what, with units (`the tread`, `AtLeast`, `28` to `30`,
`centimetres`), so that nothing has to be read from a sentence.

## On pull requests

Whether a pull request may be merged, by whom it is approved, is another question:
[who may change what](ownership.md#on-github).

The `model review` workflow (`.github/workflows/model-review.yml`) runs on
every pull request that changes a file under `model/`. It posts the review of
each changed model as one comment, updated on every push: the change in the
model's own sentences, then the diagrams before and after, which GitHub
renders. Reviewers see what a change means without installing anything. The
same page is in the run's job summary, which is all there is for a pull
request from a fork (its token cannot comment).

Locally, `scripts/review-changes.sh BASE [HEAD]` prints the same page for the
models changed since `BASE` (by default, in the working tree):

```sh
scripts/review-changes.sh origin/main
```

Target models and recorded sessions are left out: they have their own checks.

## Safety

Model text can quote any string, such as a rule comparing a name with
`"<none>; #1"`. Before such text reaches a diagram or a page it is escaped:
- in Mermaid labels and tooltips, as entity codes;
- in Markdown text, with backslashes.

A model therefore cannot change a diagram's structure or inject HTML.
Descriptions are Markdown on purpose and are kept as they are; Markdown
viewers sanitize them.

## Turning pages into SVG or PDF

[mermaid-cli](https://github.com/mermaid-js/mermaid-cli) renders every diagram
of a page:

```sh
npx -y @mermaid-js/mermaid-cli -i shop.md -o shop-rendered.md   # SVG files
```

Pandoc, or any Markdown-to-PDF tool, can then print the result. CI renders
every committed page with mermaid-cli (`scripts/check-diagrams.sh`), so a
diagram that qed generates is never broken.
