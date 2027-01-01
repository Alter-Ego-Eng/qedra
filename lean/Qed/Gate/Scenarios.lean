/-
Scenarios (step 65h): what happens to one object, step by step. The gate runs
each one by the semantics of the model (`Qed.Refinement.fire`, the one the
procedures are proved to refine), so an accepted model is one on which its
scenarios come true.

- SC.Name: the name is an identifier, and no two scenarios share it.
- SC.Class: the class is one a scenario can run.
- SC.Checking: every requirement it checks is one of the model.
- SC.Given: what is given makes an object the rules of the class hold of.
- SC.Step: each event is one of the machine, with a value for each parameter.
- SC.Expect: what is expected can be said of an object of the class.
- SC.Holds: the scenario comes true.

The last rule is checked only of a scenario the others find nothing in: what
it would say of any other one is not the fault to repair.
-/
import Qed.Gate.Units
import Qed.Interpret

namespace Qed.Scenarios
open Qed Qed.IR Qed.Expressions
open Qed.Refinement (Obj Env World Val Outcome evalE isTrue fire inRange lookup)
open Qed.Interpret (firstCase transitionsOf)
open Qed.Diagnostics (ModelRule)

/-! ## The object and its world -/

def classOf (m : Model) (s : Scenario) : Option Class :=
  m.classes.toList.find? (·.id == s.«class»)

def isList (a : Attribute) : Bool := a.multiplicity.upper != some 1

/-- A plain value: what it is, read without an object. -/
def valueOf (e : Expr) : Option Val := evalE { state := "", get := fun _ => none } none [] e

/-- The value an attribute starts with: the one given, else its initial one; a
list starts empty. -/
def startValue (s : Scenario) (a : Attribute) : Option Val :=
  match s.«given».toList.find? (·.target == a.id) with
  | some g => valueOf g.value
  | none => match a.initial with
    | some e => valueOf e
    | none => if isList a then some (.list []) else none

/-- The object the scenario starts with. -/
def start (c : Class) (s : Scenario) : Obj where
  state := (c.statemachine.map (·.initial)).getD ""
  get id := (c.attrs.toList.find? (·.id == id)).bind (startValue s)

/-- The ranges, the lengths and the rules of the class hold of an object. -/
def rulesHold (c : Class) (o : Obj) : Bool :=
  (c.attrs.toList.all fun a => match o.get a.id with
    | some (.list xs) =>
      decide ((xs.length : Int) ≤ a.multiplicity.upper.getD 0)
      && xs.all fun x => inRange a.range (some x)
    | v => v.isSome && inRange a.range v)
  && c.invariants.toList.all fun i => isTrue (evalE o none [] i.expr)

/-- What lies outside the class: the operations of the model, by their cases. -/
def world (m : Model) (c : Class) : World where
  call op args := (m.operations.toList.find? (·.id == op)).bind fun o =>
    firstCase ((o.params.toList.zip args).map fun (p, a) => (p.name, a)) o.cases.toList
  room l o := match o.get l, c.attrs.toList.find? (·.id == l) with
    | some (.list xs), some a => decide ((xs.length : Int) < a.multiplicity.upper.getD 0)
    | _, _ => false
  rules := rulesHold c

def argsOf (st : ScenarioStep) : Env :=
  st.args.toList.filterMap fun a => (valueOf a.value).map (a.name, ·)

/-- What the step does to the object. -/
def after (m : Model) (c : Class) (o : Obj) (st : ScenarioStep) : Outcome × Obj :=
  fire (world m c) (transitionsOf c st.event) o (argsOf st)

/-! ## A scenario that comes true -/

/-- The step does what it says: it is refused (by a condition, or because the
state takes no such event), or it is accepted, and the state and the condition
it names are then so. A value out of its range or a broken rule is neither. -/
def StepTrue (m : Model) (c : Class) (o : Obj) (st : ScenarioStep) : Prop :=
  (st.refused = true →
    (after m c o st).1 = .refused ∨ (after m c o st).1 = .notAllowed)
  ∧ (st.refused = false →
    (after m c o st).1 = .ok
    ∧ (st.states.toList = [] ∨ (after m c o st).2.state ∈ st.states.toList)
    ∧ st.holds.all (fun e => isTrue (evalE (after m c o st).2 none [] e)) = true)

