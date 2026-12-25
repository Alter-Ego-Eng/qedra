/-
The typing rules of expressions (`Qed.Gate.Expressions`): the inductive
relation `HasType`, and the checker's function `infer`, proved sound with
respect to it.
-/
import Qed.Gate.Expressions.Context

namespace Qed.Expressions
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR

/-! ## Typing rules (specification) -/

def UnRule : UnaryOp → TypeRef → TypeRef → Prop
  | .Not, a, t => a = boolT ∧ t = boolT
  | .Neg, a, t => Numeric a ∧ t = a

def BinRule : BinaryOp → TypeRef → TypeRef → TypeRef → Prop
  | .Add, a, b, t | .Sub, a, b, t | .Mul, a, b, t => Numeric a ∧ Numeric b ∧ t = numJoin a b
  -- A quotient is exact, a power with an exponent that is not a small
  -- whole number (those are products, `qed_model::formulas`) is too.
  | .Div, a, b, t | .Pow, a, b, t => Numeric a ∧ Numeric b ∧ t = decT
  | .Lt, a, b, t | .Le, a, b, t | .Gt, a, b, t | .Ge, a, b, t =>
      Numeric a ∧ Numeric b ∧ t = boolT
  | .Eq, a, b, t | .Ne, a, b, t => Alike a b ∧ t = boolT
  -- `is before`, `is after`: two times of the same kind.
  | .Earlier, a, b, t | .Later, a, b, t => Temporal a ∧ b = a ∧ t = boolT
  | .And, a, b, t | .Or, a, b, t => a = boolT ∧ b = boolT ∧ t = boolT

/-- The functions of a formula (step 57) on their first argument: `⌊ ⌋`
and `⌈ ⌉` give integers, `|x|`, `min` and `max` the type of their
argument, the others decimals. -/
def FunRule : Function → TypeRef → TypeRef → Prop
  | .Floor, a, t | .Ceiling, a, t => Numeric a ∧ t = intT
  | .Abs, a, t | .Min, a, t | .Max, a, t => Numeric a ∧ t = a
  | .Sqrt, a, t | .Exp, a, t | .Ln, a, t | .Sin, a, t | .Cos, a, t | .Tan, a, t =>
      Numeric a ∧ t = decT

instance (f : Function) (a t : TypeRef) : Decidable (FunRule f a t) := by
  cases f <;> unfold FunRule <;> infer_instance

instance (op : UnaryOp) (a t : TypeRef) : Decidable (UnRule op a t) := by
  cases op <;> unfold UnRule <;> infer_instance

instance (op : BinaryOp) (a b t : TypeRef) : Decidable (BinRule op a b t) := by
  cases op <;> unfold BinRule <;> infer_instance

