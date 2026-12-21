# Performance: analysis, hints and fixes (step 47)

Asked by the maintainer on 2026-12-16.

qed knows more about a program than a profiler or a linter does: the
bounds of every list and text (step 11), the keys and constraints (step
45), the queries and their orderings (step 44), the measures of recursive
operations (step 35), and the target and platform (profiles, step 43). It
uses this to analyse performance before anything runs, checks the analysis
against what can be measured on a given infrastructure, and proposes fixes
as model or profile patches, never as edits to generated code.

## What is analysed

- **Complexity from the model.** Each operation, query, effect and rule
  gets a cost in time and memory as a function of the sizes it reads
  (`the orders` times `the lines of the orders`), computed from its
  expression: a quantifier over a list is linear in it, a nested one is a
  product, a `no two … have the same …` is quadratic unless a key serves
  it, a recursive operation is bounded by its measure. Bounded lists turn
  the functions into numbers: a worst case for every transition, which is
  the worst-case execution time bound fixed-size targets need (embedded C,
  hardware cycles), stated next to the model element.
- **Static analysis of the generated code.** The cartridges know which
  structure they chose for each list and key, so they report the cost of
  each generated operation; external analysers add what qed cannot see
  (stack depth with gcc `-fstack-usage`, Clippy and Cargo's performance
  lints, the critical path from Yosys for hardware).
- **Query plans.** The SQL cartridge runs `EXPLAIN` on the generated
  queries against a schema loaded with data sized from the model's bounds
  and the profile's expected volumes, and reads the plan back: full scans,
  sorts not served by an index, nested loops over large tables.
- **Measurement on an infrastructure.** Benchmarks generated from the model
  (as the conformance tests of `qed conform`, with sizes at their bounds) run on a
  chosen target (`aec`, CI, a device), and step 30's monitoring adds the
  frequencies and latencies seen in production. Measurements are compared
  with the computed costs; a gap is reported as such, so the model of the
  costs improves instead of being trusted blindly.

Each result names the model element it comes from, its cost, the sizes
that drive it, and whether it was computed or measured. `qed perf MODEL
--profile P` gives the report; budgets can be stated in the model or the
profile (`a bolus is decided within 200 microseconds`) and checked by the
gate where the cost is computed, by the measurement where it is not.

## Hints and fixes

Proposals are patches, checked by the gate and by the tests before they are
offered, each with the cost before and after and what it costs elsewhere
(memory, write time):
- **Data structures.** A lookup in a list that can be large, by a key the
  model enforces (step 45), becomes a map on that key: an ordered map where
  order is used (the natural order of step 44), a hash map where it is not,
  a sorted array or a fixed-size table on bounded targets. The choice is a
  profile setting per list, so the model's meaning does not change.
- **Queries.** Rewrites that keep the answer: a filter moved before a join,
  a correlated subquery turned into a join or a semi-join (`there is … such
  that`), an aggregate computed once, a projection narrowed to the values
  used; indexes proposed or removed as step 45 describes.
- **Algorithms.** An equivalent and cheaper form, from a catalogue of
  rewrites each proved in Lean to keep the result (step 11c's library
  operations): a nested search replaced by a lookup, a repeated sum kept as
  a derived value updated by the effects, a sort replaced by an order
  maintained on insertion, a quadratic distinctness check by a set.
- **Model hints.** Where no rewrite applies, a note on the element: a list
  without a bound, a query without an order that forces a sort, a rule that
  reads every object on every change.

Fixes are applied automatically only when the rewrite is proved equivalent
and the profile allows it; otherwise they are offered for review on the
review page (step 12), with the costs shown.

## Order of work

1. Costs from the model for operations, queries and rules, with worst
   cases on bounded targets; `qed perf` reports them.
2. Data structure choices in the profiles, with the map and sorted-array
   rewrites for keyed lookups.
3. Query plans for the SQL cartridge (`EXPLAIN` on sized data) and query
   rewrites.
4. Generated benchmarks on an infrastructure, compared with the costs.
5. The catalogue of proved algorithm rewrites; budgets in the gate.

**Solvers (2026-12-21).** Where a choice must be optimal rather than
merely proved (the structure of each list and key under the budgets, and,
with step 30, the cheapest deployment that meets the service levels), a
MIP solver such as HiGHS may advise: its choice becomes a patch, checked
by the gate, so generation never depends on the solver (paper notes,
2026-12-21).
