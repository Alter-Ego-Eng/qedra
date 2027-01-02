# Rules on facts

A program that measures things (a drawing, a delivery, a machine) can ask which
rules of a model they break. It gives **facts**, the objects it knows with their
values, and gets for each rule: it holds, it fails, or it is undecided. What
fails comes with the value measured, the bound and how far the one is from the
other; what is undecided, with the values it lacks.

The work is `evaluate`, in the [library](library.md) and as a command.

```tuml
Model Freight, version 1.

A Material is one of: Wood, Steel, Cardboard.

A Crate has:
> A crate that goes through the door of a warehouse.
  - width: measure in centimetres with 1 decimals from 10 to 300
  - height: measure in centimetres with 1 decimals from 10 to 300
  - material: Material
  - strength: measure in kilograms with 2 decimals from 1 to 500
    > The most its floor carries.
  - label: optional text of at most 40 characters

Rule "fits the door" for a Crate:
  (the width is at most 78 and the height is at most 200) or (the height is at most 78 and the width is at most 200).
> Upright, or lying on its side.

Rule "not too heavy" for a Crate:
  (the sum, for each parcel of the parcels, of the weight of the parcel) is at most the strength.

Rule "a light parcel each" for a Crate:
  for each parcel of the parcels, the weight of the parcel is at most 25.

A Parcel has:
> What a crate holds.
  - weight: measure in kilograms with 2 decimals from 0.01 to 80
  - receiver: person name

Association Packs:
  - crate: Crate
  - parcels: list of Parcel

Preference "easy to recycle" for a Crate:
  the material is not equal to Steel.
  - weight 2
  - applies if the width is at most 100
  - source "The carrier's guide"
```

## From Python

```python
from pathlib import Path

import qedra
from qedra import Outcome, Unknown

workspace = qedra.Workspace({"freight.tuml": Path("freight.tuml").read_text()})
evaluated = workspace.evaluate("freight.tuml", [
    {"class": "Crate", "name": "c1", "values": {
        "width": 80.5,
        "height": 120,
        "material": "Wood",
        "strength": 60,
        "parcels": ["p1", "p2", "p3"],
    }},
    {"class": "Parcel", "name": "p1", "values": {"weight": 26.5}},
    {"class": "Parcel", "name": "p2", "values": {"weight": 12}},
    {"class": "Parcel", "name": "p3", "values": {"weight": Unknown("no label")}},
])
assert evaluated.verdict is qedra.Verdict.Passes  # of the model
assert not evaluated.misfits  # every fact fits it
results = {j.name: j for j in evaluated.judgements}

light = results["a light parcel each"]
assert light.outcome is Outcome.Fails  # whatever p3 weighs
finding = light.findings[0]
assert finding.path == ("p1",)
assert (finding.measured, finding.bound, finding.unit) == ("26.5", "25", "kilograms")
assert finding.difference == "1.5"
assert finding.feature == "Parcel.weight"

heavy = results["not too heavy"]
assert heavy.outcome is Outcome.Undecided
reason = heavy.reasons[0]
assert (reason.object, reason.feature, reason.text) == ("p3", "weight", "no label")
```

The model is read and checked at the first call; the calls after it, from any
thread, only evaluate. A model that fails its gate is not evaluated: `problems`
says why. Without a gate the rules are evaluated and the verdict is
`NotChecked`.

## Facts

A fact is a dictionary with a `class`, a `name` by which the results and the
other objects call it, and its `values`, by the name of each attribute or end:
`"tread length"`, `"tread_length"` and `"treadLength"` are one name.

| In the model | Given as |
| --- | --- |
| a number, a measure | a number in the unit of the model (`80.5`), or a text or `Decimal`, which lose no digit |
| a value of an enumeration | its name, `"Wood"` |
| an object, one at an end of an association | its name, or the object itself, written in place |
| a list | a list |
| a moment, a date | a `datetime` with a time zone, a `date`, or a text (`"2026-12-24T09:30:00Z"`) |
| an optional value that is not there | `None` |
| a value nobody knows | `Unknown("why")` |
| a number known within limits | `Within(1.20, 0.01)`, or `Within(1.20, percent=0.5)` |
| a list of which only some items are known | `Unknown("why", known=(…))` |

A `float` is taken for the digits Python prints: `0.1 + 0.2` is
`0.30000000000000004`, more decimals than a measure holds. Round it first.

