# Mathematical expressions in the controlled language (step 57)

Asked by the maintainer on 2026-12-23. Allow full mathematical expressions
at the places of the language where a value is written. A model's author
can then state precisely what words alone state badly: a specification
(`the flow is k · √(Δp / ρ)`), an implementation hint (how a value is
best computed, which approximation is good enough), or an important
concept of the domain (a filter, a control law, a conservation law). This
may grow into a large part of the language, so the grammar and the parser
must stay modular from the start.

## Why

- **Engineering models are full of formulas.** The main audience
  (hardware, embedded, safety-critical) writes control laws, filters,
  conversions and physical laws. Today these are spelled in words (`the
  width times the height`, `to the power of`) or left to code defined
  outside the model, where neither the gate nor the generators see them.
- **The model is the whole context.** A formula left in prose or in code is
  lost to the LLM and to the reviewer. One written in the model is checked
  (types, units, ranges), shown in the review, and generated into every
  target.
- **Specification and hint are different things.** A formula may say what
  must hold (a specification, checked by the gate or by the generated
  tests), or how to compute (a hint, which a cartridge may follow or
  replace by an equivalent it proves). The language must say which one it
  is.

## What

- **Where.** Values in derived values, queries, rule conditions,
  effects, requirements and postconditions; the readable words stay the
  default, a formula being one more kind of value. A formula reads as
  part of the sentence (`The power of a Motor is the torque · the
  speed.`).
- **Notation.** Ordinary mathematical notation, in plain text with a
  canonical spelling (`qed fmt`) and an ASCII form for keyboards:
  operators with their usual precedence, written into the grammar's
  levels (no precedence declarations, so the grammar keeps its `cfg-lr1`
  certificate, step 54f), functions (`√`, `abs`, `min`, `max`, `exp`,
  `ln`, trigonometry), sums and products over lists (`Σ` over a list, as
  `the sum of … for each`), indices, piecewise definitions (the cases
  that already exist), comparisons and intervals. Names inside a formula
  are the model's own names (`the flow`), or short symbols declared once
  with their meaning (`where Δp is the pressure drop`), so that people
  can still read it.
- **Types and units.** Every formula is typed and its units are checked
  against the unit catalogue (`model/units/units.tuml`); exact and
  approximate numbers as in step 48; ranges proved by the gate as today.
- **Specification or hint.** `is defined as` (a specification, checked)
  against `is computed as` (a hint, with the tolerance it allows): the
  gate proves what it can, the conformance tests (`qed conform`) check the
  rest, and a cartridge that replaces a hint by another computation must
  show that they agree.
- **Lowering.** Each target prints formulas through its printing grammar
  (step 54): C, no_std Rust, SystemVerilog (fixed point, with the
  precision stated), Lean (for proofs), Python (`qed translate` reads
  them back).

## Modularity (a requirement, not a later clean-up)

- **The grammar in separate files.** The mathematical sublanguage is a
  grammar module of its own (`model/grammar/math.ebnf`, and its rules in
  their own Rust module beside `grammar/modules/values.rs`), joined to the
  model grammar at one rule (where a value may be a formula). Further
  parts (sums, matrices, intervals, units) are further modules joined
  the same way, never one grammar file that grows without bound.
- **The parser in separate files.** The same split for the hand-written
  parser (`tuml/syntax/math/…`) and the printer, one module per part.
  `grammar.rs` and `tuml/syntax/expressions.rs`, both now near the
  1000-line limit, are split first.
- **Each module is checked on its own.** Step 54f's checks apply to every
  module: no useless rule, no choice the next word does not decide unless
  the lookahead catalogue gives its reason, the Englib certificates, and
  no ambiguity at the joins (a formula is delimited where it meets the
  words, so that `and`, `or` and `,` keep their meaning in sentences).
- **The grammar stays the source.** Editor support, the patch grammar, the
  completion of `qed complete` and the Lark export follow from the modules
  as they do from the model grammar now.

## Steps

1. Split `grammar.rs` and `tuml/syntax/expressions.rs` into modules, with
   the way grammar modules are joined made explicit and checked. **Done
   (2026-12-23):** ten grammar modules in `grammar/modules/` (the shared
   rules in eight: declarations, classes, types, instances, machines,
   associations, conditions, values; the heads of models and patches, and
   patch operations), each naming its joins, checked by `qed grammar
   --check` and a test; every export is byte for byte as before. The
   parser's expressions are `syntax/conditions.rs` and `syntax/values.rs`.
   Formulas will join the `values` module.
2. The formula module: arithmetic with precedence levels, functions, the
   model's names; typed, with units; printed by `qed fmt`; in the
   IR and Lean gate; lowered to C and no_std Rust. Docs and tests in the
   same change. **Done in part (2026-12-23):** the IR has `Formula`,
   `Apply` (√, |x|, min, max, exp, ln, sin, cos, tan, ⌊ ⌋, ⌈ ⌉) and the
   operators `/` and `^`, typed, with units and ranges, in the Lean gate
   (proved); the `formulas` grammar module and parser read the Unicode
   notation (ASCII `-`, `×`, `sqrt(`, `abs(` are accepted and printed
   canonically); whole powers up to 16, `|x|`, `min`, `max` and the floor
   or ceiling of a number by a whole number are read by the gate and
   lowered as products and choices; SQL writes every function. Still to
   do: lowering quotients, roots and the transcendental functions to C and
   no_std Rust, which needs the decimals of step 48 (the targets refuse
   them with the reason), and floor division in the procedure IR.
3. Specifications against hints, with tolerances, through the gate and
   `qed conform`.
4. Sums, products, indices and intervals; then the hardware and Lean
   targets.
5. Measure: the same models written in words and with formulas, read by
   people (review) and by LLMs (tokens, patch accuracy in the benchmarks).
