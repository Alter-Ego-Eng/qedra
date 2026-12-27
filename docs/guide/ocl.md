# qed and OCL

People and LLMs write one language: qed's controlled natural language. OMG
OCL 2.4 is its **semantic reference** and its **exchange format**.

- **A strict subset of OCL's semantics.** Every qed condition, value and
  transformation term below means exactly what its OCL counterpart means. qed
  adds no meaning of its own.
- **Two-valued.** OCL has four truth states: `true`, `false`, `null` and
  `invalid`. qed keeps only `true` and `false`. No qed expression can reach
  `null` or `invalid`. Where OCL would give one, qed either does not allow the
  expression, or the gate proves it cannot happen, or a transformation run
  stops with an error.
- **Exchange, not authoring.** `qed export --ocl` writes rules, guards and
  contracts as OCL. `qed import --ocl` reads that subset back. Anything else
  is refused, with the reason.

The table for Alf/fUML ([research notes](../research/notes/executable_uml_and_standards.md))
says what qed's *actions* mean. This page says what its *expressions* mean.

## Conditions and values

| qed | OCL | Notes |
| --- | --- | --- |
| `the alarm count` (attribute) | `self.alarmCount` | names are the IR's camelCase names |
| `the dose` (event parameter) | `dose` | |
| `Occlusion` (enumeration value) | `Alarm::Occlusion` | |
| `12`, `negative 3`, `2.50`, `"text"`, `true`, `false` | `12`, `-3`, `2.50`, `'text'`, `true`, `false` | decimals are exact in qed, `Real` in OCL |
| `A plus B`, `A minus B`, `A times B`, `negative A` | `A + B`, `A - B`, `A * B`, `-A` | Integers are unbounded in OCL. In qed the gate proves every result stays within its range (`R.Overflow`), so both give the same value |
| `A is equal to B`, `A is not equal to B` | `A = B`, `A <> B` | |
| `A is less than B`, `is greater than`, `is at least`, `is at most` | `<`, `>`, `>=`, `<=` | |
| `C and D`, `C or D`, `not (C)` | `C and D`, `C or D`, `not C` | qed never mixes `and` and `or` without parentheses. OCL's precedence never matters, because the export writes every group in parentheses |
| `the number of the readings` | `self.readings->size()` | |
| `the sum of the readings` | `self.readings->sum()` | 0 when empty, in both |
| `the first of the readings`, `the last of the readings` | `self.readings->first()`, `self.readings->last()` | invalid on an empty sequence in OCL; qed's gate accepts them only where the list is shown not to be empty |
| `the length of T` | `T.size()` | |
| `T contains U` | `T.indexOf(U) > 0` | OCL 2.4 `String::indexOf` |
| `there is a reading of the readings such that C` | `self.readings->exists(reading \| C)` | |
| `for each reading of the readings, C` | `self.readings->forAll(reading \| C)` | |
| `A Load belongs to a Floor or a Wall.` | `inv oneOwner: self.floor->size() + self.wall->size() = 1` | UML's `{xor}` between the associations; read back unchanged, an edit refused |
| `the elevation is a ListedElevation` | `self.elevation.oclIsKindOf(ListedElevation)` | a kind test; the import does not read it back yet |
| `the top of the elevation`, where a test shows the kind | `self.elevation.oclAsType(ListedElevation).top` | an attribute of a kind, read where the gate has shown the kind |

There is no division, and no operation that is partial in OCL. So every qed
expression is total: OCL never gives `invalid` for it.

## Model elements

