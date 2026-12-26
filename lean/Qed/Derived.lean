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

mutual
/-- The derived values an expression uses, as written. -/
def refs : Expr → List Id
  | .DerivedRef d => [d]
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .Extreme _ _ _ | .EndOf _ _ | .AllDistinct _ | .Count _ | .Sum _
  | .Linked _ | .LinkedCount _ => []
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .Lowercase e | .Formula e | .Exists _ _ e | .ForAll _ _ e
  | .Accumulate _ _ e | .Consecutive _ _ _ e | .LinkedFrom e _ | .LinkedEach _ _ _ e
  | .LinkedSum _ _ e => refs e
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .OneOf l r _
  | .ElementsOf _ _ l _ r | .EachWord _ _ l r | .Spell _ _ l r | .Parts _ _ l r
  | .Distinct _ _ _ l r => refs l ++ refs r
  | .Choice c a b | .Slice c a b | .Repeat _ c a b _ => refs c ++ refs a ++ refs b
  | .Invoke _ args => refsOfArgs args
  | .Apply _ x others => refs x ++ refsOfArgs others
def refsOfArgs : ExprList → List Id
  | .nil => []
  | .cons h t => refs h ++ refsOfArgs t
end

/-- The derived values of a model, in the order written. -/
def all (m : Model) : List (Class × Derived) :=
  m.classes.toList.flatMap fun c => c.derived.toList.map (c, ·)

/-- Each derived value with the ids of those written before it, `seen` first. -/
def withEarlier (seen : List Id) : List (Class × Derived) → List (List Id × Derived)
  | [] => []
  | (_, d) :: rest => (seen, d) :: withEarlier (d.id :: seen) rest

/-- `EDerivedOrder`: each use names a derived value written earlier. -/
def order (m : Model) : List Diagnostic :=
  (withEarlier [] (all m)).flatMap fun p =>
    report (refs p.2.value) fun r =>
      require (r ∈ p.1) (err p.2.id ModelRule.EDerivedOrder
        s!"the {words p.2.name} uses the {words (lastSegment r)}, which is not written before it"
        "write each derived value after the ones it uses; none may use itself")

/-- Every derived value uses only those written before it, so expansion ends
and none depends on itself. -/
theorem order_sound {m : Model} (h : order m = []) :
    ∀ p ∈ withEarlier [] (all m), ∀ r ∈ refs p.2.value, r ∈ p.1 := by
  intro p hp r hr
  exact require_sound (report_sound (List.flatMap_eq_nil_iff.mp h p hp) r hr)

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

/-- No timed transition is left to the gate. -/
theorem untimed_sound {m : Model} (h : untimed m = []) :
    ∀ c ∈ m.classes.toList, ∀ sm, c.statemachine = some sm → ∀ t ∈ sm.transitions.toList,
      t.after = none := by
  intro c hc sm hsm t ht
  have h1 := List.flatMap_eq_nil_iff.mp h c hc
  rw [hsm] at h1
  have h2 := List.filterMap_eq_nil_iff.mp h1 t ht
  simpa using h2

/-- Every derived value is well typed in its class. -/
theorem types_sound {m : Model} (h : types m = []) :
    ∀ p ∈ all m, ∃ τ, HasType (classCtx m p.1 []) p.2.value τ := by
  intro p hp
  have h1 := List.filterMap_eq_nil_iff.mp h p hp
  obtain ⟨c, d⟩ := p
  simp only at h1
  split at h1
  next τ hτ => exact ⟨τ, infer_sound _ _ _ hτ⟩
  next => cases h1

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
