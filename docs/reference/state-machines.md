# State machines: what they mean

What a machine does on an event, exactly, with states inside other states and
with what states do when they are entered and left (roadmap step 42a). The
[language guide](../guide/language.md#states-inside-other-states) shows how
to write them.

The meaning follows OMG's
[*Precise Semantics of UML State Machines*](https://www.omg.org/spec/PSSM/)
(PSSM) for machines with one region in each state. Where it departs from it,
[the last section](#where-it-departs-from-pssm) says so. It is defined in Lean
(`event` in `lean/Qed/NestedMeaning.lean`), and everything below is that
definition in words.

```tuml
Model Oven, version 1.

An Oven has:
  - heater: boolean, initially false
  - door locked: boolean, initially false
  - batches: integer from 0 to 1000, initially 0

State machine Baking for an Oven:
  - states: Idle (initial), Working, Faulty
  - inside Working: Heating (initial), Holding, Finished (final)
  - entering Working, set the door locked to true
  - leaving Working, set the heater to false and set the door locked to false
  - entering Heating, set the heater to true
  - on start, Idle becomes Working
  - on hot, Heating becomes Holding, then set the heater to false
  - on cold, Holding becomes Heating
  - on time up, Holding becomes Finished
  - on refill, Working stays and moves to Heating
  - when finished, Working becomes Idle if the batches is less than 1000, then set the batches to the batches plus 1
  - on failure, Working becomes Faulty
  - on repair, Faulty becomes Idle
```

## Where an object is

A state **holds** the states written `inside` it. An object is always in one
state that holds no others, and at the same time in every state around it: an
oven in `Holding` is in `Working` too. The state of an object, as callers see
it and as databases store it, is the innermost one, by its name: `Holding`.

A state that holds others starts in the one marked `(initial)`. A final state
inside another one ends what goes on there, not the machine.

## An event

An event does this, in this order:

1. **The arguments** are checked against their ranges.
2. **The transition** is chosen. The transitions of the innermost state come
   first; if none on this event has a condition that holds, those of the state
   around it, and so on outwards. Conditions read the values from before the
   event. Among the transitions of one state, the gate shows that at most one
   can happen (`SM.Deterministic`, `SM.Exclusive`). When there is no transition
   to take, the event is refused and changes nothing.
3. **States are left**, from the inside out, each doing what `leaving` says.
4. **The transition** does what comes after `then`.
5. **States are entered**, from the outside in, each doing what `entering`
   says, down through the initial states to one that holds no others.
6. **What is finished goes on.** A state that holds others is finished when a
   final state inside it is entered; a state that holds none, as soon as it is
   entered. A transition `when finished` from it, whose condition holds then,
   happens at once, as part of the same event: steps 3 to 6 again. If no
   condition holds, the object stays where it is, until another event.
7. **The rules** of the class, and what the transitions taken say
   `afterwards`, are checked once, on the object the whole event leaves. If
   one does not hold, or an operation refused, the event changes nothing at
   all.

### Which states are left and entered

| Written | Left | Entered |
| --- | --- | --- |
| `Idle becomes Working` | everything up to the innermost state that holds both, not that state | down to `Working`, then its initial states |
| `Working becomes Working` | `Working` and what is inside | the same, again from the start |
| `Working becomes Holding` | `Working` too: it is left and entered again | `Working`, then `Holding` |
| `Holding becomes Working` | `Holding` and `Working` | `Working`, then its initial states |
| `Working stays` | nothing | nothing |
| `Working stays and moves to Heating` | what is inside `Working`, not `Working` | down to `Heating` |

UML calls the first four external transitions, the fifth internal, the last
local. `stays` is said of any state, also of one that holds no others: `on
adjust, Holding stays` runs no action of `Holding`, `Holding becomes Holding`
runs both.

### Values, one action after the other

Each state left, each transition and each state entered is one **action**. An
action reads all its values before it sets any, as every effect does in qed;
the actions of an event come one after the other, each reading what the ones
before it left. So the effect of a transition reads what the states it leaves
have set, and a state entered reads what the transition has set. `X before
the event`, in what comes `afterwards`, is the value before the first of
them.

qed writes them as one effect on the object as it was before the event, by
putting the value set by one action in place of the attribute the later ones
read. This works when each value is known, which the gate checks
(`SM.Sequence`): in one event, no action may read or set

- a list that an earlier action changed (it may change it further);
- an attribute that an earlier action set to the result of an operation
  outside the model, or of one that may refuse (`… or refuse`).

Values on the way are not checked against ranges, only those the event ends
with: they are never stored, nor seen by anyone.

### Time

`after 30 minutes, Working becomes Faulty` counts the time since `Working` was
entered, whatever happens inside it; `after 5 minutes, Holding becomes
Heating` counts it since `Holding` was. When both have come, the innermost goes
first. A timed transition leaves its source: it never `stays`.

## A new object

A new object enters the initial state and those inside it, and what they do
when entered is done to its initial values. It is made with the result, so
the gate asks for values known beforehand (`SM.Entered`): `entering Idle, set
the heater to false` is one, `set the total to the price times the amount` is
not. A machine does not start in a state that is finished at once and left
(`SM.Finished`).

## The flat machine

Before the gate checks transitions and before any target is generated, qed
makes the machine flat, once for all of them
(`crates/model/src/nested.rs`): its states are those that hold no others, and
a transition from a state that holds others becomes one from each state inside
it. `qed ir lower MODEL.tuml` shows it. So the C `switch`, the Rust
enumeration, the registers of a circuit and the column of a database hold the
innermost states, under the names written, and the generated code names the
sentence each transition comes from, with the state it happens in
(`Infuser.Therapy[Running->Alarmed on occlusion] in Priming`). What a
requirement names becomes what it stands for: a state, those inside it.

- The gate judges both machines. On the machine as written, that states nest
  well (`SM.Nested`, `SM.Inside`), that what follows `when finished` ends
  (`SM.Finished`), and that actions have one meaning (`SM.Sequence`,
  `SM.Entered`); and it warns of a transition that never happens because its
  source is always left at once (`SM.Passed`). On the flat machine, everything it judges of any machine:
  ranges, rules, postconditions, reachable states, transitions that exclude
  each other. What it finds there is reported on the sentence written, with the
  states it was found in.
- The gate makes the flat machine itself, in Lean, and
  `scripts/check-ir-agreement.sh` compares it with the one the generators read.
- `flat_fires` (`lean/Qed/NestedProof.lean`) proves that the flat machine does
  on every event exactly what the nested one means, for every object in a
  state between two events, all arguments, and whatever operations outside
  the model answer. It says nothing of an event on whose way a value has no
  meaning or a list has no room: of the flat machine the gate asks that this
  never happens, of a value set on the way and set again it does not.
- What time does (the counters of `time passes`) is lowered before, in Rust
  only, and tested.

## Changing the nesting of a model in use

Stored objects hold the name of an innermost state, so:

- moving a state into another one, or out of it, changes no stored value;
  the transitions of the states around it now apply to it, or no longer do;
- putting states inside one that held none leaves stored objects in a state
  that no longer is one: they need to be put in one of its inner states.
  `qed review` reports this as a hazard to stored data;
- removing a state removes what is inside it, with the same hazard as any
  state removed.

## Where it departs from PSSM

- **One effect.** The assignments of one action are done at once in qed, one
  after the other in PSSM (`set the a to the b and set the b to the a`
  exchanges them here). From one action to the next, both agree.
- **All or nothing.** In PSSM an event that is taken always ends. In qed, an
  event that would break a rule, or whose operation refuses, changes nothing,
  not even what states did on the way.
- **An event no state takes** is refused, and the caller told; PSSM drops it
  silently.
- **`when finished` belongs to the event** that finishes the state. PSSM puts
  a completion event first in the queue of the object, before any other event,
  so no one sees the difference in the object; but rules are checked once
  after both, not in between.
- **Entry and exit actions** set attributes and change lists. They send no
  signals, read no parameters of the event, and cannot refuse.
- **No choice is left open.** Where PSSM lets an implementation pick one of
  several enabled transitions, the gate asks that they exclude each other.

## Not yet

Regions side by side (orthogonal states), fork and join, history, deferred
events, activities that go on while in a state (`do`), entry and exit points,
and signals between objects. The meaning above is written so that they can
follow, as [step 42a](../roadmap/42-uml-and-omg-coverage.md) says.
