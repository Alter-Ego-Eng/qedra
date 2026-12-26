/-
Instances (step 38a): the objects a model writes, checked against its
classes and associations (catalogue entries I.*).

- I.Name: no two instances have the same name, nor the id of a class, an
  enumeration or an association.
- I.Class: an instance is of a class of the model that is not abstract.
- I.Slot: each attribute and end is written at most once, and is one of the
  class (or its superclasses) or a far end of one of its associations.
- I.Type, I.Range, I.Object: each value written has the type of its
  attribute or end, lies within its range, length or capacity, and names
  instances that exist.
- I.Required: an attribute that is single, not optional and without an
  initial value is written.
- I.Multiplicity: the instances linked at each end, written at either end,
  are as many as the end allows.
- I.Rule: every rule of the class holds for the instance, evaluated by
  `eval` with the values written and the initial ones; a rule `eval` cannot
  evaluate is a warning (I.Unevaluated), never a pass.

The meaning of a rule on instances is `eval`: two-valued, with links read
from both ends. It evaluates the expressions of rules over values, lists
and the ends of associations, decimals exactly (never rounded); formulas
that divide, values computed in rounds, calls of operations and a few others
have no value here yet.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Ranges.Eval

namespace Qed.InstanceGate
open Qed Qed.IR Qed.Expressions
open Qed.Instances (Datum Instance Slot)
open Qed.Diagnostics (ModelRule)

/-! ## Values -/

inductive Val where
  | int (n : Int)
  /-- A decimal that is not a whole number, in its shortest form (`num`), so
  that equal numbers are equal values. -/
  | dec (d : Ranges.Dec)
  | bool (b : Bool)
  | text (s : String)
  | lit (id : Id)
  | obj (name : String)
  | list (xs : List Val)
  /-- An optional value not given, or an end with no object. -/
  | absent
  deriving Repr, BEq, Inhabited

/-- `n` parts of 10 to the power `k` in its shortest form: an integer when it
is whole. -/
def shortest (n : Int) : Nat → Val
  | 0 => .int n
  | k + 1 => if n % 10 = 0 then shortest (n / 10) k else .dec ⟨n, k + 1⟩

/-- A number as a value. -/
def num (d : Ranges.Dec) : Val := shortest d.n d.k

/-- A value as a number, if it is one. -/
def number : Val → Option Ranges.Dec
  | .int n => some (.ofInt n)
  | .dec d => some d
  | _ => none

/-- A value written; a decimal exactly. -/
partial def ofDatum : Datum → Option Val
  | .IntDatum n => some (.int n)
  | .DecimalDatum v => (Ranges.parseDecimal v).map num
  | .TextDatum s => some (.text s)
  | .BoolDatum b => some (.bool b)
  | .LiteralDatum l => some (.lit l)
  | .ObjectDatum o => some (.obj o)
  | .ListDatum items => (items.toArray.toList.mapM ofDatum).map .list

/-! ## The model's classes, as instances read them -/

def classOf (m : Model) (id : Id) : Option Class := m.classes.find? (·.id == id)

/-- The class and its superclasses, nearest first (at most as many as the
classes, so a circle the gate reports elsewhere ends). -/
def lineage (m : Model) (id : Id) : List Class :=
  let rec go : Nat → Id → List Class
    | 0, _ => []
    | n + 1, c => match classOf m c with
      | none => []
      | some k => k :: (match k.superclass with
        | some s => go n s
        | none => [])
  go m.classes.size id

def lineageIds (m : Model) (id : Id) : List Id := (lineage m id).map (·.id)

/-- Whether an instance of `c` is one of `target`. -/
def conforms (m : Model) (c target : Id) : Bool := (lineageIds m c).contains target

def attrsOf (m : Model) (id : Id) : List Attribute :=
  (lineage m id).reverse.flatMap (·.attrs.toList)

def rulesOf (m : Model) (id : Id) : List Invariant :=
  (lineage m id).reverse.flatMap (·.invariants.toList)

