# Diagnostics

## Reading problems

Problems reading a model or a patch (syntax, names, patch operations) are
reported all at once, in source order, as `file:line:column: error: message`,
each followed by its fixes:

```text
pump.tuml:24:7: error: Pump has no attribute "delivred"
  fix: change "delivred" to "delivered" (qed fix applies it)
pump.tuml:29:105: error: unknown state Programed
  fix: change "Programed" to "Programmed" (qed fix applies it)
2 errors
```

- Syntax: every error; the parser resumes at the next item of the
  same list (an attribute, a value, a state, a transition, a case, an end,
  a holder), or else at the next declaration (in a patch,
  at the next `Add`, `Replace` or `Remove` at the start of a line).
- Names: every name that does not resolve, also when another part of the
  text has a syntax error (a name written in the lines a syntax error made
  the parser skip is not reported: that error is the root cause). A
  declaration, attribute, case or transition with a problem is skipped and the
  rest read; a use of a skipped element (such as an effect setting an
  attribute whose type is misspelled) is a follow-on problem and is not
  reported: its root cause is.
- Patch operations: each operation that does not apply to the model (removing
  something it does not have, replacing an element that does not exist) is
  skipped and reported.

`--format json` gives each problem as `{"rule": "Read", "severity":
"error", "element": null, "message", "hint": null, "location", "fixes":
[{"title", "automatic", "edit": {"line", "column", "length", "text"}}]}`, in
the result object of [the JSON contract](json-contract.md).

### Fixes

