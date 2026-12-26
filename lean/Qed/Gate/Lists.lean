/-
List and text rules (`list of at most N`, `text of at most N characters`):

- R.Length: a length is stated only on a text, and is at least 1.
- E.UpdateTarget, E.UpdateType: `add V to the L` adds a value of the list's
  element type to a list attribute of the class; `clear the L` takes no value.
- R.ListFull: adding never exceeds the list's maximum: the transition's
  condition shows that the list has room (`if the number of the L is less
  than N`). So the maximum of every list is a proved invariant, like ranges.
- R.ListEmptied: `clear the L` is not on a list that always holds a value
  (`one or more`, `list of at least N and at most M`), unless the transition
  adds as many after it.
- R.EffectRange: an added element lies within the range of the list's
  elements, as for `set`.
- R.TextLength: a text set to an attribute, added to a list, or an initial
  value, fits the length of the attribute (of the elements of the list).

Like assignments, list updates read the state from before the event.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions
import Qed.Gate.Ranges

namespace Qed.Lists
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions Qed.Ranges

/-! ## Where the rules apply -/

def classUpdates (m : Model) : List (Class × Transition × ListUpdate) :=
  (classTransitions m).flatMap fun p => p.2.updates.toList.map (p.1, p.2, ·)

def eventParams (m : Model) : List (Transition × Parameter) :=
  (classTransitions m).flatMap fun p => p.2.event.params.toList.map (p.2, ·)

def updateCtx (m : Model) (q : Class × Transition × ListUpdate) : Ctx :=
  transitionCtx m (q.1, q.2.1)

/-- How many values a transition adds to a list. -/
def adds (t : Transition) (a : Id) : Int :=
  (t.updates.toList.filter fun u => u.target == a && u.op == .Append).length

/-- How many values a transition adds to a list after it last clears it; none
when it does not. -/
def refilled (a : Id) (us : List ListUpdate) : Option Int :=
  us.foldl (fun k u =>
    if u.target = a then
      match u.op with
      | .Clear => some 0
      | .Append => k.map (· + 1)
    else k) none

/-- The maximum of a list attribute, if it has one. -/
def maxOf (x : Attribute) : Option Int := x.multiplicity.upper

/-- The length of a text attribute, if it has one. -/
def lengthOf (Γ : Ctx) (a : Id) : Option Int :=
  (Γ.attrs.find? (·.id == a)).bind (·.length)

/-! ## Specification -/

/-- Only texts have lengths, of at least 1 character. Generated from the
operation "measures" of `model/self/types.tuml` (step 56f). -/
abbrev LengthOk (t : TypeRef) (n : Int) : Prop := Qed.Types.measures t n = true

/-- An update is well typed: a list attribute, and an element of its type to add. -/
def UpdateTyped (Γ : Ctx) (u : ListUpdate) : Prop :=
  match u.op, u.value with
  | .Append, some v => ∃ x σ, Γ.listAttr u.target = some x ∧ HasType Γ v σ ∧ Assignable x.type σ
  | .Clear, none => ∃ x, Γ.listAttr u.target = some x
  | _, _ => False

def Spec (m : Model) : Prop :=
  (∀ a ∈ allAttrs m, ∀ n, a.length = some n → LengthOk a.type n)
  ∧ (∀ q ∈ eventParams m, ∀ n, q.2.length = some n → LengthOk q.2.type n)
  ∧ (∀ q ∈ classUpdates m, UpdateTyped (updateCtx m q) q.2.2)
  -- Adding keeps the list within its maximum, counting every value the
  -- transition adds to it.
  ∧ (∀ q ∈ classUpdates m, q.2.2.op = .Append → ∀ x n, (updateCtx m q).listAttr q.2.2.target = some x →
      maxOf x = some n → ∀ ρ, Fits (ctxBounds (updateCtx m q)) ρ → GuardHolds ρ q.2.1.guard →
      ∀ xs, ρ.list q.2.2.target = some xs → (xs.length : Int) + adds q.2.1 q.2.2.target ≤ n)
  -- A cleared list holds again as many values as it always does.
  ∧ (∀ q ∈ classUpdates m, ∀ x k, (updateCtx m q).listAttr q.2.2.target = some x →
      refilled q.2.2.target q.2.1.updates.toList = some k → x.multiplicity.lower ≤ k)
  -- An added element lies within the range of the list's elements.
  ∧ (∀ q ∈ classUpdates m, ∀ v t r, q.2.2.op = .Append → q.2.2.value = some v →
      rangeFor (updateCtx m q) q.2.2.target = some (t, r) →
      ∀ ρ, Fits (ctxBounds (updateCtx m q)) ρ → GuardHolds ρ q.2.1.guard →
      ∀ w, eval ρ v = some w → InRange t r w)
  -- A text set to an attribute fits its length.
  ∧ (∀ q ∈ classAssignments m, ∀ n, lengthOf (transitionCtx m (q.1, q.2.1)) q.2.2.target = some n →
      ∀ ρ, Fits (ctxBounds (transitionCtx m (q.1, q.2.1))) ρ → GuardHolds ρ q.2.1.guard →
      ∀ s, eval ρ q.2.2.value = some (.text s) → (s.length : Int) ≤ n)
  -- So does a text added to a list.
  ∧ (∀ q ∈ classUpdates m, ∀ v n, q.2.2.op = .Append → q.2.2.value = some v →
      lengthOf (updateCtx m q) q.2.2.target = some n →
      ∀ ρ, Fits (ctxBounds (updateCtx m q)) ρ → GuardHolds ρ q.2.1.guard →
      ∀ s, eval ρ v = some (.text s) → (s.length : Int) ≤ n)
  -- And so does an initial text.
  ∧ (∀ a ∈ allAttrs m, ∀ n s, a.length = some n → a.initial = some (.StringLit s) → (s.length : Int) ≤ n)

