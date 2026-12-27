# fUML and Alf: what qed covers

qed's models are meant to mean what OMG's Foundational UML (fUML 1.5) and
its action language, Alf 1.1, would make them mean, for the constructs qed
has. This page states that construct by construct (roadmap step 42k), so
that "a subset of fUML and Alf" is a checked statement, not an intention.

Each row says one of:

- **covered**: qed says the same thing, with the sentence that says it; the
  example below or the [language guide](../guide/language.md) shows it;
- **partly**: qed says part of it, and the row says which part;
- **planned**: not yet, with the roadmap step;
- **outside, by design**: qed leaves it out on purpose, with the reason.
  Most reasons are the same one: every model must be checked by the gate
  and generated for fixed-size targets, so loops are bounded, effects read
  the state from before the event, and nothing is unbounded.

The model below uses most of the covered constructs. Its sentences are
checked like every example of the documentation, and the gate checks it
(`scripts/check-gate.sh`).

```tuml
Model Depot, version 1.

A Mode is one of: Manual, Automatic.

A Product has:
> An article kept in the depot.
  - name: text
  - weight: integer from 0 to 1000, initially 0

A Shelf has:
> A shelf holds crates, at most ten of them.
  - label: text
  - mode: Mode, initially Manual
  - loads: list of at most 10 integer from 0 to 100
  - stored: integer from 0 to 1000, initially 0

Association Holds:
  - shelf: Shelf
  - products: list of Product

The room of a Shelf is 1000 minus the stored.

Rule "manual shelves are light" for a Shelf:
  the mode is equal to Automatic or the stored is at most 1000.

Rule "every load is light" for a Shelf:
  for each load of the loads, the load is at most 100.

Operation clamp with n (integer from 0 to 2000) gives integer from 0 to 1000:
> At most 1000.
  - 1000 if the n is greater than 1000
  - the n otherwise

State machine Use for a Shelf:
  - states: Empty (initial), Loaded
  - on load with amount (integer from 1 to 100), Empty becomes Loaded, then set the stored to the result of clamp with (the stored plus the amount)
  - on load with amount (integer from 1 to 100), Loaded becomes Loaded if the stored is at most 900, then set the stored to the stored plus the amount
  - on recount, Loaded becomes Loaded, then set the stored to (the sum, for each load of the loads, of the load)
  - on clear, Loaded becomes Empty, then set the stored to 0 and clear the loads

Query heavy:
  each Product such that its weight is greater than 500.
```

The abstract syntax of Alf that qed writes is itself a qed model,
[`model/self/alf.tuml`](../../model/self/alf.tuml): units, members,
statements and expressions. `qed export --alf MODEL.tuml` makes it from a
model with a transformation written in qed,
[`model/transformations/alf.tuml`](../../model/transformations/alf.tuml),
and prints it with the printing grammar
[`model/grammar/alf.print.ebnf`](../../model/grammar/alf.print.ebnf) (step
54c); what it writes reads back with Alf's grammar,
[`model/grammar/alf.ebnf`](../../model/grammar/alf.ebnf), on every domain
model in the tests that it exports.

- **Structure.** Enumerations, classes, attributes with their types,
  multiplicities and initial values, associations and their ends. A
  measure with decimals is a `Real` (qed keeps it as a scaled integer;
  Alf has no units); an enumeration value is named by its enumeration
  (`Alarm::None`).
- **Operations.** An operation of the library is an activity, whose cases
  become `if … else if … else`, each returning its value; a bridge is a
  stub (`activity median(in values : Integer[0..5]) : Integer[0..1];`,
  `[0..1]` when it may refuse). An operation of a class is a member of its
  class, reading the object's attributes as `this.rate`; it calls another
  of its class's operations by name, which Alf reads as a call on `this`.
- **Queries.** A query of a class's list is an operation of the class
  returning a sequence (`highReadings(in floor : Integer[1..1]) :
  Integer[0..*]`, `return this.readings->select reading (reading >
  floor);`). A finder is an activity selecting from the class extent,
  `Order.allInstances()->select order (order.largeOrdersCondition(minimum))`:
  its condition names the object's attributes as qed's does, so it is an
  operation of the selected class reading `this.total`. A projection is
  `->collect order (order.currency)`; answers given once (`the distinct
  currency of each Order`) are gathered in order by a `for` into a local
  sequence, `let answers : Currency[] = Currency[]{};`, each added unless
  `answers->excludes` it.
