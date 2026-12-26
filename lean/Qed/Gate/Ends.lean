/-
The ends of lists (step 27): `the first of the readings` and `the last of the
readings` have no value on an empty list, so the gate accepts them only where
the bounds of the state show the list is not empty.

- R.ListEnd: at every place an expression reads the first or last element of
  a list, the number of its elements is at least 1. The bounds of that place
  are those of its site (a rule, a guard, a value set by an effect, a case of
  an operation, with its condition), narrowed by the conditions on the way:
  a chosen value sees its condition hold and the other value sees it fail;
  the right side of `and` sees the left side hold, that of `or` sees it fail,
  as generated code evaluates them. Quantifier bodies are sites of their own
  (`Ranges.bodies`).

`sound` proves it of the ends that are evaluated, wherever in a rule, a
condition, an effect, a call or a body (`Ranges.Runs`). Every end written in
the model must be one the gate follows: as many places as `EndOf` nodes in
the model's JSON, or the gate says where it does not follow them (in a
postcondition, a query).
-/
import QedJson
import Qed.Report
import Qed.Model
import Qed.Gate.Ranges

namespace Qed.Ends
open QedJson Qed Qed.IR Qed.Expressions Qed.Ranges
open Qed.Diagnostics (ModelRule)

/-! ## Where the ends of lists are read -/

mutual
/-- The ends of lists in an expression, each with the bounds of the state it
is read in. Quantifier bodies are sites of their own. -/
def ends (B : Bounds) : Expr → List (Bounds × Id)
  | .EndOf a _ => [(B, a)]
  | .Choice c a b => ends B c ++ ends (refine B c) a ++ ends (refineFalse B c) b
  | .Binary .And l r => ends B l ++ ends (refine B l) r
  | .Binary .Or l r => ends B l ++ ends (refineFalse B l) r
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .OneOf l r _ =>
    ends B l ++ ends B r
  | .Slice t s e => ends B t ++ ends B s ++ ends B e
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .LinkedFrom e _ | .Lowercase e | .Formula e
  | .Repeat _ e _ _ _ | .Spell _ _ e _ | .EachWord _ _ e _ | .ElementsOf _ _ e _ _
  | .Parts _ _ e _ => ends B e
  | .Invoke _ args => endsOfArgs B args
  | .Apply _ x others => ends B x ++ endsOfArgs B others
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .DerivedRef _ | .Extreme _ _ _ | .AllDistinct _
  | .Count _ | .Sum _ | .Linked _ | .LinkedCount _ | .Exists _ _ _ | .ForAll _ _ _
  | .Accumulate _ _ _ | .Consecutive _ _ _ _ | .Distinct _ _ _ _ _ | .LinkedEach _ _ _ _
  | .LinkedSum _ _ _ => []
def endsOfArgs (B : Bounds) : ExprList → List (Bounds × Id)
  | .nil => []
  | .cons h t => ends B h ++ endsOfArgs B t
end

/-- Every end that is read is followed, with bounds that hold where it is. -/
theorem ends_here {ρ : Env} {e : Expr} {a : Id} {w : ListEnd} (h : Here ρ e (.EndOf a w)) :
    ∀ B, Fits B ρ → ∃ q ∈ ends B e, q.2 = a ∧ Fits q.1 ρ := by
  generalize hn : Expr.EndOf a w = n at h
  induction h with
  | self => intro B hB; subst hn; exact ⟨_, List.mem_singleton_self _, rfl, hB⟩
  | @part e p n hp _ ih =>
    intro B hB
    have args : ∀ {x : Expr} {l : ExprList} {c : Bounds × Id}, Arg x l → c ∈ ends B x →
        c ∈ endsOfArgs B l := by
      intro x l c ha hm
      induction ha with
      | head => simp only [endsOfArgs, List.mem_append]; exact .inl hm
      | tail _ ih => simp only [endsOfArgs, List.mem_append]; exact .inr ih
    cases hp with
    | argument ha =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      exact ⟨c, by simp only [ends]; exact args ha hc, h⟩
    | others ha =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      exact ⟨c, by simp only [ends, List.mem_append]; exact .inr (args ha hc), h⟩
    | chosen ht =>
      obtain ⟨c, hc, h⟩ := ih hn _ (refine_sound _ B hB ht)
      exact ⟨c, by simp only [ends, List.mem_append]; exact .inl (.inr hc), h⟩
    | other ht =>
      obtain ⟨c, hc, h⟩ := ih hn _ (refineFalse_sound _ B hB ht)
      exact ⟨c, by simp only [ends, List.mem_append]; exact .inr hc, h⟩
    | @left op l r =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      refine ⟨c, ?_, h⟩
      cases op <;> simp only [ends, List.mem_append] <;> exact .inl hc
    | @right op l r h1 h2 =>
      cases op with
      | And =>
        obtain ⟨c, hc, h⟩ := ih hn _ (refine_sound _ B hB (h1 rfl))
        exact ⟨c, by simp only [ends, List.mem_append]; exact .inr hc, h⟩
      | Or =>
        obtain ⟨c, hc, h⟩ := ih hn _ (refineFalse_sound _ B hB (h2 rfl))
        exact ⟨c, by simp only [ends, List.mem_append]; exact .inr hc, h⟩
      | _ =>
        obtain ⟨c, hc, h⟩ := ih hn B hB
        exact ⟨c, by simp only [ends, List.mem_append]; exact .inr hc, h⟩
    | _ =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      refine ⟨c, ?_, h⟩
      simp only [ends, List.mem_append]
      simp only [hc, or_true, true_or]

