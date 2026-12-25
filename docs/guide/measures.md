# Measures

A length, an area or a flow is not just a number: it has a unit. A
**measure** states it, and the gate checks that values of different units
are never added, compared or set to one another (step 48, brought forward
for building design, step 49).

```tuml
Model Rooms, version 1.

A Room has:
> A room of a house.
  - width: measure in millimetres from 600 to 12000, initially 3000
  - depth: measure in millimetres from 600 to 12000, initially 3000
  - floor: measure in square metres from 1 to 200, initially 9
  - doors: integer from 0 to 4, initially 1

Rule "not too narrow" for a Room:
  the width is at least 900 and the width is at most the depth times 3.
> 900 here is 900 millimetres: a number written in a model takes the unit of
> what it is compared with.

State machine Life for a Room:
  - states: Planned (initial), Built (final)
  - on widen with extra (measure in millimetres from 0 to 600), Planned becomes Built if the width is at most 11400, then set the width to the width plus the extra
```

## Writing a measure

`measure in UNIT`, then a range and an initial value like any integer. A
measure holds whole numbers of its unit: choose the unit of the precision
you need (millimetres, not metres, for a wall). Decimal measures with a
resolution come with the rest of step 48.

Units are named in the plural, as in a sentence, and composed:
- `square` and `cubic` before a length: `square metres`, `cubic metres`;
- `per` before a unit in the singular: `millilitres per hour`,
  `metres per second`.

The names come from the unit catalogue `model/units/units.tuml`, itself a
model of instances: lengths (millimetres to kilometres), volumes
(millilitres, litres), masses, times (milliseconds to days), currents,
temperatures in kelvins, amounts, luminous intensities, plane angles in
degrees, frequencies, forces, pressures, energies, powers, voltages and
resistances. A misspelled unit is refused with the nearest names. Degrees
Celsius and Fahrenheit, whose zero is not zero, come later with affine
units.

## Decimals

A measure may be written with a fixed number of decimals: its
**resolution**. `measure in metres with 2 decimals` holds lengths to the
centimetre, written in metres:

```tuml
Model Flat, version 1.

A Room has:
> A room of a flat.
  - width: measure in metres with 2 decimals from 0.6 to 30, initially 2.4
  - depth: measure in metres with 2 decimals from 0.6 to 30, initially 3

Rule "rooms are wider than a door" for a Room:
  the width is at least 0.9.

The Room Nook has:
  - width: 2.5
  - depth: 2.75
```

- From 1 to 9 decimals, on attributes and on the parameters of events and
  operations (`on resize with new width (measure in metres with 2
  decimals from 0.6 to 30)`). A parameter is lowered like an attribute:
  numbers written beside it in a condition or a case, and numbers given
  for it in a call (`the result of trimmed with (1.5)`), are counts of its
  resolution.
- Values are written as decimals with at most that many decimals: `2.405`
  in metres with 2 decimals is refused where it is written (an initial
  value, a value of an instance, a fix), or by the gate in a rule or a
  condition.
- The model keeps values as written (`"2.5"` in the IR). The range is
  stored in counts of the resolution: `from 0.6 to 30` is `{"min": 60,
  "max": 3000}` with `"decimals": 2`.
- For the gate, the evaluator and the generators, the measure becomes a
  whole number of its resolution: the width above is a count of hundredths
  of a metre, and every number written beside it is scaled (`0.9` is 90).
  Generated code stays in integers (fixed point); no floating point is
  involved. `qed ir lower MODEL` prints the model in that form, as
  canonical JSON (`.tuml` or IR JSON in): a tool can read the counts the
  gate checks instead of placing the decimals itself.
- The resolution is part of the unit: metres with 2 decimals and metres
  with 3 decimals are the same quantity at different sizes, and the gate
  refuses to compare them, as for millimetres and metres.

## Ranges of decimals

