/-
Preferences (step 49): weighted, sourced conditions. The gate checks that
each is well formed (catalogue entries P.*); whether a preference holds is
not a gate result but an evaluation, `evaluate`, on the instances of its
class, which `qed-check --evaluate` prints and the program that uses the
model weighs.

- P.Name: no two preferences have the same name.
- P.Condition: the condition and the applicability are true/false
  conditions on the class, and their units agree (as U.Mismatch).
- P.Weight: the weight is from 1 to 100.
- P.Source: the source is written.
- P.Conflict: each preference it conflicts with is another preference of
  the model.
- P.Fix: each value of the fix is of the attribute's type and within its
  range, and the attribute is single-valued.
-/
import Qed.Gate.Units
import Qed.Gate.Instances

namespace Qed.PreferenceGate
open Qed Qed.IR Qed.Expressions
open Qed.Instances (Preference Instance)
open Qed.Diagnostics (ModelRule)
open QedJson (Json ToJson toJson)

/-! ## Checks -/

def classCtxOf (m : Model) (p : Preference) : Option Ctx :=
  (m.classes.toList.find? (·.id == p.«class»)).map fun c => classCtx m c []

def nameOk (m : Model) (p : Preference) : Bool :=
  (m.preferences.toList.filter (·.name == p.name)).length == 1

def conditionOk (m : Model) (p : Preference) : Bool :=
  match classCtxOf m p with
  | none => false
  | some Γ =>
    infer Γ p.condition == some boolT
    && (match p.applies with
        | some a => infer Γ a == some boolT
        | none => true)
    && UnitGate.isOk (UnitGate.unitOf Γ p.condition)
    && (match p.applies with
        | some a => UnitGate.isOk (UnitGate.unitOf Γ a)
        | none => true)

def weightOk (p : Preference) : Bool := 1 ≤ p.weight && p.weight ≤ 100

def sourceOk (p : Preference) : Bool := p.source.any (fun c => !c.isWhitespace)

/-- A preference's name as written (`kitchens on the ground floor`). -/
def written (p : Preference) : String := words p.name

def conflictsOk (m : Model) (p : Preference) : Bool :=
  p.conflicts.toList.all fun c =>
    c ≠ written p && m.preferences.toList.any (written · == c)

def fixOne (Γ : Ctx) (a : Assignment) : Bool :=
  match Γ.attrs.find? (·.id == a.target), infer Γ a.value with
  | some x, some σ =>
    x.multiplicity.upper == some 1 && decide (Assignable (readType x) σ)
    && (match x.range, a.value with
        | some r, .IntLit n => r.holds (.ofInt n)
        | some r, .DecimalLit d => (Ranges.parseDecimal d).any r.holds
        | _, _ => true)
  | _, _ => false

def fixOk (m : Model) (p : Preference) : Bool :=
  match classCtxOf m p with
  | none => p.fix.isEmpty
  | some Γ => p.fix.toList.all (fixOne Γ)

inductive Task where
  | name (p : Preference)
  | condition (p : Preference)
  | weight (p : Preference)
  | source (p : Preference)
  | conflicts (p : Preference)
  | fix (p : Preference)

def tasks (m : Model) : List Task :=
  m.preferences.toList.flatMap fun p =>
    [.name p, .condition p, .weight p, .source p, .conflicts p, .fix p]

def Good (m : Model) : Task → Prop
  | .name p => nameOk m p = true
  | .condition p => conditionOk m p = true
  | .weight p => weightOk p = true
  | .source p => sourceOk p = true
  | .conflicts p => conflictsOk m p = true
  | .fix p => fixOk m p = true

/-- Every preference is well formed. -/
def Spec (m : Model) : Prop := ∀ t ∈ tasks m, Good m t

def taskCheck (m : Model) : Task → Option Diagnostic
  | .name p => require (nameOk m p = true) (err p.id ModelRule.PName
      s!"two preferences are named \"{written p}\""
      "give each preference a name of its own")
  | .condition p => require (conditionOk m p = true) (err p.id ModelRule.PCondition
      s!"the condition of the preference \"{written p}\", or when it applies, is not a true/false condition on its class, or mixes units"
      "write comparisons such as \"the level is equal to 0\", of values of one unit")
  | .weight p => require (weightOk p = true) (err p.id ModelRule.PWeight
      s!"the weight of the preference \"{written p}\" is {p.weight}, not from 1 to 100"
      "write \"- weight N\" with N from 1 to 100")
  | .source p => require (sourceOk p = true) (err p.id ModelRule.PSource
      s!"the preference \"{written p}\" has no source"
      "write \"- source \\\"…\\\"\": a reference, a standard or a person")
  | .conflicts p => require (conflictsOk m p = true) (err p.id ModelRule.PConflict
      s!"the preference \"{written p}\" conflicts with a preference the model does not have, or with itself"
      "name other preferences of the model, as written in quotes")
  | .fix p => require (fixOk m p = true) (err p.id ModelRule.PFix
      s!"the fix of the preference \"{written p}\" sets a value outside the type or the range of its attribute"
      "set single-valued attributes of the class to values of their type and range")

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  cases t with
  | name p => show nameOk m p = true; unfold taskCheck at h; exact require_sound h
  | condition p => show conditionOk m p = true; unfold taskCheck at h; exact require_sound h
  | weight p => show weightOk p = true; unfold taskCheck at h; exact require_sound h
  | source p => show sourceOk p = true; unfold taskCheck at h; exact require_sound h
  | conflicts p => show conflictsOk m p = true; unfold taskCheck at h; exact require_sound h
  | fix p => show fixOk m p = true; unfold taskCheck at h; exact require_sound h

theorem sound (m : Model) (h : check m = []) : Spec m :=
  fun t ht => taskCheck_sound m t (report_sound h t ht)

/-! ## Evaluation on instances -/

inductive Outcome where
  | holds
  | fails
  | notApplicable
  /-- The evaluator cannot evaluate it on this instance yet. -/
  | unevaluated
  deriving BEq, Repr

def Outcome.text : Outcome → String
  | .holds => "holds"
  | .fails => "fails"
  | .notApplicable => "not applicable"
  | .unevaluated => "unevaluated"

/-- What a preference gives on an instance of its class. -/
def outcome (m : Model) (i : Instance) (p : Preference) : Outcome :=
  let applies := match p.applies with
    | none => some true
    | some a => match InstanceGate.eval m i.name [] a with
      | some (.bool b) => some b
      | _ => none
  match applies with
  | none => .unevaluated
  | some false => .notApplicable
  | some true => match InstanceGate.eval m i.name [] p.condition with
    | some (.bool true) => .holds
    | some (.bool false) => .fails
    | _ => .unevaluated

structure Evaluation where
  inst : String
  /-- The preference's id in the IR (`Room.generousBedrooms`). -/
  element : String
  preference : String
  «class» : String
  weight : Int
  result : Outcome

instance : ToJson Evaluation where
  toJson e := .obj #[("class", .str e.«class»), ("element", .str e.element), ("instance", .str e.inst),
    ("preference", .str e.preference), ("result", .str e.result.text),
    ("weight", .num e.weight)]

/-- Every preference on every instance of its class (or of a subclass), in
the order of the instances, then of the preferences. -/
def evaluate (m : Model) : List Evaluation :=
  m.instances.toList.flatMap fun i =>
    (m.preferences.toList.filter (InstanceGate.conforms m i.«class» ·.«class»)).map fun p =>
      { inst := i.name, element := p.id, preference := written p, «class» := p.«class»,
        weight := p.weight, result := outcome m i p }

end Qed.PreferenceGate
