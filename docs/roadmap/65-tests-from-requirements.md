# Tests generated from requirements and specifications (step 65)

Asked by the maintainer on 2026-12-28: qed should be able to generate tests from the requirements
and the specifications of a system, not only from its model's behaviour.

**Status: started (2026-12-30): the code coverage of qed's Rust workspace is measured per crate in CI, with a floor that no change may lower (65j, first part). 2027-01-01: qed's own tests are measured by where they come from (65g). The rest is planned.**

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

## qed's own tests (self-hosting, asked 2026-12-28)

The same applies to qed itself: by the self-hosting principle ([step 56](56-self-hosting.md)) qed should
generate its own tests as far as it can, ideally all of them. Two sources:

- **From what qed's models say.** The models of qed (`model/self/`, its processes, its interpreters, its
  diagnostics catalogue) hold requirements, rules, state machines and contracts. Their tests (boundary values of
  every range, every rule of the catalogue with an example that breaks it and one that keeps it, each
  transition of the change loop, each contract of a port against its interpreter) are generated as for any
  other model, instead of being written by hand in Rust and in Lean.
- **From tests said in the model.** What no requirement or rule states (a regression found by a user,
  a case that came out of a bug, an example of the documentation) is written as a test in the model's own
  controlled language, as a scenario with its expected result (`Given … When … Then …`, or the form the
  language settles on), a first-class element with a name and a trace to what it checks. A test of this kind
  is as much a part of the model as a rule, changes by a patch, passes the gate and is rendered for the
  target (a Rust `#[test]`, a Lean `example`, a script).

Parts, after 65a to 65f:

- **65g, qed's tests are measured.** Count, as step 56 counts code, the tests that are generated, the tests
  said in a model, and those still written by hand; the aim is that the last list shrinks and each
  remaining entry says why (an engine port, a browser, a platform).
  **Done 2027-01-01**: the groups of tests of `model/self/architecture.tuml`, each with its origin (derived
  from a model, said in one, coded by hand), its reason and the step that changes it; `qed architecture`
  counts their cases, and `--check`, in CI, refuses a test that belongs to no group. The first measure: 0
  derived, 264 said (the recorded sessions, 16%), 1,425 coded (84%). Of those, 1,116 name 65h as what may
  change them; the other 309 say why they stay: ports held to their contract, a browser, the bindings, a package
  beside qed, tools, examples of Lean's. The scripts that check generated code (`scripts/check-*.sh`) are
  not cases and are not counted.
- **65h, the language of tests.** The metamodel gains the test as an element (name, scenario, expected
  outcome, requirement it checks); the controlled language, its grammar and its printer follow, and the
  existing hand-written tests are lifted into it one family at a time, starting with the ones that
  already work from a table (the diagnostics catalogue, the recorded sessions, the golden models).
  **First part done 2027-01-01**: [scenarios](65h-scenarios.md) of one object with a state machine, run by
  the gate, and the change loop of qed tested by eight of them.
  **Next, proposed 2027-01-01**: [examples](65k-examples.md) of an operation or a format, a line each.
- **65i, the fixed point of tests.** As for the code: regenerating the tests of qed from its models
  reproduces the committed ones byte for byte, and a test said in a model cannot be edited as text.

- **65j, code coverage, measured and kept under control** (asked 2026-12-28). Coverage says where the tests do
  not look, and so whether more tests are needed, or whether the code is not needed. Two levels:
  - *qed itself*: line and branch coverage of the Rust workspace (source-based, `llvm-cov`), of the Lean
    checkers that can be measured, and of the scripts and the web runtime (Python, TypeScript), run on GitHub
    Actions or `aec`, never locally at full size. Reported per crate and per module with the lines and
    branches that no test reaches, beside the measure of code by origin (step 56): code that is generated
    should be reached by the tests of its model, and what is hand-written and not reached is either missing a
    test (a requirement of 65a not yet written) or dead.
  - *the generated code of a model*: the coverage that the generated tests reach in the generated C
    (gcov), Rust, Python, TypeScript, and in the circuit (the coverage of the simulator), per target; a
    generated line that no generated test reaches means the model says something that no requirement
    covers, or a test is missing. It is reported with the model coverage of 65d (transitions, guards,
    ranges).
  - *kept under control*: a floor per crate and per target, written down in the repository and **never
    lowered by a change**: CI refuses a change that makes a covered line or branch uncovered without
    saying why (a ratchet, as the fixed point of the generated files is), and the report of `qed plan`
    (step 64) says what a change does to coverage. A coverage number is never the aim: it is read with the
    list of what is not reached, and a line that is covered by a test that checks nothing counts for
    nothing, which is what the mutation check of 65d is for.

What stays out, for good reasons that each entry says: tests of the engines that are ports (they check
the oracle's contract, not the oracle's own code), of Lean's kernel, and of the platforms that run the
checks.

## Not in this step

Choosing what to require; tests of what no model states (performance on a given machine, usability);
mutation testing of the generated tests (a check that they fail when the code is wrong may come
with 65d).