A plain `decimal`, a number without a unit, may have a range too, with
bounds that have decimals. A bound may be left out of the range: `greater
than` and `less than` exclude it, `at least` and `at most` include it, and
when both bounds are in, the range is written `from … to …`:

```tuml
Model Stiffness, version 1.

A Member has:
> A structural member checked against its capacity.
  - utilisation: decimal from 0 to 1.5, initially 0
  - stiffness factor: decimal greater than 0 and at most 1, initially 1
  - damping: decimal at least 0 and less than 0.2, initially 0.05

State machine Steps for a Member:
  - states: Elastic (initial), Cracked
  - on crack, Elastic becomes Cracked, then set the stiffness factor to 0.5
```

- Four spellings, one for each pair of bounds: `from 0 to 1`, `greater
  than 0 and at most 1`, `at least 0 and less than 1`, `greater than 0 and
  less than 1`. `at least 0 and at most 1` is refused: write `from 0 to 1`.
- Only decimals exclude a bound. An integer's range holds whole numbers,
  both bounds included: `integer greater than 0 and at most 10` is refused
  by the gate (R.RangeBound) with the range to write, `from 1 to 10`.
- A range that excludes a bound needs a maximum above its minimum
  (R.RangeEmpty).
- The gate compares decimals exactly, never in floating point: initial
  values and instances (R.InitialRange, I.Range), and effects
  (R.EffectRange) from numbers, values with ranges, sums, differences,
  products and choices of them.
- Services check the range: python-firestore and python-mcp before a write
  or a call, rust-axum in `violations()` and before an event, and
  PostgreSQL with a `CHECK` (`"stiffness_factor" > 0 AND
  "stiffness_factor" <= 1`). Fixed-size targets refuse decimals: use a
  measure with decimals there.
- `with N decimals` stays with measures: a plain decimal keeps the
  decimals its bounds are written with. Design note:
  `docs/research/decimal-ranges.md`.

### Ranges with one bound

Many physical quantities have one bound only: a utilisation is at least 0,
and above 1 the check fails, which is a result of the check, not invalid
data. A decimal's range may then have one bound, written with the same
words:

```tuml
Model Checks, version 1.

A Check has:
> A design check of a member: it fails above a utilisation of 1.
  - utilisation: decimal at least 0, initially 0
  - stiffness factor: decimal greater than 0, initially 1
  - margin: decimal at most 1, initially 0
  - slip: decimal less than 0.5, initially 0

State machine Steps for a Check:
  - states: Open (initial), Done (final)
  - on assess with demand (decimal at least 0) and capacity factor (decimal from 0 to 2), Open becomes Done, then set the utilisation to the demand times the capacity factor
```

- `at least 0`, `greater than 0`: no maximum; `at most 1`, `less than 1`:
  no minimum. With both bounds, a range keeps the spellings above.
- The gate checks initial values, instances and effects against the bound
  there is: the utilisation above may become anything at least 0, which
  its range holds; `set the slip to the slip plus the demand` is refused
  (`may become any number`).
- Only decimals have ranges with one bound. Integers and measures keep
  both, because fixed-size targets choose their width from them: `integer
  at least 0` and `measure in newtons at least 0` are refused (R.RangeBound,
  "write both bounds, \"from 0 to MAX\", or make the type decimal").
- Services check the bound alone: pydantic `ge=0` (python-mcp), the
  contract's `must be at least 0` (python-firestore and python-mcp),
  `self.utilisation < Decimal::new(0, 0)` (rust-axum) and `CHECK
  ("utilisation" >= 0)` in PostgreSQL. The OCL export writes
  `self.utilisation >= 0`; the Alf export refuses an event parameter with
  such a range. Design note: `docs/research/decimal-ranges.md`.

## Numbers with units

A number may be written with its unit, `9 square metres`, as a constant
reads in a rule. It has that unit wherever it stands, so a count times it
is a measure:

