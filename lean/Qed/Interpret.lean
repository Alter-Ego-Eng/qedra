/-
The interpreters' ports, run back to back with their semantics (step 56e).

The simulator (`qed_sim::Sim::fire`) and the procedure interpreter
(`qed_sim::Sim::perform`) stay hand-written. Their calls are recorded as
the contract model writes them (`model/self/interpreters.tuml`, a
`Firing`: the object before, the arguments, what the operations called
gave), and this module runs the same calls as `Qed.Refinement.fire` and
`Qed.Refinement.perform` state them. `qed-check --interpret` prints what
Lean gives; the Rust test `crates/sim/tests/lean.rs` compares it with the
ports on every model of the repository.

What lies outside the semantics is given here as the port is given it:
- the operations the model does not define give what the call records
  (`answers`; one missing refuses, as a test that gives no result), and
  library operations give their first case that holds;
- a list has room while it holds fewer items than its capacity;
- the ranges and capacities are the bounds the record gives each value
  (the bounded view's, which the view gate checks against the model), and
  the rules are the class's own, evaluated by `evalE`.
-/
import Qed.Refinement
import QedSelf.Interpreters

namespace Qed.Interpret
open Qed Qed.IR Qed.Refinement QedJson
open Qed.Procedure (Procedure)

/-- The literals of an enumeration, by its id. -/
def literals (m : Model) (e : Id) : List EnumLiteral :=
  ((m.enums.find? (·.id == e)).map (·.literals.toList)).getD []

/-- A value as the contract writes it (a whole number, a truth value as 1
or 0, a literal's position), read by its type. -/
def toVal (m : Model) (t : TypeRef) (n : Int) : Option Val :=
  match t with
  | .PrimTypeRef .Bool => some (.bool (n != 0))
  | .EnumTypeRef e => if n < 0 then none else ((literals m e)[n.toNat]?).map fun l => .lit l.id
  | _ => some (.int n)

/-- A value as the contract writes it. -/
def ofVal (m : Model) (t : TypeRef) : Val → Int
  | .int n => n
  | .bool b => if b then 1 else 0
  | .lit id => match t with
    | .EnumTypeRef e => (((literals m e).findIdx? (·.id == id)).map Int.ofNat).getD (-1)
    | _ => -1
  | .text _ => -1
  | .list xs => xs.length

/-- The type of an attribute of the class. -/
def attrType (c : Class) (a : Id) : TypeRef :=
  ((c.attrs.find? (·.id == a)).map (·.type)).getD (.PrimTypeRef .Int)

def slotVal (m : Model) (c : Class) (s : Interpreters.Slot) : Option Val :=
  let t := attrType c s.attribute
  if s.capacity.isSome then (s.items.toList.mapM (toVal m t)).map Val.list
  else toVal m t s.value

/-- The object a snapshot records. -/
def obj (m : Model) (c : Class) (snap : Interpreters.Snapshot) : Obj where
  state := snap.state
  get a := (snap.values.find? (·.attribute == a)).bind (slotVal m c)

/-- An object as a snapshot, with the attributes and bounds of `like`. -/
def snapshot (m : Model) (c : Class) (like : Interpreters.Snapshot) (o : Obj) :
    Interpreters.Snapshot where
  state := o.state
  values := like.values.map fun s =>
    let t := attrType c s.attribute
    match o.get s.attribute with
    | some (.list xs) => { s with value := xs.length, items := (xs.map (ofVal m t)).toArray }
    | some v => { s with value := ofVal m t v, items := #[] }
    | none => s

def within (s : Interpreters.Slot) (n : Int) : Bool :=
  s.least.all (· ≤ n) && s.most.all (n ≤ ·)

/-- The ranges, capacities and rules of the class hold of an object. -/
def rulesHold (c : Class) (bounds : Interpreters.Snapshot) (o : Obj) : Bool :=
  (bounds.values.all fun s =>
    match o.get s.attribute with
    | some (.int n) => within s n
    | some (.list xs) =>
      decide ((xs.length : Int) ≤ s.capacity.getD 0) && xs.all fun
        | .int n => within s n
        | _ => true
    | _ => true)
  && c.invariants.all fun i => isTrue (evalE o none [] i.expr)

/-- A library operation: its first case that holds, on its arguments. -/
def firstCase (env : Env) : List Case → Option (Option Val)
  | [] => some none
  | k :: rest =>
    let none' : Obj := { state := "", get := fun _ => none }
    let holds := match k.condition with
      | none => some true
      | some g => (evalE none' none env g).map (· == .bool true)
    match holds with
    | none => none
    | some false => firstCase env rest
    | some true => match k.result with
      | none => some none
      | some r => (evalE none' none env r).map some

/-- What an operation the model does not define gives: the answer
recorded, within its result's range. -/
def answer (m : Model) (op : Operation) (v : Int) : Option Val :=
  match op.result.type with
  | .PrimTypeRef .Bool => some (.bool (v != 0))
  | .EnumTypeRef e => toVal m (.EnumTypeRef e) v
  | _ => if op.result.range.all fun r => decide (r.min ≤ v ∧ v ≤ r.max) then some (.int v) else none

/-- The world of one call, as the port is given it. -/
def world (m : Model) (c : Class) (f : Interpreters.Firing) : World where
  call op args :=
    match m.operations.find? (·.id == op) with
    | none => none
    | some o =>
      if o.cases.isEmpty then
        match (f.answers.find? (·.operation == op)).bind (·.value) with
        | none => if o.refuses then some none else none
        | some v => (answer m o v).map some
      else firstCase ((o.params.toList.zip args).map fun (p, a) => (p.name, a)) o.cases.toList
  room l before :=
    match before.get l, (f.start.values.find? (·.attribute == l)).bind (·.capacity) with
    | some (.list xs), some cap => decide ((xs.length : Int) < cap)
    | _, _ => false
  rules := rulesHold c f.start

/-- The transitions on an event, in the machine's order. -/
def transitionsOf (c : Class) (event : String) : List Transition :=
  ((c.statemachine.map (·.transitions.toList)).getD []).filter (·.event.name == event)

/-- The arguments, read by the types of the event's parameters. -/
def envOf (m : Model) (ts : List Transition) (args : Array Interpreters.Argument) : Env :=
  let params := (ts.head?.map (·.event.params.toList)).getD []
  args.toList.filterMap fun a =>
    (params.find? (·.name == a.name)).bind fun p => (toVal m p.type a.value).map (a.name, ·)

def outcomeOf : Outcome → Interpreters.Outcome
  | .ok => .Ok
  | .outOfRange => .OutOfRange
  | .notAllowed => .NotAllowed
  | .refused => .Refused
  | .ruleBroken => .RuleBroken

/-- The call as the model's semantics runs it (`Qed.Refinement.fire`). -/
def fired (m : Model) (c : Class) (f : Interpreters.Firing) : Interpreters.Firing :=
  let ts := transitionsOf c f.event
  let o := obj m c f.start
  let env := envOf m ts f.arguments
  let (out, n) := fire (world m c f) ts o env
  let taken := if out == .outOfRange || out == .notAllowed then none
    else (ts.find? fun t => t.source == o.state && guardHolds o env t.guard).map (·.id)
  { f with outcome := outcomeOf out, finish := snapshot m c f.start n, transition := taken }

/-- The call as the procedure's semantics runs it (`Qed.Refinement.perform`). -/
def performed (m : Model) (c : Class) (p : Procedure) (f : Interpreters.Firing) :
    Interpreters.Firing :=
  let o := obj m c f.start
  let env := envOf m (transitionsOf c f.event) f.arguments
  let (out, n) := perform (world m c f) p o env
  let taken := if out == .outOfRange || out == .notAllowed then none
    else (p.branches.toList.find? fun b => b.source == o.state && condHolds o env b).map
      (·.transition)
  { f with outcome := outcomeOf out, finish := snapshot m c f.start n, transition := taken }

/-- Every call, as `fire` runs it and as `perform` runs it with the
procedure of its event (`null` when none is given). -/
def interpret (m : Model) (procedures : Array Procedure) (fs : Array Interpreters.Firing) : Json :=
  .arr <| fs.map fun f =>
    match m.classes.find? (·.id == f.«class») with
    | none => .null
    | some c => .obj #[
        ("fire", toJson (fired m c f)),
        ("perform", match procedures.find? (·.event == f.event) with
          | some p => toJson (performed m c p f)
          | none => .null)]

end Qed.Interpret