/-- The far ends of the associations an instance of `id` takes part in, each
with its association's other end (the one the instance is at). -/
def endsOf (m : Model) (id : Id) : List (AssociationEnd × AssociationEnd) :=
  m.associations.toList.flatMap fun a => match a.ends.toList with
    | [e0, e1] =>
      (if conforms m id e0.participant then [(e1, e0)] else [])
      ++ (if conforms m id e1.participant then [(e0, e1)] else [])
    | _ => []

def instanceOf (m : Model) (n : String) : Option Instance := m.instances.find? (·.name == n)

/-- The objects a datum names. -/
partial def objects : Datum → List String
  | .ObjectDatum o => [o]
  | .ListDatum items => items.toArray.toList.flatMap objects
  | _ => []

/-- The other end of an association end. -/
def opposite (m : Model) (e : Id) : Option AssociationEnd :=
  m.associations.toList.findSome? fun a => match a.ends.toList with
    | [e0, e1] => if e0.id == e then some e1 else if e1.id == e then some e0 else none
    | _ => none

/-- The objects linked to `n` at the far end `e`, written at either end, in
the order written, each once. -/
def linked (m : Model) (n : String) (e : Id) : List String :=
  let own := match instanceOf m n with
    | some i => (i.slots.toList.filter fun (s : Slot) => s.feature == e).flatMap
        fun (s : Slot) => objects s.value
    | none => []
  let back := match opposite m e with
    | some o => (m.instances.toList.filter fun (j : Instance) =>
        j.slots.toList.any fun (s : Slot) => s.feature == o.id && (objects s.value).contains n).map
        fun (j : Instance) => j.name
    | none => []
  (own ++ back).eraseDups

/-! ## Evaluation -/

/-- The value of attribute `a` of instance `n`: as written, else its initial
value, else nothing for an optional attribute and the empty list for a list. -/
def attrValue (m : Model) (n : String) (a : Id) : Option Val :=
  match instanceOf m n with
  | none => none
  | some i => match i.slots.toList.find? (·.feature == a) with
    | some s => ofDatum s.value
    | none => match (attrsOf m i.«class»).find? (·.id == a) with
      | none => none
      | some attr => match attr.initial with
        | some (.IntLit k) => some (.int k)
        | some (.DecimalLit d) => (Ranges.parseDecimal d).map num
        | some (.BoolLit b) => some (.bool b)
        | some (.StringLit s) => some (.text s)
        | some (.EnumLit l) => some (.lit l)
        | some _ => none
        | none => if attr.multiplicity.upper == some 1 then some .absent else some (.list [])

/-- The end `e` of `n` as a value: the object or nothing for an end of at most
one, the list of objects otherwise. -/
def endValue (m : Model) (n : String) (e : Id) : Option Val :=
  let os := linked m n e
  match m.associations.toList.findSome? (fun a => a.ends.toList.find? (·.id == e)) with
  | some end_ => if end_.multiplicity.upper == some 1 then
      some (match os with | [] => .absent | o :: _ => .obj o)
    else some (.list (os.map .obj))
  | none => none

abbrev Env := List (String × Val)

def lookup (env : Env) (v : String) : Option Val := (env.find? (·.1 == v)).map (·.2)

/-- Two values, neither absent, or a truth of any two. -/
def present2 : BinaryOp → Val → Val → Option Val
  | .Add, .int a, .int b => some (.int (a + b))
  | .Sub, .int a, .int b => some (.int (a - b))
  | .Mul, .int a, .int b => some (.int (a * b))
  | .Eq, a, b => some (.bool (a == b))
  | .Ne, a, b => some (.bool (a != b))
  | .Lt, .int a, .int b => some (.bool (decide (a < b)))
  | .Le, .int a, .int b => some (.bool (decide (a ≤ b)))
  | .Gt, .int a, .int b => some (.bool (decide (a > b)))
  | .Ge, .int a, .int b => some (.bool (decide (a ≥ b)))
  | .And, .bool a, .bool b => some (.bool (a && b))
  | .Or, .bool a, .bool b => some (.bool (a || b))
  | op, a, b => match number a, number b with
    | some x, some y => match op with
      | .Add => some (num (x.add y))
      | .Sub => some (num (x.add y.neg))
      | .Mul => some (num (x.mul y))
      | .Lt => some (.bool (x.lt y))
      | .Le => some (.bool (x.le y))
      | .Gt => some (.bool (y.lt x))
      | .Ge => some (.bool (y.le x))
      | _ => none
    | _, _ => none

