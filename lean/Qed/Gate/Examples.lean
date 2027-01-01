/-
Examples (step 65k): what an operation gives for some values, and which texts
are of a kind. The gate runs them by the semantics of values (the one the
procedures are proved to refine) and by the meaning of a pattern (`Matches`),
so an accepted model is one on which its examples come true.

- EX.Of: they are of one operation that reads no object, or of one kind of
  text, and no others are of the same one.
- EX.Checking: every requirement they check is one of the model.
- EX.Value: a value for each parameter, each one the parameter takes, and a
  result the operation may give.
- EX.Holds: the examples come true, of an operation the gate can run.
- EX.Run (a warning): the gate can run the operation.
-/
import Qed.Gate.Scenarios
import Qed.Gate.Ranges
import Qed.Gate.Formats.Matching

namespace Qed.Examples
open Qed Qed.IR Qed.Expressions
open Qed.Types (TextFormat)
open Qed.Refinement (Env Val inRange)
open Qed.Interpret (firstCase)
open Qed.Scenarios (valueOf told)
open Qed.Diagnostics (ModelRule)

def opOf (m : Model) (x : ExampleSet) : Option Operation :=
  x.operation.bind fun o => m.operations.toList.find? (·.id == o)

def formatOf (m : Model) (x : ExampleSet) : Option TextFormat :=
  x.format.bind (FormatGate.findFormat m)

/-- What the examples are of, in words. -/
def subject (m : Model) (x : ExampleSet) : String :=
  match opOf m x, formatOf m x with
  | some o, _ => s!"\"{words o.name}\""
  | _, some f => f.name
  | _, _ => x.id

/-! ## What they are of -/

def OfOk (m : Model) (x : ExampleSet) : Prop :=
  x.examplesAreOfOneThing
  ∧ (x.operation.isSome || x.format.isSome) = true
  ∧ (m.examples.toList.map (·.id)).count x.id = 1
  ∧ (m.examples.toList.map fun y => (y.operation, y.format)).count (x.operation, x.format) = 1
  ∧ (x.operation.isSome = true → (opOf m x).any (·.context.isNone) = true)
  ∧ (x.format.isSome = true → (formatOf m x).isSome = true)

instance (m : Model) (x : ExampleSet) : Decidable (OfOk m x) := by unfold OfOk; infer_instance

def CheckingOk (m : Model) (x : ExampleSet) : Prop :=
  ∀ r ∈ x.checking.toList, r ∈ m.requirements.toList.map (·.id)

instance (m : Model) (x : ExampleSet) : Decidable (CheckingOk m x) := by
  unfold CheckingOk; infer_instance

/-! ## Texts of a kind -/

/-- The text is of the kind: as long as its texts are, and written as they
are, by the meaning of the pattern. -/
def IsOf (f : TextFormat) (t : String) : Prop :=
  (∀ k, f.minimumLength = some k → k ≤ t.length)
  ∧ (∀ k, f.length = some k → (t.length : Int) ≤ k)
  ∧ (∀ p, f.pattern = some p → FormatGate.Matches p t.toList)

def isOf (f : TextFormat) (t : String) : Bool :=
  f.minimumLength.all (fun k => decide (k ≤ (t.length : Int)))
  && f.length.all (fun k => decide ((t.length : Int) ≤ k))
  && f.pattern.all (fun p => FormatGate.isOne p t.toList)

theorem isOf_iff {f : TextFormat} {t : String} : isOf f t = true ↔ IsOf f t := by
  simp only [isOf, IsOf, Bool.and_eq_true, Option.all_eq_true, decide_eq_true_eq,
    FormatGate.isOne_iff, and_assoc]

instance (f : TextFormat) (t : String) : Decidable (IsOf f t) := decidable_of_iff _ isOf_iff

/-! ## Values -/

/-- A text within the lengths of its parameter, and of its kind. -/
def textOk (m : Model) (p : Parameter) : Option Val → Bool
  | some (.text t) =>
    p.minimumLength.all (fun k => decide (k ≤ (t.length : Int)))
    && p.length.all (fun k => decide ((t.length : Int) ≤ k))
    && (p.format.bind (FormatGate.findFormat m)).all (isOf · t)
  | _ => true

/-- A plain value the parameter takes, or the result may be. -/
def itemOk (m : Model) (p : Parameter) (e : Expr) : Bool :=
  Scenarios.valueOk (Ranges.literalCtx m) p.type p.range e && textOk m p (valueOf e)

