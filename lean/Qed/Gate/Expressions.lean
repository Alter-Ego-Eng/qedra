/-
Expression rules: every rule and every `if` condition is a well-typed
true/false condition, and every `set ... to ...` assigns a value of a
compatible type to a single-valued attribute of the class.

The typing rules are the inductive relation `HasType`. The checker uses the
function `infer`, which is proved sound with respect to `HasType`.
-/
import Qed.Gate.Expressions.Typing

namespace Qed.Expressions
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR

/-! ## Contexts of a model -/

def literals (m : Model) : List (Id × Id) :=
  m.enums.toList.flatMap fun e => e.literals.toList.map fun l => (l.id, e.id)

def findClass (m : Model) (id : Id) : Option Class := m.classes.toList.find? (·.id == id)

/-- Attributes of a class and of its superclasses (bounded by the class count). -/
def inheritedAttrs (m : Model) : Nat → Class → List Attribute
  | 0, c => c.attrs.toList
  | n + 1, c =>
    c.attrs.toList ++
      match c.superclass.bind (findClass m) with
      | some s => inheritedAttrs m n s
      | none => []

/-- Each class that is a kind of another, with that class. -/
def supers (m : Model) : List (Id × Id) :=
  m.classes.toList.filterMap fun k => k.superclass.map (k.id, ·)

/-- A class and its superclasses (bounded by the class count). -/
def ancestors (m : Model) : Nat → Class → List Id
  | 0, c => [c.id]
  | n + 1, c =>
    c.id :: match c.superclass.bind (findClass m) with
      | some s => ancestors m n s
      | none => []

/-- The far ends an object of class `k` reaches: of each association of
two ends, the end holding at most one object whose other end is `k` or one
of its superclasses, with its class (step 28d). -/
def farEnds (m : Model) (k : Class) : List (Id × Id) :=
  let ks := ancestors m m.classes.size k
  m.associations.toList.flatMap fun a =>
    match a.ends.toList with
    | [e1, e2] =>
      (if ks.contains e2.participant && e1.multiplicity.upper == some 1
        then [(e1.id, e1.participant)] else [])
      ++ (if ks.contains e1.participant && e2.multiplicity.upper == some 1
        then [(e2.id, e2.participant)] else [])
    | _ => []

def links (m : Model) : List (Id × List (Id × Id)) :=
  m.classes.toList.map fun k => (k.id, farEnds m k)

/-- The far ends an object of class `k` reaches whose end holds a list
(`the orders` of a customer), with their class. -/
def listEnds (m : Model) (k : Class) : List (Id × Id) :=
  let ks := ancestors m m.classes.size k
  m.associations.toList.flatMap fun a =>
    match a.ends.toList with
    | [e1, e2] =>
      (if ks.contains e2.participant && e1.multiplicity.upper != some 1
        then [(e1.id, e1.participant)] else [])
      ++ (if ks.contains e1.participant && e2.multiplicity.upper != some 1
        then [(e2.id, e2.participant)] else [])
    | _ => []

def lists (m : Model) : List (Id × List (Id × Id)) :=
  m.classes.toList.map fun k => (k.id, listEnds m k)

def classCtx (m : Model) (c : Class) (params : List Parameter) : Ctx :=
  { attrs := inheritedAttrs m m.classes.size c, params, literals := literals m,
    members := m.classes.toList.map fun k => (k.id, inheritedAttrs m m.classes.size k),
    ops := m.operations.toList, supers := supers m, self := some c.id, links := links m,
    lists := lists m }

def classInvariants (m : Model) : List (Class × Invariant) :=
  m.classes.toList.flatMap fun c => c.invariants.toList.map (c, ·)

def classTransitions (m : Model) : List (Class × Transition) :=
  m.classes.toList.flatMap fun c =>
    match c.statemachine with
    | some sm => sm.transitions.toList.map (c, ·)
    | none => []

def transitionCtx (m : Model) (p : Class × Transition) : Ctx :=
  classCtx m p.1 p.2.event.params.toList

def classAssignments (m : Model) : List (Class × Transition × Assignment) :=
  (classTransitions m).flatMap fun p => p.2.effect.toList.map (p.1, p.2, ·)

/-- A decimal attribute accepts an integer value; otherwise types must match. -/
def Assignable (target value : TypeRef) : Prop := value = target ∨ (target = decT ∧ value = intT)

instance (a b : TypeRef) : Decidable (Assignable a b) := by unfold Assignable; infer_instance

/-! ## Specification -/

def Spec (m : Model) : Prop :=
  (∀ p ∈ classInvariants m, HasType (classCtx m p.1 p.2.params.toList) p.2.expr boolT)
  ∧ (∀ p ∈ classTransitions m, ∀ g, p.2.guard = some g → HasType (transitionCtx m p) g boolT)
  ∧ (∀ q ∈ classAssignments m, ∃ τ σ,
      (transitionCtx m (q.1, q.2.1)).attrType q.2.2.target = some τ
      ∧ HasType (transitionCtx m (q.1, q.2.1)) q.2.2.value σ ∧ Assignable τ σ)
  -- A transition sets each attribute once: generated from the rule "an
  -- attribute is set once" of `model/self/machines.tuml`.
  ∧ (∀ p ∈ classTransitions m, Transition.anAttributeIsSetOnce p.2)

