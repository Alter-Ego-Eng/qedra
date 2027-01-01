/-
The whole run of the gate on a model (`qed-check IR.json`), as one function,
and what it means when it reports no error.

Some rules are checked before the others, on the model as written: derived
values use only earlier ones, no timed transition is left, states inside
others nest well and their actions have one meaning, calls end and pass what
their operations take. Then nested machines are made flat, derived values and
calls are expanded, and `Qed.gate` checks the model the generators read. `run_sound` is about all
of them: nothing `qed-check` reports is outside it.
-/
import Qed.Gate
import Qed.Derived
import Qed.Nested
import Qed.Calls
import Qed.Gate.Exclusive
import Qed.Gate.Coherence
import Qed.Gate.Optional
import Qed.Gate.Requirements

namespace Qed.Run
open QedJson Qed Qed.IR
open Qed.Diagnostics (ModelRule)

/-- What the steps before the expansion found: they stop the run when they
report, as the expansion assumes what they check. -/
inductive Outcome where
  /-- The model cannot be expanded: a fault of the gate or of its input. -/
  | failed (why : String)
  | reported (ds : List Diagnostic)

/-- Decode the model with every derived value expanded. -/
def called (raw : Model) (json : Json) : Except String Model := fromJson? (Derived.expand raw json)

/-- Decode the model with every call expanded. -/
def expanded (m : Model) : Except String Model := fromJson? (Calls.expand m (toJson m))

/-- Warnings: findings proved true, none of which refuses the model. -/
def advice (m : Model) : List Diagnostic :=
  Exclusive.advice m ++ Coherence.advice m ++ Optional.advice m ++ Requirements.advice m
    ++ Examples.advice m

/-- The model with its nested machines made flat, and its JSON: as given when
it has none. -/
def unnested (raw : Model) (json : Json) : Model × Json :=
  if Nested.anyNested raw then (Nested.flatten raw, toJson (Nested.flatten raw)) else (raw, json)

/-- Every check, on the model `raw` decoded from `json`. -/
def run (raw : Model) (json : Json) : Outcome :=
  let order := Derived.order raw ++ Derived.untimed raw ++ Nested.check raw
  if !order.isEmpty then .reported order else
  match called (unnested raw json).1 (unnested raw json).2 with
  | .error e => .failed s!"cannot expand the derived values of the model: {e}"
  | .ok c =>
    let shape := Calls.shape c ++ Calls.followed c
    if !shape.isEmpty then .reported shape else
    match expanded c with
    | .error e => .failed s!"cannot expand the calls of the model: {e}"
    | .ok m =>
      .reported (Calls.types c ++ Calls.measures c ++ Calls.pre c ++ gate m ++ Derived.types m
        ++ advice m ++ Nested.advice raw)

/-- No diagnostic is an error: `qed-check` exits with 0. -/
def Accepted (ds : List Diagnostic) : Prop := ∀ d ∈ ds, d.severity ≠ .Error

end Qed.Run