instance (m : Model) (c : Class) (o : Obj) (st : ScenarioStep) : Decidable (StepTrue m c o st) := by
  unfold StepTrue; infer_instance

/-- Every step does what it says, each on what the one before it left. -/
def StepsTrue (m : Model) (c : Class) : Obj → List ScenarioStep → Prop
  | _, [] => True
  | o, st :: rest => StepTrue m c o st ∧ StepsTrue m c (after m c o st).2 rest

def decideSteps (m : Model) (c : Class) : ∀ (o : Obj) (sts : List ScenarioStep),
    Decidable (StepsTrue m c o sts)
  | _, [] => .isTrue trivial
  | o, st :: rest =>
    match (inferInstance : Decidable (StepTrue m c o st)) with
    | .isFalse h => .isFalse fun hs => h hs.1
    | .isTrue h => match decideSteps m c (after m c o st).2 rest with
      | .isTrue hr => .isTrue ⟨h, hr⟩
      | .isFalse hr => .isFalse fun hs => hr hs.2

instance (m : Model) (c : Class) (o : Obj) (sts : List ScenarioStep) :
    Decidable (StepsTrue m c o sts) := decideSteps m c o sts

/-- The scenario comes true: from the object it starts with, every step does
what it says. -/
def ComesTrue (m : Model) (s : Scenario) : Prop :=
  ∃ c, classOf m s = some c ∧ StepsTrue m c (start c s) s.steps.toList

instance (m : Model) (s : Scenario) : Decidable (ComesTrue m s) :=
  match h : classOf m s with
  | none => .isFalse fun ⟨c, hc, _⟩ => by rw [h] at hc; cases hc
  | some c =>
    if hs : StepsTrue m c (start c s) s.steps.toList then .isTrue ⟨c, h, hs⟩
    else .isFalse fun ⟨c', hc, hs'⟩ => by
      rw [h] at hc; cases hc; exact hs hs'

/-! ## What a scenario can run -/

/-- The semantics covers the expression: `evalE` gives some expressions a
fixed value because fixed-size targets refuse them, and a scenario must not
come true by one of those. -/
def covered : Expr → Bool
  | .BoolLit _ | .IntLit _ | .EnumLit _ | .AttrRef _ | .ParamRef _ | .Before _ => true
  | .Count _ | .Sum _ | .Extreme _ _ _ | .EndOf _ _ => true
  | .Repeat _ s st u _ => covered s && covered st && covered u
  | .Accumulate _ _ b | .Exists _ _ b | .ForAll _ _ b => covered b
  | .Unary _ x | .Formula x | .Convert x _ _ => covered x
  | .Binary .Div _ _ | .Binary .Pow _ _ => false
  | .Binary _ l r => covered l && covered r
  | .Choice c a b => covered c && covered a && covered b
  | _ => false

/-- The attribute holds what a scenario can say: a whole number, a truth value
or a value of an enumeration, or a list of these with a most. -/
def simple (a : Attribute) : Bool :=
  a.kind == .Value
  && (match a.type with
      | .PrimTypeRef .Int | .PrimTypeRef .Bool | .EnumTypeRef _ => true
      | _ => false)
  && (if isList a then a.multiplicity.upper.isSome else a.multiplicity.lower == 1)

/-- The operation has cases, and the semantics covers them. -/
def answered (m : Model) (op : Id) : Bool :=
  (m.operations.toList.find? (·.id == op)).any fun o =>
    !o.cases.isEmpty
    && o.cases.toList.all fun k => k.condition.all covered && k.result.all covered

def transitionCovered (t : Transition) : Bool :=
  t.guard.all covered && t.afterwards.all covered
  && t.effect.toList.all (covered ·.value)
  && t.updates.toList.all (fun u => u.value.all covered)
  && t.calls.toList.all (fun c => c.args.toList.all covered)