**A number that was measured** is known within limits: `Within(1.20, 0.01,
source="a tape")` is 1.20 give or take 0.01, in the unit of the model. A rule
then has three answers: `the width is at least 1.19` certainly holds, `at least
1.25` certainly fails, and `at least 1.195` is undecided, because of `give or
take 0.01, a tape`. The limits belong to the value and not to the attribute, so two
readings of one height have their own. They are ends that the value is never
beyond, not a standard deviation: for one, give the multiple you trust (twice, three
times), and say so in the `source`. In JSON it is `{"value": "1.20", "within":
"0.01", "source": "a tape"}`, or with `"percent"`; in TypeScript, `new
Within("1.20", { limit: "0.01" }, "a tape")`.

**What is not given is unknown, never assumed**: not its initial value, not
absent. A link is written at either end; an end nobody wrote is unknown too,
since other objects may be linked to it. A program that gives every link says
so with `closed=True`: an end that was not written then holds what the other
ends say, and nothing else.

Objects of the [types of a model](types.md) are facts as they are, by the `id`
they have; `fact` changes some of their values. These objects hold a link at
the end that has one object (`crate_id`), so `closed=True` goes with them:

```text
workspace.evaluate("freight.tuml", [crate, fact(parcel, weight=Unknown("no label"))], closed=True)
```

### Facts that do not fit

A value of the wrong type, out of its range, with a name the model does not
have, or a link to nothing does not raise: `misfits` lists each with its
object, its attribute, the rule of the [catalogue](../reference/diagnostics.md)
it breaks and a message. The value then counts as unknown, for that reason, and
everything that does not depend on it is still evaluated. Only facts that are
no list of objects are a `MisuseError`.

## What is settled, and what is not

A result is decided when no value the unknown ones may have would change it:

| Unknown | Decided when |
| --- | --- |
| one side of `and`, `or` | the other settles it: `false and …`, `true or …` |
| an element in `for each …`, `there is …` | another element fails it, or meets it |
| the condition of `(A if …, otherwise B)` | both values give the same result |
| a number | its bounds do: a value nobody knows is within the range of its attribute, one known within limits is between them, and what is computed from it within what that gives |

So numbers are known between bounds:

- **A sum** with an unknown item is at least the others plus the least the item
  may be. If that is already too much, the rule fails.
- **The smallest** of a list is at most the smallest known; the largest, at
  least the largest known.
- **The number** of the items of a list is known when only the items are
  unknown. Of a list that may hold more, it is at least the number known.
- **The first, the last and the next** of a list that may hold more are
  unknown: it is not known where the others go.
- **`no two … have the same …`** fails when two known ones do; it holds only
  when every key is known, or cannot be equal.
- **A division** by a number that may be zero is unknown. By zero itself, it
  has no value, and the rule is undecided unless something else settles it.
- **A square root** is computed between two numbers with nine decimals, which
  settles nearly every comparison. `exp`, `ln`, `sin`, `cos` and `tan` have no
  exact value: what depends on them is undecided.

Each unknown value is taken by itself: `the width minus the width` of an unknown
width is not seen to be zero. A result may then be undecided although every
value would give the same; it is never decided wrongly.