/-- Every end read in the model, with its element and its bounds. -/
def places (m : Model) : List (Id × Bounds × Id) :=
  (sites m).flatMap fun s =>
    (ends (refineOpt s.bounds s.guard) s.expr).map fun p => (s.element, p.1, p.2)

/-- An end of a list at a node of a JSON tree. -/
def endAt : Json → List _root_.Unit
  | .obj #[("EndOf", _)] => [()]
  | _ => []

/-- The ends of lists as written: `EndOf` nodes in a JSON tree. -/
def written (j : Json) : Nat := (j.walk endAt).length

/-! ## Specification -/

/-- Whenever a rule, a condition, an effect, a call or a body reads the first
or the last element of a list, wherever in it, the list is not empty. -/
def Spec (m : Model) : Prop :=
  ∀ s ∈ baseSites m, ∀ ρ, Fits s.bounds ρ → GuardHolds ρ s.guard →
    ∀ ρ' a w, Runs ρ s.expr ρ' (.EndOf a w) → ∀ xs, ρ'.list a = some xs → xs ≠ []

/-! ## Checks -/

def endOk (p : Id × Bounds × Id) : Option Diagnostic :=
  let what := s!"the {words (lastSegment p.2.2)}"
  let hint := s!"read it where a condition shows the list is not empty, such as \"if the number of {what} is greater than 0\""
  match p.2.1.count p.2.2 with
  | some i =>
    if 1 ≤ i.lo then none
    else some (err p.1 ModelRule.RListEnd s!"{what} may be empty here, and an empty list has no first or last element" hint)
  | none => some (err p.1 ModelRule.RListEnd s!"cannot show that {what} is not empty here" hint)

/-- Every end written is followed: as many places as ends written. -/
def followedCheck (m : Model) : List Diagnostic :=
  let n := written (toJson m)
  if (places m).length == n then []
  else [err m.name ModelRule.RListEnd
    s!"{n - (places m).length} first or last element(s) of lists are where the gate does not follow them yet"
    "read the first or last element of a list in rules, guards, effects and bodies; not in postconditions or queries"]

def check (m : Model) : List Diagnostic :=
  report (places m) endOk ++ followedCheck m

/-! ## Soundness -/

theorem endOk_sound {p : Id × Bounds × Id} (h : endOk p = none) :
    ∀ ρ, Fits p.2.1 ρ → ∀ xs, ρ.list p.2.2 = some xs → xs ≠ [] := by
  intro ρ hB xs hxs hnil
  unfold endOk at h
  split at h
  next i hi =>
    split at h
    next hlo =>
      have := hB.count _ i xs hi hxs
      rw [hnil] at this
      unfold Iv.has at this; simp at this; omega
    next => cases h
  next => cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  intro s hs ρ hB hg ρ' a w hrun xs hxs
  obtain ⟨s', hs', hf, hm⟩ := site_of_run hs hB hg hrun
  obtain ⟨q, hq, ha, hfq⟩ := ends_here hm _ hf
  have hp : (s'.element, q.1, q.2) ∈ places m :=
    List.mem_flatMap.mpr ⟨s', hs', List.mem_map.mpr ⟨q, hq, rfl⟩⟩
  exact endOk_sound (report_sound (append_eq_nil_left h) _ hp) ρ' hfq xs (ha ▸ hxs)

end Qed.Ends