| qed | OCL |
| --- | --- |
| `Rule "never more than programmed" for a Pump: C.` | `context Pump inv neverMoreThanProgrammed: C` |
| `- rate: integer from 0 to 1200, initially 0` | `context Pump inv rateRange: self.rate >= 0 and self.rate <= 1200` and `context Pump::rate : Integer init: 0` |
| `- utilisation: decimal at least 0` ([a range with one bound](measures.md#ranges-with-one-bound)), `decimal greater than 0 and at most 1` | `inv utilisationRange: self.utilisation >= 0` (one comparison), `self.ratio > 0 and self.ratio <= 1` (`>` and `<` for an excluded bound); the import reads them back |
| `- samples: list of at most 5 integer from 0 to 4095` | `samples : Sequence(Integer)`, with `inv samplesRange: self.samples->size() <= 5 and self.samples->forAll(x \| x >= 0 and x <= 4095)` |
| an event's parameter range, `dose (integer from 1 to 100)` | `context Pump::tick(dose : Integer) pre doseRange: dose >= 1 and dose <= 100`. Generated code does more than the precondition asks: it refuses the event (`out of range`) |
| the transitions of an event, `on tick with dose (…), Running becomes Running if G1, then set the remaining to E1` and `…, Running becomes Done if G2, then …` | one postcondition of the event's operation, a chain in the machine's order: `post tick: if self.oclIsInState(Running)@pre and G1 then self.oclIsInState(Running) and self.remaining = E1 and … else if … else` *nothing changes* `endif endif`. Conditions and new values read attributes as `self.x@pre`, since effects read the values from before the event. Each branch gives every attribute's new value (`self.x = self.x@pre` when it keeps it). The first branch whose state and condition hold decides, as in qed. In the last `else`, the event is refused and nothing changes |
| `Operation median with values (…) gives integer from 0 to 4095 or refuses.` | `context Filter::median(values : Sequence(Integer)) : Integer`, `pre:` for the parameters' ranges and `post: result >= 0 and result <= 4095`. `or refuses` has no counterpart in a two-valued subset: it is exported as a comment, and the postcondition constrains the result when there is one |
| a library operation's cases, `- 0 if C1 - E2 if C2 - E3 otherwise` | `post: result = (if C1 then 0 else if C2 then E2 else E3 endif endif)` |
| a list update, `add the value to the readings`, `clear the readings` | `self.readings = self.readings@pre->append(value)`, `self.readings = Sequence{}`; several in a row are chained |
| a call, `set the filtered to the result of median with (the samples)` | `self.filtered = Probe::median(self.samples@pre)` |
| `Query large orders with minimum (decimal): each Order such that the total is at least the minimum.` | `context Shop::largeOrders(minimum : Real) : Sequence(Order)`, `post body: result = Order.allInstances()->select(order \| order.total >= minimum)`: a query of the package, side-effect free; parameter ranges are preconditions |
| `the distinct currency of each Order` | `Order.allInstances()->collect(order \| order.currency)->asOrderedSet()`, of type `OrderedSet(Currency)`; without `distinct`, a `Sequence` |
| `Query high readings for a Sampler with floor (…): each reading of the readings such that …` | `context Sampler::highReadings(floor : Integer) : Sequence(Integer)`, `post body: result = self.readings->select(reading \| reading > floor)` |
| `Query parts below for a Part: each Part reachable through the components.` | `context Part::partsBelow() : Sequence(Part)`, `post body: result = self.components->closure(part \| part.components)->asSequence()`: every part reached in one or more steps, each once |
| `each Order such that …, ordered by the total, highest first` | `…->select(…)->sortedBy(order \| -order.total)`: negating the key keeps equal keys in their order, where `->reverse()` would turn them round; texts cannot be ordered from the highest this way, and their export is refused |
| `…, afterwards C` on a transition, with `the delivered before the event` | in the transition's branch of the event's postcondition: `… and (C)`, with `self.delivered@pre`. The import reads every part of a branch after the attributes' new values as the postcondition |

## Export and import

```
qed export --ocl model/domain/pump.tuml > pump.ocl
qed import --ocl pump.ocl --model model/domain/pump.tuml --out pump.tpatch
qed apply model/domain/pump.tuml pump.tpatch
```

`qed export --ocl` writes every class's ranges and rules as invariants, the
initial values as `init`, each event as preconditions (its parameters'
ranges) and the postcondition above, each library operation's contract, and
each query as an operation with a `body`.

`qed import --ocl` reads the same subset back as a patch of the model.
`qed apply` then puts the patch through the gate, like any other. An import
can change ranges, rules (or add them), initial values, parameter ranges,
and an event's transitions: their states, conditions and effects. It keeps
the descriptions, and the order of effects, of the transitions it replaces.
Operation contracts and queries are only compared: they are changed in qed. What the
OCL leaves out stays as it is, with a note.

Every model of the repository round-trips: exporting it and importing the
result gives no patch (`crates/ocl/tests/ocl.rs`).

## Transformation terms

Transformation terms ([Model transformations](transformations.md)) are OCL
navigation and iteration. Their mappings correspond to QVT Operational
`map` or ATL rules, because OCL itself makes no objects.

| qed | OCL | Notes |
| --- | --- | --- |
| `the source of the move` | `move.source` | |
| `the source of each move of …` (over a list) | `….source` | OCL's implicit `collect`, flattened |
| `the distinct source of …` | `….source->asOrderedSet()` | keeps the first of equal values |
| `the first of L` | `L->first()` | `invalid` in OCL when `L` is empty. In qed, the run stops with an error |
| `each move of L such that C` | `L->select(move \| C)` | |
| `the Transition identified by X` | `Transition.allInstances()->any(t \| t.id = X)` | OCL's `any` on no match is `invalid`. In qed, the run stops with an error |
| `each Transition identified by L` | `L->collect(x \| Transition.allInstances()->any(t \| t.id = x))` | |
| `the move has a guard`, `the move has no guard` | `move.guard->notEmpty()`, `move.guard->isEmpty()` | the only way to test an optional value; navigating from nothing stops the run |
| `there is a Call within L such that C` | `L->closure(oclContents())->select(oclIsKindOf(Call))->exists(call \| C)` | `oclContents()` is Eclipse OCL's containment operation; OCL 2.4 has none |
| `there is a part of the parts of the e such that C`, `if the e is a Binary` | none: the export refuses it | the direct contents of an object (Eclipse OCL's `oclContents()`) and `oclIsKindOf` would read it; OCL 2.4 has no containment operation |
| `A followed by B`, `the characters I to J of X`, `the lowercase of X`, `(the concatenation, for each character …)` | none: the export refuses it | `concat`, `substring` and `toLowerCase` would read the first three, but OCL's `substring` is invalid outside the text where qed leaves such positions out; the fourth would need `->iterate` over characters |
| `whether C` | `C` | |
| `The moves of an Event are T.` | `context Event def: moves : Sequence(Transition) = T` | |
| `a Bounds from the range of the parameter` | QVTo `self.range.map toBounds()` | nothing when the range is absent: the optional attribute is left empty, as with `->collect` on an empty value |

## What qed leaves out of OCL

The rest of OCL is outside the subset:
- `null`, `invalid`, `oclIsUndefined()` and `oclIsInvalid()`;
- `let`, `iterate` and general `closure`;
- tuples, `Bag` and `Set` semantics (qed lists are sequences);
- `/`, `div`, `mod` and `Real` arithmetic beyond exact decimals;
- string operations other than `size` and `indexOf`;
- `allInstances()` outside the lookup above;
- message expressions (`^`, `^^`);
- `oclIsInState` outside the exported postconditions of transitions.

`qed import --ocl` refuses each of these, naming the construct and why. Some
may be added later, each only when it keeps expressions two-valued and total:
- `let`, as a named value.

`if … then … else … endif` is read as a [conditional
value](language.md#conditional-values) (`(A if C, otherwise B)`), and
exported as one.
