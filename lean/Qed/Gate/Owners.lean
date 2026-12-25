/-
Objects that belong to one of two owners: `A Load belongs to a Floor or a
Wall.` Each load is owned by a floor or by a wall, never by both and never by
neither. The model writes an association to each owner (`- floor: optional
Floor`, `- loads: list of Load`); the sentence is UML's `{xor}` constraint
between them (OCL: `self.floor->size() + self.wall->size() = 1`).

- S.Owners: a class that names owners names two distinct classes of the
  model, other than itself, and is neither abstract nor a kind of another;
  each owner is related to it by exactly one association of two ends, whose
  end at the owner holds at most one object and whose end at the class holds
  a list. So `the floor` of a load is an optional object, read with `is
  present`, and the stores have one key per owner.
- I.Owner: every instance of such a class (or of a kind of it) is linked to
  exactly one owner, at the owners' ends of those associations, written at
  either end. An instance is the only object a model creates; services check
  the same on every write.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Instances

namespace Qed.Owners
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR
open Qed.Instances (Instance)

/-- The associations of two ends between class `c` and class `o`, each as
its end at `o` and its end at `c`. -/
def ownerEnds (m : Model) (c o : Id) : List (AssociationEnd × AssociationEnd) :=
  m.associations.toList.flatMap fun a => match a.ends.toList with
    | [e0, e1] =>
      (if e0.participant == o && e1.participant == c then [(e0, e1)] else [])
      ++ (if e1.participant == o && e0.participant == c then [(e1, e0)] else [])
    | _ => []

/-- An end at the owner holding at most one object, and one at the class
holding a list. -/
def fits (far near : AssociationEnd) : Bool :=
  far.multiplicity.lower == 0 && far.multiplicity.upper == some 1
    && near.multiplicity.upper != some 1

/-- Two distinct classes of the model, other than the class, which is
neither abstract nor a kind of another. -/
def shapeOk (m : Model) (c : Class) : Bool :=
  match c.owners.toList with
  | [a, b] =>
    a != b && a != c.id && b != c.id && (classIds m).contains a && (classIds m).contains b
      && !c.abstract && c.superclass.isNone
  | _ => false

/-- Exactly one association relates the class to the owner, and it fits. -/
def endOk (m : Model) (c : Class) (o : Id) : Bool :=
  match ownerEnds m c.id o with
  | [(far, near)] => fits far near
  | _ => false

/-- The owners an instance is linked to, at the owners' ends of the
associations of class `c`, written at either end. -/
def ownersOf (m : Model) (c : Class) (n : String) : List String :=
  c.owners.toList.flatMap fun o =>
    (ownerEnds m c.id o).flatMap fun p => InstanceGate.linked m n p.1.id

/-- The classes that name owners. -/
def owned (m : Model) : List Class := m.classes.toList.filter (!·.owners.isEmpty)

inductive Task where
  | shape (c : Class)
  | owner (c : Class) (o : Id)
  | linked (i : Instance) (c : Class)

def tasks (m : Model) : List Task :=
  (owned m).flatMap (fun c => .shape c :: c.owners.toList.map (.owner c))
  ++ m.instances.toList.flatMap fun i =>
    ((owned m).filter fun c => InstanceGate.conforms m i.«class» c.id).map (.linked i)

/-! ## Specification -/

def Good (m : Model) : Task → Prop
  | .shape c => shapeOk m c = true
  | .owner c o => endOk m c o = true
  | .linked i c => (ownersOf m c i.name).length = 1

def Spec (m : Model) : Prop := ∀ t ∈ tasks m, Good m t

/-! ## Checks -/

def taskCheck (m : Model) : Task → Option Diagnostic
  | .shape c => require (shapeOk m c = true) (err c.id ModelRule.SOwners
      s!"{c.name} belongs to {" and ".intercalate (c.owners.toList.map lastSegment)}: a class belongs to two distinct classes of the model other than itself, and is neither abstract nor a kind of another"
      s!"write \"A {c.name} belongs to a … or a …\" with two other classes of the model")
  | .owner c o => require (endOk m c o = true) (err c.id ModelRule.SOwners
      s!"{c.name} belongs to {lastSegment o}, but {match ownerEnds m c.id o with
        | [] => "no association relates them"
        | [_] => "the end of their association at " ++ lastSegment o ++ " does not hold at most one object, or the end at " ++ c.name ++ " is not a list"
        | _ => "several associations relate them"}"
      s!"write one association between them, with an end \"- {words (lastSegment o).decapitalize}: optional {lastSegment o}\" and an end that holds a list of {c.name}")
  | .linked i c => require ((ownersOf m c i.name).length = 1) (err i.name ModelRule.IOwner
      s!"{i.name} is linked to {(ownersOf m c i.name).length} owners, and a {c.name} belongs to exactly one of {" or ".intercalate (c.owners.toList.map lastSegment)}"
      s!"link {i.name} to one {" or one ".intercalate (c.owners.toList.map lastSegment)}")

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  cases t with
  | shape c =>
    show shapeOk m c = true
    unfold taskCheck at h
    exact require_sound h
  | owner c o =>
    show endOk m c o = true
    unfold taskCheck at h
    exact require_sound h
  | linked i c =>
    show (ownersOf m c i.name).length = 1
    unfold taskCheck at h
    exact require_sound h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  intro t ht
  exact taskCheck_sound m t (report_sound h t ht)

end Qed.Owners