def compares : BinaryOp → Bool
  | .Eq | .Ne | .Lt | .Le | .Gt | .Ge | .Earlier | .Later => true
  | _ => false

/-- An operation on two values. A comparison holds only of values that are
there: with one that is absent it does not hold, `is not equal to` included,
as in the generated services and qed's own rules (docs/guide/language.md,
"Optional values"). -/
def op2 (op : BinaryOp) (a b : Val) : Option Val :=
  if compares op && (a == .absent || b == .absent) then some (.bool false)
  else present2 op a b

/-- The sum of numbers, 0 of none. -/
def total (vs : List Val) : Option Val :=
  vs.foldlM (init := .int 0) fun a b => op2 .Add a b

def ints : List Val → Option (List Int) :=
  List.mapM fun v => match v with | .int n => some n | _ => none

def asList : Option Val → Option (List Val)
  | some (.list xs) => some xs
  | _ => none

def asBool : Option Val → Option Bool
  | some (.bool b) => some b
  | _ => none

/-- Whether `p` holds for every element (`all`) or some element, the body
evaluated with the element bound to `v`; none when one has no value. -/
def quantify {α} (all : Bool) (xs : List α) (body : α → Option Bool) : Option Bool :=
  (xs.mapM body).map fun bs => if all then bs.all id else bs.any id

/-- Each element with each of those after it. -/
def pairs {α} : List α → List (α × α)
  | [] => []
  | x :: rest => rest.map (x, ·) ++ pairs rest