def classFault (m : Model) (s : Scenario) : Option String :=
  match classOf m s with
  | none => some s!"\"{s.«class»}\" is not a class of the model"
  | some c => match c.statemachine with
    | none => some s!"{c.name} has no state machine, so nothing happens to it"
    | some sm =>
      if c.abstract || c.superclass.isSome then
        some s!"{c.name} is abstract or a kind of another class"
      else match c.attrs.toList.find? (!simple ·) with
      | some a => some s!"the {words a.name} of {c.name} is not a whole number, a truth value, a value of an enumeration or a list of these with a most"
      | none => match sm.transitions.toList.find? (!transitionCovered ·) with
      | some t => some s!"the transition on \"{words t.event.name}\" reads something a scenario does not hold"
      | none => match (sm.transitions.toList.flatMap (·.calls.toList)).find? (!answered m ·.operation) with
      | some k => some s!"a transition calls \"{k.operation}\", whose cases the model does not say"
      | none => (c.invariants.toList.find? fun i => !covered i.expr || !i.params.isEmpty).map fun i =>
        s!"the rule \"{words i.name}\" of {c.name} reads something a scenario does not hold"

/-! ## What is given, done and expected -/

/-- A plain value of the type and within the range. -/
def valueOk (Γ : Ctx) (t : TypeRef) (r : Option Range) (e : Expr) : Bool :=
  infer Γ e == some t && (valueOf e).isSome && inRange r (valueOf e)

def givenFault (m : Model) (s : Scenario) : Option String :=
  (classOf m s).bind fun c =>
    let Γ := classCtx m c []
    let wrong := s.«given».toList.find? fun g =>
      !(c.attrs.toList.any fun a => a.id == g.target && !isList a && valueOk Γ a.type a.range g.value)
    match wrong with
    | some g => match c.attrs.toList.find? (·.id == g.target) with
      | none => some s!"\"{g.target}\" is not an attribute of {c.name}"
      | some a =>
        if isList a then some s!"the {words a.name} is a list, which starts empty"
        else some s!"the value given to the {words a.name} is not of its type or is outside its range"
    | none =>
      match s.«given».toList.find? fun g => (s.«given».toList.filter (·.target == g.target)).length != 1 with
      | some g => some s!"\"{g.target}\" is given two values"
      | none => match c.attrs.toList.find? fun a => (startValue s a).isNone with
      | some a => some s!"the {words a.name} has no value: it has no initial one, and none is given"
      | none =>
        if rulesHold c (start c s) then none
        else match c.invariants.toList.find? fun i => !isTrue (evalE (start c s) none [] i.expr) with
          | some i => some s!"the rule \"{words i.name}\" does not hold of the {c.name} it starts with"
          | none => some s!"a value the {c.name} starts with is outside its range"

def stepFault (m : Model) (c : Class) (st : ScenarioStep) : Option String :=
  match (transitionsOf c st.event).head? with
  | none => some s!"no transition of {c.name} is on \"{words st.event}\""
  | some t =>
    let ps := t.event.params.toList
    if st.args.toList.map (·.name) != ps.map (·.name) then
      some s!"\"{words st.event}\" does not have one value for each of its parameters"
    else ((st.args.toList.zip ps).find? fun (a, p) =>
        !valueOk (classCtx m c []) p.type p.range a.value).map fun (a, _) =>
      s!"the value of the {words a.name} of \"{words st.event}\" is not of its type or is outside its range"

def stepsFault (m : Model) (s : Scenario) : Option String :=
  (classOf m s).bind fun c => s.steps.toList.findSome? (stepFault m c)

