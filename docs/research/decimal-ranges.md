# Decimal ranges and excluded bounds (2026-12-25)

Engineering services check numbers that are not counts: a utilisation from
0 to 1.5, a stiffness factor that may be 1 but never 0, a damping ratio
below 0.2. Until now only integers and measures had ranges, and both
bounds were always included. This note records the design of ranges on
plain decimals and of bounds a range excludes.

## What is needed

1. A range on `decimal`, with bounds that have decimals (`from 0 to 1.5`).
2. A bound the range does not hold: `greater than 0`, `less than 0.2`.
3. One spelling for each pair of bounds (`qed fmt` prints it), read by a
   grammar that stays free of LR conflicts.
4. Every layer checks the range: the gate (values, initial values, effects
   and instances), the services (python-firestore, python-mcp, rust-axum)
   and the database (`CHECK` in PostgreSQL).

## The spelling

| Bounds | Written |
| --- | --- |
| both included | `from 0 to 1.5` |
| minimum excluded | `greater than 0 and at most 1` |
| maximum excluded | `at least 0 and less than 0.2` |
| both excluded | `greater than 0 and less than 1` |

The words are the model's own comparisons: conditions already read `is
greater than`, `is at least`, `is less than` and `is at most`, and texts
already read `of at least 2 and at most 60 characters`. A reader who knows
the conditions knows the ranges. `at least A and at most B` means the same
as `from A to B`, so the parser refuses it with the canonical spelling
("write \"from N to M\" when both bounds are in the range"): one meaning,
one text, as for every other construct.

Candidates not taken:

- Interval notation (`(0, 1]`, `]0, 1]`): unreadable for the people the
  language is for, and two notations exist.
- `from 0 (excluded) to 1`: a parenthesis inside a type, which the grammar
  already uses around parameters (`with ratio (decimal from 0 to 1)`), so
  readers would meet nested parentheses.
- `above 0 and up to 1`, `over`, `under`, `below`: new words where the
  language already has four, and `up to` hides whether the bound is in.

The grammar (`model/grammar/qed/types.ebnf`) has three alternatives for a
range, decided by their first word (`from`, `greater`, `at`); after `at`,
`least` decides against `at most` in a text length, which only follows
`of`. `qed grammar model --check` and `qed grammar patch --check` find no
LR(1) conflict (the LALR(1) automata have 4460 and 4781 states). The
printing grammar (`model/grammar/tuml.print.ebnf`) prints the four forms
from two flags, the first alternative that fits.

## The IR

`Range` keeps its two integers and gains three fields (`types.tuml`, session
`self-decimal-ranges`):

- `decimals`: the number of decimals of a plain decimal's bounds, the
  largest written (`from 0 to 1.25` is `{"min": 0, "max": 125, "decimals":
  2}`); absent for an integer and for a measure, whose bounds are counts of
  its own resolution (`attr.decimals`). Bounds stay exact integers, as
  measures keep them, so JSON never carries a floating-point bound.
- `minExcluded`, `maxExcluded`: whether a bound is not in the range.

## Integers

An integer's range is whole and holds both its bounds: `integer greater
than 0 and at most 10` is the same set as `integer from 1 to 10`, and one
meaning has one spelling. The gate refuses it (R.RangeBound) with the
whole range as the fix. The parser refuses a bound with decimals on an
integer.

## The gate

- R.RangeType: only integers (and measures) and decimals have ranges.
- R.RangeBound: an integer's range is whole and inclusive.
- R.RangeEmpty: `MIN ≤ MAX`, and `MIN < MAX` when a bound is excluded.
- R.InitialRange and I.Range: decimal literals are compared exactly (cross
  multiplication of `n / 10^k`), never in floating point.
- R.EffectRange for decimals: an interval with exact ends, each end open
  or closed, from numbers, the ranges of the attributes and parameters a
  value reads, sums, differences, products and choices. The interval of a
  product keeps its ends closed, so it is never narrower than the values.
  This is a check, not a proof: the evaluator the soundness theorems speak
  about (`Ranges/Eval.lean`) has no decimals. An integer's proofs are
  unchanged: the integer interval of a range is its hull, bounds rounded
  inwards.
- B.Contract: an operation's decimal parameters and results may have
  ranges.

## Why not `with N decimals` on a plain decimal

Measures already have `with N decimals`: the value becomes a count of its
resolution, and every target, fixed-size ones included, keeps it in
integers. The same words on a plain decimal would either mean the same
lowering (then the decimal is a dimensionless measure, and the right
spelling is a measure without a unit, which needs its own design) or only
a check of the decimals written (then two meanings for one phrase). A
plain decimal stays a decimal number in services (`Decimal` in Rust,
`numeric` in PostgreSQL, a `float` checked against its bounds in Python),
and its range alone is checked. Left open: a dimensionless fixed-point
number, which would let fixed-size targets take ratios.

## Targets

- python-firestore and python-mcp: the contract compares with the bounds,
  `<=` or `<` by the flags, and says the range as the model writes it;
  pydantic fields take `gt`/`ge`, `lt`/`le`.
- rust-axum: `Decimal::new(n, k)` bounds, exact; a range that includes both
  bounds is `RangeInclusive::contains`, one that excludes a bound two
  comparisons.
- sql-postgres: a `CHECK` for every ranged integer and decimal column
  (`CHECK ("ratio" > 0 AND "ratio" <= 1)`), and `ALL` for arrays (`CHECK (0
  < ALL ("factors") AND 10 > ALL ("factors"))`).
- OCL export: `>` and `<` for excluded bounds, and bounds with their
  decimals; the import reads them back.
- Alf export: refuses an event parameter whose range has decimals or
  excludes a bound.
- Fixed-size targets (C, SystemVerilog, no_std Rust, WebAssembly) keep
  refusing decimals, with their reason.

## Left open

- Guards do not narrow a decimal's interval (an integer's are narrowed):
  `if the ratio is less than 0.5, set the share to the ratio * 2` is refused
  when the ratio's range alone allows more.
- Division, functions and aggregates of decimals are not bounded.
- The checked decimal interval is not yet a proved one: that needs decimals
  in the evaluator.