/-- The value of an expression for the instance `self`. -/
partial def eval (m : Model) (self : String) (env : Env) : Expr → Option Val
  | .BoolLit b => some (.bool b)
  | .IntLit n => some (.int n)
  | .StringLit s => some (.text s)
  | .DecimalLit d => (Ranges.parseDecimal d).map num
  | .EnumLit l => some (.lit l)
  | .AttrRef a => attrValue m self a
  | .ParamRef p => lookup env p
  | .Member o a => match eval m self env o with
    | some (.obj n) => attrValue m n a
    | some .absent => some .absent
    | _ => none
  | .Unary .Not x => match eval m self env x with
    | some (.bool b) => some (.bool !b)
    | _ => none
  | .Unary .Neg x => match eval m self env x with
    | some (.int n) => some (.int (-n))
    | some (.dec d) => some (.dec d.neg)
    | _ => none
  | .Binary op l r => match eval m self env l, eval m self env r with
    | some a, some b => op2 op a b
    | _, _ => none
  | .Count l => (asList (attrValue m self l)).map fun xs => .int xs.length
  | .Sum l => (asList (attrValue m self l)).bind total
  | .Extreme l w k => ((asList (attrValue m self l)).bind ints).map fun ns =>
    match ns with
    | [] => .int k
    | n :: rest => .int (rest.foldl (if w == .Largest then max else min) n)
  | .EndOf l w => (asList (attrValue m self l)).bind fun xs =>
    if w == .Last then xs.getLast? else xs.head?
  | .Length t => match eval m self env t with
    | some (.text s) => some (.int s.length)
    | _ => none
  | .Convert e _ f => match eval m self env e with
    | some (.int n) => some (.int (n * f))
    | _ => none
  | .Contains t p => match eval m self env t, eval m self env p with
    | some (.text s), some (.text q) => some (.bool ((s.splitOn q).length > 1))
    | _, _ => none
  | .Concat a b => match eval m self env a, eval m self env b with
    | some (.text s), some (.text t) => some (.text (s ++ t))
    | _, _ => none
  | .Lowercase t => match eval m self env t with
    | some (.text s) => some (.text (s.map Char.toLower))
    | _ => none
  | .Choice c a b => match eval m self env c with
    | some (.bool true) => eval m self env a
    | some (.bool false) => eval m self env b
    | _ => none
  | .Presence v p => match eval m self env v with
    | some .absent => some (.bool !p)
    | some _ => some (.bool p)
    | none => none
  | .Exists v l b => (asList (attrValue m self l)).bind fun xs =>
    (quantify false xs fun x => asBool (eval m self ((v, x) :: env) b)).map .bool
  | .ForAll v l b => (asList (attrValue m self l)).bind fun xs =>
    (quantify true xs fun x => asBool (eval m self ((v, x) :: env) b)).map .bool
  | .Accumulate v l x => (asList (attrValue m self l)).bind fun xs =>
    (xs.mapM fun e => eval m self ((v, e) :: env) x).bind total
  | .ElementsOf all v o l b => match eval m self env o with
    | some (.obj n) => (asList (attrValue m n l)).bind fun xs =>
      (quantify all xs fun x => asBool (eval m self ((v, x) :: env) b)).map .bool
    | _ => none
  | .Linked e => endValue m self e
  | .LinkedFrom o e => match eval m self env o with
    | some (.obj n) => endValue m n e
    | some .absent => some .absent
    | _ => none
  | .LinkedCount e => some (.int (linked m self e).length)
  | .LinkedEach all v e b =>
    (quantify all ((linked m self e).map .obj) fun x => asBool (eval m self ((v, x) :: env) b)).map .bool
  | .LinkedSum v e x =>
    (((linked m self e).map Val.obj).mapM fun o => eval m self ((v, o) :: env) x).bind total
  | .KindTest v k => match eval m self env v with
    | some (.obj n) => some (.bool ((instanceOf m n).any fun i => conforms m i.«class» k))
    | some .absent => some (.bool false)
    | _ => none
  | .TextTest t sh => match eval m self env t with
    | some (.text s) => some (.bool (Ranges.textShape sh s))
    | _ => none
  | .Distinct v w l f s => (asList (attrValue m self l)).bind fun xs =>
    -- Those that meet the filter, then each with those after it.
    ((xs.mapM fun x => (asBool (eval m self ((v, x) :: env) f)).map (x, ·)).bind fun ys =>
      quantify true (pairs ((ys.filter (·.2)).map (·.1))) fun (x, y) =>
        (asBool (eval m self ((w, y) :: (v, x) :: env) s)).map (!·)).map .bool
  | _ => none

/-! ## Obligations -/

/-- What the gate checks of the instances, one obligation at a time. -/
inductive Task where
  | name (i : Instance)
  | cls (i : Instance)
  | slots (i : Instance)
  | slot (i : Instance) (s : Slot)
  | required (i : Instance) (a : Attribute)
  | ends (i : Instance) (far near : AssociationEnd)
  | rule (i : Instance) (r : Invariant)

def tasks (m : Model) : List Task :=
  m.instances.toList.flatMap fun i =>
    [.name i, .cls i, .slots i] ++ i.slots.toList.map (.slot i)
    ++ (attrsOf m i.«class»).map (.required i)
    ++ (endsOf m i.«class»).map (fun p => .ends i p.1 p.2)
    ++ (rulesOf m i.«class»).map (.rule i)

def modelIds (m : Model) : List Id :=
  classIds m ++ enumIds m ++ m.associations.toList.map (·.id)

def nameOk (m : Model) (i : Instance) : Bool :=
  (m.instances.toList.filter (·.name == i.name)).length == 1 && !(modelIds m).contains i.name

def classOk (m : Model) (i : Instance) : Bool :=
  match classOf m i.«class» with
  | some c => !c.abstract
  | none => false

def featureIds (m : Model) (i : Instance) : List Id :=
  (attrsOf m i.«class»).map (·.id) ++ (endsOf m i.«class»).map (·.1.id)

def slotsOk (m : Model) (i : Instance) : Bool :=
  let fs := i.slots.toList.map (·.feature)
  fs.eraseDups.length == fs.length && fs.all (featureIds m i).contains

def items : Datum → List Datum
  | .ListDatum xs => xs.toArray.toList
  | d => [d]