/-! ## Checks -/

def lengthCheck (element what : String) (t : TypeRef) (n : Int) : Option Diagnostic :=
  if LengthOk t n then none
  else if t = textT then
    some (err element ModelRule.RLength s!"{what} has a length of {num n} characters, but a text holds at least 1"
      "write \"text of at most N characters\" with N at least 1")
  else
    some (err element ModelRule.RLength s!"{what} has a length but is not a text"
      "only texts have lengths: remove \"of at most ... characters\"")

def attrLengthOk (a : Attribute) : Option Diagnostic :=
  match a.length with
  | none => none
  | some n => lengthCheck a.id s!"the {words a.name}" a.type n

def paramLengthOk (q : Transition × Parameter) : Option Diagnostic :=
  match q.2.length with
  | none => none
  | some n => lengthCheck q.1.id s!"the parameter {words q.2.name}" q.2.type n

def updateCheck (Γ : Ctx) (owner : Id) (u : ListUpdate) : Option Diagnostic :=
  let what := s!"the {words (lastSegment u.target)}"
  match Γ.listAttr u.target with
  | none => some (err owner ModelRule.EUpdateTarget s!"{u.target} is not a list attribute of this class"
      "add to or clear an attribute declared as \"list of at most N ...\"")
  | some x =>
    match u.op, u.value with
    | .Append, some v =>
      match infer Γ v with
      | none => some (err owner ModelRule.EUpdateType s!"the value added to {what} is ill-typed: {why Γ v}"
          "fix the value expression")
      | some σ =>
        if Assignable x.type σ then none
        else some (err owner ModelRule.EUpdateType s!"cannot add a {typeName σ} to {what} (a list of {typeName x.type})"
          s!"add a value of type {typeName x.type}")
    | .Clear, none => none
    | .Append, none => some (err owner ModelRule.EUpdateType s!"nothing is added to {what}"
        "write \"add VALUE to the LIST\"")
    | .Clear, some _ => some (err owner ModelRule.EUpdateType s!"clearing {what} takes no value"
        "write \"clear the LIST\"")

def updateOk (m : Model) (q : Class × Transition × ListUpdate) : Option Diagnostic :=
  updateCheck (updateCtx m q) q.2.1.id q.2.2

def fullCheck (Γ : Ctx) (t : Transition) (u : ListUpdate) (n : Int) : Option Diagnostic :=
  let what := s!"the {words (lastSegment u.target)}"
  match (refineOpt (ctxBounds Γ) t.guard).count u.target with
  | some i =>
    if i.hi + adds t u.target ≤ n then none
    else some (err t.id ModelRule.RListFull
      s!"{if adds t u.target = 1 then "adding a value" else s!"adding {adds t u.target} values"} to {what} may exceed its maximum of {n} values: it may already hold {num i.hi}"
      s!"add a condition such as \"if the number of the {words (lastSegment u.target)} is less than {n}\"")
  | none => some (err t.id ModelRule.RListFull s!"cannot show that {what} has room for one more value"
      s!"add a condition such as \"if the number of the {words (lastSegment u.target)} is less than {n}\"")