def expectFault (m : Model) (c : Class) (st : ScenarioStep) : Option String :=
  let states := (c.statemachine.map fun sm => sm.states.toList.map (·.id)).getD []
  let Γ := classCtx m c []
  if st.refused && (!st.states.isEmpty || st.holds.isSome) then
    some s!"\"{words st.event}\" is refused, so nothing changes: no state or condition can be expected of it"
  else if !(st.states.toList.all (states.contains ·)) then
    some s!"what \"{words st.event}\" leads to is not a state of {c.name}"
  else if !(st.holds.all fun e => infer Γ e == some boolT && UnitGate.isOk (UnitGate.unitOf Γ e)) then
    some s!"what must hold after \"{words st.event}\" is not a true/false condition on {c.name}"
  else if !(st.holds.all covered) then
    some s!"what must hold after \"{words st.event}\" reads something a scenario does not hold"
  else none

def expectsFault (m : Model) (s : Scenario) : Option String :=
  (classOf m s).bind fun c => s.steps.toList.findSome? (expectFault m c)

/-! ## The story of the step that does not come true -/

def lastSegment (id : Id) : String := ((id.splitOn ".").getLast?).getD id

def told : Val → String
  | .int n => toString n
  | .bool b => toString b
  | .lit l => lastSegment l
  | .text s => s!"\"{s}\""
  | .list xs => s!"a list of {xs.length}"

/-- The object in words: its state and its values. -/
def described (c : Class) (o : Obj) : String :=
  let values := c.attrs.toList.filterMap fun a => (o.get a.id).map fun v =>
    s!"the {words a.name} {told v}"
  ", ".intercalate (s!"the state {lastSegment o.state}" :: values)

def stepStory (m : Model) (c : Class) (o : Obj) (st : ScenarioStep) : String :=
  let (out, n) := after m c o st
  match out with
  | .ok =>
    if st.refused then s!"is accepted, not refused; it leaves {described c n}"
    else if !(st.states.isEmpty || st.states.contains n.state) then
      s!"leads to {lastSegment n.state}, not to {", ".intercalate (st.states.toList.map lastSegment)}"
    else s!"leaves {described c n}, of which the condition is not true"
  | .refused => s!"is refused: no condition of its transitions holds with {described c o}"
  | .notAllowed => s!"is refused: nothing happens on it in the state {lastSegment o.state}"
  | .outOfRange => "gives a value outside its range"
  | .ruleBroken => s!"would break a rule or a range of {c.name}, with {described c o}"

/-- The first step that does not do what it says, with its place. -/
def story (m : Model) (c : Class) : Nat → Obj → List ScenarioStep → String
  | _, _, [] => "every step does what it says"
  | n, o, st :: rest =>
    if StepTrue m c o st then story m c (n + 1) (after m c o st).2 rest
    else s!"step {n}, \"{words st.event}\", {stepStory m c o st}"

/-! ## The rules -/

def NameOk (m : Model) (s : Scenario) : Prop :=
  s.theNameOfAScenarioIsAnIdentifier ∧ (m.scenarios.toList.map (·.id)).count s.id = 1

instance (m : Model) (s : Scenario) : Decidable (NameOk m s) := by unfold NameOk; infer_instance

def CheckingOk (m : Model) (s : Scenario) : Prop :=
  ∀ r ∈ s.checking.toList, r ∈ m.requirements.toList.map (·.id)

instance (m : Model) (s : Scenario) : Decidable (CheckingOk m s) := by
  unfold CheckingOk; infer_instance

def Spec (m : Model) : Prop :=
  (∀ s ∈ m.scenarios.toList, NameOk m s)
  ∧ (∀ s ∈ m.scenarios.toList, classFault m s = none)
  ∧ (∀ s ∈ m.scenarios.toList, CheckingOk m s)
  ∧ (∀ s ∈ m.scenarios.toList, givenFault m s = none)
  ∧ (∀ s ∈ m.scenarios.toList, stepsFault m s = none)
  ∧ (∀ s ∈ m.scenarios.toList, expectsFault m s = none)
  ∧ (∀ s ∈ m.scenarios.toList, ComesTrue m s)

def nameCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  require (NameOk m s) (err s.id ModelRule.SCName
    s!"the name \"{words s.name}\" is not one of its own, of lowercase words"
    "name each scenario with words such as \"a pump that runs dry\"")

def checkingCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  require (CheckingOk m s) (err s.id ModelRule.SCChecking
    s!"the scenario \"{words s.name}\" checks a requirement the model does not have"
    "name a requirement of the model, or write it")

def classCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  match classFault m s with
  | none => none
  | some why => some (err s.id ModelRule.SCClass
      s!"the scenario \"{words s.name}\" cannot be run: {why}"
      "write scenarios for a class with a state machine, whose attributes are whole numbers, truth values or values of enumerations")

def givenCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  match givenFault m s with
  | none => none
  | some why => some (err s.id ModelRule.SCGiven
      s!"the scenario \"{words s.name}\" cannot start: {why}"
      "give each attribute without an initial value one that its range and the rules allow")

def stepCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  match stepsFault m s with
  | none => none
  | some why => some (err s.id ModelRule.SCStep
      s!"in the scenario \"{words s.name}\", {why}"
      "write an event of the state machine, with a value for each parameter")

def expectCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  match expectsFault m s with
  | none => none
  | some why => some (err s.id ModelRule.SCExpect
      s!"in the scenario \"{words s.name}\", {why}"
      "expect a state of the machine, a condition on the attributes, or that the step is refused")

/-- Nothing else is wrong with the scenario, so it can be run. -/
def Ready (m : Model) (s : Scenario) : Prop :=
  classFault m s = none ∧ givenFault m s = none ∧ stepsFault m s = none ∧ expectsFault m s = none

instance (m : Model) (s : Scenario) : Decidable (Ready m s) := by unfold Ready; infer_instance

def holdsCheck (m : Model) (s : Scenario) : Option Diagnostic :=
  require (Ready m s → ComesTrue m s) (err s.id ModelRule.SCHolds
    s!"the scenario \"{words s.name}\" does not come true: {((classOf m s).map fun c => story m c 1 (start c s) s.steps.toList).getD ""}"
    "correct the scenario if it asks for the wrong thing, or the state machine if it does the wrong thing")

def check (m : Model) : List Diagnostic :=
  report m.scenarios.toList (nameCheck m) ++ report m.scenarios.toList (classCheck m)
  ++ report m.scenarios.toList (checkingCheck m) ++ report m.scenarios.toList (givenCheck m)
  ++ report m.scenarios.toList (stepCheck m) ++ report m.scenarios.toList (expectCheck m)
  ++ report m.scenarios.toList (holdsCheck m)

/-- A model the gate finds nothing in is one on which every scenario comes
true. -/
theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h6 := append_eq_nil_left h
  have h5 := append_eq_nil_left h6
  have h4 := append_eq_nil_left h5
  have h3 := append_eq_nil_left h4
  have h2 := append_eq_nil_left h3
  have hclass : ∀ s ∈ m.scenarios.toList, classFault m s = none := fun s hs => by
    have := report_sound (append_eq_nil_right h2) s hs
    unfold classCheck at this; split at this
    · assumption
    · cases this
  have hgiven : ∀ s ∈ m.scenarios.toList, givenFault m s = none := fun s hs => by
    have := report_sound (append_eq_nil_right h4) s hs
    unfold givenCheck at this; split at this
    · assumption
    · cases this
  have hstep : ∀ s ∈ m.scenarios.toList, stepsFault m s = none := fun s hs => by
    have := report_sound (append_eq_nil_right h5) s hs
    unfold stepCheck at this; split at this
    · assumption
    · cases this
  have hexpect : ∀ s ∈ m.scenarios.toList, expectsFault m s = none := fun s hs => by
    have := report_sound (append_eq_nil_right h6) s hs
    unfold expectCheck at this; split at this
    · assumption
    · cases this
  exact ⟨fun s hs => require_sound (report_sound (append_eq_nil_left h2) s hs), hclass,
    fun s hs => require_sound (report_sound (append_eq_nil_right h3) s hs), hgiven, hstep, hexpect,
    fun s hs => require_sound (report_sound (append_eq_nil_right h) s hs)
      ⟨hclass s hs, hgiven s hs, hstep s hs, hexpect s hs⟩⟩

end Qed.Scenarios