inductive HasType : Ctx → Expr → TypeRef → Prop
  | bool {Γ : Ctx} (v : Bool) : HasType Γ (.BoolLit v) boolT
  | int {Γ : Ctx} (v : Int) : HasType Γ (.IntLit v) intT
  | decimal {Γ : Ctx} (v : Decimal) : HasType Γ (.DecimalLit v) decT
  | string {Γ : Ctx} (v : String) : HasType Γ (.StringLit v) textT
  | enumLit {Γ : Ctx} {l e : Id} : Γ.literalEnum l = some e → HasType Γ (.EnumLit l) (.EnumTypeRef e)
  | attr {Γ : Ctx} {a : Id} {t : TypeRef} : Γ.attrType a = some t → HasType Γ (.AttrRef a) t
  | param {Γ : Ctx} {p : String} {t : TypeRef} : Γ.paramType p = some t → HasType Γ (.ParamRef p) t
  /-- A call: of the type of what the operation gives; its arguments are
  typed by `L.CallType`. -/
  | invoke {Γ : Ctx} {o : Id} {args : ExprList} {t : TypeRef} :
      Γ.opType o = some t → HasType Γ (.Invoke o args) t
  /-- `the X before the event`: only in a postcondition. -/
  | before {Γ : Ctx} {a : Id} {t : TypeRef} :
      Γ.post = true → Γ.attrType a = some t → HasType Γ (.Before a) t
  | unary {Γ : Ctx} {op : UnaryOp} {e : Expr} {a t : TypeRef} :
      HasType Γ e a → UnRule op a t → HasType Γ (.Unary op e) t
  /-- The right side of `and` is read where the left side holds, that of
  `or` where it fails: what a kind test shows there is known (step 58). -/
  | binary {Γ : Ctx} {op : BinaryOp} {l r : Expr} {a b t : TypeRef} :
      HasType Γ l a → HasType (Γ.after op l) r b → BinRule op a b t →
      HasType Γ (.Binary op l r) t
  /-- `the number of the LIST`: an integer. -/
  | count {Γ : Ctx} {a : Id} {x : Attribute} : Γ.listAttr a = some x → HasType Γ (.Count a) intT
  /-- `the sum of the LIST`, for a list of integers. -/
  | sum {Γ : Ctx} {a : Id} {x : Attribute} :
      Γ.listAttr a = some x → x.type = intT → HasType Γ (.Sum a) intT
  /-- `the X of the Y`: an attribute of an object of a class type, or of
  a kind a kind test shows it to be of. -/
  | member {Γ : Ctx} {o : Expr} {c a : Id} {t : TypeRef} :
      HasType Γ o (.ClassTypeRef c) → Γ.memberAt o c a = some t → HasType Γ (.Member o a) t
  /-- `the Y is a K`: an object, and a class that is a kind of its class
  (step 58). -/
  | kindTest {Γ : Ctx} {v : Expr} {c k : Id} :
      HasType Γ v (.ClassTypeRef c) → Γ.isKindOf k c = true → HasType Γ (.KindTest v k) boolT
  /-- `the customer`: the object at a far end, from this object (step 28d). -/
  | linked {Γ : Ctx} {c e : Id} {t : TypeRef} :
      Γ.self = some c → Γ.link c e = some t → HasType Γ (.Linked e) t
  /-- `the customer of the order`: the same, from another object. -/
  | linkedFrom {Γ : Ctx} {o : Expr} {c e : Id} {t : TypeRef} :
      HasType Γ o (.ClassTypeRef c) → Γ.link c e = some t → HasType Γ (.LinkedFrom o e) t
  /-- `the number of the orders`: how many objects a far end holds. -/
  | linkedCount {Γ : Ctx} {c e k : Id} :
      Γ.self = some c → Γ.linkList c e = some k → HasType Γ (.LinkedCount e) intT
  /-- `for each order of the orders, …`: the object named in the condition. -/
  | linkedEach {Γ : Ctx} {all : Bool} {v : String} {b : Expr} {c e k : Id} :
      Γ.self = some c → Γ.linkList c e = some k →
      HasType (Γ.bindObj v k) b boolT → HasType Γ (.LinkedEach all v e b) boolT
  /-- `(the sum, for each order of the orders, of the total of the order)`:
  an integer or decimal value of each object, added. -/
  | linkedSum {Γ : Ctx} {v : String} {b : Expr} {c e k : Id} {t : TypeRef} :
      Γ.self = some c → Γ.linkList c e = some k →
      HasType (Γ.bindObj v k) b t → (t = intT ∨ t = decT) → HasType Γ (.LinkedSum v e b) t
  /-- `the nickname is absent` (`… is present`): whether an optional value
  is given. -/
  | presence {Γ : Ctx} {v : Expr} {t : TypeRef} {p : Bool} :
      HasType Γ v t → HasType Γ (.Presence v p) boolT
  /-- `the largest (smallest) of the LIST`, for a list of integers. -/
  | extreme {Γ : Ctx} {a : Id} {w : Extremum} {k : Int} {x : Attribute} :
      Γ.listAttr a = some x → x.type = intT → HasType Γ (.Extreme a w k) intT
  /-- `the first (last) of the LIST`, for a list of values, not of objects
  (step 27): an element, of the list's type. -/
  | endOf {Γ : Ctx} {a : Id} {w : ListEnd} {x : Attribute} :
      Γ.listAttr a = some x → x.type.isClass = false → HasType Γ (.EndOf a w) x.type
  /-- `the length of TEXT`: an integer. -/
  | length {Γ : Ctx} {e : Expr} : HasType Γ e textT → HasType Γ (.Length e) intT
  /-- `2 to the power of E`: an integer of an integer (step 28c). -/
  | powerOfTwo {Γ : Ctx} {e : Expr} : HasType Γ e intT → HasType Γ (.PowerOfTwo e) intT
  /-- `E in UNIT`: an integer of an integer (its unit: `Qed.UnitGate`); a
    number written with its unit (`1.8 square metres`) that the lowering
    could not make a count stays a decimal, which the unit gate refuses. -/
  | convert {Γ : Ctx} {e : Expr} {u : Qed.Types.Unit} {f : Int} {t : TypeRef} :
      HasType Γ e t → (t = intT ∨ t = decT) → HasType Γ (.Convert e u f) t
  -- A formula has the type of its body (step 57).
  | formula {Γ : Ctx} {e : Expr} {t : TypeRef} : HasType Γ e t → HasType Γ (.Formula e) t
  -- A function of one argument; `min` and `max` of several are choices
  -- before the gate reads them (`qed_model::formulas`).
  | apply {Γ : Ctx} {f : Function} {x : Expr} {a t : TypeRef} :
      HasType Γ x a → FunRule f a t → HasType Γ (.Apply f x .nil) t
  -- The floor or ceiling of a number by a whole number written in the
  -- model: `⌊x / 4⌋` as `qed_model::formulas` writes it.
  | rounded {Γ : Ctx} {f : Function} {x : Expr} {a : TypeRef} {k : Int} :
      HasType Γ x a → Numeric a → (f = .Floor ∨ f = .Ceiling) →
      HasType Γ (.Apply f x (.cons (.IntLit k) .nil)) intT
  /-- `TEXT contains PART`. -/
  | contains {Γ : Ctx} {t p : Expr} :
      HasType Γ t textT → HasType Γ p textT → HasType Γ (.Contains t p) boolT
  /-- `for each end of the ends of the association, …`: a list of another
  object, its element named in the condition. -/
  | elementsOf {Γ : Ctx} {all : Bool} {v : String} {o b : Expr} {c a : Id} {x : Attribute} :
      HasType Γ o (.ClassTypeRef c) → Γ.memberListAt o c a = some x →
      HasType (Γ.bind v x) b boolT → HasType Γ (.ElementsOf all v o a b) boolT
  /-- `there is a part of the parts of the e such that …` (step 35e): the
  part is an object of the class whose kinds contain one another. -/
  | parts {Γ : Ctx} {all : Bool} {v : String} {o b : Expr} {c : Id} :
      HasType Γ o (.ClassTypeRef c) →
      HasType (Γ.bindObj v (Γ.root c)) b boolT → HasType Γ (.Parts all v o b) boolT
  /-- `V is reachable from O through the EDGES from the S to the T`: the
  value, the origin and both ends of an edge have one type. -/
  | reachable {Γ : Ctx} {v o : Expr} {l s t c : Id} {x : Attribute} {ty : TypeRef} :
      HasType Γ v ty → HasType Γ o ty → Γ.listAttr l = some x → readType x = .ClassTypeRef c →
      Γ.member c s = some ty → Γ.member c t = some ty → HasType Γ (.Reachable v o l s t) boolT
  /-- `no two LIST such that FILTER have the same KEY`: the filter is a
  condition on one element, `same` on two (step 31a). -/
  | distinct {Γ : Ctx} {v o : String} {a : Id} {f s : Expr} {x : Attribute} :
      Γ.listAttr a = some x → HasType (Γ.bind v x) f boolT →
      HasType ((Γ.bind v x).bind o x) s boolT → HasType Γ (.Distinct v o a f s) boolT
  /-- `the ids of the enums followed by … are distinct`: parts of one type
  (step 28c). -/
  | allDistinct {Γ : Ctx} {ps : Array Collected} {p : Collected} {rest : List Collected}
      {t : TypeRef} :
      ps.toList = p :: rest → Γ.collectedType p = some t →
      (∀ q ∈ rest, Γ.collectedType q = some t) → HasType Γ (.AllDistinct ps) boolT
  /-- `TEXT starts with a capital letter`, `TEXT has only letters and digits`. -/
  | textTest {Γ : Ctx} {t : Expr} {sh : TextShape} :
      HasType Γ t textT → HasType Γ (.TextTest t sh) boolT
  /-- `there is a V of the LIST such that BODY`: the body is a condition on the element. -/
  | exists_ {Γ : Ctx} {v : String} {a : Id} {b : Expr} {x : Attribute} :
      Γ.listAttr a = some x → HasType (Γ.bind v x) b boolT → HasType Γ (.Exists v a b) boolT
  /-- `for each V of the LIST, BODY`. -/
  | forAll {Γ : Ctx} {v : String} {a : Id} {b : Expr} {x : Attribute} :
      Γ.listAttr a = some x → HasType (Γ.bind v x) b boolT → HasType Γ (.ForAll v a b) boolT
  /-- `(A if C, otherwise B)`: a condition, and two values of one type, the
  first read where the condition holds, the other where it fails. -/
  | choice {Γ : Ctx} {c a b : Expr} {t : TypeRef} :
      HasType Γ c boolT → HasType (Γ.learn c) a t → HasType (Γ.learnNot c) b t →
      HasType Γ (.Choice c a b) t
  /-- `(the sum, for each V of the LIST, of B)`: an integer value of each
  element. -/
  | accumulate {Γ : Ctx} {v : String} {a : Id} {b : Expr} {x : Attribute} :
      Γ.listAttr a = some x → HasType (Γ.bind v x) b intT → HasType Γ (.Accumulate v a b) intT
  /-- `(starting at S, the V becomes T until C, at most N times)`: an
  integer start and step, and a stop condition, V an integer in both. -/
  | repeat_ {Γ : Ctx} {v : String} {s st u : Expr} {n : Int} :
      HasType Γ s intT → HasType (Γ.bindInt v) st intT → HasType (Γ.bindInt v) u boolT →
      HasType Γ (.Repeat v s st u n) intT
  /-- `A followed by B` (step 35e): two texts. -/
  | concat {Γ : Ctx} {a b : Expr} :
      HasType Γ a textT → HasType Γ b textT → HasType Γ (.Concat a b) textT
  /-- `the characters S to E of T`: a text and two integer positions. -/
  | slice {Γ : Ctx} {t s e : Expr} :
      HasType Γ t textT → HasType Γ s intT → HasType Γ e intT → HasType Γ (.Slice t s e) textT
  /-- `the lowercase of T`. -/
  | lowercase {Γ : Ctx} {t : Expr} : HasType Γ t textT → HasType Γ (.Lowercase t) textT
  /-- `(the concatenation, for each character V at position I of T, of B)`:
  a text, and a text for each character and its position. -/
  | spell {Γ : Ctx} {v i : String} {t b : Expr} :
      HasType Γ t textT → HasType (Γ.bindSpell v i) b textT → HasType Γ (.Spell v i t b) textT
  /-- `for each V and the next N of the LIST, BODY` (step 28c): both are
  elements of the list. -/
  | consecutive {Γ : Ctx} {v n : String} {a : Id} {b : Expr} {x : Attribute} :
      Γ.listAttr a = some x → HasType ((Γ.bind v x).bind n x) b boolT →
      HasType Γ (.Consecutive v n a b) boolT
  /-- `for each word V of T, BODY` (step 28c): a text, and a condition on
  each of its words, a text. -/
  | eachWord {Γ : Ctx} {all : Bool} {v : String} {t b : Expr} :
      HasType Γ t textT → HasType (Γ.bindText v) b boolT → HasType Γ (.EachWord all v t b) boolT
  /-- `V is one of the ids of … of O followed by …` (step 28c): parts
  collected from an object, of the type of the value. -/
  | oneOf {Γ : Ctx} {val o : Expr} {ps : Array Collected} {p : Collected} {rest : List Collected}
      {c : Id} {t u : TypeRef} :
      HasType Γ o (.ClassTypeRef c) → ps.toList = p :: rest → Γ.collectedTypeAt c p = some t →
      (∀ q ∈ rest, Γ.collectedTypeAt c q = some t) → HasType Γ val u → Alike u t →
      HasType Γ (.OneOf val o ps) boolT