def fullOk (m : Model) (q : Class × Transition × ListUpdate) : Option Diagnostic :=
  let Γ := updateCtx m q
  match q.2.2.op with
  | .Clear => none
  | .Append =>
    match Γ.listAttr q.2.2.target with
    | none => none
    | some x =>
      match maxOf x with
      | none => none
      | some n => fullCheck Γ q.2.1 q.2.2 n

def emptiedOk (m : Model) (q : Class × Transition × ListUpdate) : Option Diagnostic :=
  match (updateCtx m q).listAttr q.2.2.target, refilled q.2.2.target q.2.1.updates.toList with
  | some x, some k =>
    if x.multiplicity.lower ≤ k then none
    else some (err q.2.1.id ModelRule.RListEmptied
      s!"clearing the {words (lastSegment q.2.2.target)} leaves it with {num k} values, but it always holds at least {num x.multiplicity.lower}"
      "add the values it must hold after clearing it, or declare it \"list of at most N\"")
  | _, _ => none

/-- A value whose type is wrong is reported by `updateOk` only. -/
def elementOk (m : Model) (q : Class × Transition × ListUpdate) : Option Diagnostic :=
  let Γ := updateCtx m q
  if (updateOk m q).isSome then none else
  match q.2.2.op, q.2.2.value, rangeFor Γ q.2.2.target with
  | .Append, some v, some (t, r) =>
    effectCheck s!"a value added to the {words (lastSegment q.2.2.target)}" Γ q.2.1 v t r
  | _, _, _ => none

def textCheck (Γ : Ctx) (t : Transition) (a : Assignment) (n : Int) : Option Diagnostic :=
  let what := s!"the {words (lastSegment a.target)}"
  match lengthBound (refineOpt (ctxBounds Γ) t.guard) a.value with
  | some i =>
    if i.hi ≤ n then none
    else some (err t.id ModelRule.RTextLength
      s!"{what} holds at most {num n} characters, but the text set to it may have {num i.hi}"
      "set a text with a stated length no longer than the attribute's, or a shorter literal")
  | none => some (err t.id ModelRule.RTextLength
      s!"cannot show that the text set to {what} fits its {num n} characters"
      "set a text parameter or attribute with a stated length (\"text of at most N characters\")")

def textOk (m : Model) (q : Class × Transition × Assignment) : Option Diagnostic :=
  let Γ := transitionCtx m (q.1, q.2.1)
  match lengthOf Γ q.2.2.target with
  | none => none
  | some n => textCheck Γ q.2.1 q.2.2 n

/-- A value whose type is wrong is reported by `updateOk` only. -/
def addedTextOk (m : Model) (q : Class × Transition × ListUpdate) : Option Diagnostic :=
  let Γ := updateCtx m q
  if (updateOk m q).isSome then none else
  match q.2.2.op, q.2.2.value, lengthOf Γ q.2.2.target with
  | .Append, some v, some n =>
    let what := s!"a text added to the {words (lastSegment q.2.2.target)}"
    match lengthBound (refineOpt (ctxBounds Γ) q.2.1.guard) v with
    | some i =>
      if i.hi ≤ n then none
      else some (err q.2.1.id ModelRule.RTextLength
        s!"{what} may have {num i.hi} characters, but each holds at most {num n}"
        "add a text with a stated length no longer than the elements', or a shorter literal")
    | none => some (err q.2.1.id ModelRule.RTextLength
        s!"cannot show that {what} fits the {num n} characters each holds"
        "add a text parameter or attribute with a stated length (\"text of at most N characters\")")
  | _, _, _ => none

def initialTextOk (a : Attribute) : Option Diagnostic :=
  match a.length, a.initial with
  | some n, some (.StringLit s) =>
    if (s.length : Int) ≤ n then none
    else some (err a.id ModelRule.RTextLength
      s!"the initial value of the {words a.name} has {s.length} characters, more than its {num n}"
      "choose a shorter initial text")
  | _, _ => none

def check (m : Model) : List Diagnostic :=
  report (allAttrs m) attrLengthOk
  ++ report (eventParams m) paramLengthOk
  ++ report (classUpdates m) (updateOk m)
  ++ report (classUpdates m) (fullOk m)
  ++ report (classUpdates m) (emptiedOk m)
  ++ report (classUpdates m) (elementOk m)
  ++ report (classAssignments m) (textOk m)
  ++ report (classUpdates m) (addedTextOk m)
  ++ report (allAttrs m) initialTextOk

/-! ## Soundness -/

theorem lengthCheck_sound {e w : String} {t : TypeRef} {n : Int}
    (h : lengthCheck e w t n = none) : LengthOk t n := by
  unfold lengthCheck at h
  split at h
  · assumption
  · split at h <;> cases h

