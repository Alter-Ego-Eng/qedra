/-
The types and contexts of the expression rules (`Qed.Gate.Expressions`): the
attributes, parameters, associations and lists a context gives names to.
-/
import Qed.Report
import Qed.Model

namespace Qed.Expressions
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR

/-! ## Types and contexts -/

def boolT : TypeRef := .PrimTypeRef .Bool
def intT : TypeRef := .PrimTypeRef .Int
def decT : TypeRef := .PrimTypeRef .Decimal
def textT : TypeRef := .PrimTypeRef .String
def momentT : TypeRef := .PrimTypeRef .Moment
def dateT : TypeRef := .PrimTypeRef .Date

def Numeric (t : TypeRef) : Prop := t = intT ∨ t = decT

instance (t : TypeRef) : Decidable (Numeric t) := by unfold Numeric; infer_instance

/-- A time: a moment (an instant in UTC) or a date. Times compare only with
`is before`, `is after` and `is equal to`, and only with a time of the same
kind: no arithmetic, no order of numbers. -/
def Temporal (t : TypeRef) : Prop := t = momentT ∨ t = dateT

instance (t : TypeRef) : Decidable (Temporal t) := by unfold Temporal; infer_instance

/-- A text or an identifier: every target stores an identifier as a text,
so the two compare (step 28c: the element a span is traced to and the name
of a model). -/
def Texty (t : TypeRef) : Prop := t = .PrimTypeRef .String ∨ t = .PrimTypeRef .Id

instance (t : TypeRef) : Decidable (Texty t) := by unfold Texty; infer_instance

/-- Values that `is equal to` compares: of one type, both numbers or both
texts. -/
def Alike (a b : TypeRef) : Prop := a = b ∨ (Numeric a ∧ Numeric b) ∨ (Texty a ∧ Texty b)

instance (a b : TypeRef) : Decidable (Alike a b) := by unfold Alike; infer_instance

/-- integer with integer stays integer; anything with a decimal is decimal. -/
def numJoin (a b : TypeRef) : TypeRef := if a = intT ∧ b = intT then intT else decT

