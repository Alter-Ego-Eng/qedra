# Patches

A patch is the only way an LLM changes a model, and the easiest way for a
person to propose one. It is written in the same language as the model, in a
`.tpatch` file:

```tpatch
Patch for Shop, version 1.

Add:
  An Order has:
    - refunded amount: decimal

  Rule "refund within payment" for an Order:
    the refunded amount is at most the paid amount.

  State machine Lifecycle for an Order:
    - states: Refunded (final)
    - on refund with amount (decimal), Paid becomes Refunded if the amount is at most the paid amount, then set the refunded amount to the amount

Remove from state machine Lifecycle for an Order:
  - on cancel, Placed becomes Cancelled
```

Apply it with:

```sh
qed apply shop.tuml refunds.tpatch            # rewrites shop.tuml if the gate passes
qed apply shop.tuml refunds.tpatch --dry-run  # prints the result instead
```

`qed apply` parses the patch, applies it, resolves the whole model again and
runs the Lean gate. **The model file is rewritten only if all of this
succeeds**, in canonical form. Otherwise nothing changes and every problem is
reported, as with `qed check`.

To have an LLM (or any program) write the patch, and repair it until the gate
accepts it, use [the change loop](change-loop.md): `qed change`.

## The header

`Patch for Shop, version 1.` names the model and the version the patch was
written against. qed refuses a patch for another model or another version. The
version changes only when you change it, so it does not say whether someone else has
changed the model since you read it: [the record](#what-a-patch-was-written-against)
does.

`>` lines right after the header describe the model itself: they set its
description, or replace the one it has.

A patch for a model file that does not exist yet creates the model: qed
starts from the empty model the header names, at the header's version, and
applies the patch as usual (the gate included). The file must be named
after the model, `probe-kit.tuml` for `ProbeKit`, so a mistyped path never
creates a model:

```tpatch
Patch for ProbeKit, version 1.
> Probes and what they measure.

Add:
  A Probe has:
  > One probe.
    - reading: integer from 0 to 99, initially 0
```

`qed apply probe-kit.tuml new.tpatch` writes `probe-kit.tuml`. This is how a
new package of a metamodel starts (step 34a), since models in
`model/self/` and `model/domain/` change only through patches.

## Operations

Operations run in order. Each one is one of:

| Operation | Effect |
| --- | --- |
| `Add:` followed by declarations | New elements are added. An element that already exists is **extended**: new values for an enumeration, new attributes for a class, new states and transitions for a state machine, new values for an instance. Adding something that already exists is an error that points to `Replace:`. |
| `Replace:` followed by declarations | Each declaration replaces the existing element of the same name, in place: a whole enumeration, class (its kind and attributes), rule, state machine or association. |
| `Change:` followed by instances | Each instance must exist (else the error points to `Add:`): the values and links listed replace those written, or are added; the others are kept. A link lists all the objects at that end. |
| `Remove operation median.` | Removes an operation (a bridge); the gate then reports every call left to it. |
| `Remove Customer.` | Removes a class (with its rules and state machine), an enumeration, an association or an [instance](instances.md). |
| `Remove from an Order:` then items | Removes attributes (`- item count`), derived values (`- the room`), rules (`- Rule "non negative total"`), [preferences](preferences.md) written in this model (`- Preference "roomy flats"`, also for a class of a used model) or the state machine (`- State machine Lifecycle`) of a class, or values of an enumeration (`- USD`). |
| `Remove from Courtyard:` then items | Removes values or links written for an [instance](instances.md) (`- plot area`), named without an article; each must be written. |
| `Remove from state machine Lifecycle for an Order:` then items | Removes states (`- state Shipped`, together with its transitions) and transitions, written as in the model without condition and effects (`- on cancel, Placed becomes Cancelled`). |
| `Move State, Transition and StateMachine to Machines.` | Moves classes (with their rules, derived values and state machines), enumerations and associations to another model of the directory, created when new (a `>` description may follow); the model then uses it. A patch of its own: see [Moving declarations](#moving-declarations). |
| `Written against:` followed by declarations | Changes nothing: [what the patch was written against](#what-a-patch-was-written-against), written by tools. |
| `Use House.` | Adds models of the directory to those the model uses, so that it can name their classes ([instances](instances.md) of another model). |

When only transitions are added to an existing state machine, the states line
can be left out:

```tpatch
Patch for Shop, version 1.

Add:
  State machine Lifecycle for an Order:
    - on reopen, Cancelled becomes Draft
```

## What a patch was written against

Ada and Ben read the same `Shop`. Ada's patch adds the value `GBP` to the currencies.
Ben's replaces the same enumeration to describe it, with the values as he had read them.
Applied after Ada's, it would drop `GBP`. So a patch can say what its author had
read of the elements it names, in the words of the model:

```tpatch
Patch for Shop, version 1.

Replace:
  A Currency is one of: EUR, USD.
  > The currencies a customer may pay in.

Written against:
  A Currency is one of: EUR, USD.
```

You never write this part, and neither does an LLM:

- `qed apply MODEL PATCH --record` writes it into the patch (with `--dry-run`, the
  model stays as it is). Do so before you send a patch to someone.
- `qed apply MODEL PATCH --base FILE` takes the model as the author had read it, for a
  patch that does not say.
- `qed mcp` remembers each model as the agent read it with `context`, and `qed change`
  the model its rounds started from.
- The [library](library.md) gives the patch with its record as `patch` of `apply`'s
  result.

It also holds the elements the patch only reads, such as the attributes of a rule it adds. If
one of these has changed since, the patch still applies, with the warning
`M.Surprising`: its author wrote it for something else.

The record changes nothing in the model. If an element is not today as the record says,
someone has changed it since, and what the patch does is [merged](merging.md) with what they
did, property by property: `GBP` stays, and the description is added. Where both changed the
same thing, that is a conflict: the model is left as it is, and the report shows the
element as it was read, as it is now and as the patch writes it (rules `M.*` of the
[diagnostics](../reference/diagnostics.md)). An element the record does not hold did not
exist for the author.

A patch without a record is applied as before. If it replaces an element and changes
several of its parts, or drops one, qed cannot tell what its author meant from what
someone else has changed since: it says what the patch does, with the warning
`M.Unrecorded`.

## What it will do

[`qed plan MODEL PATCH`](plan.md) says it before anything is written: what is at stake, the generated
files that differ, whose approval is missing, what must be verified again. A plan can be kept, and
applied later exactly as it was read.

## Who may apply it

In a project with a policy of [who may change what](ownership.md), `qed apply` says after the
gate what the change still needs, from whom and why, or refuses it with exit status 4 when the
policy says so. `--approvals FILE` gives who proposed and approved it.

## Several patches

```sh
qed apply shop.tuml ada.tpatch ben.tpatch cleo.tpatch
```

Patches written against the same model are [merged](merging.md), and the gate runs once. A
patch that needs what another adds is applied after it, wherever it is in the list. When not all hold,
qed applies those that do, each in the order given, and tells the others with the
patches they do not hold with: one bad patch does not hold up the rest. The exit
status is then 1. `--dry-run` prints the result and writes nothing.

A patch written for the model of last week is written for the one of today with:

```sh
qed rebase shop.tuml ben.tpatch --out ben.tpatch
```

What it was written against comes from its record, or from `--base FILE`. If the author's
operations still do what they did, only the record changes. Otherwise the patch is written
anew, with what it still changes, under the names of today. If it conflicts, qed says so as
`apply` does, and writes nothing.

## Moving declarations

A model that grows too large is split by moving declarations to another
model, one patch at a time (qed's own metamodel was split this way into
`qed.tuml`, `expressions.tuml`, `types.tuml` and `machines.tuml`):

```text
Patch for Qed, version 1.

Move StateMachine, State, Transition, Event, Assignment, ListUpdate, ListOp and Call to Machines.
> The state machines of classes: states, transitions, their events and effects.
```

`qed apply qed.tuml move.tpatch` then:

- writes `machines.tuml` (`Model Machines, version 1, uses Expressions and
  Types.`), created if it does not exist, with the moved declarations as
  they were written, and the models they name;
- names the classes that stay by forward declaration (`An Attribute is
  defined in Qed.`), so the new model does not use the old one: no cycle;
- adds `Machines` to the uses of the old model;
- checks that the old model, read with the models it uses, declares the
  same enumerations, classes and associations as before, and that both pass
  the gate. Otherwise nothing is written.

What stays and is held by value by what moves is refused (`Event.params
holds a Parameter by value, and Parameter stays in Qed: move Parameter too,
or make it a reference`), and so is a subclass whose superclass stays: move
the shared types first, to a model both use. Associations whose ends all
move go with them. A move changes two models, so it is a patch of its own;
it changes no element, so it has no review page.

## Descriptions in patches

Descriptions (`>` lines, see [the language](language.md#descriptions)) travel
with the elements they describe:
- `Add:` on a new element adds it with its descriptions.
- `Add:` on an existing element gives it a description only if it has none.
  If it already has one, the patch is rejected; use `Replace:` to change it.
- `Replace:` replaces the element and its description together.

## What is written stays written

`qed apply` and `qed change` keep the text people wrote. A declaration the
patch does not change stays as it stands in the model, byte for byte, even
when it is laid out differently from `qed fmt`; a declaration the patch adds
or replaces is written as the patch wrote it. Only a declaration that
merges the model's text with the patch's (items added to an existing class,
for instance) is printed in the canonical form. Declarations keep the order
and the blank lines they were written with: qed finds each one by what it
declares (`class Order`, `rule Order "non negative total"`) at the lines
the parser read it on, never by where `qed fmt` would put it; a new one goes
after the declaration before it in the canonical order, and a changed one
stays in its place. Whatever is kept, the result is read back and must mean
exactly the patched model; otherwise the whole model is printed in
canonical form. Moves, review pages and `qed fmt` pair declarations the same
way.

## Saying no

Whoever is asked for a patch may answer that the change cannot be done, in
the language of patches (step 63b):

```tpatch
This cannot be done to Order and Customer, because:
> The model does not say who approves a refund: a customer or a clerk?
```

`This cannot be done, because:` names nothing in particular; the names, if
any, are classes, enumerations, associations or instances of the model. It is
an answer for [the change loop](change-loop.md#saying-no), not a patch: `qed
apply` changes nothing, says what it is with its reason, and exits with
status 3.

## Errors

Errors in a patch point into the patch (`patch line 4, column 5`). When a
target does not exist, the message lists what does, so the next attempt can be
right:

```text
qed: refunds.tpatch: patch line 4, column 5: Order has no attribute "itemcount"; its attributes are: total, item count, paid amount, currency
```

If the patch is well formed but breaks the model (for example, it removes an
attribute that a rule still uses), the error points into the model. If the
model is well formed but wrong (an unreachable state, a rule that is not a
true/false condition), the gate reports it.

## Grammar for constrained decoding

`qed grammar patch --format gbnf|lark|ebnf` prints the patch grammar for an LLM
engine that supports grammar-constrained decoding. With
`--vocabulary shop.tuml`, the header must name the model and its version, and
everything a patch removes or replaces must be an element of the model: the
grammar itself rules out targets that do not exist. New names (in `Add:`) stay
free. `--free-text` lets the LLM [think first](../reference/grammar.md#free-text-first).
See the [command line](cli.md).

| Engine | Format | How to load it |
| --- | --- | --- |
| llama.cpp | `gbnf` | `--grammar-file patch.gbnf`, or the `grammar` field of a request to its server |
| XGrammar | `gbnf` | `xgrammar.Grammar.from_ebnf(text)` |
| llguidance | `lark` | `llguidance.LLMatcher(tokenizer, text)` |

All three are checked in CI at the versions of `scripts/engines-tools.txt`:
they accept every patch of qed's repository and refuse the same broken ones.
A text they let through follows the grammar; that it reads, applies and passes
the gate is still for `qed apply` or `qed change` to say
([what the exports leave out](../reference/grammar.md#exports-for-constrained-decoding)).

## A patch as JSON

Some LLM services do not take a grammar, only a JSON Schema the answer must follow.
For them a patch can be written as data:

```json
{
  "refusal": null,
  "patch": {
    "model": "Shop",
    "version": 1,
    "description": null,
    "operations": [
      {"Addition": {"declarations": ["An Order has:\n  - refunded amount: decimal"]}},
      {"RemovalOfItems": {
        "target": "state machine Lifecycle for an Order",
        "items": ["on cancel, Placed becomes Cancelled"]
      }}
    ]
  }
}
```

`qed grammar patch --format json-schema` prints the schema. It is made from qed's
own model of patches, [`model/self/patches.tuml`](../../model/self/patches.tuml). With
`--vocabulary shop.tuml` it also has the model's name and version, and the names of what can be
removed (an attribute with more than 250 names to choose from stays any text).

The operations are data and the declarations are sentences of the language, one in each
string, as in the model. So the schema decides which operations there are, what each
has, and, with a vocabulary, which elements they remove. It does not check the
sentences: the parser does, as for any patch. If the service takes a grammar, use the
grammar, which checks both.

An answer has either a `patch` or a `refusal`, which says why there is none: `{"elements": ["Pump"],
"reason": "The model says nothing of a battery."}`. The other is `null`. qed reads a refusal
as the sentence it stands for ([saying no](change-loop.md#saying-no)) and changes nothing.

`qed apply`, `qed change`, `qed diff --patch`, `qed rebase`, the MCP server's `apply`,
`apply_all` and `review` tools and the [library](library.md) take this form wherever they take a
patch. There is one way through: the JSON is written out as the patch text above, and that text is
parsed and checked. `qed change` and `qed apply --record` write the text. A problem is reported
where it is in the JSON, with a [JSON pointer](https://www.rfc-editor.org/rfc/rfc6901) to the
string, then the line and the column in that string:

```text
answer.json#/patch/operations/0/Addition/declarations/0:2:22: error: ...
```

A string that holds a second operation (`"Order.\n\nRemove Customer"`) is refused.

`qed patch answer.json` prints the patch as text, for people to read and to commit;
`qed patch change.tpatch --format json` prints the JSON of a patch.

### What services accept

The schema keeps to what these services document (read on 2026-12-27; qed's tests call
none of them):

| | [Claude](https://platform.claude.com/docs/en/build-with-claude/structured-outputs/schema-rules) | [OpenAI](https://developers.openai.com/api/docs/guides/structured-outputs) | [Gemini](https://aistudio.google.com/docs/structured-output) |
| --- | --- | --- | --- |
| Every property required, no others allowed | no others: must be said | both must be said | both can be said |
| Choice between forms | `anyOf`, not `oneOf` | `anyOf`, not at the root | `anyOf`; `oneOf` is read as `anyOf` |
| Recursion | refused | accepted | accepted, within limits |
| `minItems` | 0 or 1 | accepted | enforced |
| Size | not stated; "too complex" is an error | 10 levels, 5,000 properties, 1,000 enum values | not stated; too large is an error |

So the schema has no `$ref`, `oneOf` or `allOf`, no bounds on numbers, `minItems` of 1 at most,
an object at the root, and `null` for what is left out. If a service says that the schema is too
complex, leave out `--vocabulary`.