/-- One value, or for a list no fewer and no more than it takes. -/
def argOk (m : Model) (p : Parameter) (a : ExampleValue) : Bool :=
  a.items.toList.all (itemOk m p)
  && match p.capacity with
    | none => a.items.size == 1
    | some c => decide ((a.items.size : Int) ≤ c) && decide (p.fewest.getD 0 ≤ a.items.size)

def lineFault (m : Model) (o : Operation) (e : Example) : Option String :=
  let ps := o.params.toList
  if (o.result :: ps).any (·.type == .PrimTypeRef .Decimal) then
    some "the operation has a decimal with no fixed number of decimals, which examples do not say yet"
  else if e.text.isSome then some "an example of an operation is not a text"
  else if e.args.toList.map (·.name) != ps.map (·.name) then
    some "an example does not give one value to each parameter, in their order"
  else match (e.args.toList.zip ps).find? fun (a, p) => !argOk m p a with
  | some (a, _) =>
    some s!"a value of the {words a.name} is not of its type, or is outside its range or its length"
  | none => match e.refused, e.answer with
    | true, some _ => some "an example refuses and gives a value"
    | true, none =>
      if o.refuses then none else some "the operation never refuses, and an example says it does"
    | false, none => some "an example says neither what it gives nor that it refuses"
    | false, some v =>
      if o.result.capacity.isNone && itemOk m o.result v then none
      else some "what an example gives is not of the type of the result, or is outside its range or its length"

def textFault (e : Example) : Option String :=
  if e.text.isSome && e.args.isEmpty && e.answer.isNone then none
  else some "an example of a kind of text is a text, and nothing else"

def valueFault (m : Model) (x : ExampleSet) : Option String :=
  match opOf m x with
  | some o => x.examples.toList.findSome? (lineFault m o)
  | none => x.examples.toList.findSome? textFault

/-! ## Running them -/

/-- The semantics of values covers the expression with the parameters alone:
`evalE` reads the items of a list from an object, which an operation that
reads none does not have, and gives some expressions a fixed value because
fixed-size targets refuse them. No example must come true, or fail, by one of
those. -/
def covered : Expr → Bool
  | .BoolLit _ | .IntLit _ | .StringLit _ | .EnumLit _ | .ParamRef _ => true
  | .Repeat _ s st u _ => covered s && covered st && covered u
  | .Unary _ x | .Formula x | .Convert x _ _ => covered x
  | .Binary .Div _ _ | .Binary .Pow _ _ => false
  | .Binary _ l r => covered l && covered r
  | .Choice c a b => covered c && covered a && covered b
  | _ => false

/-- The model says the cases of the operation, and the semantics covers them. -/
def answered (o : Operation) : Bool :=
  !o.cases.isEmpty
  && o.cases.toList.all fun k => k.kind.isNone && k.condition.all covered && k.result.all covered

/-- The gate can run the examples; those of a kind of text it always can. -/
def Runs (m : Model) (x : ExampleSet) : Prop := (opOf m x).all answered = true

instance (m : Model) (x : ExampleSet) : Decidable (Runs m x) := by unfold Runs; infer_instance

def argsOf (o : Operation) (e : Example) : Env :=
  (e.args.toList.zip o.params.toList).filterMap fun (a, p) =>
    let v := if p.capacity.isSome then (a.items.toList.mapM valueOf).map Val.list
      else a.items.toList.head?.bind valueOf
    v.map (p.name, ·)

/-- What the cases of the operation give: a value, or a refusal. -/
def given (o : Operation) (e : Example) : Option (Option Val) := firstCase (argsOf o e) o.cases.toList

/-- The operation gives what the example says. -/
def gives (o : Operation) (e : Example) : Bool :=
  match given o e with
  | some (some v) => !e.refused && (e.answer.bind valueOf).any (Val.same v ·)
  | some none => e.refused
  | none => false

def LineTrue (m : Model) (x : ExampleSet) (e : Example) : Prop :=
  match opOf m x with
  | some o => gives o e = true
  | none => ∀ f, formatOf m x = some f → ∀ t, e.text = some t → (e.refused = false ↔ IsOf f t)

instance (m : Model) (x : ExampleSet) (e : Example) : Decidable (LineTrue m x e) := by
  unfold LineTrue
  cases opOf m x with
  | some o => exact inferInstanceAs (Decidable (gives o e = true))
  | none =>
    cases formatOf m x with
    | none => exact .isTrue fun _ h => by cases h
    | some f =>
      cases e.text with
      | none => exact .isTrue fun _ _ _ h => by cases h
      | some t =>
        exact if h : e.refused = false ↔ IsOf f t then
          .isTrue fun _ hf _ ht => by cases hf; cases ht; exact h
        else .isFalse fun H => h (H f rfl t rfl)

