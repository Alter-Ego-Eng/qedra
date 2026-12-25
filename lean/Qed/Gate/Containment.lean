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

def Spec (m : Model) : Prop :=
  ∀ a ∈ allAttrs m, ∀ t, containedOnce a = some t → made m (canMake m) t = true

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

theorem attrOk_sound {m : Model} {a : Attribute} (h : attrOk m a = none) :
    ∀ t, containedOnce a = some t → made m (canMake m) t = true := by
  intro t ht
  unfold attrOk at h
  rw [ht] at h
  simp only at h
  split at h
  next hm => exact hm
  next => cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  intro a ha
  exact attrOk_sound (report_sound h a ha)

end Qed.Containment