/-! ## Type inference (checker) -/

def unResult : UnaryOp → TypeRef → TypeRef
  | .Not, _ => boolT
  | .Neg, a => a

def binResult : BinaryOp → TypeRef → TypeRef → TypeRef
  | .Add, a, b | .Sub, a, b | .Mul, a, b => numJoin a b
  | .Div, _, _ | .Pow, _, _ => decT
  | _, _, _ => boolT

def funResult : Function → TypeRef → TypeRef
  | .Floor, _ | .Ceiling, _ => intT
  | .Abs, a | .Min, a | .Max, a => a
  | _, _ => decT

def funType (f : Function) (a : TypeRef) : Option TypeRef :=
  if FunRule f a (funResult f a) then some (funResult f a) else none

/-- The type of a function of a formula applied to an argument of type `a`
and to `o`: one argument, or a floor or ceiling by a whole number. -/
def applyType : Function → ExprList → TypeRef → Option TypeRef
  | f, .nil, a => funType f a
  | .Floor, .cons (.IntLit _) .nil, a | .Ceiling, .cons (.IntLit _) .nil, a =>
    if Numeric a then some intT else none
  | _, _, _ => none

def unType (op : UnaryOp) (a : TypeRef) : Option TypeRef :=
  if UnRule op a (unResult op a) then some (unResult op a) else none

