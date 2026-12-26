# Instances

A model can write **objects** as well as classes: a house with its rooms, a
configuration, the data a test or a design starts from. An instance names
its class and itself, then the values written for its attributes and the
objects at the far ends of its associations. The gate checks every instance
against its class (catalogue entries `I.*`, `qed rules`), and patches change
instances as they change classes (step 38a).

```tuml
Model Flat, version 1.

A Use is one of: Living, Kitchen, Bedroom.

A Flat has:
  - name: text
  - floor area: integer from 20 to 400

A Room has:
  - use: Use
  - area: integer from 1 to 200
  - level: integer from 0 to 3, initially 0

Rule "bedrooms of a decent size" for a Room:
  the use is not equal to Bedroom or the area is at least 9.
> A bedroom has at least 9 square metres.

Association Contains:
  - flat: Flat
  - rooms: list of Room

The Flat Attic has:
  - name: "Attic"
  - floor area: 48
  - rooms: Galley and Nook

The Room Galley has:
  - use: Kitchen
  - area: 9

The Room Nook has:
  - use: Bedroom
  - area: 12
```

- `The Flat Attic has:` starts an instance: `The`, the class, then the
  instance's name, with a capital letter. An instance with nothing written
  is `The Room Spare.`
- Each line writes one attribute or one far end of an association, by its
  name. Several values (a list, or an end that holds several objects) are
  separated by commas and `and`, in order.
- A value is a number (`negative 3`, `2.5`), a text in quotes, `true` or
  `false`, a value of the attribute's enumeration, or the name of an
  instance. Inside a text, `\"` writes a double quote and `\\` a
  backslash, as in every text of a model.
- An attribute not written has its initial value (`level` above is 0), an
  optional one has none, a list is empty.
- A link is written at either end: `rooms: Galley and Nook` on the flat, or
  `flat: Attic` on each room. The gate reads both.
- Instances are printed after the other declarations, each with its values
  in the order of its class (`qed fmt`).

## What the gate checks

| Rule | Checks |
| --- | --- |
| I.Name | no two instances share a name, nor the name of a class, enumeration or association |
| I.Class | the class exists and is not abstract |
| I.Slot | each attribute and end is written once and belongs to the class |
| I.Type | each value has the type of its attribute; one value for a single attribute, a list for a list; instances of the right class at an end |
| I.Range | numbers within their range, texts within their length, lists within their capacity |
| I.Object | the instances named exist |
| I.Required | an attribute that is single, not optional and without an initial value is written |
| I.Multiplicity | each end links as many instances as its multiplicity allows |
| I.Rule | every rule of the class holds for the instance |
| I.Unevaluated | (warning) a rule the gate cannot evaluate on instances yet |

Rules are evaluated on the instances: `there is a room of the rooms such
that …`, `the sum, for each room of the rooms, of …` and `the towards is
absent` follow the links written, and decimals are compared exactly, never
rounded. A rule the gate cannot evaluate yet (one with a value computed in
rounds or a division) is reported as a warning, never passed silently.

[Questions](questions.md) ask the instances of a model what meets a
condition and what breaks a rule: `qed ask home.tuml "Which Room is such
that the area is less than 12?"`.

## Instances of another model

Instances often live apart from their classes: one model for the kinds of
things, one per design or data set. The instance model uses the other, as
any model of the directory may:

```text
Model Home, version 1, uses House.

The House Courtyard has:
  - plot area: 300
  - rooms: Galley, Lounge, Den and Patio
…
```

[`model/domain/home.tuml`](../../model/domain/home.tuml) writes one house of
[`model/domain/house.tuml`](../../model/domain/house.tuml) this way. A patch
creates such a model and changes it:

```text
Patch for Home, version 1.

Use House.

Add:
  The House Courtyard has:
    - plot area: 300
```

- `Use House.` adds a model of the directory to those this one uses.
- `Add:` writes new instances, or values not yet written of an instance
  that exists; `Replace:` replaces a whole instance; `Remove Courtyard.`
  removes one. The gate then checks the result: removing an instance that
  another still names is refused (I.Object).

A patch changes some values of an instance that exists, and keeps the
others, with `Change:`; `Remove from Courtyard:` removes values (no article:
`Courtyard` is an instance, not a class):

```text
Patch for Home, version 1.

Change:
  The House Courtyard has:
    - plot area: 320

Remove from Galley:
  - fronts
```

- A value listed replaces the one written, or is added if there was none; a
  link lists all the objects at its end.
- Changing an instance that does not exist is an error that points to
  `Add:`; removing a value not written is an error too.
- `qed diff` reads each changed value as one sentence: `change the value
  plot area of Courtyard: "300" becomes "320"`.
- `qed apply MODEL PATCH --dry-run --format json` gives the patched model
  as text (`text`) and as canonical IR (`model`) in one call, without
  writing anything.

In canonical JSON (`qed parse --format json`), instances are the
`instances` of the model, each with its `class`, its `name` and its
`slots`: the id of an attribute or end (`feature`) and a `value`
(`IntDatum`, `DecimalDatum`, `TextDatum`, `BoolDatum`, `LiteralDatum`,
`ObjectDatum`, `ListDatum`), as the schema
[`docs/reference/ir/instances.v1.schema.json`](../reference/ir/instances.v1.schema.json)
says.
