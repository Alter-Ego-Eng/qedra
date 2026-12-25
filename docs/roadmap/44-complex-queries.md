# Complex queries, declarative and functional (step 44)

Asked by the maintainer on 2026-12-15. Step 24 made queries model elements
(`each … of … such that …`, finders, projections with `distinct`) and step
27 added `the first of`, `the last of` and `ordered by`. Real systems ask
more: this step brings the declarative and functional features of query
languages into the controlled language, each with one canonical spelling,
a meaning in OCL (step 22) and in Lean, and a translation per cartridge
(SQL for services, iterators for Rust, bounded loops for fixed-size targets
where the result has a stated maximum size, a refusal with the reason
elsewhere).

## Default order: the model's natural order

Answers are ordered by default, never in an order the database or the
hash of a map chooses. The order comes from the model: the identifying
key of step 45, in its stated priority, then the order of the list for
values. `ordered by` overrides it. Today, services order stored objects by
their generated id; with step 45 they order by the natural key. A test
compares the answers of every cartridge, in order, on the same population.

## Features

- **Filtering.** Beyond `such that`: membership (`whose status is one of
  Open, Held`, `whose code is in the codes of the region`), existence and
  absence (`that has a line such that …`, `that has no line`), ranges
  (`whose total is between 10 and 20`), text tests (`starts with`, `ends
  with`, `contains`), absent values (`whose discount is absent`).
- **Projections.** Several attributes at once, renamed (`the name and the
  total of each order, as name and amount`), and computed values; the
  result has a type of its own, declared or inferred and shown to the
  reader.
- **Grouping and aggregates.** `the orders grouped by the customer, with
  the number of the orders and the sum of the totals`: groups as values,
  aggregates `number of`, `sum of`, `minimum of`, `maximum of`, `average
  of` (decimal, with its rounding stated), and `distinct` inside an
  aggregate.
- **Filtering over groups** (SQL `HAVING`): `…, keeping the groups whose
  number of orders is at least 3`.
- **Ordering over groups:** by a key or by an aggregate, highest or lowest
  first, then by the natural order.
- **Joins of every kind**, as navigation where an association exists
  (step 28d) and as explicit correspondence otherwise: inner (`each order
  with its customer`), left outer with an absent value made explicit
  (`each customer with their orders, if any`), right and full outer as
  their mirror and union, semi- and anti-joins as `that has` and `that has
  no`, cross product only when written (`each pair of …`), and self-joins
  with named roles.
- **Subqueries:** a query used as a value (`whose total is greater than
  the average of the totals of all orders`), correlated or not; named
  queries reused by name, as today's operations.
- **Map and reduce:** `the totals of the orders` (map), `the sum of …`
  and folds with an initial value and a combining operation stated in the
  action language (reduce), `flattened` for lists of lists.
- **Broadcasting:** an operation applied element by element to lists of
  one length (`the prices times the quantities`), with the lengths checked
  by the gate, and a scalar spread over a list (`the prices times 2`).
- **Others:** `the top 10 …` and pagination (limit and offset, stable by
  the natural order), `the first … such that` (find), `any` and `all`,
  partitioning (`split into those that … and the others`), zipping
  (`each price with its quantity`), windows over an ordered list (running
  sums, the previous value), set operations (union, intersection,
  difference of answers of one type).

## What the gate checks

The type of every result and every aggregate; that grouping keys and
ordering keys can be compared; that a left outer join is read with its
absent value handled; that broadcast lists have one length; that every
answer on a fixed-size target has a stated maximum size; and the
termination of folds (structural, step 35). Soundness theorems state what
each answer holds, as `_mem` and `_sorted` do today for the self cartridge.

## Order of work

Filtering and projections first (they need no new result types), then
aggregates and grouping with having, then joins with step 28d, then
subqueries, map and reduce, broadcasting and windows.

## Progress

- 2026-12-25: pages (`…, in pages of at most 50`), asked by a downstream
  project in place of projections, once the question was what its screens
  lack. The bound is in the model, since callers count on it; the cursor is
  the order's value and the object's path. Firestore stores generate them,
  merged queries included. Open: pages in services (SQL's row comparison on
  the key and the id) and a count.
- 2026-12-25: joins by navigation, as pairs (`each use of the uses with its
  run`), ordered by a value of either side; an empty end gives the answer
  alone, last. Firestore stores generate them. Open: services, pairs in
  pages or merged from several queries, more than one object beside.
