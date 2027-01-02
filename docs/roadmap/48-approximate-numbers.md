# Approximate numbers: money, measures and precision (step 48)

Asked by the maintainer on 2026-12-18.

Most numbers in real models are not exact integers. Some are amounts of money,
others are measures (a length, a flow rate, a temperature), and others are
results of computations that round. Each kind has its own rules: money is
exact to a minor unit and rounds in a stated way, a measure has a unit, a
resolution and an uncertainty, and a binary floating-point value cannot be
compared for equality. Today qed has `integer` with ranges and one `decimal`,
which services store as an exact decimal (Rust `Decimal`, SQL `numeric`).
`decimal` has no range, precision or unit, and fixed-size targets refuse it
(use an integer in tenths). qed should handle these numbers correctly by
construction: the model states what a number is, the gate checks every
computation against that statement, and each target gets a representation
that keeps it.

## What the model states

- **Precision and range of decimals.** `- total: decimal from 0 to 100000
  with 2 places` gives the range and the scale (digits after the point). The
  range analysis of step 11 extends to decimals, and to rationals in the Lean
  semantics. An effect that could leave the range, or produce more places
  than the attribute keeps, needs a condition or an explicit rounding.
- **Rounding, stated where it happens.** `rounded to 2 places, half to even`,
  with the usual modes (half up, half even, toward zero, up, down). The gate
  refuses an implicit rounding: dividing, multiplying by a rate or converting
  units states its rounding, or the result type keeps every digit. This
  makes a model's rounding reviewable, and the same on every target.
- **Money.** A money type has a currency, fixed by the attribute
  (`price: money in EUR`) or held by the value (`amount: money`). Its minor
  unit comes from the currency (ISO 4217: 2 for EUR, 0 for JPY, 3 for KWD).
  The gate refuses adding amounts of different currencies, and multiplying
  two amounts. Conversion goes through an explicit rate and a stated
  rounding. Splitting an amount into parts (instalments, shares, taxes per
  line) uses an allocation that loses nothing: the parts add up to the
  whole, which is proved once in Lean for the library operation.
- **Measures with units.** `- flow: measure in millilitres per hour from 0
  to 1200 with resolution 0.1`. Units have dimensions (length, time, mass,
  current, temperature and their products). The gate checks that every sum
  and comparison is between the same dimension and every conversion is by a
  known factor, which prevents mixed-unit failures like the Mars Climate
  Orbiter's. It also checks that a product or quotient gets the dimension it
  is assigned to. Affine units (degrees Celsius and Fahrenheit) allow
  differences but not sums of two temperatures. Unit catalogues are models
  (SI and its accepted units first, then domain catalogues), and names
  follow UCUM.
- **Tolerances and uncertainty.** A measure may carry an uncertainty
  (`with uncertainty 0.5`, or relative, `0.1 percent`). Comparisons then say
  what they mean: `is within 0.01 of`, `is certainly greater than` (the
  whole interval is above) or `is possibly greater than`. The gate
  propagates intervals through computations (interval arithmetic, the
  sound version of error propagation). It warns when a decision depends on
  a difference smaller than the uncertainty, for example an alarm threshold
  inside the sensor's error band.
- **Floating point, only when chosen.** Binary floating point is a
  representation, not a model type. A profile may pick it for a measure
  when speed or hardware calls for it and the stated precision allows it.
  The gate then refuses equality on such values (only tolerance comparisons
  are allowed), checks that no computation can give NaN or infinity within
  the stated ranges, and bounds the accumulated rounding error of
  sums and products against the stated precision (as Gappa or FPTaylor do).

## What each target gets

The cartridge picks the representation from the statement and the target
model, never from a table in its code:
- services: Rust `Decimal` with the scale enforced, or a money type holding
  its currency. SQL gets `numeric(p, s)` with `p` and `s` from the range and
  places, plus a `check` constraint for the range and a currency column or
  constraint. JSON carries decimals as strings, so clients do not read them
  as binary floats.
- fixed-size targets (embedded C, `no_std` Rust, SystemVerilog, WIT): a
  fixed-point integer whose format comes from the range and resolution (a Q
  format, or a scaled integer in the unit's resolution), with saturation or a
  refused overflow proved by the range analysis. The rule "use an integer in
  tenths" becomes something qed does by itself. Hardware gets the bit widths
  from the same computation, and Frama-C contracts state the scaled
  ranges.
- Lean: rationals for exact semantics, intervals for uncertainties, and
  a floating-point model only where a profile chose floats.
- Reverse engineering (step 26) reads `float`, `double`, `BigDecimal` and
  money libraries in existing code as measures or money with a proposed
  precision. The review flags a float used for money as a hazard.

## Order of work

1. Decimal ranges and places, with rounding stated where precision is lost.
   This extends the range analysis to decimals (rationals in Lean) and
   generates `numeric(p, s)` and checked scales in services.
2. Money: currencies, minor units, refusal to mix currencies, conversions
   by rate with rounding, lossless allocation proved in Lean.
3. Measures with units and dimensions: unit catalogues as models,
   dimension checks in the gate, conversions by factor, affine units.
4. Fixed-point lowering for fixed-size targets from range and resolution,
   replacing the refusal of `decimal` in the C, Rust and SystemVerilog
   target models.
5. Uncertainty and tolerance comparisons, with interval propagation in the
   gate, and floating point as a profile choice with bounded error.

## Progress

- 2026-12-18: 3 started, brought forward by step 49. Measures in whole
  numbers of a unit (`measure in square metres`), the unit catalogue as a
  model of instances (`model/units/units.tuml`; square, cubic and per
  composed), the unit in the IR, and the Lean unit gate (U.Mismatch, U.Set):
  sums, comparisons, choices and effects of one unit, products of units.
  Next: conversions by exact factor, then affine units with 1.
- 2027-01-01: point 5 planned after step 65k, with what a program that measures
  buildings (ink) asked for. An uncertainty belongs to each VALUE, and not only
  to the attribute: two readings of one height have their own. It is absolute or
  relative, and a standard deviation or a limit, and which one is stated. A rule
  over such values has three answers: it certainly holds, it certainly fails, or
  it cannot be told (1.20 m give or take 0.01, against `at least 1.195`). `qed
  evaluate` already answers `undecided` for an unknown value; this extends it to
  a value known within limits, and the lowered IR says it too.
- 2027-01-02: point 5 started with the facts of `qed evaluate`, which needed no
  new sentence: a fact may be a number within absolute limits or a percentage of
  it, with its source (`Within`), and an undecided rule names it as the cause
  (`Uncertain`). The evaluator already computed between bounds. Not done: standard
  deviations (only limits decide, so a program gives the multiple it trusts),
  values that depend on each other (each is taken by itself), and sentences of a
  model that say `certainly` or give the uncertainty of an attribute.