def isList : Datum → Bool
  | .ListDatum _ => true
  | _ => false

/-- A single value of a type: its kind, and for an enumeration one of its values. -/
def typed (m : Model) : TypeRef → Datum → Bool
  | .PrimTypeRef .Int, .IntDatum _ => true
  | .PrimTypeRef .Decimal, .DecimalDatum _ => true
  | .PrimTypeRef .Decimal, .IntDatum _ => true
  | .PrimTypeRef .String, .TextDatum _ => true
  | .PrimTypeRef .Id, .TextDatum _ => true
  | .PrimTypeRef .Bool, .BoolDatum _ => true
  | .EnumTypeRef e, .LiteralDatum l =>
    match m.enums.find? (·.id == e) with
    | some en => en.literals.any (·.id == l)
    | none => false
  | .ClassTypeRef c, .ObjectDatum o =>
    match instanceOf m o with
    | some j => conforms m j.«class» c
    | none => true -- I.Object reports it
  | _, _ => false

def inRange (a : Attribute) : Datum → Bool
  | .IntDatum n => match a.range with
    | some r => r.holds (.ofInt n)
    | none => true
  | .DecimalDatum v => match a.range with
    | some r => (Ranges.parseDecimal v).any r.holds
    | none => true
  | .TextDatum s => match a.length with
    | some k => decide ((s.length : Int) ≤ k)
    | none => true
  | _ => true

def within (mu : Multiplicity) (n : Nat) : Bool :=
  decide (mu.lower ≤ (n : Int)) && match mu.upper with
    | some u => decide ((n : Int) ≤ u)
    | none => true

/-- What is wrong with a value written, if anything: the rule and the reason. -/
def slotProblem (m : Model) (i : Instance) (s : Slot) : Option (ModelRule × String) :=
  let what := words (lastSegment s.feature)
  let missing := (objects s.value).filter fun o => (instanceOf m o).isNone
  match (attrsOf m i.«class»).find? (·.id == s.feature) with
  | some a =>
    let many := a.multiplicity.upper != some 1
    if many != isList s.value then
      some (.IType, s!"the {what} of {i.name} is {if many then "a list" else "one value"}: write {if many then "its values separated by commas" else "one value"}")
    else if !(items s.value).all (typed m a.type) then
      some (.IType, s!"a value of the {what} of {i.name} is not of its type")
    else if !(items s.value).all (inRange a) then
      some (.IRange, s!"a value of the {what} of {i.name} is outside its range or length")
    else if !within a.multiplicity (items s.value).length && many then
      some (.IRange, s!"the {what} of {i.name} holds {(items s.value).length} values, more than it can")
    else match missing with
      | o :: _ => some (.IObject, s!"the {what} of {i.name} names {o}, which is not an instance of the model")
      | [] => none
  | none => match (endsOf m i.«class»).find? (·.1.id == s.feature) with
    | some (far, _) =>
      if !(items s.value).all (fun d => match d with | .ObjectDatum _ => true | _ => false) then
        some (.IType, s!"the {what} of {i.name} are instances, written by their names")
      else match missing with
        | o :: _ => some (.IObject, s!"the {what} of {i.name} names {o}, which is not an instance of the model")
        | [] =>
          if (objects s.value).all fun o => match instanceOf m o with
              | some j => conforms m j.«class» far.participant
              | none => true then none
          else some (.IType, s!"the {what} of {i.name} are each a {far.participant}")
    | none => none -- I.Slot reports it

def requiredOk (i : Instance) (a : Attribute) : Bool :=
  a.multiplicity.lower == 0 || a.multiplicity.upper != some 1 || a.initial.isSome
    || i.slots.any (·.feature == a.id)

def endsOk (m : Model) (i : Instance) (far : AssociationEnd) : Bool :=
  within far.multiplicity (linked m i.name far.id).length

/-- Whether an obligation holds. -/
def Good (m : Model) : Task → Prop
  | .name i => nameOk m i = true
  | .cls i => classOk m i = true
  | .slots i => slotsOk m i = true
  | .slot i s => slotProblem m i s = none
  | .required i a => requiredOk i a = true
  | .ends i far _ => endsOk m i far = true
  | .rule i r => eval m i.name [] r.expr = some (.bool true)