/-! ## Explanations (diagnostic text only; not part of soundness) -/

def typeName : TypeRef → String
  | .PrimTypeRef .Bool => "true/false"
  | .PrimTypeRef .Int => "integer"
  | .PrimTypeRef .Decimal => "decimal"
  | .PrimTypeRef .String => "text"
  | .PrimTypeRef .Id => "identifier"
  | .PrimTypeRef .Moment => "moment"
  | .PrimTypeRef .Date => "date"
  | .EnumTypeRef e => last e
  | .ClassTypeRef c => last c
where last (s : String) : String := (s.splitOn ".").getLast!

def opWord : BinaryOp → String
  | .Add => "plus" | .Sub => "minus" | .Mul => "times" | .Div => "/" | .Pow => "^"
  | .Eq => "is equal to" | .Ne => "is not equal to"
  | .Lt => "is less than" | .Le => "is at most" | .Gt => "is greater than" | .Ge => "is at least"
  | .Earlier => "is before" | .Later => "is after"
  | .And => "and" | .Or => "or"

/-- The kinds of class `c` (directly or through others) that have the
single attribute `a`. -/
def Ctx.kindsWith (Γ : Ctx) (c a : Id) : List Id :=
  Γ.supers.filterMap fun p => if Γ.isKindOf p.1 c && (Γ.member p.1 a).isSome then some p.1 else none

/-- Why `infer` failed: the innermost offending sub-expression, with the
rule it breaks when it is one of kinds (step 58). -/
def blame (Γ : Ctx) : Expr → Option ModelRule × String
  | .EnumLit l => (none, s!"{l} is not a value of any enumeration")
  | .AttrRef a => (none, s!"\"{words (lastSegment a)}\" is not a single-valued attribute of this class")
  | .ParamRef p => (none, s!"{p} is not a parameter of this event")
  | .Unary op e =>
    match infer Γ e with
    | none => blame Γ e
    | some a => match op with
      | .Not => (none, s!"\"not\" needs a true/false condition, got {typeName a}")
      | .Neg => (none, s!"\"negative\" needs a number, got {typeName a}")
  | .Binary op l r =>
    match infer Γ l, infer (Γ.after op l) r with
    | none, _ => blame Γ l
    | _, none => blame (Γ.after op l) r
    | some a, some b => (none, s!"\"{opWord op}\" cannot combine {typeName a} and {typeName b}")
  | .Choice c a b =>
    match infer Γ c, infer (Γ.learn c) a with
    | none, _ => blame Γ c
    | _, none => blame (Γ.learn c) a
    | _, _ => blame (Γ.learnNot c) b
  | .Presence v _ => blame Γ v
  | .Member o a =>
    match infer Γ o with
    | none => blame Γ o
    | some (.ClassTypeRef c) =>
      match Γ.kindsWith c a with
      | k :: _ => (some ModelRule.EKindRead,
          s!"the {words (lastSegment a)} is an attribute of {lastSegment k}, and the object may be another kind of {lastSegment c} here: read it where a test shows its kind (\"… is a {lastSegment k} and …\")")
      | [] => (none, s!"\"{words (lastSegment a)}\" is not a single-valued attribute of {lastSegment c}")
    | some t => (none, s!"\"{words (lastSegment a)}\" is read of a {typeName t}, which is not an object")
  | .KindTest v k =>
    match infer Γ v with
    | none => blame Γ v
    | some (.ClassTypeRef c) => (some ModelRule.EKindTest,
        s!"{lastSegment k} is not a kind of {lastSegment c}: test the object for one of the kinds of its class")
    | some t => (some ModelRule.EKindTest, s!"a kind test needs an object, got {typeName t}")
  | _ => (none, "ill-typed expression")

def why (Γ : Ctx) (e : Expr) : String := (blame Γ e).2

def describe (Γ : Ctx) (e : Expr) (expected : TypeRef) : String :=
  match infer Γ e with
  | none => why Γ e
  | some t => s!"expected {typeName expected}, got {typeName t}"

/-- The rule a condition that is not well typed breaks: one of kinds when
the problem is a kind test or a read of a kind's attribute, else `dflt`. -/
def ruleOf (Γ : Ctx) (e : Expr) (dflt : ModelRule) : ModelRule :=
  match infer Γ e with
  | none => ((blame Γ e).1).getD dflt
  | some _ => dflt

/-- The hint for a condition that is not well typed: `dflt`, unless the
problem is one of kinds. -/
def hintOf (Γ : Ctx) (e : Expr) (dflt : String) : String :=
  match infer Γ e with
  | none =>
    match (blame Γ e).1 with
    | some .EKindRead => "test the kind first, then read its attributes: \"the elevation is a ListedElevation and the number of the heights of the elevation is at least 1\", or \"not (the elevation is a ListedElevation) or …\""
    | some .EKindTest => "test an object (an attribute holding one, or an element of a list of objects) for one of the kinds of its class"
    | _ => dflt
  | some _ => dflt

