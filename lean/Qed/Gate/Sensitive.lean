/-
Values marked as personal data or as secrets (step 58).

- S.Sensitive: `personal data` and `secret` are said of a value, not of an
  object it refers to; a secret is a single text, optional or not, with no
  initial value, and not the caller who creates the object.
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

/-- How often a value names an element, besides the `id` that declares it
and the requirements it satisfies, which say why it exists. -/
partial def names (id : String) : QedJson.Json → Nat
  | .str s => if s == id then 1 else 0
  | .arr items => items.foldl (fun n x => n + names id x) 0
  | .obj kvs => kvs.foldl
      (fun n (k, v) => if k == "id" || k == "satisfiedBy" then n else n + names id v) 0
  | _ => 0

def unread (m : Model) (a : Attribute) : Bool := names a.id (QedJson.toJson m) == 0

inductive Task where
  | mark (a : Attribute)
  | secret (a : Attribute)

def tasks (m : Model) : List Task :=
  ((attributes m).filter (·.sensitivity.isSome)).map .mark
    ++ ((attributes m).filter (·.sensitivity == some .Secret)).map .secret

/-! ## Specification -/

def Good (m : Model) : Task → Prop
  | .mark a => markOk a = true
  | .secret a => unread m a = true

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

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  cases t with
  | mark a =>
    show markOk a = true
    unfold taskCheck at h
    exact require_sound h
  | secret a =>
    show unread m a = true
    unfold taskCheck at h
    exact require_sound h

theorem sound (m : Model) (h : check m = []) : Spec m :=
  fun t ht => taskCheck_sound m t (report_sound h t ht)

end Qed.Sensitive