- **State machines.** A class with a state machine is active. Its states
  are an enumeration named after the machine, the current one an
  attribute (`therapy : Therapy = Therapy::Idle`), each event a reception
  with its parameters. The classifier behaviour is a loop, `while (true)
  { accept (received : tick) { … } or accept … }`: an event reads its
  parameters from the signal and checks their ranges, then the first of
  its transitions whose source and guard hold fires (`if … else if`), as
  qed's semantics has it. Every value is computed from the state before
  the transition (`let remainingNext : Integer = …;`) when it writes
several values, then written (directly when it writes one), with
  list updates as `->add` and `->clear`; a call that may refuse the event
  guards the writes (`if (filteredNext->notEmpty()) { … }`). Entering a
  final state leaves the loop (`break`). A postcondition (`afterwards`) is
  not written: the gate has proved it, so it never refuses an event, and
  OCL carries it (`qed export --ocl`). A machine with states inside others
  is written flat (`qed ir lower`), since Alf has no state machines: one
  value of the enumeration for each innermost state.

Alf has no negative literals: a negative number, initial value or bound
is a negation (`= -18`, `value < -40`).

What the export cannot write yet is refused with its element, and roadmap
step 54c lists these gaps: decimal ranges of event
parameters, timed transitions, several calls that may refuse in one
transition, cases that refuse, sorted queries and queries reachable
through an association end, and a few expressions (texts, `Repeat`,
`Accumulate`, `Parts`). Lists and associations are Alf's sequences and
links: `the number of` is `->size()`, `the sum of` `(x->isEmpty() ? 0 :
x->reduce IntegerFunctions::'+')`, `the largest of` a reduction by
`IntegerFunctions::Max`, quantifiers `->exists` and `->forAll`, `the
customer` (an association end) `this.customer`.

## Structure (fUML: classes and data)

