/-
The procedure gate (step 21e): the procedures qed makes from a model
(`model/transformations/procedures.tuml`, run by `qed-transform`) are
exactly the procedures this file makes from the same bounded view and
model.

`ofView` is the transformation written a third time, independently of the
one in qed and of the Rust oracle, in the language the gate's proofs are
written in: what each event of a bounded class does, as branches tried in
order, the states where it is refused, and its arguments. `check` compares,
and reports the first difference of each procedure with the element at
fault; `sound` states that no diagnostic means equality.

The procedures compared are those before the target's rewrites (step 21d):
rewrites are validated by `qed-sim`, back to back with the model.
-/
import QedSelf.Procedure
import Qed.Procedures.Same
import QedSelf.Bounded
import Qed.Report
import Qed.Model

namespace Qed.Procedures
open Qed.Diagnostics (ProcedureRule)
open Qed Qed.IR
open Qed.Procedure (Value Branch Procedure Machine Procedures Argument Bounds Write Update
  Invocation Operator)

/-! ## Values: one constructor per kind of expression -/

def unary : UnaryOp → Operator
  | .Not => .Not
  | .Neg => .Neg

def binary : BinaryOp → Operator
  | .Add => .Add
  | .Sub => .Sub
  | .Mul => .Mul
  | .Eq => .Eq
  | .Ne => .Ne
  | .Lt => .Lt
  | .Le => .Le
  | .Gt => .Gt
  | .Ge => .Ge
  | .And => .And
  | .Or => .Or
  -- Times never reach a procedure (fixed-size targets refuse them); as
  -- `qed_cartridge_api::procedure` does, they order as numbers.
  | .Earlier => .Lt
  | .Later => .Gt
  -- Never used: `lower` reads quotients and powers first.
  | .Div | .Pow => .Mul

/-- An expression of the model as a value of procedures. -/
def lower : Expr → Value
  | .BoolLit b => .Truth b
  | .IntLit n => .Constant n
  | .DecimalLit d => .Fraction d
  | .StringLit s => .Text s
  | .EnumLit l => .Literal l
  | .AttrRef a => .Field a
  | .ParamRef p => .Name p
  | .Unary op x => .Unary (unary op) (lower x)
  -- Never reached: formulas are expanded before the gate reads the model,
  -- and what needs decimals is refused by fixed-size targets
  -- (`qed_model::formulas`).
  | .Binary .Div _ _ | .Binary .Pow _ _ => .Truth false
  | .Formula e => lower e
  | .Apply _ _ _ => .Truth false
  | .Binary op l r => .Binary (binary op) (lower l) (lower r)
  | .Count l => .Count l
  | .Sum l => .Total l
  | .Extreme l w k => .Pick l (w == .Largest) k
  | .EndOf l w => .Item l (w == .Last)
  | .Length t => .Length (lower t)
  | .Convert e _ f => .Binary (binary .Mul) (lower e) (.Constant f)
  | .Contains t p => .Contains (lower t) (lower p)
  | .Exists v l b => .Exists v l (lower b)
  | .ForAll v l b => .ForAll v l (lower b)
  | .Before a => .Earlier a
  | .Choice c a b => .Choice (lower c) (lower a) (lower b)
  -- Expanded before the gate reads the model (`Qed.Derived.expand`).
  | .DerivedRef d => .Name d
  -- Never reached: fixed-size objects hold no other objects.
  | .Member _ a => .Name a
  -- Never reached either: fixed-size targets refuse optional values.
  | .Presence _ _ => .Truth false
  -- Never reached either: fixed-size targets refuse class hierarchies.
  | .KindTest _ _ => .Truth false
  | .ElementsOf _ _ _ _ _ => .Truth false
  -- Never reached either: only operations over objects read parts.
  | .Parts _ _ _ _ => .Truth false
  | .Reachable _ _ _ _ _ => .Truth false
  -- Never reached either: pairs are over lists of objects.
  | .Distinct _ _ _ _ _ => .Truth false
  -- Never reached either: fixed-size targets refuse `are distinct`.
  | .AllDistinct _ => .Truth false
  -- Never reached either: fixed-size targets refuse powers (step 28c).
  | .PowerOfTwo _ => .Truth false
  -- Never reached either: fixed-size targets refuse associations.
  | .Linked _ | .LinkedFrom _ _ => .Truth false
  | .LinkedCount _ => .Constant 0
  | .LinkedEach _ _ _ _ => .Truth false
  | .LinkedSum _ _ _ => .Constant 0
  -- Never reached either: fixed-size targets refuse text tests.
  | .TextTest _ _ => .Truth false
  -- Expanded before the gate reads the model, like derived values.
  | .Invoke o _ => .Name o
  -- Never reached either: fixed-size targets refuse values computed in
  -- rounds (`Refused: a value computed in rounds`).
  | .Repeat v s st u n => .Repeat v (lower s) (lower st) (lower u) n none none none
  | .Accumulate v l b => .Accumulate v l (lower b) none none
  -- Never reached either: fixed-size targets refuse texts made from texts
  -- (step 35e).
  | .Concat _ _ | .Slice _ _ _ | .Lowercase _ | .Spell _ _ _ _ => .Truth false
  -- Never reached either: fixed-size targets refuse the next element, the
  -- words of a text and `is one of` (step 28c).
  | .Consecutive _ _ _ _ | .EachWord _ _ _ _ | .OneOf _ _ _ => .Truth false