/-! ## Checker -/

def invariantCheck (Γ : Ctx) (i : Invariant) : Option Diagnostic :=
  if infer Γ i.expr = some boolT then none
  else some (err i.id (ruleOf Γ i.expr ModelRule.ERuleType) s!"rule \"{words i.name}\" is not a true/false condition: {describe Γ i.expr boolT}"
    (hintOf Γ i.expr "compare values with \"is equal to\", \"is at least\", ... and combine conditions with \"and\"/\"or\""))

def invariantOk (m : Model) (p : Class × Invariant) : Option Diagnostic :=
  invariantCheck (classCtx m p.1 p.2.params.toList) p.2

def guardOk (m : Model) (p : Class × Transition) : Option Diagnostic :=
  match p.2.guard with
  | none => none
  | some g =>
    let Γ := transitionCtx m p
    if infer Γ g = some boolT then none
    else some (err p.2.id (ruleOf Γ g ModelRule.EGuardType) s!"the condition after \"if\" is not a true/false condition: {describe Γ g boolT}"
      (hintOf Γ g "write a comparison such as \"the item count is greater than 0\""))

def assignCheck (Γ : Ctx) (owner : Id) (a : Assignment) : Option Diagnostic :=
  match Γ.attrType a.target, infer Γ a.value with
  | some τ, some σ =>
    if Assignable τ σ then none
    else some (err owner ModelRule.EAssignType s!"cannot set the {words (lastSegment a.target)} ({typeName τ}) to a {typeName σ}"
      s!"use a {typeName τ} value")
  | none, _ => some (err owner ModelRule.EAssignTarget s!"{a.target} is not a single-valued attribute of this class"
      "set an attribute of the class that owns the state machine")
  | some _, none => some (err owner ModelRule.EAssignType s!"the value set to the {words (lastSegment a.target)} is ill-typed: {why Γ a.value}"
      "fix the value expression")

def assignOk (m : Model) (q : Class × Transition × Assignment) : Option Diagnostic :=
  assignCheck (transitionCtx m (q.1, q.2.1)) q.2.1.id q.2.2

/-- The attributes a transition sets more than once: what the diagnostic
names. -/
def setTwice (t : Transition) : List Id :=
  let ts := t.effect.toList.map (·.target)
  (ts.filter fun a => ts.count a > 1).eraseDups

def setOnce (p : Class × Transition) : Option Diagnostic :=
  require (Transition.anAttributeIsSetOnce p.2)
    (err p.2.id ModelRule.EAssignTarget
      s!"{" and ".intercalate ((setTwice p.2).map fun a => "the " ++ words (lastSegment a))} is set more than once: only the last value would stay"
      "set each attribute once in a transition")

def check (m : Model) : List Diagnostic :=
  report (classInvariants m) (invariantOk m)
  ++ report (classTransitions m) (guardOk m)
  ++ report (classAssignments m) (assignOk m)
  ++ report (classTransitions m) setOnce

/-! ## Soundness -/

theorem invariantOk_sound {m : Model} {p : Class × Invariant} (h : invariantOk m p = none) :
    HasType (classCtx m p.1 p.2.params.toList) p.2.expr boolT := by
  unfold invariantOk invariantCheck at h
  split at h
  next hi => exact infer_sound _ _ _ hi
  next => cases h

theorem guardOk_sound {m : Model} {p : Class × Transition} (h : guardOk m p = none) :
    ∀ g, p.2.guard = some g → HasType (transitionCtx m p) g boolT := by
  intro g hg
  unfold guardOk at h
  rw [hg] at h
  simp only at h
  split at h
  next hi => exact infer_sound _ _ _ hi
  next => cases h

theorem assignOk_sound {m : Model} {q : Class × Transition × Assignment} (h : assignOk m q = none) :
    ∃ τ σ, (transitionCtx m (q.1, q.2.1)).attrType q.2.2.target = some τ
      ∧ HasType (transitionCtx m (q.1, q.2.1)) q.2.2.value σ ∧ Assignable τ σ := by
  unfold assignOk assignCheck at h
  split at h
  next τ σ hτ hσ =>
    split at h
    next ha => exact ⟨τ, σ, hτ, infer_sound _ _ _ hσ, ha⟩
    next => cases h
  next => cases h
  next => cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h4 := append_eq_nil_right h
  have h := append_eq_nil_left h
  have h3 := append_eq_nil_right h
  have h2 := append_eq_nil_right (append_eq_nil_left h)
  have h1 := append_eq_nil_left (append_eq_nil_left h)
  exact ⟨fun p hp => invariantOk_sound (report_sound h1 p hp),
    fun p hp => guardOk_sound (report_sound h2 p hp),
    fun q hq => assignOk_sound (report_sound h3 q hq),
    fun p hp => require_sound (report_sound h4 p hp)⟩

end Qed.Expressions