def binType (op : BinaryOp) (a b : TypeRef) : Option TypeRef :=
  if BinRule op a b (binResult op a b) then some (binResult op a b) else none

def infer : Ctx → Expr → Option TypeRef
  | _, .BoolLit _ => some boolT
  | _, .IntLit _ => some intT
  | _, .DecimalLit _ => some decT
  | _, .StringLit _ => some textT
  | Γ, .EnumLit l => (Γ.literalEnum l).map .EnumTypeRef
  | Γ, .AttrRef a => Γ.attrType a
  | Γ, .ParamRef p => Γ.paramType p
  | Γ, .Before a => if Γ.post then Γ.attrType a else none
  -- Untyped until expanded (`Qed.Derived.expand`).
  | _, .DerivedRef _ => none
  -- Calls left after expansion: of an operation that calls itself.
  | Γ, .Invoke o _ => Γ.opType o
  | Γ, .Unary op e =>
    match infer Γ e with
    | some a => unType op a
    | none => none
  | Γ, .Binary op l r =>
    match infer Γ l with
    | some a =>
      match infer (Γ.after op l) r with
      | some b => binType op a b
      | none => none
    | none => none
  | Γ, .Count a =>
    match Γ.listAttr a with
    | some _ => some intT
    | none => none
  | Γ, .Sum a =>
    match Γ.listAttr a with
    | some x => if x.type = intT then some intT else none
    | none => none
  | Γ, .Presence v _ =>
    match infer Γ v with
    | some _ => some boolT
    | none => none
  | Γ, .Member o a =>
    match infer Γ o with
    | some (.ClassTypeRef c) => Γ.memberAt o c a
    | _ => none
  | Γ, .KindTest v k =>
    match infer Γ v with
    | some (.ClassTypeRef c) => if Γ.isKindOf k c then some boolT else none
    | _ => none
  | Γ, .Linked e =>
    match Γ.self with
    | some c => Γ.link c e
    | none => none
  | Γ, .LinkedFrom o e =>
    match infer Γ o with
    | some (.ClassTypeRef c) => Γ.link c e
    | _ => none
  | Γ, .LinkedCount e =>
    match Γ.self with
    | some c => (Γ.linkList c e).map fun _ => intT
    | none => none
  | Γ, .LinkedEach _ v e b =>
    match Γ.self with
    | some c =>
      match Γ.linkList c e with
      | some k => if infer (Γ.bindObj v k) b = some boolT then some boolT else none
      | none => none
    | none => none
  | Γ, .LinkedSum v e b =>
    match Γ.self with
    | some c =>
      match Γ.linkList c e with
      | some k =>
        match infer (Γ.bindObj v k) b with
        | some t => if t = intT ∨ t = decT then some t else none
        | none => none
      | none => none
    | none => none
  | Γ, .Extreme a _ _ =>
    match Γ.listAttr a with
    | some x => if x.type = intT then some intT else none
    | none => none
  | Γ, .EndOf a _ =>
    match Γ.listAttr a with
    | some x => if x.type.isClass = false then some x.type else none
    | none => none
  | Γ, .Length e => if infer Γ e = some textT then some intT else none
  | Γ, .PowerOfTwo e => if infer Γ e = some intT then some intT else none
  | Γ, .Convert e _ _ =>
    match infer Γ e with
    | some t => if t = intT ∨ t = decT then some t else none
    | none => none
  | Γ, .Formula e => infer Γ e
  | Γ, .Apply f x o => (infer Γ x).bind (applyType f o)
  | Γ, .Contains t p =>
    if infer Γ t = some textT ∧ infer Γ p = some textT then some boolT else none
  | Γ, .TextTest t _ => if infer Γ t = some textT then some boolT else none
  | Γ, .Reachable v o l s t =>
    match infer Γ v, infer Γ o, Γ.listAttr l with
    | some ty, some ty', some x =>
      match readType x with
      | .ClassTypeRef c =>
        if ty' = ty ∧ Γ.member c s = some ty ∧ Γ.member c t = some ty then some boolT else none
      | _ => none
    | _, _, _ => none
  | Γ, .ElementsOf _ v o a b =>
    match infer Γ o with
    | some (.ClassTypeRef c) =>
      match Γ.memberListAt o c a with
      | some x => if infer (Γ.bind v x) b = some boolT then some boolT else none
      | none => none
    | _ => none
  | Γ, .Parts _ v o b =>
    match infer Γ o with
    | some (.ClassTypeRef c) =>
      if infer (Γ.bindObj v (Γ.root c)) b = some boolT then some boolT else none
    | _ => none
  | Γ, .Exists v a b =>
    match Γ.listAttr a with
    | some x => if infer (Γ.bind v x) b = some boolT then some boolT else none
    | none => none
  | Γ, .ForAll v a b =>
    match Γ.listAttr a with
    | some x => if infer (Γ.bind v x) b = some boolT then some boolT else none
    | none => none
  | Γ, .Distinct v o a f s =>
    match Γ.listAttr a with
    | some x =>
      if infer (Γ.bind v x) f = some boolT ∧ infer ((Γ.bind v x).bind o x) s = some boolT
      then some boolT else none
    | none => none
  | Γ, .AllDistinct ps =>
    match ps.toList with
    | [] => none
    | p :: rest =>
      match Γ.collectedType p with
      | some t => if rest.all (fun q => decide (Γ.collectedType q = some t)) then some boolT else none
      | none => none
  | Γ, .Choice c a b =>
    match infer (Γ.learn c) a with
    | some t =>
      if infer Γ c = some boolT ∧ infer (Γ.learnNot c) b = some t then some t else none
    | none => none
  | Γ, .Accumulate v a b =>
    match Γ.listAttr a with
    | some x => if infer (Γ.bind v x) b = some intT then some intT else none
    | none => none
  | Γ, .Repeat v s st u _ =>
    if infer Γ s = some intT ∧ infer (Γ.bindInt v) st = some intT ∧
        infer (Γ.bindInt v) u = some boolT
    then some intT else none
  | Γ, .Concat a b => if infer Γ a = some textT ∧ infer Γ b = some textT then some textT else none
  | Γ, .Slice t s e =>
    if infer Γ t = some textT ∧ infer Γ s = some intT ∧ infer Γ e = some intT
    then some textT else none
  | Γ, .Lowercase t => if infer Γ t = some textT then some textT else none
  | Γ, .Spell v i t b =>
    if infer Γ t = some textT ∧ infer (Γ.bindSpell v i) b = some textT then some textT else none
  | Γ, .Consecutive v n a b =>
    match Γ.listAttr a with
    | some x => if infer ((Γ.bind v x).bind n x) b = some boolT then some boolT else none
    | none => none
  | Γ, .EachWord _ v t b =>
    if infer Γ t = some textT ∧ infer (Γ.bindText v) b = some boolT then some boolT else none
  | Γ, .OneOf val o ps =>
    match infer Γ o with
    | some (.ClassTypeRef c) =>
      match ps.toList with
      | [] => none
      | p :: rest =>
        match Γ.collectedTypeAt c p with
        | some t =>
          match infer Γ val with
          | some u =>
            if rest.all (fun q => decide (Γ.collectedTypeAt c q = some t)) ∧ Alike u t
            then some boolT else none
          | none => none
        | none => none
    | _ => none