/-- Whether an expression names the parameter. -/
def names (p : String) : Expr → Bool
  | .ParamRef q => q == p
  | .Unary _ x | .Length x | .PowerOfTwo x | .Convert x _ _ | .Exists _ _ x | .ForAll _ _ x
  | .Accumulate _ _ x => names p x
  | .Binary _ l r | .Contains l r => names p l || names p r
  | .Choice c a b | .Repeat _ c a b _ => names p c || names p a || names p b
  | _ => false

/-! ## Branches, procedures, machines -/

def branch (t : Transition) : Branch where
  transition := t.id
  source := t.source
  target := t.target
  guarded := t.guard.isSome
  condition := t.guard.map lower
  writes := t.effect.map fun a => { «attribute» := a.target, value := lower a.value }
  updates := t.updates.map fun u => { list := u.target, value := u.value.map lower }
  calls := t.calls.map fun c =>
    { «attribute» := c.target, operation := c.operation, arguments := c.args.map lower,
      refuse := c.refuse }
  afterwards := t.afterwards.map lower
  stores := #[]

/-- Every expression a transition holds. -/
def exprs (t : Transition) : List Expr :=
  t.guard.toList ++ (t.effect.toList.map (·.value)) ++ (t.updates.toList.filterMap (·.value))
    ++ (t.calls.toList.flatMap (·.args.toList)) ++ t.afterwards.toList

/-- The transitions of the model with these ids, in this order. -/
def moves (m : Model) (ids : Array Id) : List Transition :=
  let all := m.classes.toList.flatMap fun c =>
    (c.statemachine.map (·.transitions.toList)).getD []
  ids.toList.filterMap fun id => all.find? (·.id == id)

/-- The parameter is read when it has a range, which is checked, or when a
condition or an effect of one of the transitions names it. -/
def argument (ts : List Transition) (p : Parameter) : Argument where
  name := p.name
  read := p.range.isSome || ts.any fun t => (exprs t).any (names p.name)
  range := p.range.map fun r => { min := r.min, max := r.max }

/-- Sources of guarded transitions with no unguarded rival from the same
state: there, when no condition holds, the event is refused. Each once, in
the order of the transitions. -/
def refused (ts : List Transition) : List Id :=
  (ts.filter fun t => t.guard.isSome &&
      !(ts.any fun o => o.source == t.source && o.guard.isNone)).map (·.source)
    |>.eraseDups

def procedure (m : Model) (e : Qed.Bounded.Event) : Procedure :=
  let ts := moves m e.transitions
  { event := e.name
    arguments := ((ts.head?.map (·.event.params.toList)).getD []).map (argument ts) |>.toArray
    branches := (ts.map branch).toArray
    refused := (refused ts).toArray
    callsRefuse := ts.any fun t => t.calls.any (·.refuse) }

def machine (m : Model) (c : Qed.Bounded.BoundedClass) (id : Id) : Machine where
  «class» := c.«class»
  machine := id
  procedures := c.events.map (procedure m)

/-- The rules of a bounded class as values, lowered like its transitions'
conditions. -/
def rules (m : Model) (c : Qed.Bounded.BoundedClass) : List Qed.Procedure.Rule :=
  match m.classes.find? (·.id == c.«class») with
  | some k => k.invariants.toList.map fun i =>
      { «class» := c.«class», rule := i.id, name := i.name, value := lower i.expr }
  | none => []