/-- Every example comes true. -/
def ComesTrue (m : Model) (x : ExampleSet) : Prop := ∀ e ∈ x.examples.toList, LineTrue m x e

instance (m : Model) (x : ExampleSet) : Decidable (ComesTrue m x) := by
  unfold ComesTrue; infer_instance

/-- What happens instead, for a line that does not come true. -/
def lineStory (m : Model) (x : ExampleSet) (e : Example) : String :=
  match opOf m x with
  | none =>
    let t := e.text.getD ""
    if e.refused then s!"\"{t}\" is one" else s!"\"{t}\" is not one"
  | some o =>
    let args := (argsOf o e).map fun (n, v) => s!"{told v} as the {words n}"
    let head := if args.isEmpty then "it" else s!"with {" and ".intercalate args}, it"
    let said := if e.refused then "does not refuse" else match e.answer.bind valueOf with
      | some v => s!"not {told v}"
      | none => "not what is said"
    match given o e with
    | some (some v) => s!"{head} gives {told v}, {if e.refused then "and " else ""}{said}"
    | some none => s!"{head} refuses"
    | none => s!"{head} gives nothing"

def story (m : Model) (x : ExampleSet) : String :=
  match x.examples.toList.find? fun e => decide (¬ LineTrue m x e) with
  | some e => lineStory m x e
  | none => "every example comes true"

/-! ## The rules -/

def Spec (m : Model) : Prop :=
  (∀ x ∈ m.examples.toList, OfOk m x)
  ∧ (∀ x ∈ m.examples.toList, CheckingOk m x)
  ∧ (∀ x ∈ m.examples.toList, valueFault m x = none)
  ∧ (∀ x ∈ m.examples.toList, Runs m x → ComesTrue m x)

def ofCheck (m : Model) (x : ExampleSet) : Option Diagnostic :=
  require (OfOk m x) (err x.id ModelRule.EXOf
    s!"the examples of {subject m x} are not of one operation that reads no object, or of one kind of text, or others are of the same one"
    "write all the examples of one operation or kind together; of an operation of a class, write a scenario")

def checkingCheck (m : Model) (x : ExampleSet) : Option Diagnostic :=
  require (CheckingOk m x) (err x.id ModelRule.EXChecking
    s!"the examples of {subject m x} check a requirement the model does not have"
    "name a requirement of the model, or write it")

def valueCheck (m : Model) (x : ExampleSet) : Option Diagnostic :=
  match valueFault m x with
  | none => none
  | some why => some (err x.id ModelRule.EXValue s!"in the examples of {subject m x}, {why}"
      "give each parameter a value it takes, and say what the operation then gives, or that it refuses")

def holdsCheck (m : Model) (x : ExampleSet) : Option Diagnostic :=
  require (valueFault m x = none → Runs m x → ComesTrue m x) (err x.id ModelRule.EXHolds
    s!"an example of {subject m x} does not come true: {story m x}"
    "correct the example if it asks for the wrong thing, or the operation or the kind of text if it does the wrong thing")

def check (m : Model) : List Diagnostic :=
  report m.examples.toList (ofCheck m) ++ report m.examples.toList (checkingCheck m)
  ++ report m.examples.toList (valueCheck m) ++ report m.examples.toList (holdsCheck m)

/-- A model the gate finds nothing in is one on which every example it can run
comes true. -/
theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h3 := append_eq_nil_left h
  have h2 := append_eq_nil_left h3
  have hvalue : ∀ x ∈ m.examples.toList, valueFault m x = none := fun x hx => by
    have := report_sound (append_eq_nil_right h3) x hx
    unfold valueCheck at this; split at this
    · assumption
    · cases this
  exact ⟨fun x hx => require_sound (report_sound (append_eq_nil_left h2) x hx),
    fun x hx => require_sound (report_sound (append_eq_nil_right h2) x hx), hvalue,
    fun x hx => require_sound (report_sound (append_eq_nil_right h) x hx) (hvalue x hx)⟩

/-- Said of examples the gate cannot run: they are not checked, and no one
should think they are. -/
def unrun (m : Model) (x : ExampleSet) : Option Diagnostic :=
  require (Runs m x) (warn x.id ModelRule.EXRun
    s!"the gate does not run the examples of {subject m x}: the model does not say all it does, or in a way the gate cannot evaluate"
    "nothing to correct: they say what whoever provides the operation must give; write its cases in the model for the gate to run them")

def advice (m : Model) : List Diagnostic := report m.examples.toList (unrun m)

theorem advice_sound (m : Model) (h : advice m = []) : ∀ x ∈ m.examples.toList, Runs m x :=
  fun x hx => require_sound (report_sound h x hx)

end Qed.Examples
