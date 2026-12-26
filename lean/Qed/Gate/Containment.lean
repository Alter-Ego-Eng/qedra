/-
Objects contained once (step 58): `- settings: Settings` contains exactly
one object of its class, `- pin: optional PinPoint` at most one, and a
union of kinds is an abstract class contained so (`- elevation:
Elevation`, its kinds `A ListedElevation is a kind of Elevation …`).

- S.Containment: an object of a class an attribute contains exactly once
  can be made. A class can be made when it is not abstract and each object
  it contains exactly once (its own attributes and those it inherits) can
  be made in turn, or when it is abstract and one of its kinds can be made.
  So no class contains itself exactly once, directly or through others: a
  circle of such attributes would need an object inside itself. An optional
  object or a list breaks a circle (a tree of expressions, each holding
  others, ends at a kind that holds none).

Classes of other models (declared here as defined there) count as made: their
own model is checked for them.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions

namespace Qed.Containment
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-- The class an attribute contains exactly once: a value of a class type,
single and required. -/
def containedOnce (a : Attribute) : Option Id :=
  if a.kind = .Value ∧ 1 ≤ a.multiplicity.lower ∧ a.multiplicity.upper = some 1 then
    match a.type with
    | .ClassTypeRef c => some c
    | _ => none
  else none

/-- Whether the class `t` counts as made, given the classes `s` known to be. -/
def made (m : Model) (s : List Id) (t : Id) : Bool :=
  s.contains t || !(classIds m).contains t

/-- The classes whose objects can be made, after `n` rounds: each round adds
the classes whose objects contained once are of classes made before, and
the abstract classes with a kind made before. -/
def makeable (m : Model) : Nat → List Id
  | 0 => []
  | n + 1 =>
    let s := makeable m n
    m.classes.toList.filterMap fun c =>
      let ok :=
        if c.abstract then
          m.classes.toList.any fun k => k.superclass == some c.id && s.contains k.id
        else
          (inheritedAttrs m m.classes.size c).all fun a =>
            match containedOnce a with
            | some t => made m s t
            | none => true
      if ok then some c.id else none

/-- The classes that can be made: enough rounds for every class to be added. -/
def canMake (m : Model) : List Id := makeable m (m.classes.size + 1)

/-! ## Specification -/

/-- An object of the class can be made: a class of another model is made
there; a class that is not abstract can when each object it contains exactly
once can; an abstract one when one of its kinds can. The construction is
finite, so no class contains itself. -/
inductive Makeable (m : Model) : Id → Prop
  | elsewhere {t : Id} : t ∉ classIds m → Makeable m t
  | class_ {c : Class} : c ∈ m.classes.toList → c.abstract = false →
      (∀ a ∈ inheritedAttrs m m.classes.size c, ∀ t, containedOnce a = some t → Makeable m t) →
      Makeable m c.id
  | kind {c k : Class} : c ∈ m.classes.toList → k ∈ m.classes.toList → k.superclass = some c.id →
      Makeable m k.id → Makeable m c.id

/-- Each object an attribute contains exactly once can be made. -/
def Spec (m : Model) : Prop :=
  ∀ a ∈ allAttrs m, ∀ t, containedOnce a = some t → Makeable m t

/-! ## Checks -/

def attrOk (m : Model) (a : Attribute) : Option Diagnostic :=
  match containedOnce a with
  | some t =>
    if made m (canMake m) t then none
    else some (err a.id ModelRule.SContainment
      s!"the {words (lastSegment a.id)} contains exactly one {lastSegment t}, and no object of {lastSegment t} can be made: it contains itself exactly once, directly or through other classes, or it is abstract without a kind that can be made"
      s!"make one attribute on the circle optional (\"optional {lastSegment t}\") or a list, or give {lastSegment t} a kind that holds no such object")
  | none => none

def check (m : Model) : List Diagnostic :=
  report (allAttrs m) (attrOk m)

/-! ## Soundness -/

theorem made_makeable {m : Model} {s : List Id} (hs : ∀ t ∈ s, Makeable m t) {t : Id}
    (h : made m s t = true) : Makeable m t := by
  unfold made at h
  simp only [Bool.or_eq_true, List.contains_iff_mem, Bool.not_eq_true'] at h
  rcases h with h | h
  · exact hs t h
  · refine .elsewhere fun hc => ?_
    rw [List.contains_iff_mem.mpr hc] at h; cases h

/-- What the rounds find can be made. -/
theorem makeable_sound (m : Model) : ∀ (n : Nat), ∀ t ∈ makeable m n, Makeable m t
  | 0, t, h => by simp [makeable] at h
  | n + 1, t, h => by
    simp only [makeable, List.mem_filterMap] at h
    obtain ⟨c, hc, h⟩ := h
    simp only [Option.ite_none_right_eq_some, Option.some.injEq] at h
    obtain ⟨hok, rfl⟩ := h
    split at hok
    next ha =>
      obtain ⟨k, hk, hks⟩ := List.any_eq_true.mp hok
      simp only [Bool.and_eq_true, beq_iff_eq, List.contains_iff_mem] at hks
      exact .kind hc hk hks.1 (makeable_sound m n _ hks.2)
    next ha =>
      refine .class_ hc (by simpa using ha) fun a ha t ht => ?_
      have := List.all_eq_true.mp hok a ha
      rw [ht] at this
      exact made_makeable (makeable_sound m n) this

theorem attrOk_sound {m : Model} {a : Attribute} (h : attrOk m a = none) :
    ∀ t, containedOnce a = some t → Makeable m t := by
  intro t ht
  unfold attrOk at h
  rw [ht] at h
  simp only at h
  split at h
  next hm => exact made_makeable (makeable_sound m _) hm
  next => cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  intro a ha
  exact attrOk_sound (report_sound h a ha)

end Qed.Containment