| fUML | qed | Status |
| --- | --- | --- |
| Class | `A Shelf has:` with attributes | covered |
| Abstract class, generalization | `A Value is abstract.`, `A Truth is a kind of Value and has:`; one parent | covered; several parents outside, by design (one reading of each attribute) |
| DataType (values without identity) | none: every class has objects | planned (42k) |
| Enumeration | `A Mode is one of: Manual, Automatic.` | covered |
| PrimitiveType Boolean, Integer, String | `boolean`, `integer from 0 to 1000`, `text` | covered; integers always have a range, checked by the gate |
| PrimitiveType Real | `decimal`, exact; with a range whose bounds may be excluded (`decimal greater than 0 and at most 1`) | partly: exact decimals with bounds, or one bound (`decimal at least 0`); the Alf export refuses an event parameter whose range has decimals, excludes a bound or has one bound only |
| none (fUML and Alf have no time type; SysML v2's `ISO8601DateTime`) | `moment` (an instant in UTC), `date` (a day), compared with `is before` and `is after` | an extension: values that only compare and order; `qed export --alf` and `--ocl` refuse them ([Times](../guide/times.md)) |
| PrimitiveType UnlimitedNatural | upper bounds of lists (`list of at most 10 …`) | partly: lists of a class's attributes are bounded or say they are not |
| Property, multiplicity | `- loads: list of at most 10 integer …`, `optional`, `list of` | covered |
| Property, ordered and unique | lists keep their order; no set type | planned (42k) |
| Property, default value | `, initially Manual` | covered |
| Association, ends, navigability | `Association Holds:` with its two ends; `the shelf of the product` | covered |
| Operation, `in` parameters, return | `Operation clamp with n (…) gives integer …:` | covered |
| Operation, `out` and `inout` parameters | none | planned (42k) |
| Operation redefinition, `super` | none | planned (42k) |
| Signal, Reception | an event of a state machine with its parameters (`on load with amount (…)`) | covered |
| Constraint (invariant) | `Rule "every load is light" for a Shelf:` | covered; written in qed's sentences, exported as OCL (`qed export --ocl`) |
| Derived property | `The room of a Shelf is 1000 minus the stored.` | covered |

## Execution model (fUML: semantics)

| fUML | qed | Status |
| --- | --- | --- |
| Active class, classifier behaviour | a class with a state machine; the initial state is entered when the object is created | covered; exported as `while (true) { accept … }` |
| Event pool, run to completion | one event at a time, each to completion; its effects read the object as it was before the event, and are kept only if the rules hold | partly: the order of the pool belongs to the platform (services, the C step function), not to the model |
| Event dispatch, deferred events | an event no transition takes is refused (services answer `409`) | partly; deferral planned (42a) |
| Concurrency between objects | each object's events in turn; services serialise them in the database | partly (41) |
| Semantic strategies (choice among enabled transitions) | none needed: transitions from a state on the same event (rivals) exclude each other, so at most one is enabled (`SM.Deterministic`, `SM.Exclusive`) | covered, deterministically |
| Object creation and destruction | by the platform: services create and delete stored objects | outside the action language, by design for now (42k) |

## Actions (fUML)

| fUML action | qed | Status |
| --- | --- | --- |
| ValueSpecificationAction | literals: `1000`, `Manual`, `"kg"`, `true` | covered |
| ReadSelfAction | implicit: `the stored` is the object's | covered |
| ReadStructuralFeatureAction | `the stored`, `the label of the shelf` | covered |
| AddStructuralFeatureValueAction | `set the stored to …`, `add … to the loads` | covered |
| ClearStructuralFeatureAction | `clear the loads` | covered |
| RemoveStructuralFeatureValueAction | none | planned (42k) |
| CreateObjectAction, DestroyObjectAction | by the platform | outside the action language, for now |
| TestIdentityAction | `is equal to` on objects of a list | partly |
| ReadExtentAction | a query: `each Product such that …` | covered |
| ReadIsClassifiedObjectAction | `if the e is a ParamRef` in operations that walk objects | covered |
| ReclassifyObjectAction | none: an object's class never changes; its state does | outside, by design |
| StartClassifierBehaviorAction | implicit at creation | covered |
| StartObjectBehaviorAction | none | outside, by design (one behaviour per object) |
| CallBehaviorAction | `the result of clamp with (…)` | covered; calls end (an operation calls only those written before it, or itself with a decreasing measure) |
| CallOperationAction | an operation of a class, `Operation spare for a Pool …` | covered |
| SendSignalAction | none: an effect does not send events to other objects | planned (42f, interactions) |
| AcceptEventAction | a transition: `on load …, Empty becomes Loaded` | covered |
| ReadLinkAction | `the shelf of the product`, `the products of the shelf` | covered |
| CreateLinkAction, DestroyLinkAction, ClearAssociationAction | by the platform (services) | planned (42k) |
| ReduceAction | `(the sum, for each load of the loads, of …)`, `the largest of …` | covered |
| RaiseExceptionAction, exception handlers | none: a refused event is a status, decided by conditions | outside, by design |

## Activities (fUML)

| fUML | qed | Status |
| --- | --- | --- |
| Activity, parameters | a library operation: `Operation clamp with n (…) gives …:` | covered |
| DecisionNode, MergeNode, ConditionalNode | cases of an operation (`- 1000 if the n is greater than 1000`, `- the n otherwise`), conditional values | covered; the cases must cover every input (`L.Cover`) |
| LoopNode | `(starting at …, the x becomes … until …, at most N times)` | covered when bounded; unbounded loops outside, by design |
| ExpansionRegion (iterative) | `for each load of the loads, …`, sums | covered |
| ExpansionRegion (parallel, stream) | none | outside, by design (results do not depend on an order) |
| ForkNode, JoinNode | none | planned (42a: split and join) |
| StructuredActivityNode, variables | the body of an operation; the named value of rounds | partly |
| ObjectFlow, ControlFlow, pins | none written: values are nested expressions | outside, by design (the textual form is the canonical one) |

## State machines (PSSM)

| PSSM | qed | Status |
| --- | --- | --- |
| State, initial and final | `- states: Empty (initial), Loaded`, `(final)` | covered |
| Composite state, one region | `- inside Running: Priming (initial), Delivering`, nested as deep as wanted | covered; each starts in an initial state |
| Orthogonal regions, fork, join | none | planned (42a) |
| Transition, trigger, guard, effect | `on load with amount (…), Empty becomes Loaded if …, then set …` | covered |
| Which transition fires | the innermost state's first, then outwards; those of one state exclude each other | covered; no choice is left open |
| Kinds of transition | external `Running becomes Priming`, internal `Running stays`, local `Running stays and moves to Priming` | covered, but for an external transition from an inner state to the state around it: qed leaves that state and enters it again, PSSM does not (Transition 011-C) |
| Entry and exit behaviours | `entering Running, set …`, `leaving Running, set …` | partly: assignments and changes of lists, one after the other in PSSM's order; no signals, no event data |
| Do behaviours | none | planned (42a) |
| Completion transitions | `when finished, Running becomes Idle`, of a state whose inner final state is entered or that holds none | covered; in the same event, and chains of them end (`SM.Finished`) |
| Time events | time in state: `after 30 seconds`, also of a state that holds others | partly (see the guide, Time in state) |
| Entry and exit points, junctions, choices, terminate | none | planned (42a) |
| History, shallow and deep | none | planned (42a) |
| Deferred events | none | planned (42a) |

[State machines: what they mean](state-machines.md) says all this exactly,
and where qed departs from PSSM on purpose. OMG's test suite for PSSM is run
as far as qed can write its cases: of 104, 15 are written and 14 run as
published, on the simulator and on the generated C and Rust ([the score, case
by case](../benchmarks/results/pssm.md)).

## Alf units

| Alf | qed | Status |
| --- | --- | --- |
| Package, namespace | the model: `Model Depot, version 1.` | covered |
| Import | `uses Qed` | covered |
| Class, active class | a class; with a state machine, active | covered |
| Datatype | none | planned (42k) |
| Enumeration | `A Mode is one of: …` | covered |
| Association | `Association Holds:` | covered |
| Signal, reception | an event and its parameters | covered |
| Activity | a library operation | covered |
| Documentation comments | `>` descriptions | covered |
| Stereotypes, annotations (`@apply`) | target profiles, kept out of the model | outside, by design (the PIM stays free of the platform) |

## Alf statements

| Alf | qed | Status |
| --- | --- | --- |
| Block | the effects of a transition, the body of an operation | covered |
| Local name declaration (`let`) | derived values; the integer of rounds | partly |
| Expression statement, assignment | `set the stored to …` | covered; effects read the state from before the event, so their order does not matter |
| `if`, `else if`, `else` | conditional transitions, cases, conditional values | covered |
| `switch` | cases of an operation | covered |
| `for` (sequential) | `for each … of …`, sums, rounds | covered |
| `while`, `do … while` | rounds with `at most N times` | partly: only bounded |
| `break` | `until …` in rounds | covered |
| `return` | the value of an operation's case | covered |
| `accept` | the transitions of a state machine | covered |
| `classify` | none | outside, by design (see ReclassifyObjectAction) |
| `@parallel`, `@isolated` | none | outside, by design |

## Alf expressions

| Alf | qed | Status |
| --- | --- | --- |
| Boolean, natural and string literals | `true`, `1000`, `"kg"` | covered |
| Real literals | decimals | partly (48) |
| Name, `this` | `the stored`, `its weight` | covered |
| Property access | `the label of the shelf` | covered |
| Behaviour invocation | `the result of clamp with (…)` | covered |
| Feature (operation) invocation | an operation of a class | covered |
| Instance creation (`new`) | none | outside the action language, for now |
| Class extent (`Product.allInstances()`) | `each Product` in a query | covered |
| Link operations | none | planned (42k) |
| Sequence construction | `followed by` (texts and lists) | partly |
| Sequence access (`a[i]`) | `the characters I to J of X` for texts | partly |
| `->size()`, `->includes()` | `the number of the loads`, `is one of` | covered |
| `->reduce` | sums, `the largest of`, `the smallest of` | covered |
| `->forAll`, `->exists` | `for each …, …`, `there is … such that …` | covered |
| `->select`, `->reject` | `such that` in quantifiers and queries | covered |
| `->isUnique` | `no two … have the same …` | covered |
| `->collect`, `->iterate`, `->one` | none | planned (42k) |
| Unary `!`, `-` | `not (…)`, `negative 5` | covered |
| Arithmetic `+`, `-`, `*` | `plus`, `minus`, `times` | covered; the gate proves every result in range |
| `/`, `%` | none | planned (48) |
| Relational, equality | `is greater than`, `is at least`, `is equal to` | covered |
| Classification (`instanceof`, `hastype`) | `is a ParamRef` in operations that walk objects | partly |
| Conditional logical `&&`, `\|\|` | `and`, `or`, never mixed without parentheses | covered |
| Logical `&`, `\|`, `^`, bitwise `~`, shifts | none | outside, by design for models (hardware targets lower to bits) |
| Conditional test `?:` | `(25 if … , otherwise 15)` | covered |
| Increment `++`, compound assignment `+=` | `set the x to the x plus 1` | outside, by design (one spelling of each construct) |
| Cast, isolation `$` | none | outside, by design |

## Sources

- OMG, [Semantics of a Foundational Subset for Executable UML Models (fUML)](https://www.omg.org/spec/FUML/).
- OMG, [Action Language for Foundational UML (Alf)](https://www.omg.org/spec/ALF/).
- OMG, [Precise Semantics of UML State Machines (PSSM)](https://www.omg.org/spec/PSSM/).
