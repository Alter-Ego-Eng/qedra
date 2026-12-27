# UML and OMG standards still missing, and user interfaces (step 42)

Asked by the maintainer on 2026-12-14, during step 35: which parts of UML
and of the OMG standards qed should include and still lacks, whether user
interfaces should be generated from state charts the way AndroMDA generated
them from activity diagrams attached to use cases, and whether SysML
belongs.

## What qed has today

| Standard | Covered | Missing |
| --- | --- | --- |
| UML classes | classes, attributes with ranges and lengths, enumerations, inheritance, abstract classes, associations, containment, derived values, operations with bodies, packages and imports | interfaces and realisation (planned in 40c and 39a), association classes, qualified associations, templates (generic classes), data types as value objects, aggregation as a kind distinct from containment, `isReadOnly` (41a) |
| UML state machines | states inside others (one region), entry and exit actions, internal, local and external transitions, completion, guards, effects, postconditions, time in state | orthogonal regions, fork and join, history, do behaviours, deferred events, entry and exit points, signals sent between objects, sub-machines |
| UML activities | none (loops and operation bodies cover some uses) | activities with actions, decisions, fork and join, object flows, swimlanes by role |
| UML interactions | Lean counterexamples drawn as sequences (step 15) | sequence diagrams as specifications: scenarios checked against the machines, and turned into tests |
| UML use cases | planned in step 36 | actors, use cases, include and extend |
| UML components and deployment | ports in the hardware target; deployment in target profiles and step 30 | components with provided and required interfaces, composite structure, deployment diagrams drawn from the platform model |
| UML profiles | planned in step 41 | stereotypes as models, applied per model |
| fUML, Alf, PSSM | the action language is meant to stay a subset of fUML and Alf | a conformance statement per construct, OMG's test suites (PSSM, fUML) as fixtures, and an Alf export run back to back (42k) |
| OCL | export of rules and queries (`docs/guide/ocl.md`) | import |
| QVT | transformations inspired by QVT Operational | none needed beyond that |
| MOF and XMI | metamodels in `.tuml`, IR in JSON | XMI import and export, so Papyrus, Cameo, Enterprise Architect and Capella models come and go |

## What to add, by value to qed's users