A misspelled name is compared with the names of the right kind in scope: the
states of the machine for a state, the attributes of the class (with the
event's parameters) for an attribute, the values of the enumerations, the
types, the operations. Names within two edits (or a quarter of the name's
length, for long names) are suggested, nearest first. When one name is
nearest, and within two edits, the fix is **machine-applicable** (as rustc's
applicability levels): `qed fix`, `qed apply --fix`, the MCP `apply` tool and
the change loop apply it without asking, and say so. Otherwise it is a
suggestion. It is also only a suggestion when the misspelling is written
more often than the name it would become: then the declaration is the likely
typo.

A syntax error is repaired as Burke and Fisher do (TOPLAS 1987): each
single-token repair the grammar allows at the error (inserting a word or
symbol it expects there, or replacing a misspelled word by one it expects)
is tried, and kept only if the text then has fewer syntax errors and none
left on that line. When exactly one repair works, it is machine-applicable:

```text
pump.tuml:30:26: error: expected "becomes", found "Running"
  fix: insert "becomes" (qed fix applies it)
```

The [fault-injection benchmark](../benchmarks/faults.md) measures these
fixes: they restore 88% of models with one injected fault, and none to a
different valid model.

Unknown names are about half of all build errors, and about three quarters
of them are typos (Seo et al., ICSE 2014), so these fixes save most repair
rounds of this kind.

### Concrete fixes for gate errors

Every gate diagnostic has a hint. For the common range problems qed computes
the exact text from the model, so the hint is the fix itself and nobody has
to guess a number:

| Rule | Concrete hint |
| --- | --- |
| `R.EffectRange` | the condition that keeps the attribute in its range: for `set the T to the T plus E`, `the T is at most MAX − (largest E)`; for `minus`, `the T is at least MIN + (largest E)`; for `set the T to P`, the bounds P must respect; for a calculation with another attribute, or without the attribute itself (`the T plus the U`, `the sum of the L plus the P`), the bound on the whole calculation (`if the T plus the U is at most MAX`); for a problem that only follows from a range written backwards, that range and "change nothing here"; as a new `if`, or added to the condition with `and` |
| `R.RangeEmpty`, `B.Contract` (empty range) | the bounds in order, for attributes, event parameters and contracts |
| `R.InitialRange` | the nearest initial value within the range |
| `SM.Reachable` | for a state reached only from another unreachable state, that state and "change nothing here"; otherwise, when exactly one transition has an event named after the state (`deliver`, `Delivered`), the target to write in it |

```text
tank.tuml:9:3: error[R.EffectRange] Tank.Use[Open->Open on fill]: the level may become anything from 1 to 120, outside its range (from 0 to 100)
  hint: add the condition "if the level is at most 80" before ", then"
```

Applied as written, these hints make the model pass those rules (tested in
`crates/harness/src/gatefix.rs`). They are hints, not automatic fixes: a
guard changes behaviour, which a person or the LLM decides. Measured by
[`qed-bench gate`](../benchmarks/faults.md#gate-faults-concrete-hints): a
repairer applying hints as written fixes all 34 injected range faults in one
round with these hints, none with the gate's generic ones.

## Gate diagnostics

The Lean gate (`qed check FILE`) reports **every** problem of a model in one
pass. Each diagnostic names the element by its qualified ID, a stable rule ID, a
message and a deterministic fix hint:

```json
{
  "element": "Order.Lifecycle.Archived",
  "hint": "add a transition that ends in Archived, or remove the state",
  "message": "state Archived cannot be reached from the initial state",
  "rule": "SM.Reachable",
  "severity": "Error"
}
```

### Locations and formats

For a `.tuml` model, and for `qed apply`, each diagnostic also points at the
place where its element is written: the name that introduces it, such as the
attribute's name, the state in the states line, the transition's line or the
rule's head. An element added or replaced by a patch points into the patch.
For IR JSON input there is no location.

`qed check FILE [--format text|json|markdown]` (and `qed apply … --format F`):

- `text` (default), compiler style, so editors can jump to the line:

  ```text
  shop.tuml:11:38: error[SM.Reachable] Order.Lifecycle.Archived: state Archived cannot be reached from the initial state
    hint: add a transition that ends in Archived, or remove the state
  ```

- `json` (or `--json`): one object in [the JSON contract](json-contract.md)
  (`qed.v1`), its `problems` the list above, each with a `location`
  (`{"column", "file", "line"}`, or `null`).
- `markdown`: a section per diagnostic, quoting the offending line (for a rule,
  its head and condition) in a `tuml` block, then the message and the fix. It
  suits pull-request comments and LLM prompts:

  ````markdown
  ## 1. Error SM.Reachable: `Order.Lifecycle.Archived`

  `shop.tuml`, line 11:

  ```tuml
    - states: Draft (initial), Placed, Archived (final)
  ```

  state Archived cannot be reached from the initial state.

  **Fix:** add a transition that ends in Archived, or remove the state.
  ````

Ordering and cascades:

- Name rules come first, then structural rules, then state machines, then expressions. Root
  causes come before what they may cause.
- Duplicates are removed.
- Known cascades are suppressed: while a state machine has no valid initial
  state (`SM.Initial`), its states are not also reported as unreachable.

**Soundness.** Each rule has a theorem in `lean/Qed/Proofs/`, of the rule's
own name (`Qed.Proofs.Model.SMReachable`). The last column of the tables below
says what it proves:

| Proof | Meaning |
| --- | --- |
| sound | when the rule reports no error, the model has the property the rule states |
| exact | sound, and an error is reported only of a model without the property |
| no false alarm | an error is reported only of a model without the property |
| by definition | sound, but the property is the check's own calculation: there is no other statement of it to compare with, so read the check |
| true finding | what a warning says of the model is true |

The theorems speak of the whole gate, not of one check apart.
`Qed.Proofs.run_sound` combines them: when `qed check` reports no error (it may
warn), the model has every property. `Qed.Safety.accepted_safe` says what that
means for a running object: from a valid state, every transition an accepted
model takes ends in a valid state, with each value in its range, each text and
list within its length, and each rule of the class true.

`scripts/check-proofs.sh` (in CI) compares the column with the theorems: each
exists, has the form the word promises, and its property uses no function that is
opaque to proofs. All rest on Lean's three standard axioms, without `sorry`. The
theorems are then exported and checked from nothing by two kernels, Lean's own
and nanoda, written apart in Rust.

What is outside the theorems: reading the JSON of the model, and printing the
diagnostics.

**Coherence warnings.** `SM.Stuck`, `SM.Progress`, `SM.Never` and `R.Never`
(`lean/Qed/Gate/Coherence.lean`) do not refuse a model: they point at what it
says that is very likely not meant. They are the converse of `SM.Exclusive`:
each comes with a theorem that what it reports is true (the state is reachable
and has no way out; no state within the ranges meets the condition), so a
warning is never a doubt. What the checks cannot show is not reported.

## Rules

The tables of rules on this page are generated from the catalogue,
[`model/self/diagnostics.tuml`](../../model/self/diagnostics.tuml)
(`qed rules --docs docs/reference/diagnostics.md`): change a rule there, by a
patch, never in a table. `qed rules` prints the catalogue.

<!-- qed rules ModelRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `S.Identifier` | any named element | the name is an identifier: `Order` (capital, letters and digits) or `itemCount` (lowercase first) | exact |
| `S.Synonym` | class, attribute, state, enumeration value or association end | a synonym is an identifier of the element's kind (`Client`, `mailAddress`), names no other element of its namespace (the model's types and associations for a class; the attributes and derived values of its class for an attribute; the states of its machine for a state; the values of its enumeration for a value; the attributes and far ends of the near class for an end), and is declared once | by definition |
| `S.UniqueId` | any element | every id is used by exactly one element | exact |
| `S.Superclass` | class | `is a kind of` names a declared class | exact |
| `S.Inheritance` | class | no class is a kind of itself, directly or through other classes | exact |
| `S.TypeResolves` | attribute | the type is a primitive or a declared enumeration or class | exact |
| `S.Multiplicity` | attribute | `0 ≤ lower`, and `1 ≤ upper` and `lower ≤ upper` when bounded | exact |
| `S.AssociationEnds` | association | at least two ends | exact |
| `S.AssociationEnd` | association end | refers to a declared class, valid multiplicity | exact |
| `SM.Initial` | state machine | the initial state is one of its states | exact |
| `SM.Endpoints` | transition | source and target are states of the machine | exact |
| `SM.Reachable` | state | reachable from the initial state through transitions | exact |
| `SM.FinalNoExit` | transition | does not leave a final state | exact |
| `SM.Deterministic` | transition | an unguarded transition has no rival with the same source and event | exact |
| `SM.Exclusive` (warning) | transition | rivals (same source and event) never both happen: some part of one condition compares the same calculation with numbers no value meets together (`is greater than 100` and `is at most 100`, `is 7` and `is not 7`), compares the same value with two different enumeration values, or is `there is … such that C` against `for each …, not C`. A transition without a condition rivals any other. Proved sound (`Qed.Exclusive.advice_sound`) but outside `Qed.Spec`: conditions may exclude each other for reasons it does not see, so it does not refuse the model. On the transition with fewer conditions; the hint adds the opposite of a part of the other's condition | sound |
| `SM.Stuck` (warning) | state | a reachable state that is not final has a transition out; otherwise an object that reaches it stays there. A true finding (`Qed.Coherence.stuck_sound`) | true finding |
| `SM.Progress` (warning) | state | in a machine with final states, some final state can be reached from every reachable state that has a transition out (whatever the conditions); otherwise an object that reaches it never ends. A true finding (`progress_sound`) | true finding |
| `SM.Never` (warning) | transition | its condition can hold for values within their ranges: no part of it compares a value with a number outside what the ranges and the rest of the condition allow (`the level is greater than 100` for a level from 0 to 100), and no two parts exclude each other. A true finding (`transitionNever_sound`) | true finding |
| `R.Never` (warning) | rule | the rule can hold for values within their ranges, as for `SM.Never`; otherwise no object can be valid. A true finding (`ruleNever_sound`) | true finding |
| `R.InitialRule` | rule | a new object meets the rule: with its initial values, its lists empty, the rule is not false. A rule that reads a value without an initial value, a list of at least one element (`one or more`), or the objects at the ends of an association (linked after the object is made), is not decided here | exact |
| `E.RuleType` | rule | the rule is a well-typed true/false condition | sound |
| `E.GuardType` | transition | the `if` condition is a well-typed true/false condition | sound |
| `E.AssignTarget` | transition | `set` targets a single-valued attribute of the class, and each attribute once: of two values one would be lost | sound |
| `E.AssignType` | transition | the value's type fits the attribute (an integer fits a decimal) | sound |
| `R.RangeType` | attribute, transition (parameter), query (parameter) | only numbers have ranges: integers (and measures) and decimals | sound |
| `R.RangeEmpty` | attribute, transition (parameter), query (parameter) | the range is not empty: `MIN ≤ MAX`, and `MIN < MAX` when a bound is excluded; a decimal's range with one bound (`at least 0`) always holds values | sound |
| `R.InitialType` | attribute | the initial value is a literal of the attribute's type, on a single-valued attribute | sound |
| `R.InitialRange` | attribute | an integer or decimal initial value lies within the range | sound |
| `R.EffectRange` | transition | every value set to a ranged attribute lies within its range, whenever the transition can happen | sound |
| `R.Overflow` | rule, transition | every intermediate result of a bounded calculation fits 32-bit integers, wherever it is computed: inside a rounding, a power, a text or a condition on the elements of a list | sound |
| `P.Type` | transition | the postcondition (`afterwards …`) is a true/false condition on the attributes, the event's parameters and the values before the event; `the X before the event` appears only there | sound |
| `P.Unproved` | transition | the postcondition holds after the transition, in every state that meets the ranges and the transition's condition: proved by `Qed.Post.sound` from linear arithmetic with cancellation, the ranges narrowed by the condition, comparisons of literals and of a value with itself, and the condition's own parts. What it cannot prove is refused. The hint is the condition the postcondition needs before the event, or the part of the condition that contradicts it | sound |
| `P.Unsupported` | transition | the postcondition does not read an attribute that an operation's result sets, a list the transition changes more than once, or a list through `there is` or `for each` (the number and the sum of a list changed once are followed) | sound |
| `R.Aggregate` | rule, transition | every count (`the number of`), sum and length fits 32-bit integers | sound |
| `R.ListFull` | transition | `add … to the L` never exceeds the list's maximum: the condition shows there is room for every value the transition adds to it | sound |
| `R.ListEmptied` | transition | `clear the L` leaves a list that always holds a value (`one or more`, `list of at least N and at most M`) with as many values as it always holds: the transition adds them after clearing it | sound |
| `R.TextLength` | transition, attribute | a text set to an attribute, or its initial text, fits the attribute's length | sound |
| `R.Length` | attribute, transition | a length is stated only on a text, and is at least 1 | sound |
| `B.Contract` | operation | a contract is bounded: every integer parameter and the result have a range, every text a length, every list parameter a maximum of at least 2; the result is one value; events take single values | sound |
| `B.Call` | transition | a call names an operation, passes one value per parameter of the parameter's type (a list attribute for a list), and sets a single-valued attribute of the result's type that nothing else in the transition sets | sound |
| `B.Pre` | transition | every value passed to an operation is within its parameter's range, length or maximum, whenever the transition can happen | sound |
| `B.Post` | transition | every result the contract allows fits the attribute it is set to | sound |
| `B.Refusal` | transition | a call to an operation that may refuse ends with `or refuse`, and only such a call does | sound |
| `L.Body` | operation | a library operation's body sees only its parameters, each a single value; every condition is a condition; every case gives a value of the result's type, or refuses only if the operation may refuse | sound |
| `L.Cover` | operation | the last case of a body says `otherwise`, and only the last: some case always decides | sound |
| `L.Meets` | operation | every value a case gives is within the contract's range and length, for all parameters within theirs, given that its condition holds and the conditions before it do not | sound |
| `L.Call` | operation, or the element whose value calls | a value calls an operation with a body that never refuses, with one value per parameter; an operation's body calls only operations written before it, so calls end; calls are followed in rules, guards, effects, calls and bodies | sound |
| `L.CallPre` | operation, or the element whose value calls | every value passed to a called operation is within its parameter's range and length, in every state where the call is evaluated | sound |
| `L.CallType` | operation, or the element whose value calls | every value passed to a called operation has the type of its parameter | sound |
| `L.Measure` | operation | an operation calling itself names an integer parameter with a range (`decreasing the n`), and every call its body makes of itself passes a smaller value for it, so the calls end | sound |
| `Q.Source` | query | what the query selects exists: a finder names a class; a query for a class names one of its lists | sound |
| `Q.Type` | query | the condition is a true/false condition on the selected object (a finder, as a rule reads it) or on the element, the parameters and the object's values (a query for a class) | sound |
| `Q.Projection` | query | `the X of each C` names a single-valued attribute of C, on a finder only | by definition |
| `Q.Through` | query | `each C reachable through the E` is a query for the class C, and E is an end of an association whose ends are all of class C, so every object reached is again a C | by definition |
| `RQ.Name` | requirement | the name is words of letters, digits and hyphens separated by single spaces (`SRS-12 never overdose`), so it reaches comments and reports safely | exact |
| `RQ.Unique` | requirement | no two requirements share a name | exact |
| `RQ.Element` | requirement | every element the requirement names exists in the model | exact |
| `RQ.Order` | requirement | a requirement refines only requirements written before it, so refinement never goes round in a circle | exact |
| `RQ.Unmet` (warning) | requirement | some element meets the requirement, or some requirement refines it (`Qed.Requirements.advice_sound`). A warning, so requirements can be written before the model meets them | sound |
| `E.UpdateTarget` | transition | `add` and `clear` change a list attribute of the class | sound |
| `E.UpdateType` | transition | `add` adds a value of the list's element type; `clear` takes none | sound |
| `E.DerivedOrder` | derived value | a derived value uses only the derived values written before it, so none depends on itself | sound |
| `E.DerivedType` | derived value | the value of a derived value is well typed | sound |
| `SM.Timed` | transition | a timed transition reaches the gate lowered: qed gives its class a `time in state` attribute and a `time passes` event first | sound |
| `R.ListEnd` | rule, transition, operation | the first or last element of a list (`the first of`, `the last of`) is read only where a condition shows the list is not empty, such as `if the number of the readings is greater than 0` | sound |
| `Q.Order` | query | `ordered by the K` names a single integer, decimal or text attribute of the objects a finder selects (the attribute given, with `distinct`), or the element of a list a query reads | by definition |
| `I.Name` | instance | no two instances of a model have the same name | by definition |
| `I.Class` | instance | an instance is of a class of the model that is not abstract | by definition |
| `I.Slot` | instance | each attribute and each end of an instance is written at most once | by definition |
| `I.Type` | instance | each value written has the type of its attribute: a number for an integer, a text for a text, a value of the enumeration, one value for a single attribute and a list for a list, an instance of the class at an end or a class-typed attribute | by definition |
| `I.Range` | instance | an integer or a decimal lies within the range of its attribute, a text within its length, a list within its capacity | by definition |
| `I.Object` | instance | the instances an instance names exist | by definition |
| `I.Required` | instance | an attribute that is neither optional, a list, nor has an initial value is written | by definition |
| `I.Multiplicity` | instance | the instances linked at each end of an association, written at either end, are as many as the end's multiplicity allows | by definition |
| `I.Rule` | instance | every rule of the instance's class (and of its superclasses) holds for the instance, with the values written and the initial ones | sound |
| `I.Unevaluated` (warning) | instance | a rule of the instance's class is one the gate cannot evaluate on instances yet (such as a value computed in rounds, or a division) | true finding |
| `U.Mismatch` | rule, transition, derived value | values added, subtracted, compared or chosen between are of one unit: a number written in the model takes the unit it is used with, a product has the product of the units, and another integer or decimal is a plain number | by definition |
| `U.Set` | transition | a value set to an attribute is of the attribute's unit | by definition |
| `P.Name` | preference | no two preferences of a model have the same name | by definition |
| `P.Condition` | preference | the condition of a preference, and when it applies, are true/false conditions on its class, of values of one unit | by definition |
| `P.Weight` | preference | the weight of a preference is from 1 to 100 | by definition |
| `P.Source` | preference | a preference has a source | by definition |
| `P.Conflict` | preference | a preference conflicts only with other preferences of the model | by definition |
| `P.Fix` | preference | the fix of a preference sets single-valued attributes of its class to values of their type and range | by definition |
| `U.Convert` | rule, transition, derived value | a value converted to another unit (`the width in millimetres`) is a measure of the same quantity, and its factor is the whole number of the new unit that one of the old makes | by definition |
| `S.Format` | text format | the pattern is well formed: a text in quotes or a list of characters is not empty, a repetition comes at most once or more and never fewer times than its fewest, a group in parentheses has two parts or alternatives or more, and the format's name is given to no other type of the model | by definition |
| `R.Format` | attribute, operation, transition | `written as` is on a text and names a format of the model, and some text of the format can have the text's length: the shortest text the pattern matches is not above the maximum length, and the longest, when there is one, is not below the minimum | no false alarm |
| `R.TextBounds` | attribute, operation, transition | a minimum length (`of at least N characters`) is on a text, at least 1, and not above the maximum length | exact |
| `R.ListMinimum` | operation | the fewest values of a list parameter (`list of at least N and at most M`) are at least 1 and not above its maximum | exact |
| `R.RangeBound` | attribute, transition (parameter), query (parameter) | a range of whole numbers has whole bounds, both written and both included: only a decimal excludes a bound (`greater than 0 and at most 1`) or has one only (`at least 0`); an integer or a measure takes the next whole number (`from 1 to 5`) and both bounds, which fixed-size targets need | sound |
| `S.Containment` | attribute | an object of the class an attribute contains exactly once (`- settings: Settings`) can be made: the class is not abstract and each object it contains exactly once can be made in turn, or it is abstract and one of its kinds can be made, so no class contains itself exactly once, directly or through others | sound |
| `E.KindTest` | rule, transition, operation, query | a kind test (`the elevation is a ListedElevation`) tests an object, for a class that is a kind of the object's class, directly or through others | sound |
| `E.KindRead` | rule, transition, operation, query | an attribute that only a kind of the object's class has (`the heights of the elevation`) is read only where a kind test shows the object is of that kind: on the right of `and` after the test, on the right of `or` after `not (the elevation is a …)`, or in the value a conditional value chooses when the test holds | sound |
| `S.Owners` | class | a class that belongs to one of its owners (`A Load belongs to a Floor or a Wall.`) names two distinct classes of the model, and is related to each by exactly one association of two ends: its end at the owner holds at most one object (`- floor: optional Floor`), its end at the class a list (`- loads: list of Load`) | by definition |
| `I.Owner` | instance | an instance of a class that belongs to one of its owners is linked to exactly one owner, at the end of one of the associations to them | sound |
| `S.Actor` | actor | an actor's name is no class's, enumeration's or other actor's, and `a kind of` names an actor of the model; no actor is a kind of itself, directly or through other actors | by definition |
| `S.Holder` | actor | who holds an actor (`the user of a PersonalSpace`, `the user of each member of the members of a Team such that …`) is a single text attribute of a class of the model, or of the objects of one of its lists; the condition is a boolean of the list's element; an actor is held once on a class | by definition |
| `S.Right` | right | a right names an actor of the model, and either actions on a class (`create`, `read`, `change`, `delete` or an event of its state machine, each once) or a query, whose `with the caller as` names one of its text parameters; its actor, or an actor that is a kind of it, can be held where the right applies: at the end it names (`of its team`: an end of an association that holds at most one object, of the class or of a whole its objects are parts of, directly or through others), on the class's objects or on such a whole, or everywhere; for a query, the class is that of an object it is asked about (`for a Project`, or a parameter); no two rights of an actor are about the same class or query, and the same end | by definition |
| `S.Creator` | attribute | an attribute that holds the caller who creates the object is a single text, neither optional nor a list, with no initial value: the caller's identity is its value | by definition |
| `S.Sensitive` | attribute, operation, transition, rule or query | `personal data` and `secret` are said of a value, not of an object it refers to; a secret is a single text attribute, optional or not, with no initial value, and not the caller who creates the object: never a parameter | by definition |
| `R.Secret` | attribute | nothing in the model reads or sets a secret: no rule, derived value, condition, effect, query, actor or instance names it. It is given when the object is made or changed, and only a guess is ever checked against it | sound |
| `Q.Page` | query | a query in pages (`in pages of at most 50`) has at least one answer a page and an order (`ordered by the K`), since a page of answers in no stated order says nothing; it gives whole objects, not one attribute of each | by definition |
| `Q.With` | query | a query that gives an object beside each answer (`each use of the uses with its run`) names an end of an association of the answers' class that holds at most one object; it gives whole objects, and is ordered by a value of that object (`the finished of the run`) only when it names it, and then not in pages: every pair is read to be sorted | by definition |
| `R.Kind` | attribute, operation, transition, rule or query | a value of a kind of text (`email address`) is a text whose kind the model declares or qed ships, with the length, the format and the mark of the kind wherever it does not state its own | exact |
| `R.Required` (warning) | rule | an object without an optional value of its class can meet the rule: a comparison that reads a value not given does not hold, so `the level is at least 3` makes an optional level required, and a service refuses to create an object without one. Say `the level is absent or …`, or leave out `optional`. A rule that no new object meets at all is `R.InitialRule`; one that reads the value in a quantifier, a sum or a call is not looked into. A true finding (`Optional.required_sound`) | true finding |
| `SM.Nested` | state | an inner state is inside a state of the machine that starts in one of its inner states, no state is inside itself, and a final state has no inner states | sound |
| `SM.Inside` | transition | the state a transition moves to without leaving its source (`Running stays and moves to Delivering`) is inside the source | sound |
| `SM.Finished` | transition | the transitions `when finished` that follow an event come to an end: the states they pass through never come back to one passed before, and a new object does not start in a finished state that a transition leaves | sound |
| `SM.Sequence` | transition or state | what an event does in turn (leaving states, the transition, entering states) reads only values it knows: no action reads or changes an attribute that an earlier action of the same event set to the result of an operation outside the model or one that may refuse, or reads a list that an earlier action changed | sound |
| `SM.Entered` | state | entering the states a new object starts in only gives its attributes values known beforehand: an object is made with them | sound |
| `SM.Passed` (warning) | transition | the transition can be taken from some state an object may be in between two events: every state it leaves is not left at once by a transition `when finished` without a condition, nor takes its event by a transition of a state further inside without one | true finding |
| `SC.Name` | scenario | the name is an identifier, and no two scenarios share it | exact |
| `SC.Class` | scenario | the class is one a scenario can run: it has a state machine and no superclass, each of its attributes is a whole number, a truth value, a value of an enumeration or a list of these with a most, and its transitions call only operations whose cases the model says | sound |
| `SC.Checking` | scenario | every requirement the scenario checks is a requirement of the model | exact |
| `SC.Given` | scenario | what is given sets attributes of the class, each once, to values of their type and range; every attribute then has a value, and the rules of the class hold of the object | sound |
| `SC.Step` | scenario | the event is one of the state machine, and each of its parameters has one value, of its type and range | sound |
| `SC.Expect` | scenario | the state is one of the state machine, and what must hold is a condition on the attributes of the class; a refused step says neither, since nothing changes | sound |
| `SC.Holds` | scenario | the scenario comes true: run by the semantics of the state machine, each step is accepted, or refused where the scenario says so, and what it says holds after it | sound |
| `EX.Of` | examples | the examples are of one operation that reads no object, or of one kind of text, and no others are of the same one | exact |
| `EX.Checking` | examples | every requirement the examples check is a requirement of the model | exact |
| `EX.Value` | examples | each example gives one value to every parameter, and its result is a value or a refusal: each of its type, its range and its length; only an operation that may refuse is expected to | sound |
| `EX.Holds` | examples | the examples come true: the cases of the operation give what each says, or the text is, or is not, of the kind | sound |
| `EX.Run` (warning) | examples | the gate runs the examples. It does not run those of an operation whose cases the model does not say, or whose cases read what the semantics of values does not cover: they say what whoever provides the operation must give | sound |
<!-- end qed rules -->

Typing rules for expressions (`HasType` in `lean/Qed/Gate/Expressions.lean`):

- `plus`, `minus`, `times`: numbers; integer with integer gives integer,
  otherwise decimal.
- `is less than`, `is at most`, `is greater than`, `is at least`: numbers;
  the result is true/false.
- `is equal to`, `is not equal to`: the same type, or two numbers.
- `and`, `or`, `not`: true/false.
- `negative`: a number.
- Only single-valued attributes (upper bound 1) can be used in expressions,
  except as the list of `the number of`, `the sum of` (integers only) and
  the quantifiers `there is a … of the L such that …` and `for each … of the
  L, …`, whose condition sees the element as a parameter.
- `the length of T`: T is a text; the result is an integer. `T contains U`:
  two texts.

Range rules (`lean/Qed/Gate/Ranges.lean`) are stated over an evaluator of
expressions (`eval`): "whenever every ranged attribute and parameter is within
its range and the transition's condition is true, the value set is within the
target's range". The checker computes intervals (`bound`), narrowed by the
comparisons with a number in the condition (`refine`); both are proved sound.
A comparison of a calculation with a number (`if the delivered plus the
remaining is at most 5000`) bounds that calculation as a whole wherever the
same calculation appears in the transition (`known`). Rules relating two
values are not used to narrow intervals: write the condition the effect
needs. A calculation that uses an integer without a range is not bounded, so
`R.Overflow` does not apply to it; `R.EffectRange` refuses it when the target
has a range, and the embedded cartridge refuses integers without ranges.

## Platform gate

`qed lower` runs it on every platform-specific model it produces, and
`qed check FILE.psm.json` runs it on any PSM. Its rules hold for every
profile. The specifications, checkers and the theorem
`Qed.PlatformGate.platform_gate_sound` are in `lean/Qed/PlatformGate.lean`.

<!-- qed rules PlatformRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `P.Auth` | operation | every operation except the health check requires authentication | sound |
| `P.SecretValue` | setting | a setting whose name holds `PASSWORD`, `TOKEN` or `SECRET`, or ends with `_URL`, has no plain value | sound |
| `P.SecretRef` | setting | a secret reference names a declared secret | sound |
| `P.Tls` | platform | a Kubernetes deployment uses TLS | sound |
| `P.Route` | operation | no two operations share a method and a path | sound |
| `P.PrimaryKey` | table | the table has a primary key | sound |
| `P.Column` | column | an array column (a bounded list) holds at least 2 values and is not part of a key; a length is on a text column and at least 1 | sound |
| `P.ForeignKey` | foreign key | it joins an existing column to an existing table | sound |
| `P.Replicas` | platform, service | `1 <= min <= max`, and the service starts within these bounds | sound |
<!-- end qed rules -->

Golden diagnostics: `model/fixtures/platform/`.

## Target gate

`qed check` runs it on a target model (`model/targets/*.tuml`) or on
`*.target.json`. The specifications, checkers, `Qed.TargetGate.target_gate_sound`,
`choose_sound` and `choose_total` are in `lean/Qed/TargetGate.lean`; see
[Target models](../guide/targets.md).

<!-- qed rules TargetRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `T.TypeRange` | type | its stated range is exactly what its bits hold | sound |
| `T.Covers` | target | with first-type storage, some type holds every 32-bit integer | sound |
| `T.Exact` | target | only first-type storage lists types | sound |
| `T.Unique` | type, status, reserved word | declared once (statuses and reserved words share one namespace) | sound |
| `T.Escape` | target | a non-empty escape prefix or suffix (or both); an escaped word is not reserved | sound |
| `T.Outcomes` | target | with statuses, each required outcome has exactly one, the others at most one | sound |
| `T.Refuses` | target | a fixed-width target refuses integers without a range and ranges wider than 32 bits; nothing is refused twice | sound |
| `T.Emulation` | target | a rewrite under `Emulated:` is stated once, and what it needs holds: a target that unrolls lists refuses lists without a maximum and accepts lists with one | sound |
| `T.Fact` | target | each fact under `Language:` states one thing (typing, absent values, unsigned or signed overflow, errors), and each is stated at most once | sound |
| `T.Overflow` | target | overflow `cannot happen` exactly when integers are stored as unbounded integers; fixed-width targets say what happens instead | sound |
| `T.Idiom` | target | an idiom under `Idioms:` is listed once, and a construct written by an idiom is not also rewritten: quantifiers or sums as iterators exclude quantifiers as loops and lists unrolled | sound |
| `T.Spelling` | target type | a type's other spellings (`also written …`) name that type only: no name or spelling is listed twice | sound |
| `T.Values` | target | each kind of value under `Values are written:` is spelled once; the spelling of a form that holds another value (optional values, lists, a value of its own kind) has one `{}`, the others none | sound |
<!-- end qed rules -->

Golden diagnostics: `model/fixtures/targets/`.

## Bounded-view gate

`qed-check --view VIEW.json IR.json` compares the bounded view qed gives a
fixed-size target (`qed view MODEL --target T`) with the one computed in Lean
from the model (`lean/Qed/ViewGate.lean`, `Qed.ViewGate.sound`).
`scripts/check-gate.sh` runs it on every model a fixed-size target accepts,
and on wrong views, which it must refuse.

<!-- qed rules ViewRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `B.Faithful` | class, event | the view is exactly `Qed.ViewGate.viewOf` of the model: the classes in order, their values (kind, range, capacity), machine and events (each name once, in the order it first appears, with all its transitions in the machine's order and their shared parameters), and the operations | sound |
<!-- end qed rules -->

## Trace gate

`qed-check --trace TRACE.json IR.json` checks the trace of a generated
directory (`qed trace MODEL --dir DIR`, `model/self/trace.tuml`) against its
model (`lean/Qed/TraceGate.lean`, `Qed.TraceGate.trace_gate_sound`).

<!-- qed rules TraceRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `X.Model` | trace | the trace is of this model | sound |
| `X.Element` | span | the element it names is an element of the model (or the model, an operation, a query, a declared code element) | sound |
| `X.Lines` | span | it runs from its first line, at least 1, to its last | sound |
| `X.Order` | span | it starts after the previous span of its file ends: each line has one element at most | sound |
<!-- end qed rules -->

## Procedure gate

`qed-check --procedures VIEW.json IR.json PROCEDURES.json` compares the
procedures qed makes from a model (`qed view MODEL --target T --procedures
--transformed`) with those the transformation written in Lean makes
(`lean/Qed/Procedures.lean`, `Qed.Procedures.sound`).
`scripts/check-gate.sh` runs it on every model a fixed-size target accepts,
and on wrong procedures, which it must refuse.

<!-- qed rules ProcedureRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `P.Refines` | procedure | the procedures made from a model (before the target's rewrites) are exactly those `Qed.Procedures.ofView` makes from its bounded view: arguments, branches in order and their content, refused states, whether a call refuses | sound |
<!-- end qed rules -->

## Language gate

`qed language --check` checks the words of the language
(`model/self/language.tuml`, computed from the grammar), from which editor
support is generated. Proved sound in `lean/Qed/LanguageGate.lean`.

<!-- qed rules LanguageRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `L.Unique` | word | listed once | sound |
| `L.Spelling` | word | letters and digits, starting with a letter; capitalised exactly when it opens a declaration or operation | sound |
| `L.Grammars` | word | used in at least one kind of text (models, patches, target models), each listed once | sound |
| `L.Types` | language | the type words are exactly the IR's built-in types, one each | sound |
| `L.Values` | language | the value words are exactly `true` and `false` | sound |
| `L.Tolerated` | tolerance | a tolerated phrase is listed once and differs from its canonical phrase | sound |
| `L.Canonical` | tolerance | every word of a canonical phrase is a word of the language | sound |
| `L.Accepted` | tolerance | an accepted phrase reads as a phrase of the language in one step: its canonical phrase is no tolerated phrase | sound |
<!-- end qed rules -->

## Assembly gate

`qed check DIR` runs the gate on every model under DIR, then the assembly
gate (`lean/Qed/AssemblyGate.lean`, `qed-check --assembly MODELS.json`) on
all of them together. `assembly_gate_sound`: no error means its `Spec`.
Each diagnostic names a model and points at its header.

<!-- qed rules AssemblyRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `A.Unique` | model | no other model of the assembly has its name | sound |
| `A.Uses` | model | each model it uses is another model of the assembly | sound |
| `A.Library` | model | none of its libraries is a model of the assembly (write `uses X`) | sound |
| `A.Cycle` (warning) | model | the model does not depend on itself through `uses`. Reported once per tangle (models that all depend on each other), on its first model by name, with one cycle and the members. The search is not trusted: each cycle is checked edge by edge before it is reported (`advice_sound`: a warning's model depends on itself) | true finding |
<!-- end qed rules -->

## Grammar gate

`qed grammar model|patch|target|transformation --check` writes the grammar
in plain BNF (`model/self/grammars.tuml`, step 54a) and runs the grammar
gate on it (`lean/Qed/GrammarGate.lean`, `qed-check --grammar FILE.json`).
`grammar_gate_sound`: no diagnostics means its `Spec`. qed then reports
rules that derive no text (an error) and the choices the next word does
not decide (LL(1) conflicts). For a grammar qed reads text with (the
model, patch, target and transformation grammars, and Alf's), each such
choice must be listed with its reason in
[`model/grammar/lookahead.tuml`](../../model/grammar/lookahead.tuml): one
that is not, or one listed that the next word now decides, is an error, so
that a change to the language cannot make the parser read further unseen.

A grammar may list `Suffix` groups instead (today the transformation
grammar): words that may go on with a value or a condition, such as `such
that`, `sorted by`, `followed by`, `minus`, `and` or a comma, which a value
inside it could take as well. The parser gives them to the innermost value
that can take them, and the plain BNF says the same: a value followed by a
word of a group never ends where it could have gone on with that group.
Such a grammar is checked by its LALR(1) automaton, not by the LL(1)
catalogue: `--check` reports `LR(1): its LALR(1) automaton (N states) has
no conflict: every text has one derivation`, or each conflict with its
items as an error.

The other grammars qed reads text with (models, patches, Alf) need two or
three words to decide in a few places (`add the rate to the count` beside
`2 to the power of the bits`, `and the same name` beside `and the name is`).
Their choices stay listed in the catalogue, as the parser reads them, and
`--check` also builds the LALR(1) automaton of the grammar rewritten so that
one word decides, with the same language: the words that follow a rule are
copied into its end (`S w` becomes a rule whose texts are those of `S`
followed by `w`), and an optional part is written in place where the
automaton would otherwise decide it is absent before reading on. A conflict
left is an error; today there is none, so every text of a model, a patch
or Alf has one derivation, and the `cfg-lr1` certificate written by
`--certificates` is of the rewritten grammar.

`qed grammar NAME --certificates DIR` writes the grammar's
[Englib](https://github.com/englib-community/Englib) certificates for its
checker to prove: `NAME.cfg-useful.json` (every production is used in some
derivation of text from the start) and, when every choice is decided by
the next word, `NAME.cfg-ll1.json` (the grammar is unambiguous); otherwise
it builds the grammar's LALR(1) automaton and writes `NAME.cfg-lr1.json`
when it has no conflict, or lists its conflicts. qed
computes the sets; `englib-check` does not trust them, it checks that they
are closed. CI proves them with a pinned Englib release on every change:
today every grammar is shown free of useless rules, and the grammars of
targets, SQL and WIT unambiguous. The plain BNF is left-factored as it is
made (alternatives sharing their first words joined), so a certificate is
about the same language as the readable grammar.

```tuml
Model Lookahead, version 1.

A Choice has:
  - grammars: list of text
  - rules: list of text

The Choice Removals has:
> `Remove NAME.`, `Remove operation` and `Remove from` all begin with
> `Remove`: the word after it decides.
  - grammars: "patch"
  - rules: "operation"
```

<!-- qed rules GrammarRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `G.Start` | grammar | the start is a rule of the grammar | sound |
| `G.Undefined` | production | each symbol it derives is a terminal or a rule of the grammar | sound |
| `G.Terminal` | production | the rule it defines is not also a terminal | sound |
| `G.Uses` | grammar | its uses are exactly the rules each production names | sound |
| `G.Unreachable` | production | the rule it defines can be reached from the start | sound |
<!-- end qed rules -->

## Code checks

`qed lift DIR --check` reports, as warnings, what the structure level of a
codebase shows (`crates/lift/src/check.rs`):

<!-- qed rules CodeRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `C.Import` | Python module or function | an import of one of the codebase's own modules names nothing in it (not a module, class, function or value it binds, and nothing on disk) | not a gate: a check of `qed lift`, in Rust, without a proof |
| `C.Undefined` | C or C++ function | declared in a header, defined nowhere in the C and C++ code read; the message says how many concepts use it | not a gate: a check of `qed lift`, in Rust, without a proof |
<!-- end qed rules -->

## Who may change what

What `qed may` finds in the policy of a project and in the changes it
judges ([Who may change what](../guide/ownership.md)). `W.Approval` is not a fault of
the model: it says whose approval lacks.

<!-- qed rules OwnershipRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `W.Policy` | model | a policy uses `Ownership` alone, and has exactly one `Policy` | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Model` | area | the model an area names is a model of the project; until it is, the area holds the whole project | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Element` | area | the elements and the requirements an area names are in its model; until they are, the area holds the whole model | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Account` | person | no two people have the same account, whatever its capitals | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Approvers` | need, policy | as many may approve as approvals are asked for: different accounts, and people where an agent does not count | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Proposer` (warning) | need, policy | one more may approve than approvals are asked for: otherwise a change that one of them proposes cannot be approved | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Needless` (warning) | area | some need applies to the area: otherwise anybody changes it alone | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Repeated` (warning) | need | no other need is about the same matters of the same areas with the same approvers: every need that applies holds, so only the one that asks for more says anything | not a gate: a check of `qed may`, in Rust, without a proof |
| `W.Approval` | any | a change has the approvals that the policy asks for | not a gate: a check of `qed may`, in Rust, without a proof |
<!-- end qed rules -->

## Several people at once

What `qed apply` finds when a model has changed since a patch was written
([Patches](../guide/patches.md#what-a-patch-was-written-against)). A
conflict changes nothing: it is reported with the element as it was
read, as it has become and as the patch writes it.

<!-- qed rules MergeRule -->
| Rule | Element | Specification | Proof |
| --- | --- | --- | --- |
| `M.Property` | any | two changes give a property of the element (its range, its description, its condition) two different values; or a patch replaces, changes or removes an element that is no longer as its author had read it | not a gate: a check of `qed merge`, in Rust, without a proof |
| `M.Removed` | any | one change removes the element, and the other changes it or uses it | not a gate: a check of `qed merge`, in Rust, without a proof |
| `M.Name` | any | two changes give the name to two different elements | not a gate: a check of `qed merge`, in Rust, without a proof |
| `M.Order` | any with parts | two changes put the parts of the element (the values of an enumeration, the attributes of a class) in two different orders | not a gate: a check of `qed merge`, in Rust, without a proof |
| `M.Together` | any | each change keeps the rules of the model alone, and both together break one | the rule broken is a gate's, with its own; that no smaller set of changes breaks it is not proved |
| `M.Surprising` (warning) | any | one change sets or bounds what the other's change reads: the gate accepts both, and their authors have not seen them together | not a gate: a check of `qed merge`, in Rust, without a proof |
| `M.Unrecorded` (warning) | any with parts | a patch that replaces an element with parts, and changes several of them, says what it was written against (`Written against:`): otherwise a change made by someone else since cannot be told from the patch's own, and is lost | not a gate: a check of `qed apply`, in Rust, without a proof |
<!-- end qed rules -->

## Generators in the same report

`qed check MODEL --profile P` (repeatable; the MCP `check` tool's `profiles`;
`qed change --profile P`) adds to the gate's report what each profile refuses,
located like gate diagnostics, so one report holds every problem:

| Rule | Element | Meaning |
| --- | --- | --- |
| `Gen.<cartridge>` | the element at fault | the cartridge cannot generate it on its target (for example `Gen.c-embedded`: a text on a C target), with the target's reason |
| `Gen.TextMaximum` | attribute, transition, query or operation | a warning: a text a caller sends has no maximum length, on a target that takes texts from outside (`rust-axum`, `python-mcp`, `python-firestore`); write `text of at most N characters` |
| `Lower.<profile>` | the model | the lowering for a deployment profile failed |
| platform rules | platform element | the [platform gate](#platform-gate) on the lowered model |

Cartridges run even when the Lean gate rejects the model, so a patch that
breaks both is told both at once. In the change loop a patch passes only if
every profile accepts it.

```text
pump.tuml:5:7: error[Gen.c-embedded] Pump.patient: the patient is text, which C targets do not store yet
```

## Planned

- `expected` / `actual` fields and a `cause` link from follow-on errors to
  their root cause.
- Fix templates for gate rules (as ready patches), and findings of compilers
  and MISRA checkers on generated code mapped back to model elements.