theorem updateCheck_sound {Γ : Ctx} {o : Id} {u : ListUpdate} (h : updateCheck Γ o u = none) :
    UpdateTyped Γ u := by
  unfold updateCheck at h
  simp only at h
  split at h
  · cases h
  next x hx =>
    unfold UpdateTyped
    split at h
    next v hop hv =>
      rw [hop, hv]
      split at h
      · cases h
      next σ hσ =>
        split at h
        next ha => exact ⟨x, σ, hx, infer_sound _ _ _ hσ, ha⟩
        · cases h
    next hop hv => rw [hop, hv]; exact ⟨x, hx⟩
    · cases h
    · cases h

theorem fullCheck_sound {Γ : Ctx} {t : Transition} {u : ListUpdate} {n : Int}
    (h : fullCheck Γ t u n = none) :
    ∀ ρ, Fits (ctxBounds Γ) ρ → GuardHolds ρ t.guard →
      ∀ xs, ρ.list u.target = some xs → (xs.length : Int) + adds t u.target ≤ n := by
  intro ρ hB hg xs hxs
  unfold fullCheck at h
  simp only at h
  split at h
  next i hi =>
    split at h
    next hw =>
      have := (refineOpt_sound hB hg).count u.target i xs hi hxs
      unfold Iv.has at this
      omega
    · cases h
  · cases h

theorem textCheck_sound {Γ : Ctx} {t : Transition} {a : Assignment} {n : Int}
    (h : textCheck Γ t a n = none) :
    ∀ ρ, Fits (ctxBounds Γ) ρ → GuardHolds ρ t.guard →
      ∀ s, eval ρ a.value = some (.text s) → (s.length : Int) ≤ n := by
  intro ρ hB hg s hs
  unfold textCheck at h
  simp only at h
  split at h
  next i hi =>
    split at h
    next hw =>
      have := lengthBound_sound (refineOpt_sound hB hg) hi hs
      unfold Iv.has at this
      omega
    · cases h
  · cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h7 := append_eq_nil_right h
  have h := append_eq_nil_left h
  have ht := append_eq_nil_right h
  have h := append_eq_nil_left h
  have h6 := append_eq_nil_right h
  have h5 := append_eq_nil_right (append_eq_nil_left h)
  have h := append_eq_nil_left (append_eq_nil_left h)
  have he := append_eq_nil_right h
  have h4 := append_eq_nil_right (append_eq_nil_left h)
  have h3 := append_eq_nil_right (append_eq_nil_left (append_eq_nil_left h))
  have h2 := append_eq_nil_right (append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h)))
  have h1 := append_eq_nil_left (append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h)))
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro a ha n hn
    have := report_sound h1 a ha
    unfold attrLengthOk at this; rw [hn] at this
    exact lengthCheck_sound this
  · intro q hq n hn
    have := report_sound h2 q hq
    unfold paramLengthOk at this; rw [hn] at this
    exact lengthCheck_sound this
  · intro q hq
    exact updateCheck_sound (report_sound h3 q hq)
  · intro q hq hop x n hx hn
    have := report_sound h4 q hq
    unfold fullOk at this; simp only at this; rw [hop, hx] at this; simp only at this
    rw [hn] at this
    exact fullCheck_sound this
  · intro q hq x k hx hk
    have := report_sound he q hq
    unfold emptiedOk at this
    rw [hx, hk] at this
    simp only at this
    split at this
    · assumption
    · cases this
  · intro q hq v t r hop hv hr
    have := report_sound h5 q hq
    unfold elementOk at this
    simp only [report_sound h3 q hq, Option.isSome_none, Bool.false_eq_true, ↓reduceIte] at this
    rw [hop, hv, hr] at this
    exact effectCheck_sound this
  · intro q hq n hn
    have := report_sound h6 q hq
    unfold textOk at this; simp only at this; rw [hn] at this
    exact textCheck_sound this
  · intro q hq v n hop hv hn ρ hB hg s hs
    have := report_sound ht q hq
    unfold addedTextOk at this
    simp only [report_sound h3 q hq, Option.isSome_none, Bool.false_eq_true, ↓reduceIte] at this
    rw [hop, hv, hn] at this
    simp only at this
    split at this
    next i hi =>
      split at this
      next hw =>
        have := lengthBound_sound (refineOpt_sound hB hg) hi hs
        unfold Iv.has at this
        omega
      · cases this
    · cases this
  · intro a ha n s hn hs
    have := report_sound h7 a ha
    unfold initialTextOk at this; rw [hn, hs] at this; simp only at this
    split at this
    · assumption
    · cases this

end Qed.Lists