theorem unType_sound {op : UnaryOp} {a t : TypeRef} (h : unType op a = some t) : UnRule op a t := by
  unfold unType at h
  split at h
  · cases h; assumption
  · cases h

theorem funType_sound {f : Function} {a t : TypeRef} (h : funType f a = some t) :
    FunRule f a t := by
  unfold funType at h
  split at h
  · cases h; assumption
  · cases h

theorem binType_sound {op : BinaryOp} {a b t : TypeRef} (h : binType op a b = some t) :
    BinRule op a b t := by
  unfold binType at h
  split at h
  · cases h; assumption
  · cases h

theorem infer_sound (Γ : Ctx) : ∀ (e : Expr) (t : TypeRef), infer Γ e = some t → HasType Γ e t := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) generalizing Γ with
  | BoolLit v => intro t h; cases h; exact .bool v
  | IntLit v => intro t h; cases h; exact .int v
  | DecimalLit v => intro t h; cases h; exact .decimal v
  | StringLit v => intro t h; cases h; exact .string v
  | EnumLit l =>
    intro t h
    simp only [infer, Option.map_eq_some_iff] at h
    obtain ⟨e, he, rfl⟩ := h
    exact .enumLit he
  | AttrRef a => intro t h; exact .attr h
  | ParamRef p => intro t h; exact .param h
  | DerivedRef d => intro t h; cases h
  | Invoke o args _ => intro t h; exact .invoke h
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Before a =>
    intro t h
    simp only [infer] at h
    split at h
    next hp => exact .before hp h
    next => cases h
  | Unary op e ih =>
    intro t h
    simp only [infer] at h
    split at h
    next a ha => exact .unary (ih _ a ha) (unType_sound h)
    next => cases h
  | Binary op l r ihl ihr =>
    intro t h
    simp only [infer] at h
    split at h
    next a ha =>
      split at h
      next b hb => exact .binary (ihl _ a ha) (ihr _ b hb) (binType_sound h)
      next => cases h
    next => cases h
  | Count a =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx => cases h; exact .count hx
    next => cases h
  | Sum a =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hi => cases h; exact .sum hx hi
      next => cases h
    next => cases h
  | Presence v p ih =>
    intro t h
    simp only [infer] at h
    split at h
    next u hu => cases h; exact .presence (ih _ _ hu)
    next => cases h
  | Member o a ih =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc => exact .member (ih _ _ hc) h
    next => cases h
  | KindTest v k ih =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      split at h
      next hk => cases h; exact .kindTest (ih _ _ hc) hk
      next => cases h
    next => cases h
  | Linked e =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc => exact .linked hc h
    next => cases h
  | LinkedFrom o e ih =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc => exact .linkedFrom (ih _ _ hc) h
    next => cases h
  | LinkedCount e =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      cases hk : Γ.linkList c e with
      | none => simp [hk] at h
      | some k => simp [hk] at h; subst h; exact .linkedCount hc hk
    next => cases h
  | LinkedEach all v e b ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      split at h
      next k hk =>
        split at h
        next hb => cases h; exact .linkedEach hc hk (ihb _ _ hb)
        next => cases h
      next => cases h
    next => cases h
  | LinkedSum v e b ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      split at h
      next k hk =>
        split at h
        next u hu =>
          split at h
          next ht => cases h; exact .linkedSum hc hk (ihb _ _ hu) ht
          next => cases h
        next => cases h
      next => cases h
    next => cases h
  | Extreme a w k =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hi => cases h; exact .extreme hx hi
      next => cases h
    next => cases h
  | EndOf a w =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hi => cases h; exact .endOf hx hi
      next => cases h
    next => cases h
  | Length e ih =>
    intro t h
    simp only [infer] at h
    split at h
    next he => cases h; exact .length (ih _ _ he)
    next => cases h
  | PowerOfTwo e ih =>
    intro t h
    simp only [infer] at h
    split at h
    next he => cases h; exact .powerOfTwo (ih _ _ he)
    next => cases h
  | Convert e u f ih =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next ht => cases h; exact .convert (ih _ _ hx) ht
      next => cases h
    next => cases h
  | Formula e ih => intro t h; exact .formula (ih _ _ h)
  | Apply f x xs ih _ =>
    intro t h
    simp only [infer] at h
    cases hx : infer Γ x with
    | none => simp [hx] at h
    | some a =>
      simp only [hx, Option.bind] at h
      unfold applyType at h
      split at h
      next => exact .apply (ih _ _ hx) (funType_sound h)
      next =>
        split at h
        next hn => cases h; exact .rounded (ih _ _ hx) hn (.inl rfl)
        next => cases h
      next =>
        split at h
        next hn => cases h; exact .rounded (ih _ _ hx) hn (.inr rfl)
        next => cases h
      next => cases h
  | Contains a b iha ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next he => cases h; exact .contains (iha _ _ he.1) (ihb _ _ he.2)
    next => cases h
  | TextTest t sh ih =>
    intro ty h
    simp only [infer] at h
    split at h
    next ht => cases h; exact .textTest (ih _ _ ht)
    next => cases h
  | Reachable v o l s t ihv iho =>
    intro ty h
    simp only [infer] at h
    split at h
    next a b x hv ho hx =>
      split at h
      next c hc =>
        split at h
        next hcond =>
          cases h
          obtain ⟨h1, h2, h3⟩ := hcond
          subst h1
          exact .reachable (ihv _ _ hv) (iho _ _ ho) hx hc h2 h3
        next => cases h
      next => cases h
    next => cases h
  | ElementsOf all v o a b iho ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      split at h
      next x hx =>
        split at h
        next hb => cases h; exact .elementsOf (iho _ _ hc) hx (ihb _ _ hb)
        next => cases h
      next => cases h
    next => cases h
  | Parts all v o b iho ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      split at h
      next hb => cases h; exact .parts (iho _ _ hc) (ihb _ _ hb)
      next => cases h
    next => cases h
  | Exists v a b ih =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hb => cases h; exact .exists_ hx (ih _ _ hb)
      next => cases h
    next => cases h
  | ForAll v a b ih =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hb => cases h; exact .forAll hx (ih _ _ hb)
      next => cases h
    next => cases h
  | Distinct v o a f s ihf ihs =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hk => cases h; exact .distinct hx (ihf _ _ hk.1) (ihs _ _ hk.2)
      next => cases h
    next => cases h
  | AllDistinct ps =>
    intro t h
    simp only [infer] at h
    split at h
    next => cases h
    next p rest hps =>
      split at h
      next u hu =>
        split at h
        next hall =>
          cases h
          exact .allDistinct hps hu (fun q hq => by
            have := List.all_eq_true.mp hall q hq
            simpa using this)
        next => cases h
      next => cases h
  | Choice c a b ihc iha ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next u hu =>
      split at h
      next hk => cases h; exact .choice (ihc _ _ hk.1) (iha _ _ hu) (ihb _ _ hk.2)
      next => cases h
    next => cases h
  | Accumulate v a b ih =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hb => cases h; exact .accumulate hx (ih _ _ hb)
      next => cases h
    next => cases h
  | Repeat v s st u n ihs ihst ihu =>
    intro t h
    simp only [infer] at h
    split at h
    next hk => cases h; exact .repeat_ (ihs _ _ hk.1) (ihst _ _ hk.2.1) (ihu _ _ hk.2.2)
    next => cases h
  | Concat a b iha ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next hk => cases h; exact .concat (iha _ _ hk.1) (ihb _ _ hk.2)
    next => cases h
  | Slice x s e ihx ihs ihe =>
    intro t h
    simp only [infer] at h
    split at h
    next hk => cases h; exact .slice (ihx _ _ hk.1) (ihs _ _ hk.2.1) (ihe _ _ hk.2.2)
    next => cases h
  | Lowercase x ih =>
    intro t h
    simp only [infer] at h
    split at h
    next hk => cases h; exact .lowercase (ih _ _ hk)
    next => cases h
  | Spell v i x b ihx ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next hk => cases h; exact .spell (ihx _ _ hk.1) (ihb _ _ hk.2)
    next => cases h
  | Consecutive v n a b ih =>
    intro t h
    simp only [infer] at h
    split at h
    next x hx =>
      split at h
      next hb => cases h; exact .consecutive hx (ih _ _ hb)
      next => cases h
    next => cases h
  | EachWord all v x b ihx ihb =>
    intro t h
    simp only [infer] at h
    split at h
    next hk => cases h; exact .eachWord (ihx _ _ hk.1) (ihb _ _ hk.2)
    next => cases h
  | OneOf val o ps ihv iho =>
    intro t h
    simp only [infer] at h
    split at h
    next c hc =>
      split at h
      next => cases h
      next p rest hps =>
        split at h
        next u hu =>
          split at h
          next w hw =>
            split at h
            next hk =>
              cases h
              exact .oneOf (iho _ _ hc) hps hu (fun q hq => by
                have := List.all_eq_true.mp hk.1 q hq
                simpa using this) (ihv _ _ hw) hk.2
            next => cases h
          next => cases h
        next => cases h
    next => cases h

end Qed.Expressions