- **42a. State machines in full (UML, PSSM).** Composite states, orthogonal
  regions, fork and join, history, entry and exit behaviours, deferred
  events and signals between objects. Safety-critical and embedded users
  model these every day, and steps 41e (split and join) and the user
  interfaces below need them. The gate's semantics follow OMG's *Precise
  Semantics of UML State Machines* (PSSM), and its test suite is run as
  fixtures. Every target flattens them deterministically (C, Verilog) or
  keeps them nested (services).

  **First part done on 2026-12-27**: states inside others with one region,
  nested as deep as wanted, and entry and exit actions
  ([the meaning](../reference/state-machines.md),
  [the guide](../guide/language.md#states-inside-other-states)).
  - *Language*: `inside Running: Priming (initial), Delivering`, `entering
    Running, …`, `leaving Running, …`, `Running stays`, `Running stays and
    moves to Priming`, `when finished, Running becomes Idle`; read, printed,
    patched and merged by element.
  - *Meaning*: PSSM's, written in Lean (`event` in
    `lean/Qed/NestedMeaning.lean`). The actions of an event run one after the
    other; qed's effects, which read the values from before the event, meet
    them by substitution: each value is written in terms of those before.
  - *Lowering*: one flat machine before the gate's rules on transitions and
    every generator (`crates/model/src/nested.rs`, and the gate's own in
    `lean/Qed/Nested.lean`, compared by `scripts/check-ir-agreement.sh`).
    `flat_fires` proves that the flat machine does what the nested one means.
    The lowering is in Rust, as the other steps before the gate are: the
    transformation language makes elements from elements, and has no way to
    carry values through expressions of any shape. Every service keeps
    the flat machine too, for now.
  - *Gate*: `SM.Nested`, `SM.Inside`, `SM.Finished`, `SM.Sequence`,
    `SM.Entered`, each with its theorem; findings on the flat machine are
    told of the sentence written.

  **Next**, in the order users would miss them, and how each fits what is
  there:
  - *Regions side by side, fork and join*: an object is then in several
    innermost states. The flat machine would have one state for each
    combination, which grows as their product; keeping one state attribute a
    region, with transitions that name the region they are in, does not. The
    meaning's `path` becomes a tree, `choose` picks one transition in each
    region, and what each does commutes when they set different attributes,
    which the gate can ask (as `SM.Sequence` does of actions in turn).
  - *History*: an attribute that holds the last inner state, set when the
    state is left and read by a transition to it: one flat transition for each
    state it may hold, conditions on that attribute.
  - *Deferred events*: a bounded list of events kept on the object, and a
    step that takes them when a state is entered that does not defer them.
  - *Signals between objects*: an effect that sends (42f); the meaning
    returns what is sent beside the object.
  - *Do activities*: on fixed-size targets, `after` and `time passes` say most
    of it; the rest is a call of an operation outside the model, whose
    end is an event.
  - *Entry and exit points, junctions and choices*: compound transitions whose
    parts run between the states left and entered. `acts` already takes a list
    of actions, so a transition through a point puts one more in it. They
    are cheap, and a dozen of the suite's cases need no more than these.
- **42b. User interfaces from state charts.** AndroMDA's `bpm4struts` and
  `bpm4jsf` attached an activity graph to each use case. Front-end view
  states became pages, transitions with signals became form submissions,
  and server-side action states called the controllers. qed should keep
  the idea (the flow of a use case, written in the model, with forms
  derived from the classes), but write it with state charts. Interfaces
  are reactive, and state charts (Harel; W3C SCXML; XState today) express
  waiting, cancelling, nested screens and parallel panels that activities
  draw badly. OMG's **IFML** (Interaction Flow Modeling Language) supplies
  the names: view containers, view components (lists, details, forms),
  events, actions and navigation flows. In practice:
  - each use case (step 36) gets a state chart of its screens; a state is
    a view, a transition is a user event or a server result, and a
    composite state is a nested layout;
  - views come from the domain model by default: a list and a detail for
    each class, and forms whose fields, ranges, lengths and enumerations
    become controls with the same validation as the services (step 38's
    schemas). The model overrides only what differs;
  - roles (step 36) and exposure (step 39) decide what each user sees;
  - cartridges print them, for example a TypeScript front end with XState
    and the OpenAPI client, or server-rendered pages from `rust-axum`;
  - the gate checks every view reachable, every flow ending, and every
    form able to submit a valid object. Tests are generated as browser
    runs (Playwright) that follow the state chart, accessibility checks
    included;
  - the review draws the screens' state chart beside the domain diagram.

  2026-12-27: started with step 51 ([Web applications](../guide/web-applications.md),
  [IFML construct by construct](../reference/ifml.md)): the flow of an application is a flat state machine
  whose states are screens, forms come from the classes of commands, and a browser follows the example.
  The screens are written, not derived from the classes, and there is one flow for an application rather than
  one for a use case. Left: nested screens and parallel panels (with composite states, 42a), default
  views, flows for each use case, the state chart in the review, tests generated from the flow (those of
  the example are written by hand).
- **42c. SysML v2.** Yes, for the systems and embedded audience
  (`docs/guide/domains.md` lists it as planned). SysML v2 has a textual
  notation and a standard API, which suits qed. The parts worth taking:
  - requirements with verification links (qed's requirements already
    exist);
  - parts and ports with flows (a block view over classes and the hardware
    target);
  - constraint blocks and parametric diagrams (equations over attributes,
    checked by the gate with intervals);
  - allocation of functions to parts;
  - variants.

  Import and export of the SysML v2 textual notation and of its API let
  qed models join an MBSE toolchain. KerML is the ground of SysML v2, so
  qed's IR is mapped to it rather than to UML.
- **42d. Interchange.** XMI for UML tools, ReqIF for requirements (DOORS,
  Polarion), SysML v2 API, and OCL import. Imported models pass through
  the gate and come out as `.tuml` and patches, like code lifted by
  `qed lift`.
- **42e. Activities and processes.** UML activities, for algorithms and
  workflows that are not reactive, with object flows and swimlanes by
  role. They serve as the source for **BPMN** export (business process
  engines), and for **DMN** decision tables, which read like qed's rules
  already and become rules and conditional values.
- **42f. Interactions as specifications.** Sequence diagrams written in the
  language ("the Customer sends place to the Order, then the Order sends
  reserve to the Stock"). They are checked against the state machines (is
  this scenario possible, is it the only one) and become conformance tests.
  The **UML Testing Profile** (UTP 2) gives the test vocabulary.
- **42g. Safety and assurance.** OMG's **RAAML** (risk analysis: FMEA,
  fault trees, STPA), linked to the model's hazards and review hazards,
  and **SACM** (Structured Assurance Case Metamodel). The latter lets qed
  produce the assurance case of a release: claims from requirements,
  evidence from the gate's proofs, Frama-C, formal hardware checks and
  conformance tests. This is the strongest argument for the
  safety-critical audience.
- **42h. The controlled language and SBVR.** OMG's **SBVR** (Semantics of
  Business Vocabulary and Business Rules) is the standard behind
  structured-English rules. qed's language is a stricter relative. Mapping
  qed's rules to SBVR's vocabulary and rule kinds (structural and
  operative, obligations and necessities) documents the semantics and
  allows export to rule tools.