/-- The transformation: the procedures of a model for a target, from its
bounded view. -/
def ofView (v : Qed.Bounded.View) (m : Model) : Procedures where
  model := v.model
  target := v.target
  machines := (v.classes.toList.filterMap fun c => c.machine.map (machine m c)).toArray
  rules := (v.classes.toList.flatMap (rules m)).toArray
  computations := (m.operations.toList.filter (·.cases.size > 0)).toArray.map fun o =>
    { operation := o.id,
      cases := o.cases.map fun c =>
        { condition := c.condition.map lower, result := c.result.map lower } }
  selections := (m.queries.toList.filterMap fun q =>
    match q.context, q.list, q.follows with
    | some c, some l, none =>
        some { query := q.id, «class» := c, list := l, element := q.element.getD "",
               condition := q.condition.map lower, positions := #[] }
    | _, _, _ => none).toArray

/-! ## The gate -/

def Spec (v : Qed.Bounded.View) (m : Model) (p : Procedures) : Prop :=
  p = ofView v m

/-- The first difference between a procedure and the one the model gives. -/
def differs (got want : Procedure) : Option (String × String) :=
  if got.event != want.event then some ("the event", s!"{got.event} instead of {want.event}")
  else if got.arguments != want.arguments then some ("the arguments", "")
  else if got.refused != want.refused then
    some ("the refused states", s!"{got.refused.toList} instead of {want.refused.toList}")
  else if got.callsRefuse != want.callsRefuse then some ("whether a call refuses", "")
  else if got.branches.size != want.branches.size then
    some ("the branches", s!"{got.branches.size} instead of {want.branches.size}")
  else match (got.branches.toList.zip want.branches.toList).find? (fun (g, w) => g != w) with
    | some (g, w) => some (s!"the branch of {w.transition}",
        if g.transition != w.transition then s!"{g.transition} instead" else "its content")
    | none => none

def machineDiagnostics (got want : Machine) : List Diagnostic :=
  if got.«class» != want.«class» || got.machine != want.machine then
    [err got.«class» ProcedureRule.PRefines s!"the procedures of {got.«class»} are not those of {want.«class»}"
      "regenerate the procedures from the model"]
  else if got.procedures.size != want.procedures.size then
    [err want.machine ProcedureRule.PRefines
      s!"{got.procedures.size} procedures instead of {want.procedures.size}, one per event"
      "regenerate the procedures from the model"]
  else (got.procedures.toList.zip want.procedures.toList).filterMap fun (g, w) =>
    (differs g w).map fun (what, detail) =>
      err s!"{want.machine}.{w.event}" ProcedureRule.PRefines
        s!"the procedure of {w.event} disagrees with the model on {what}{if detail.isEmpty then "" else s!": {detail}"}"
        "the transformation from the bounded view to procedures disagrees with the model"

/-- The differences found, or one diagnostic for the whole when only the
header differs: never nothing. -/
def orWhole (model : String) (found : List Diagnostic) : List Diagnostic :=
  if found.isEmpty then
    [err model ProcedureRule.PRefines "the procedures differ from the model's"
      "regenerate the procedures from the model"]
  else found

theorem orWhole_ne_nil (model : String) (found : List Diagnostic) : orWhole model found ≠ [] := by
  unfold orWhole
  split
  · exact List.cons_ne_nil _ _
  · rename_i hne
    intro h
    rw [h] at hne
    exact hne rfl

/-- Every difference between the procedures and those the model gives. -/
def differences (v : Qed.Bounded.View) (p want : Procedures) : List Diagnostic :=
  if p.machines.size != want.machines.size then
    [err v.model ProcedureRule.PRefines
      s!"{p.machines.size} machines instead of {want.machines.size}"
      "regenerate the procedures from the model"]
  else ((p.machines.toList.zip want.machines.toList).flatMap fun (g, w) =>
    machineDiagnostics g w) ++
  if p.rules.size != want.rules.size then
    [err v.model ProcedureRule.PRefines
      s!"{p.rules.size} rules instead of {want.rules.size}"
      "regenerate the procedures from the model"]
  else ((p.rules.toList.zip want.rules.toList).filterMap fun (g, w) =>
    if g == w then none
    else some (err w.rule ProcedureRule.PRefines
      s!"the rule {w.name} disagrees with the model"
      "the transformation from the bounded view to procedures disagrees with the model")) ++
  if p.selections.size != want.selections.size then
    [err v.model ProcedureRule.PRefines
      s!"{p.selections.size} queries instead of {want.selections.size}"
      "regenerate the procedures from the model"]
  else ((p.selections.toList.zip want.selections.toList).filterMap fun (g, w) =>
    if g == w then none
    else some (err w.query ProcedureRule.PRefines
      s!"the query {w.query} disagrees with the model"
      "the transformation from the bounded view to procedures disagrees with the model")) ++
  if p.computations.size != want.computations.size then
    [err v.model ProcedureRule.PRefines
      s!"{p.computations.size} operations defined by cases instead of {want.computations.size}"
      "regenerate the procedures from the model"]
  else (p.computations.toList.zip want.computations.toList).filterMap fun (g, w) =>
    if g == w then none
    else some (err w.operation ProcedureRule.PRefines
      s!"the body of the operation {w.operation} disagrees with the model"
      "the transformation from the bounded view to procedures disagrees with the model")

def check (v : Qed.Bounded.View) (m : Model) (p : Procedures) : List Diagnostic :=
  if sameProcedures p (ofView v m) then [] else orWhole v.model (differences v p (ofView v m))

theorem sound (v : Qed.Bounded.View) (m : Model) (p : Procedures) (h : check v m p = []) :
    Spec v m p := by
  unfold check at h
  unfold Spec
  by_cases he : sameProcedures p (ofView v m) = true
  · exact sameProcedures_eq _ _ he
  · simp only [he, Bool.false_eq_true, ↓reduceIte] at h
    exact absurd h (orWhole_ne_nil _ _)

end Qed.Procedures