/-- What an expression can see: attributes, event parameters, enum literals. -/
structure Ctx where
  attrs : List Attribute
  params : List Parameter
  literals : List (Id × Id)
  /-- In a postcondition (`afterwards …`): `the X before the event` may be
  read. -/
  post : Bool := false
  /-- The attributes of each class, with its superclasses': what `the X of
  the Y` reads on an object of that class (navigation, step 28a). -/
  members : List (Id × List Attribute) := []
  /-- The model's operations: what a call left after expansion gives
  (step 35b). -/
  ops : List Operation := []
  /-- Each class with its superclass: the class whose kinds contain one
  another, which the parts of an object are of (step 35e). -/
  supers : List (Id × Id) := []
  /-- The class of the object a condition is about, when there is one. -/
  self : Option Id := none
  /-- For each class, the far ends it reaches through associations whose
  far end holds at most one object, with that end's class (step 28d). -/
  links : List (Id × List (Id × Id)) := []
  /-- For each class, the far ends it reaches whose far end holds a list,
  with that end's class (`the orders`, step 28d). -/
  lists : List (Id × List (Id × Id)) := []
  /-- What kind tests show where an expression is read: each object (an
  expression) with a kind it is of there (`the elevation is a
  ListedElevation and …`). The attributes of that kind can be read on it. -/
  known : List (Expr × Id) := []

/-- The type of an attribute's value as a condition reads it: a reference
(`reference to State`) reads as the identifier of the object it names. -/
def readType (x : Attribute) : TypeRef :=
  if x.kind = .Ref then .PrimTypeRef .Id else x.type

/-- An attribute of the object (`none`) or of an object of class `c`. -/
def Ctx.attrOf (Γ : Ctx) (c : Option Id) (a : Id) : Option Attribute :=
  match c with
  | none => Γ.attrs.find? (·.id == a)
  | some c => (Γ.members.find? (·.1 == c)).bind fun p => p.2.find? (·.id == a)

/-- The class of the objects an attribute holds, when it holds objects (a
reference holds an identifier). -/
def objectClass (x : Attribute) : Option Id :=
  if x.kind = .Value then
    match x.type with
    | .ClassTypeRef c => some c
    | _ => none
  else none

/-- The type of the values one part of `are distinct` collects (step 28c):
its path walks objects from this one, and ends at a list of values when it
has no key, or at objects whose single key attribute is read. -/
def Ctx.collectedType (Γ : Ctx) (p : Collected) : Option TypeRef :=
  go none p.path.toList
where
  go (c : Option Id) : List Id → Option TypeRef
    | [] =>
      match c, p.key with
      | some cls, some k => (Γ.attrOf (some cls) k).bind fun x =>
          if x.multiplicity.upper = some 1 ∧ objectClass x = none then some (readType x) else none
      | _, _ => none
    | [a] =>
      (Γ.attrOf c a).bind fun x =>
        match p.key with
        | none =>
          if x.multiplicity.upper ≠ some 1 ∧ objectClass x = none then some (readType x) else none
        | some _ => (objectClass x).bind fun cls => go (some cls) []
    | a :: b :: rest =>
      (Γ.attrOf c a).bind fun x => (objectClass x).bind fun cls => go (some cls) (b :: rest)

/-- Only single-valued attributes can be used in expressions. -/
def Ctx.attrType (Γ : Ctx) (a : Id) : Option TypeRef :=
  match Γ.attrs.find? (·.id == a) with
  | some x => if x.multiplicity.upper = some 1 then some (readType x) else none
  | none => none

/-- The type of what an operation gives. -/
def Ctx.opType (Γ : Ctx) (o : Id) : Option TypeRef :=
  (Γ.ops.find? (·.id == o)).map (·.result.type)

/-- `the X of the Y`: a single-valued attribute of an object of class `c`. -/
def Ctx.member (Γ : Ctx) (c a : Id) : Option TypeRef :=
  match Γ.members.find? (·.1 == c) with
  | some p =>
    match p.2.find? (·.id == a) with
    | some x => if x.multiplicity.upper = some 1 then some (readType x) else none
    | none => none
  | none => none

/-- The kinds a kind test has shown the object `o` to be of. Expressions are
compared by the equality that decides (`=`): the derived `==` is opaque to
proofs. -/
def Ctx.kindsOf (Γ : Ctx) (o : Expr) : List Id :=
  Γ.known.filterMap fun p => if p.1 = o then some p.2 else none

/-- `the X of the Y`, the object `o` of class `c`: an attribute of its
class, or of a kind a kind test has shown it to be of (step 58). -/
def Ctx.memberAt (Γ : Ctx) (o : Expr) (c a : Id) : Option TypeRef :=
  match Γ.member c a with
  | some t => some t
  | none => (Γ.kindsOf o).findSome? fun k => Γ.member k a

/-- The classes a class is a kind of, directly or through others, nearest
first (at most as many steps as there are classes). -/
def Ctx.above (Γ : Ctx) (k : Id) : List Id :=
  go Γ.supers.length k
where
  go : Nat → Id → List Id
    | 0, _ => []
    | n + 1, k =>
      match Γ.supers.find? (·.1 == k) with
      | some p => p.2 :: go n p.2
      | none => []

/-- Whether `k` is a kind of `c`, directly or through others: what `the
Y is a K` may test on an object of class `c`. -/
def Ctx.isKindOf (Γ : Ctx) (k c : Id) : Bool :=
  (Γ.above k).contains c

/-- What holds where the condition `e` holds: the kind tests it makes,
alone or joined by `and`. -/
def shown : Expr → List (Expr × Id)
  | .KindTest v k => [(v, k)]
  | .Binary .And l r => shown l ++ shown r
  | _ => []

/-- What holds where the condition `e` fails: the kind tests under `not`,
alone or joined by `or`. -/
def shownFalse : Expr → List (Expr × Id)
  | .Unary .Not x => shown x
  | .Binary .Or l r => shownFalse l ++ shownFalse r
  | _ => []

/-- The context where the condition `e` holds. -/
def Ctx.learn (Γ : Ctx) (e : Expr) : Ctx := { Γ with known := shown e ++ Γ.known }

/-- The context where the condition `e` fails. -/
def Ctx.learnNot (Γ : Ctx) (e : Expr) : Ctx := { Γ with known := shownFalse e ++ Γ.known }

/-- The context of the right side of a binary operator: `and` reads it
where the left side holds, `or` where it fails, as generated code
evaluates them. -/
def Ctx.after (Γ : Ctx) : BinaryOp → Expr → Ctx
  | .And, l => Γ.learn l
  | .Or, l => Γ.learnNot l
  | _, _ => Γ

/-- `the customer` read on an object of class `c`: the class at the far end
`e` (step 28d). -/
def Ctx.link (Γ : Ctx) (c e : Id) : Option TypeRef :=
  match Γ.links.find? (·.1 == c) with
  | some p => (p.2.find? (·.1 == e)).map fun q => .ClassTypeRef q.2
  | none => none

/-- The class of the objects a far end `e` holds for an object of class `c`,
when it holds a list. -/
def Ctx.linkList (Γ : Ctx) (c e : Id) : Option Id :=
  match Γ.lists.find? (·.1 == c) with
  | some p => (p.2.find? (·.1 == e)).map (·.2)
  | none => none

/-- `the ends of the association`: a list attribute of an object of class `c`. -/
def Ctx.memberList (Γ : Ctx) (c a : Id) : Option Attribute :=
  match Γ.members.find? (·.1 == c) with
  | some p =>
    match p.2.find? (·.id == a) with
    | some x => if x.multiplicity.upper ≠ some 1 then some x else none
    | none => none
  | none => none

/-- A list attribute of the object `o` of class `c`, or of a kind a kind
test has shown it to be of (step 58). -/
def Ctx.memberListAt (Γ : Ctx) (o : Expr) (c a : Id) : Option Attribute :=
  match Γ.memberList c a with
  | some x => some x
  | none => (Γ.kindsOf o).findSome? fun k => Γ.memberList k a

def Ctx.paramType (Γ : Ctx) (p : String) : Option TypeRef :=
  (Γ.params.find? (·.name == p)).map (·.type)

def Ctx.literalEnum (Γ : Ctx) (l : Id) : Option Id :=
  (Γ.literals.find? (·.1 == l)).map (·.2)

/-- The type of objects of a class. -/
def _root_.Qed.Types.TypeRef.isClass : TypeRef → Bool
  | .ClassTypeRef _ => true
  | _ => false

/-- A list attribute (`list of ...`), for aggregates and quantifiers. -/
def Ctx.listAttr (Γ : Ctx) (a : Id) : Option Attribute :=
  match Γ.attrs.find? (·.id == a) with
  | some x => if x.multiplicity.upper ≠ some 1 then some x else none
  | none => none

/-- The query `list attributes` of qed's metamodel (`model/self/qed.tuml`,
generated into `QedSelf/IR.lean`) gives the attributes the gate takes for
lists: those whose upper bound is not 1 (step 27; QED-SRS-4 names are
identifiers). -/
theorem listAttributes_are_lists {c : Class} {a : Attribute} :
    a ∈ c.listAttributes ↔ a ∈ c.attrs ∧ a.multiplicity.upper ≠ some 1 := by
  rw [Class.listAttributes_mem]
  cases a.multiplicity.upper <;> simp

/-- An element of a list, named in a quantifier's condition like a parameter,
with the list's type, range and length. -/
def elemParam (x : Attribute) (v : String) : Parameter :=
  { name := v, type := readType x, range := x.range, length := x.length, capacity := none,
    unit := x.unit, decimals := x.decimals,
    minimumLength := x.minimumLength, fewest := none, format := x.format,
    sensitivity := none, namedKind := none,
                       defaultLength := false }

/-- The context of the step and the stop condition of a value computed in
rounds: its variable, an integer, comes first. -/
def Ctx.bindInt (Γ : Ctx) (v : String) : Ctx :=
  { Γ with params := { name := v, type := intT, range := none, length := none,
                       capacity := none, unit := none, decimals := none,
                       minimumLength := none, fewest := none, format := none,
                       sensitivity := none, namedKind := none,
                       defaultLength := false } :: Γ.params }

/-- The context of the value of `(the concatenation, for each character V at
position I of …, of …)` (step 35e): the character, a text, then its
position, an integer, come first. -/
def Ctx.bindSpell (Γ : Ctx) (v i : String) : Ctx :=
  { Γ with params := { name := i, type := intT, range := none, length := none,
                       capacity := none, unit := none, decimals := none,
                       minimumLength := none, fewest := none, format := none,
                       sensitivity := none, namedKind := none,
                       defaultLength := false } ::
                     { name := v, type := textT, range := none, length := some 1,
                       capacity := none, unit := none, decimals := none,
                       minimumLength := none, fewest := none, format := none,
                       sensitivity := none, namedKind := none,
                       defaultLength := false } :: Γ.params }

/-- The context of `for each word V of …, …` (step 28c): the word, a text,
comes first. -/
def Ctx.bindText (Γ : Ctx) (v : String) : Ctx :=
  { Γ with params := { name := v, type := textT, range := none, length := none,
                       capacity := none, unit := none, decimals := none,
                       minimumLength := none, fewest := none, format := none,
                       sensitivity := none, namedKind := none,
                       defaultLength := false } :: Γ.params }

/-- The type of the values a part collects from an object of class `c`
(`is one of`, step 28c), as `collectedType` from the rule's own object. -/
def Ctx.collectedTypeAt (Γ : Ctx) (c : Id) (p : Collected) : Option TypeRef :=
  Ctx.collectedType.go Γ p (some c) p.path.toList

/-- The context of a quantifier's condition: the element comes first. -/
def Ctx.bind (Γ : Ctx) (v : String) (x : Attribute) : Ctx :=
  { Γ with params := elemParam x v :: Γ.params }

/-- The class the parts of an object of class `c` are of: its superclass,
or `c` itself. -/
def Ctx.root (Γ : Ctx) (c : Id) : Id :=
  ((Γ.supers.find? (·.1 == c)).map (·.2)).getD c

/-- The context of `there is a part of the parts of the e such that …`: the
part, an object of the root class, comes first. -/
def Ctx.bindObj (Γ : Ctx) (v : String) (c : Id) : Ctx :=
  { Γ with params := { name := v, type := .ClassTypeRef c, range := none, length := none,
                       capacity := none, unit := none, decimals := none,
                       minimumLength := none, fewest := none, format := none,
                       sensitivity := none, namedKind := none,
                       defaultLength := false } :: Γ.params }

end Qed.Expressions