/-! ## Specification and checks -/

/-- Every obligation of every instance holds: in particular every rule of
its class evaluates to true for it. -/
def Spec (m : Model) : Prop := ∀ t ∈ tasks m, Good m t

def taskCheck (m : Model) : Task → Option Diagnostic
  | .name i => require (nameOk m i = true) (err i.name ModelRule.IName
      s!"{i.name} names two instances, or a class, an enumeration or an association of the model"
      "give each instance a name of its own")
  | .cls i => require (classOk m i = true) (err i.name ModelRule.IClass
      s!"{i.name} is a {i.«class»}, which is not a class of the model or is abstract"
      "make it an instance of a class of the model that is not abstract")
  | .slots i => require (slotsOk m i = true) (err i.name ModelRule.ISlot
      s!"{i.name} writes an attribute or end twice, or one its class does not have"
      "write each attribute and end of its class once")
  | .slot i s => match slotProblem m i s with
    | none => none
    | some (r, msg) => some (err s!"{i.name}.{lastSegment s.feature}" r msg
        "write a value of the attribute's type and range, or the names of instances of the model")
  | .required i a => require (requiredOk i a = true) (err i.name ModelRule.IRequired
      s!"{i.name} has no {words a.name}, which is neither optional nor has an initial value"
      s!"write \"- {words a.name}: …\"")
  | .ends i far near => require (endsOk m i far = true) (err i.name ModelRule.IMultiplicity
      s!"{i.name} is linked to {(linked m i.name far.id).length} {words far.name}, outside the multiplicity of the end {far.id}"
      s!"write the {words far.name} of {i.name}, or link it from the other end ({words near.name})")
  | .rule i r => match eval m i.name [] r.expr with
    | some (.bool true) => none
    | some (.bool false) => some (err i.name ModelRule.IRule
        s!"{i.name} breaks the rule \"{words r.name}\"{match r.description with
          | some d => s!": {d}"
          | none => ""}"
        "change the values of the instance, or of the instances it is linked to, so that the rule holds")
    | _ => some (warn i.name ModelRule.IUnevaluated
        s!"the rule \"{words r.name}\" cannot be evaluated on {i.name} yet"
        "the rule uses values the gate does not evaluate on instances (such as a value computed in rounds, or an operation)")

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  cases t with
  | name i =>
    show nameOk m i = true
    unfold taskCheck at h
    exact require_sound h
  | cls i =>
    show classOk m i = true
    unfold taskCheck at h
    exact require_sound h
  | slots i =>
    show slotsOk m i = true
    unfold taskCheck at h
    exact require_sound h
  | slot i s =>
    show slotProblem m i s = none
    cases hp : slotProblem m i s with
    | none => rfl
    | some p =>
      obtain ⟨r, msg⟩ := p
      simp [taskCheck, hp] at h
  | required i a =>
    show requiredOk i a = true
    unfold taskCheck at h
    exact require_sound h
  | ends i far near =>
    show endsOk m i far = true
    unfold taskCheck at h
    exact require_sound h
  | rule i r =>
    show eval m i.name [] r.expr = some (.bool true)
    cases hp : eval m i.name [] r.expr with
    | none => simp [taskCheck, hp] at h
    | some v =>
      cases v with
      | bool b => cases b with
        | true => rfl
        | false => simp [taskCheck, hp] at h
      | int _ => simp [taskCheck, hp] at h
      | dec _ => simp [taskCheck, hp] at h
      | text _ => simp [taskCheck, hp] at h
      | lit _ => simp [taskCheck, hp] at h
      | obj _ => simp [taskCheck, hp] at h
      | list _ => simp [taskCheck, hp] at h
      | absent => simp [taskCheck, hp] at h

theorem sound (m : Model) (h : check m = []) : Spec m :=
  fun t ht => taskCheck_sound m t (report_sound h t ht)

end Qed.InstanceGate
