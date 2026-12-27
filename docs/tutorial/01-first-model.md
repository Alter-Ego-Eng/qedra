# Tutorial: your first model

This tutorial writes a small shop model, formats it, turns it into IR, and shows
the errors qed reports. Every command here works today.

## 1. Write the model

Create `shop.tuml`:

```tuml
Model Shop, version 1.

A Currency is one of: EUR, USD.

An Order has:
  - total: decimal
  - item count: integer
  - paid amount: decimal
  - currency: Currency

Rule "non negative total" for an Order:
  the total is at least 0.

State machine Lifecycle for an Order:
  - states: Draft (initial), Placed, Paid, Cancelled (final)
  - on place, Draft becomes Placed if the item count is greater than 0
  - on pay with amount (decimal), Placed becomes Paid if the amount is equal to the total, then set the paid amount to the amount
  - on cancel, Placed becomes Cancelled
```

Read it aloud: it says what an Order has, the rule it must respect, and how it
moves from state to state.

## 2. Format it

```sh
qed fmt shop.tuml
```

`qed fmt` rewrites the file in its one canonical spelling: indentation, blank
lines between declarations, "a" or "an". Reviews then show only real changes.
`qed fmt --check` fails if a file is not canonical, which is what CI runs.

## 3. Look at the IR

```sh
qed parse shop.tuml
```

This prints the canonical IR JSON that every tool consumes: the Lean gate, the
diagram exporter and the generators. Names become identifiers ("item count"
becomes `itemCount`), and every element gets a qualified id such as
`Order.Lifecycle.Paid`.

## 4. Make mistakes on purpose

Change the rule to `the total is at least 0 and the total is at most 100 or the
item count is equal to 0` and run `qed parse` again:

```text
qed: shop.tuml: line 12, column 56: "and" and "or" cannot be mixed without parentheses: group the parts with ( )
```

qed refuses to guess. Write `(… and …) or …` and the rule has exactly one reading.

Refer to an attribute that does not exist, such as `the discount is at least 0`:

```text
qed: shop.tuml: line 12, column 7: Order has no attribute "discount"
```

## 5. Verify it with the gate

The parser checks the words; the Lean gate checks the meaning. Build it once
with `(cd lean && lake build)`, then run:

```sh
qed check shop.tuml
```

```text
qed: the model passes the gate
```

Now break the meaning, not the grammar. Add a state `Shipped` to the states
line, add the lines `on cancel, Placed becomes Draft` and `on reopen, Cancelled
becomes Draft` at the end of the state machine, and write the rule as `the total is at least "zero"`. Every
sentence still parses, but the gate reports every problem at once, each with
a fix:

```text
shop.tuml:15:63: error[SM.Reachable] Order.Lifecycle.Shipped: state Shipped cannot be reached from the initial state
  hint: add a transition that ends in Shipped, or remove the state
shop.tuml:20:3: error[SM.FinalNoExit] Order.Lifecycle[Cancelled->Draft on reopen]: "on reopen, Cancelled becomes Draft" leaves the final state Cancelled
  hint: remove the transition, or make its source state not final
shop.tuml:18:3: error[SM.Deterministic] Order.Lifecycle[Placed->Cancelled on cancel]: "on cancel, Placed becomes Cancelled" has no "if" condition, but another transition from Placed on cancel competes with it
  hint: add an "if" condition to one of them, or merge them
shop.tuml:19:3: error[SM.Deterministic] Order.Lifecycle[Placed->Draft on cancel]: "on cancel, Placed becomes Draft" has no "if" condition, but another transition from Placed on cancel competes with it
  hint: add an "if" condition to one of them, or merge them
shop.tuml:11:6: error[E.RuleType] Order.nonNegativeTotal: rule "non negative total" is not a true/false condition: "is at least" cannot combine decimal and text
  hint: compare values with "is equal to", "is at least", ... and combine conditions with "and"/"or"
5 errors
```

Each problem starts with the file, line and column of the element it is
about, so editors can jump to it. `qed check shop.tuml --format markdown`
gives the same list with each offending line quoted. `--json` gives it as
JSON, which is what an LLM receives to repair its change. The rules are listed in the
[diagnostics reference](../reference/diagnostics.md).

## 6. Change it with a patch

Put the model back as it was in step 1 and write `discount.tpatch`:

```tpatch
Patch for Shop, version 1.

Add:
  An Order has:
    - discount: decimal

  Rule "discount within total" for an Order:
    the discount is at most the total.
```

```sh
qed apply shop.tuml discount.tpatch
```

```text
qed: patch applied; the model passes the gate
```

`shop.tuml` now has the attribute and the rule, in canonical form. A patch that
breaks the model is refused, and `shop.tuml` stays as it was. The
[patch guide](../guide/patches.md) lists every operation.

## 7. Review the change

Put the model back as it was in step 1, and apply the patch again, this time
with a review page:

```sh
qed apply shop.tuml discount.tpatch --review review.md
```

`review.md` lists what the patch changed, in the words of the model:

```diff
  An Order has:
+   - discount: decimal
+ Rule "discount within total" for an Order: the discount is at most the total.
```

It also shows the class diagram before and after, with `Order` highlighted as
changed. `qed render shop.tuml` prints the documentation page of the whole
model. See [Diagrams and review](../guide/review.md).

## 8. Run it

Generate the service for your machine and start it with Docker. Run this
from the qed repository, where `profiles/` holds the `local` profile:

```sh
qed gen local --model shop.tuml
cd generated/local/shop/deploy-compose
sh secrets.sh
docker compose up --build
```

`http://127.0.0.1:8080/api/orders` now serves orders. An order with a negative
total is refused with the name of your rule, and `place` is refused while
the item count is 0. See [Generated services](../guide/services.md).

## 9. Target a microcontroller

The same language describes firmware. Give every integer a range and every
value an initial value, and the `embedded` profile generates C for a
microcontroller instead of a service:

```tuml
Model Counter, version 1.

A Counter has:
  - count: integer from 0 to 99, initially 0

State machine Life for a Counter:
  - states: Counting (initial)
  - on add with step (integer from 1 to 9), Counting becomes Counting if the count is at most 90, then set the count to the count plus the step
```

```sh
qed gen embedded --model counter.tuml
```

The gate proves that `count` never leaves `0..99`: try removing the `if`
condition and read its diagnostic. See [Embedded targets](../guide/embedded.md).
`qed gen hardware --model counter.tuml` turns the same model into a circuit
with a 7-bit register ([Hardware targets](../guide/hardware.md)).
`qed gen wasm --model counter.tuml` makes it a WebAssembly component
([WebAssembly components](../guide/wasm.md)).

## 10. States inside other states

As a machine grows, the same transitions repeat from many states: an alarm
stops a pump whatever it is doing. A state may hold others, and say what is
done whenever it is entered or left:

```
  - states: Idle (initial), Running, Alarmed
  - inside Running: Priming (initial), Delivering, Paused
  - entering Running, set the motor to true
  - leaving Running, set the motor to false
  - on occlusion, Running becomes Alarmed
```

`model/fixtures/infusion.tuml` is such a pump, and [the language
guide](../guide/language.md#states-inside-other-states) explains each
sentence.

## Next steps (planned)

- Deploy the same model to Kubernetes with the `cloud` profile.
- Services in Python, TypeScript and Java.