A comparison that reads a value known to be **absent** does not hold, `is not equal
to` included, as in the [generated services](language.md#optional-values) and for the
gate: write `the X is absent or …` where an absent value is allowed.

Arithmetic is exact, in fractions of 128 bits: nothing is rounded. A number
that does not fit makes the rule undecided.

In TypeScript the facts are objects of the same shape, and an unknown value is `new
Unknown("why")`: `await workspace.evaluate("freight.tuml", [{ class: "Parcel", values: {
weight: 12 } }])`. The objects that `qed gen types` makes do not know their class there, so
it is always given.

## Results

A `Judgement` for each rule, then each [preference](preferences.md), of each
object, in the order of the facts, then of the model: the object and its class,
the `element` (`Crate.fitsTheDoor`), the `name` as the model writes it, the
`weight` of a preference, and the `outcome`: `Holds`, `Fails`, `Undecided`, or
`NotApplicable` for a preference whose `applies if` does not hold.

One that **fails** has `findings`, a comparison each:

- `condition`, in the words of the model, and `path`, the elements of the lists
  it was read on: an object by its name, a value by its place (`2`).
- `measured`, `relation`, `bound`, `unit` and `difference`. The relation is
  what was asked for (`AtMost`), also under a `not`. A number that is itself
  known only between bounds is written so (`at least 1200`); one whose decimals
  do not end is a fraction (`10/3`).
- `object` and `feature`, the attribute to change, when the value measured is
  one attribute.
- `ways`: a rule that asks for one of several things, as `or` does, leaves a
  choice. Each `Way` names a `choice` and which `way` out of it the finding is
  part of. To put the rule right, take one way of each choice and put right
  every finding of that way, and every finding that has no way.

One that is **undecided** has `reasons`, what it depends on: a `cause`
(`Unknown`, `Uncertain`, `NotGiven`, `Unfit`, `TooMuchWork`, `NoValue`, `NotDefined`), the
object and the attribute, and the reason given.

A rule takes at most `steps` steps on an object, a setting of the workspace
(1000000 unless said otherwise). Beyond, it is undecided, with that cause.

### Personal data and secrets

A value marked [personal data](language.md#personal-data-and-secrets), or
computed from one, is not repeated in a result: the finding says which
comparison failed, with `hidden` true and no value. With `personal=True` it is
shown. Rules cannot read a secret (the gate refuses such a model), and one that
does not fit is not repeated either. Personal data still decides the result. The names of objects
and the reasons of unknown values are the program's own words and are repeated:
do not put personal data in them.

## The command

`qed evaluate MODEL FACTS.json` reads the same facts as a JSON list, with
`{"unknown": "why", "known": [...]}` for an unknown value, and prints what
fails and what is undecided:

```text
$ qed evaluate freight.tuml facts.json
Crate c1 breaks "fits the door"
  the width is at most 78: it is 80.5 centimetres, 2.5 over 78 (choice 1, way 1)
  the height is at most 78: it is 120 centimetres, 42 over 78 (choice 1, way 2)
Crate c1 is undecided on "not too heavy"
  for the weight of p3: no label
Crate c1 breaks "a light parcel each"
  the weight of the parcel is at most 25 (p1): it is 26.5 kilograms, 1.5 over 25
rules: 0 hold, 2 fail, 1 undecided
preferences: 1 hold, 0 fail, 0 undecided, 0 not applicable
```

It exits with 1 if the model or a fact is not right, or a rule fails. With
`--format json` it prints the [JSON contract](../reference/json-contract.md).

## Questions to a person

What the rules still wait for can be asked of somebody, in the words of the model:

```text
$ qed ask-for freight.tuml facts.json
1. What is the strength of Crate c1, in kilograms, from 1 to 500?
   The most its floor carries.
   It decides the rule "not too heavy" of Crate c1.
2. What is the weight of Parcel p3, in kilograms, from 0.01 to 80?
   It is not settled: no label.
   It decides the rule "not too heavy" of Crate c1.
```

Only what an undecided rule or [preference](preferences.md) depends on is asked, once,
and first what the most rules wait for; last, what the facts say nobody knows. Names,
units, ranges and choices are the model's, so the same facts always give the same
questions. What no one answer settles (a list, a link, a secret) is told apart.

`qed read-answer freight.tuml Parcel.weight "about 12"` reads an answer: how it was
understood, to be shown to whoever gave it, and the fact to put among the values.

| Answer | Read as |
| --- | --- |
| `12.5` | 12.5, in the unit of the question |
| `12500 grams`, `1 tonne` | the same, converted exactly |
| `12.5 give or take 0.2`, `12.5 kilograms give or take 200 grams`, `200 give or take 2 percent` | a number [known within limits](#facts) |
| `about 12`, `about 12.5`, `about 1200` | give or take one of the last digit that is not a zero: 1, 0.1 and 100 |
| `yes`, `no`; a value of the list; a date; a text | itself |
| `none` | no value, when it is optional |
| `unknown`, `unknown, no label` | not known, and why |
| a number, then a comma and a few words (`12, the driver`) | the number, and who says so, kept when it has limits |

Nothing is guessed: anything else is refused with what may be written. `12,5` is, since
it is one number in some countries and two in others. `about` is wide on purpose: too
wide, a rule stays undecided and the value is asked for again, `closer than give or take
100`; too narrow, it would be decided wrongly. Say how much with `give or take`.

In a program it is `inquire` and `answer`:

```text
for inquiry in workspace.inquire("freight.tuml", facts).inquiries:
    said = input(inquiry.question + " ")
    read = workspace.answer("freight.tuml", inquiry.class_name, inquiry.feature, said)
    print(read.said or read.refusal)
```

`read.fact` is JSON: `json.loads(read.fact)` goes among the values of the object.

## The same answer as the gate

`qed check` evaluates rules on the [instances](instances.md) a model writes, in
Lean. On facts that are known, `evaluate` gives what the gate gives, wherever
the gate gives an answer: tests compare the two on every model of the
repository, with facts made at random. Other tests replace unknown values by
others and see that nothing that was decided changes.
