/-
Values marked as personal data or as secrets (step 58).

- S.Sensitive: `personal data` and `secret` are said of a value, not of an
  object it refers to; a secret is a single text, optional or not, with no
  initial value, and not the caller who creates the object; a parameter may
  be personal data (step 59), never a secret.
- R.Secret: nothing in the model reads or sets a secret. The check walks the
  canonical form of the model, not a list of the places that may name an
  attribute: a construct added later is covered at once.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions

namespace Qed.Sensitive
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

def attributes (m : Model) : List Attribute := m.classes.toList.flatMap (·.attrs.toList)

def markOk (a : Attribute) : Bool :=
  a.kind == .Value && match a.type with
    | .ClassTypeRef _ => false
    | t => a.sensitivity != some .Secret
      || (t == textT && a.multiplicity.upper == some 1 && a.initial.isNone && !a.creator)

/-- The keys whose values name an element without reading it: the `id` that
declares it, and the requirements it satisfies, which say why it exists. -/
def declares (k : String) : Bool := k == "id" || k == "satisfiedBy"

/-- Whether the model names the attribute besides where it is declared. -/
def unread (m : Model) (a : Attribute) : Bool :=
  decide (a.id ∉ (QedJson.toJson m).texts declares)

/-- The marked parameters, each with its element. -/
def params (m : Model) : List (Id × Parameter) :=
  (m.operations.toList.flatMap fun o => (o.params.toList ++ [o.result]).map (o.id, ·))
  ++ ((smTransitions m).flatMap fun q => q.2.event.params.toList.map (q.2.id, ·))
  ++ (m.queries.toList.flatMap fun q => q.params.toList.map (q.id, ·))
  ++ (m.classes.toList.flatMap fun c => c.invariants.toList.flatMap fun i =>
      i.params.toList.map (i.id, ·))

/-- A parameter may be personal data, never a secret: what an operation is
given is in reach of every part it passes through. -/
def paramOk (p : Parameter) : Bool :=
  p.sensitivity != some .Secret && match p.type with
    | .ClassTypeRef _ => false
    | _ => true

inductive Task where
  | param (element : Id) (p : Parameter)
  | mark (a : Attribute)
  | secret (a : Attribute)

def tasks (m : Model) : List Task :=
  ((attributes m).filter (·.sensitivity.isSome)).map .mark
    ++ ((attributes m).filter (·.sensitivity == some .Secret)).map .secret
    ++ ((params m).filter (·.2.sensitivity.isSome)).map (fun q => .param q.1 q.2)

/-! ## Specification -/

def Good (m : Model) : Task → Prop
  | .mark a => markOk a = true
  | .secret a => ¬ QedJson.Json.Says declares a.id (QedJson.toJson m)
  | .param _ p => paramOk p = true

def Spec (m : Model) : Prop := ∀ t ∈ tasks m, Good m t

/-! ## Checks -/

def taskCheck (m : Model) : Task → Option Diagnostic
  | .mark a => require (markOk a = true) (err a.id ModelRule.SSensitive
      s!"{a.name} is marked {if a.sensitivity == some .Secret then "secret" else "personal data"}, but {if a.sensitivity == some .Secret
        then "is not a single text without an initial value" else "is an object, not a value"}"
      (if a.sensitivity == some .Secret
        then s!"write \"- {words a.name}: text of at most 128 characters, secret\""
        else "mark the attributes of the object that are about a person"))
  | .secret a => require (unread m a = true) (err a.id ModelRule.RSecret
      s!"{a.name} is a secret, but the model reads it, sets it or gives it in a query, a rule, an event, an actor or an instance"
      "leave the secret out: it is given when the object is made or changed, and never read back; for a value the model works with, write \"personal data\"")

  | .param e p => require (paramOk p = true) (err e ModelRule.SSensitive
      s!"the parameter {words p.name} is marked {if p.sensitivity == some .Secret then "secret, but a secret is given only with its object" else "personal data, but is an object, not a value"}"
      (if p.sensitivity == some .Secret
        then "make the secret an attribute, given when the object is made or changed"
        else "mark the attributes of the object that are about a person"))

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  cases t with
  | mark a =>
    show markOk a = true
    unfold taskCheck at h
    exact require_sound h
  | secret a =>
    show ¬ QedJson.Json.Says declares a.id (QedJson.toJson m)
    unfold taskCheck at h
    have h := require_sound h
    exact fun hs => of_decide_eq_true h (QedJson.Json.says_texts hs)
  | param e p =>
    show paramOk p = true
    unfold taskCheck at h
    exact require_sound h

theorem sound (m : Model) (h : check m = []) : Spec m :=
  fun t ht => taskCheck_sound m t (report_sound h t ht)

end Qed.Sensitive