```tuml
Model School, version 1.

A Classroom has:
  - pupils: integer from 0 to 40
  - floor: measure in square metres with 2 decimals from 0 to 500

Rule "room for every pupil" for a Classroom:
  the floor is at least the pupils times 1.8 square metres.
> Each pupil needs 1.8 square metres of floor.

Rule "big enough" for a Classroom:
  the floor is at least 9 square metres.
```

- The unit is the longest run of words after the number that names one
  (`2 metres per second`); otherwise the number is a plain number, which
  takes the unit it is used with, as before.
- Beside a measure with decimals, the number is placed at its resolution,
  inside a product too: the rule above is `floor >= pupils * 180` in
  hundredths of a square metre (`qed ir lower`). One with more decimals
  than the measure holds is refused (`1.805 square metres has more decimals
  than the measure it is used with holds`). Each case of a value chosen
  by a condition is placed the same way, as if written alone where the
  value is used: `the floor is at least (20 square metres if the pupils is
  greater than 20, otherwise 28 square metres)` compares the floor with
  2000 or 2800 hundredths, and in `(the floor if …, otherwise 28.5 square
  metres)` the number is placed at the floor's resolution.
- A number in another unit is refused as any value in another unit is
  (`compares square metres with 2 decimals with square centimetres: the
  same quantity in two units`): write it in the measure's unit, or convert
  the measure.
- The IR keeps it as a conversion of the number by one (`{"Convert":
  {"factor": 1, "unit": …, "value": {"DecimalLit": {"value": "1.8"}}}}`);
  generated code reads the number alone.

## What the gate checks

The gate (catalogue entries `U.Mismatch` and `U.Set`) reads the unit of
every value in rules, conditions, effects and derived values:
- an attribute or parameter has its unit; another integer or decimal, and
  the number of a list, is a plain number;
- a conversion (`the width in millimetres`) has the unit converted to;
- a number written in the model takes the unit it is used with; one with
  more decimals than a measure holds is refused beside it (`900.5` beside
  millimetres);
- a number written with its unit (`9 square metres`) has that unit;
- a product has the product of the units: millimetres times millimetres are
  square millimetres;
- a sum, a difference, a comparison or a choice between two values of
  different units is refused, and so is setting an attribute to a value of
  another unit.

Two units are the same when they measure the same quantity at the same
size. Millimetres and metres measure the same quantity at different sizes:
the gate refuses to compare them, with a hint to convert. Square metres and
millimetres measure different quantities and never meet.

```
error[U.Mismatch] Room.span: compares millimetres with metres: the same quantity in two units
error[U.Set] Room.Life[Planned->Built on build]: sets the floor, in square metres, to a value in metres
```

## Conversions

`VALUE in UNIT` converts a measure to another unit of the same quantity:

```tuml
Model Hall, version 1.

A Hall has:
> A hall and the door that opens into it.
  - width: measure in metres with 2 decimals from 0.6 to 30, initially 2.4
  - door: measure in millimetres from 600 to 1200, initially 900

Rule "the door fits" for a Hall:
  the width in millimetres is at least the door.

State machine Use for a Hall:
  - states: Open (initial)
  - on widen with extra (measure in metres with 1 decimals from 0 to 5), Open becomes Open if the width plus the extra in centimetres is at most 30, then set the width to the width plus the extra in centimetres
```

- A conversion is exact: the unit converted to is as fine as the value's,
  or finer, so the value times a whole number. qed computes that number,
  the **factor**, from the unit catalogue and the resolution: metres with
  2 decimals are hundredths of a metre, which are 10 millimetres, so
  `the width in millimetres` is the width times 10.
