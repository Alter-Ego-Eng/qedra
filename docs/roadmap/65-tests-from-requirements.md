# Tests generated from requirements and specifications (step 65)

Asked by the maintainer on 2026-12-28: qed should be able to generate tests from the requirements
and the specifications of a system, not only from its model's behaviour.

**Status: planned. Nothing is written yet.**

## What there is

Tests derived from the model exist, each for one kind of thing: `qed conform` (boundary values and a
breadth-first search over the state machines, run against the embedded C, step 18d), scenarios of a
state machine saved as tests (step 15), hostile tests from the model (step 58), browser tests of the
generated web applications (step 51), concurrency tests (step 41). They answer *does the code do what
the model says*. They do not answer *is each requirement tested*, and a requirement is not an input to
any of them: models can already say which requirement an element answers for, but nothing turns
a requirement into a test, and nothing says which requirements have none.

## Principles

1. **A test answers for a requirement.** Every generated test names the requirement or the sentence of
   the specification it checks, so that the trace from requirement to test to result is a product of
   qed, not a table somebody keeps.
2. **The oracle is the model.** A requirement that the model states (a range, a guard, a transition, an
   invariant, a rule) gives a test whose expected result is computed from the model, as `qed conform`
   does. A requirement that the model does not state is *not* given an invented oracle: it is listed
   as a requirement without a test, with what is missing to write one.
3. **No LLM on the default path.** The same model, requirements and profile give the same tests. An LLM
   may propose the wording of a requirement as model content, through the patch grammar and the gate,
   as everywhere else; it does not write tests.
4. **Where the tests run is a profile matter.** The same test, in the model's terms, is rendered for
   the target: C, Rust, Python, TypeScript, a service's API, a browser, a simulator of the hardware.
5. **A requirement may be met by a proof instead of a test**, and then it is said so (step 62): the
   coverage report shows for each requirement its tests, its proofs, or nothing.

## Parts

- **65a, the trace.** A requirement is a model element with an identifier, a text and the elements it
  is allocated to; the gate reports a requirement with nothing allocated and an element that answers
  for none (what the models and the gate say of requirements today is to be read first).
- **65b, tests from what the model says.** For each requirement: boundary and out-of-range values,
  each transition and each refused event, the invariants after every sequence of a bounded search,
  the roles that may and may not; each test traced to its requirement.
- **65c, tests from use cases and specification sentences.** A use case with its alternative flows, a
  sentence of the controlled language that says what must happen (`must`, `shall`, a rule), an
  acceptance criterion written as a scenario: each becomes a test in the model's terms.
- **65d, coverage.** `qed coverage`: per requirement, its tests, its proofs and its last results;
  requirements with neither; tests that answer for no requirement; the model coverage that the tests
  reach (transitions, guards and ranges), so that a requirement tested only on one side of a
  boundary is shown.
- **65e, rendering.** The tests for each target and profile, run on GitHub Actions or `aec`, never in a
  generated service's own pipeline unless the profile asks.
- **65f, requirements from outside.** Reading the requirements of a system kept elsewhere (a
  requirements tool, a document with identifiers) into model elements, so that tests can be traced to
  them; a requirement that cannot be read stays a text, listed as not testable.

## Not in this step

Choosing what to require; tests of what no model states (performance on a given machine, usability);
mutation testing of the generated tests (a check that they fail when the code is wrong may come
with 65d).
