/-
Derived values (`The room of a Tank is the capacity minus the level.`): the
canonical IR keeps each use as `DerivedRef`, so a model prints back as written.
The gate reads the model with every use replaced by its value, exactly as the
Rust side does (`qed_model::derived::expand`), so every rule and proof of the
gate applies to derived values through their uses, unchanged.

Two checks of their own, before the expansion:
- `EDerivedOrder`: a derived value uses only the derived values written before
  it, so expansion ends and none depends on itself;
- `EDerivedType`: its value is well typed in its class.
-/
import Qed.Gate.Expressions
import Qed.Report

namespace Qed.Derived
open QedJson Qed Qed.IR Qed.Expressions
open Qed.Diagnostics (ModelRule)

/-- The derived values an expression uses, as written. -/
def refs : Expr → List Id
  | .DerivedRef d => [d]
  | .Unary _ x => refs x
  | .Binary _ l r => refs l ++ refs r
  | .Length t => refs t
  | .Convert e _ _ => refs e
  | .Contains t p => refs t ++ refs p
  | .Exists _ _ b => refs b
  | .ForAll _ _ b | .Accumulate _ _ b => refs b
  | .Choice c a b | .Repeat _ c a b _ => refs c ++ refs a ++ refs b
  | .Concat a b => refs a ++ refs b
  | .Slice t s e => refs t ++ refs s ++ refs e
  | .Lowercase t => refs t
  | .Spell _ _ t b => refs t ++ refs b
  | .Consecutive _ _ _ b => refs b
  | .EachWord _ _ t b => refs t ++ refs b
  | .OneOf v o _ => refs v ++ refs o
  | _ => []

/-- The derived values of a model, in the order written. -/
def all (m : Model) : List (Class × Derived) :=
  m.classes.toList.flatMap fun c => c.derived.toList.map (c, ·)

/-- `EDerivedOrder`: each use names a derived value written earlier. -/
def order (m : Model) : List Diagnostic :=
  let rec go (seen : List Id) : List (Class × Derived) → List Diagnostic
    | [] => []
    | (_, d) :: rest =>
      let bad := (refs d.value).filter (fun r => !seen.contains r)
      let here := bad.map fun r =>
        err d.id ModelRule.EDerivedOrder
          s!"the {words d.name} uses the {words (lastSegment r)}, which is not written before it"
          "write each derived value after the ones it uses; none may use itself"
      here ++ go (d.id :: seen) rest
  go [] (all m)

/-- `SMTimed`: timed transitions are lowered before the gate (by
`qed_model::time::lower`, into a counter attribute and a `time passes` event whose
transitions the gate checks like any other); one left here is refused, never
read as an ordinary transition. -/
def untimed (m : Model) : List Diagnostic :=
  m.classes.toList.flatMap fun c =>
    match c.statemachine with
    | none => []
    | some sm => sm.transitions.toList.filterMap fun t =>
      t.after.map fun _ => err t.id ModelRule.SMTimed
        "a timed transition reached the gate without being lowered"
        "check the model with qed check, which lowers timed transitions first"

/-- `EDerivedType`: on the expanded model, each value has a type. -/
def types (m : Model) : List Diagnostic :=
  (all m).filterMap fun (c, d) =>
    match infer (classCtx m c []) d.value with
    | some _ => none
    | none => some (err d.id ModelRule.EDerivedType
        s!"the {words d.name} has no type: {why (classCtx m c []) d.value}"
        "compute it from attributes, values and earlier derived values of the class")

/-- Every `{"DerivedRef": {"derived": ID}}` replaced by its value. -/
def replace (vals : List (String × Json)) (j : Json) : Json :=
  j.substitute fun
    | .obj #[("DerivedRef", .obj #[("derived", .str id)])] => vals.lookup id
    | _ => none

/-- The model's JSON with every use of a derived value expanded: each value
expanded by the ones before it, then the whole model. Assumes `order` holds. -/
def expand (m : Model) (json : Json) : Json :=
  let vals := (all m).foldl (fun acc (_, d) =>
    acc ++ [(d.id, replace acc (toJson d.value))]) []
  replace vals json

end Qed.Derived