- A conversion to a coarser unit would lose precision and is refused where
  it is written (`the door in metres`: "millimetres are not a whole number
  of metres: convert the other value to millimetres instead"). Compare in
  the finer unit.
- Only a measure is converted: an attribute, a parameter, a value of
  another object, a sum or an extreme of a list of measures, or a sum or
  difference of those. Converting to a unit of another quantity (`the
  width in seconds`) is refused.
- It binds like `2 to the power of`, tighter than `times`, `plus` and
  `minus`: `the width plus the extra in centimetres` converts the extra
  only.
- The gate (catalogue entry `U.Convert`) checks every conversion of the IR
  again: the same quantity, and a factor that is exactly the ratio of the
  two sizes. A tampered factor or unit is refused.
- The IR keeps the conversion as written (`{"Convert": {"factor": 10,
  "unit": …, "value": …}}`); the generators and the interpreter read the
  value times the factor (`qed ir expand`), so generated code stays in
  integers: `self->width * 10 >= self->door`.

## In generated code

A measure is an integer of its range on every target, as before: services
store it as an integer column, and embedded C as a fixed-width integer. The
unit is part of the model and of its IR (`unit` on attributes and
parameters, [IR schema](../reference/ir.v1.schema.json)), so command
cartridges and readers of the JSON contract receive it.

## Formulas

A value may also be written in mathematical notation, a **formula** (step
57), where that is how engineers read it: `the torque · the speed`, not
`the torque times the speed`. A value is written one way or the other,
never both, and the words inside a formula are its factors (`the speed`,
`9.81`, `(… if …, otherwise …)`).

```tuml
Model Drive, version 1.

A Motor has:
> An electric motor.
  - torque: integer from 0 to 100, initially 0
  - speed: integer from 0 to 300, initially 0
  - target: integer from 0 to 300, initially 0
  - load: integer from 0 to 1000000, initially 0

The power of a Motor is the torque · the speed.
> The same value as `the torque times the speed`.

The gap of a Motor is |the target − the speed|.

Rule "within reach" for a Motor:
  max(the speed, the target) − min(the speed, the target) is at most 300.

State machine Control for a Motor:
  - states: Idle (initial), Running
  - on start, Idle becomes Running, then set the load to (the torque + 1) · the speed
  - on halve, Running becomes Running, then set the target to ⌊the target / 2⌋
```

| Written | Means |
| --- | --- |
| `+`, `−`, `·`, `/` | sum, difference, product, quotient |
| `x²`, `x⁻¹`, `x^(1 / 2)` | powers, which group to the right; `−x²` is `−(x²)` |
| `√(x)`, `|x|` | square root, absolute value |
| `⌊x⌋`, `⌈x⌉` | floor and ceiling: whole numbers |
| `min(a, b, …)`, `max(a, b, …)` | the smallest and the largest of two values or more |
| `exp(x)`, `ln(x)`, `sin(x)`, `cos(x)`, `tan(x)` | exponential, natural logarithm, trigonometry (in radians) |

The canonical spelling is Unicode, which `qed fmt` prints; ASCII is read
too and rewritten: `-` after a value on its line (a `-` at the start of a
line still begins an item), `×` and `⋅` for `·`, `^2` for `²`, `sqrt(`
and `abs(`. A name of a function and its `(` are written together, so
`the floor` remains a name.

The gate types a formula like a value in words: a quotient, a root, an
exponential, a logarithm and the trigonometric functions are decimals,
floors and ceilings whole numbers, and `|x|`, `min` and `max` keep the
type of their arguments. It checks units through formulas (`the distance
/ the time` is in metres per second; a square root halves the powers of
a unit) and the ranges of whole powers, `|x|`, `min`, `max`, and the floor
or ceiling of a whole number divided by a whole number written in the
model (`⌊the target / 2⌋`).

Generators read whole powers up to 16 as products and `|x|`, `min` and
`max` as conditional values, so every target writes them. SQL writes
every function. Quotients, roots, the other functions and floors need
decimals (step 48) or integer division in the generated code: until then
C, Rust, SystemVerilog and WebAssembly refuse them with the element and
the reason, as for the floor above:

```text
cartridge `c-embedded`: Motor.Control[Running->Running on halve]: unsupported: a floor (`⌊ ⌋`), which needs decimals or a division: this target does not generate it yet
```