- **42i. Reverse engineering.** OMG's **KDM** (Knowledge Discovery
  Metamodel) and **SMM** (metrics) as the exchange format of the structure
  level that `qed lift` builds from existing code (step 19), and for the
  metrics of step 33.
- **42j. Real time.** **MARTE** for timing and resources on embedded
  targets: periods, deadlines, worst-case times, schedulability checks.
  Step 41 already uses its resource names.
- **42k. fUML and Alf, construct by construct.** Asked by the maintainer
  on 2026-12-19. Three parts, so that "a subset of fUML and Alf" becomes a
  checked statement instead of an intention:
  - **A conformance statement.** Done on 2026-12-19:
    [`docs/reference/fuml-alf.md`](../reference/fuml-alf.md), its example
    checked by the gate, with the Alf metamodel
    [`model/self/alf.tuml`](../../model/self/alf.tuml) (units, members,
    statements, expressions; `else if` and `or accept` nest as statements,
    since the self cartridge refuses classes that refer to each other).
    On 2026-12-20 the self cartridge learnt rules of an abstract class and
    of its kinds (accessors for the attributes an abstract class gives its
    kinds; a rule of a kind is one of its union, true of the other kinds),
    and Alf's checks of member names, property bounds, parameters and
    natural literals are rules of the metamodel. The export's printer is to come from a
    grammar of Alf (step 54c). The plan as first written: a reference page (`docs/reference/`)
    with one row per construct of fUML (its action and activity
    metaclasses, active objects and event pools, its execution model) and
    of Alf (each statement, expression and unit). Each row gives the qed
    sentence that says the same thing, with a checked example, or
    "outside, by design" with the reason (an unbounded loop, for
    example), or "planned" with the step. Today's gaps, as known on
    2026-12-19:
    - active objects, signals sent between objects, `accept`;
    - creating and destroying objects and links in effects;
    - reclassification, `instanceof` and casts;
    - activities (42e);
    - local names and sequential statements: qed computes every effect
      from the values before the event;
    - `out` and `inout` parameters, and redefined operations;
    - real numbers (48), ordered and unique collections, `collect` and
      `iterate`;
    - state machines in full (42a).
  - **OMG's own tests as fixtures.** The PSSM test suite (state machine
    semantics) and the fUML conformance tests, each case written as a qed
    model where the statement says the construct is covered, run by
    `qed-sim`, the gate's semantics and the generated code. The score is
    published with the benchmarks, and a case qed cannot write is a row of
    the statement. Done for PSSM on 2026-12-27: 104 cases, 15 written, 14 as
    published ([the score](../benchmarks/results/pssm.md)), under
    `model/pssm/`, run by `crates/sim/tests/pssm.rs` on the simulator, the
    generated C and the generated Rust. omg.org refuses automated downloads,
    so the cases were read in the copy of the suite that Eclipse Papyrus Moka
    publishes with its sources; its number and names may differ from OMG's
    last revision. Left: the fUML tests.
  - **Models exported as Alf.** `qed export --alf` prints a model as Alf
    units (classes, operations, the state machine's effects as Alf
    statements), as the OCL export does for rules. An Alf engine (Moka
    for Papyrus, for example) then runs the same tests back to back with
    `qed-sim`. That checks the subset claim on every fixture instead of
    stating it, and lets UML tools read qed models with their behaviour.

## Order

42a first: user interfaces, split and join, and SysML behaviour all need
it. Then 42b (user interfaces) for the services audience and 42c and 42g
(SysML, safety and assurance) for the safety-critical audience, which comes
first in qed's priorities. 42d (interchange) follows whichever of these
users ask for. 42e, 42f, 42h, 42i and 42j follow when a target or a
benchmark needs them. 42k's statement comes first (it only writes down
where qed stands), then the Alf export, then the OMG test suites, whose
state machine cases grow with 42a.

## Sources

To note in `docs/research/` (open-access links only):

- the OMG specifications of UML 2.5.1, PSSM, fUML and Alf, IFML, SysML v2
  and KerML, XMI, ReqIF, BPMN, DMN, UTP 2, RAAML, SACM, SBVR, KDM, SMM and
  MARTE (all free on omg.org);
- W3C SCXML;
- D. Harel, "Statecharts: A Visual Formalism for Complex Systems" (1987);
- the AndroMDA documentation of `bpm4struts` and `bpm4jsf`.

Kept out: diagram kinds that only restate what another view already
shows (communication diagrams, interaction overview, timing diagrams
outside MARTE), and the UML elements that fUML gives no semantics to,
unless a target needs them.
