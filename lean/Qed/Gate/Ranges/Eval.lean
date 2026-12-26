/-
Intervals of integers and the meaning of expressions (`eval`), on which the
range rules (`Qed.Gate.Ranges`) are proved sound.

A decimal is a value of its own (`Val.dec`, a fraction, exact): what a rule
proves of every value of an expression holds of decimals too. Its first
version gave decimals no value, and every theorem was silently true of them:
the gate read `greater than 0` of a decimal as `at least 1`.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions
import Qed.Gate.Ranges.DecimalsSound

namespace Qed.Ranges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-! ## Intervals -/

structure Iv where
  lo : Int
  hi : Int
  deriving DecidableEq, Repr

def Iv.has (i : Iv) (v : Int) : Prop := i.lo ≤ v ∧ v ≤ i.hi

/-- `i` lies within `j`. -/
def Iv.within (i j : Iv) : Prop := j.lo ≤ i.lo ∧ i.hi ≤ j.hi

instance (i j : Iv) : Decidable (i.within j) := by unfold Iv.within; infer_instance

/-- The whole numbers a range holds: an integer's bounds; a decimal's
rounded inwards, a whole bound that is excluded left out (`greater than 0.5
and at most 2` holds 1 and 2, `greater than 0 and less than 1` none), a
missing bound the end of 64-bit integers, which the IR holds (`at least 0`
holds 0 to 9223372036854775807). The integer values set to a ranged
decimal are checked against it. -/
def ofRange (r : Range) : Iv :=
  let s := r.scale
  ⟨if r.unbounded = some .Below then -9223372036854775808
   else -((-r.min) / s) + (if r.minExcluded ∧ r.min % s = 0 then 1 else 0),
   if r.unbounded = some .Above then 9223372036854775807
   else r.max / s - (if r.maxExcluded ∧ r.max % s = 0 then 1 else 0)⟩

/-- 32-bit two's complement integers: the width of intermediate results. -/
def int32 : Iv := ⟨-2147483648, 2147483647⟩

def addIv (i j : Iv) : Iv := ⟨i.lo + j.lo, i.hi + j.hi⟩
def subIv (i j : Iv) : Iv := ⟨i.lo - j.hi, i.hi - j.lo⟩
def negIv (i : Iv) : Iv := ⟨-i.hi, -i.lo⟩
def mulIv (i j : Iv) : Iv :=
  ⟨min (min (i.lo * j.lo) (i.lo * j.hi)) (min (i.hi * j.lo) (i.hi * j.hi)),
   max (max (i.lo * j.lo) (i.lo * j.hi)) (max (i.hi * j.lo) (i.hi * j.hi))⟩

theorem mul_side (a b x y : Int) (h1 : a ≤ x) (h2 : x ≤ b) :
    min (a * y) (b * y) ≤ x * y ∧ x * y ≤ max (a * y) (b * y) := by
  rcases Int.le_total 0 y with hy | hy
  · have p1 := Int.mul_le_mul_of_nonneg_right h1 hy
    have p2 := Int.mul_le_mul_of_nonneg_right h2 hy
    generalize a * y = p at *
    generalize b * y = q at *
    generalize x * y = r at *
    omega
  · have p1 := Int.mul_le_mul_of_nonpos_right h1 hy
    have p2 := Int.mul_le_mul_of_nonpos_right h2 hy
    generalize a * y = p at *
    generalize b * y = q at *
    generalize x * y = r at *
    omega

theorem mulIv_sound {i j : Iv} {x y : Int} (hx : i.has x) (hy : j.has y) :
    (mulIv i j).has (x * y) := by
  obtain ⟨hx1, hx2⟩ := hx
  obtain ⟨hy1, hy2⟩ := hy
  have A := mul_side i.lo i.hi x y hx1 hx2
  have B := mul_side j.lo j.hi y i.lo hy1 hy2
  have C := mul_side j.lo j.hi y i.hi hy1 hy2
  rw [Int.mul_comm j.lo i.lo, Int.mul_comm j.hi i.lo, Int.mul_comm y i.lo] at B
  rw [Int.mul_comm j.lo i.hi, Int.mul_comm j.hi i.hi, Int.mul_comm y i.hi] at C
  unfold mulIv Iv.has
  simp only
  generalize i.lo * y = p at *
  generalize i.hi * y = q at *
  generalize x * y = r at *
  generalize i.lo * j.lo = s1 at *
  generalize i.lo * j.hi = s2 at *
  generalize i.hi * j.lo = s3 at *
  generalize i.hi * j.hi = s4 at *
  omega

/-! ## Values and evaluation (semantics) -/

inductive Val where
  | int (v : Int)
  /-- A decimal, exactly: a fraction. -/
  | dec (q : Rat)
  | bool (b : Bool)
  | text (s : String)
  | enum (l : Id)
  /-- Another object of the population, by its number (step 28d). -/
  | obj (o : Nat)
  /-- A moment or a date, as a position in time. -/
  | time (t : Int)
  deriving DecidableEq

/-- The number a value is: a whole number or a decimal. -/
def Val.num : Val → Option Rat
  | .int v => some (v : Rat)
  | .dec q => some q
  | _ => none

/-- A state: the values of attributes, of the event's parameters, and the
elements of list attributes. -/
structure Env where
  attr : Id → Option Val
  param : String → Option Val
  list : Id → Option (List Val)
  /-- The values of attributes before the event (`the X before the event`,
  in a postcondition). -/
  pre : Id → Option Val := fun _ => none
  /-- The value of a call of an operation that calls itself (step 35b), the
  only calls left after expansion: any function of the call, so the gate's
  results hold whatever the operation computes within its contract
  (`Fits.result`). -/
  call : Id → ExprList → Option Val := fun _ _ => none
  /-- The population the object lives in (step 28d): the objects at each
  far end of an association from this object, the objects at each far end
  from another object, and the attribute values of other objects. -/
  link : Id → List Nat := fun _ => []
  objLink : Nat → Id → List Nat := fun _ _ => []
  objAttr : Nat → Id → Option Val := fun _ _ => none

/-- The state seen by a quantifier's condition: the element named like a
parameter. -/
def Env.bind (ρ : Env) (v : String) (x : Val) : Env :=
  { ρ with param := fun p => if p = v then some x else ρ.param p }

/-- The largest (smallest) of `m` and integers, by `max` (`min`). -/
def extFrom (largest : Bool) : Int → List Val → Option Int
  | m, [] => some m
  | m, .int v :: xs => extFrom largest (if largest then max m v else min m v) xs
  | _, _ :: _ => none

/-- `the largest (smallest) of a list`: of its elements, `empty` when it has
none. -/
def extremeVals (largest : Bool) (empty : Int) : List Val → Option Int
  | [] => some empty
  | .int v :: xs => extFrom largest v xs
  | _ :: _ => none

/-- The sum of a list of integers; undefined if an element is not an integer. -/
def sumVals : List Val → Option Int
  | [] => some 0
  | .int v :: xs => (sumVals xs).map (v + ·)
  | _ :: _ => none

def intOp (op : BinaryOp) (x y : Int) : Option Val :=
  match op with
  | .Add => some (.int (x + y))
  | .Sub => some (.int (x - y))
  | .Mul => some (.int (x * y))
  | .Lt => some (.bool (decide (x < y)))
  | .Le => some (.bool (decide (x ≤ y)))
  | .Gt => some (.bool (decide (x > y)))
  | .Ge => some (.bool (decide (x ≥ y)))
  | .Eq => some (.bool (decide (x = y)))
  | .Ne => some (.bool (decide (x ≠ y)))
  -- A quotient is a decimal; a power that is not a product (those are
  -- expanded before the gate) too: not integer values.
  -- Times are not integers (`timeOp`).
  | .And | .Or | .Div | .Pow | .Earlier | .Later => none

def boolOp (op : BinaryOp) (x y : Bool) : Option Val :=
  match op with
  | .And => some (.bool (x && y))
  | .Or => some (.bool (x || y))
  | .Eq => some (.bool (decide (x = y)))
  | .Ne => some (.bool (decide (x ≠ y)))
  | _ => none

def otherOp (op : BinaryOp) (x y : Val) : Option Val :=
  match op with
  | .Eq => some (.bool (decide (x = y)))
  | .Ne => some (.bool (decide (x ≠ y)))
  | _ => none

/-- Two times: `is before`, `is after`, and equality. -/
def timeOp (op : BinaryOp) (x y : Int) : Option Val :=
  match op with
  | .Earlier => some (.bool (decide (x < y)))
  | .Later => some (.bool (decide (y < x)))
  | .Eq => some (.bool (decide (x = y)))
  | .Ne => some (.bool (decide (x ≠ y)))
  | _ => none

/-- Operators on two numbers when one is a decimal. A quotient and a power
have no value here: targets round them. -/
def decOp (op : BinaryOp) (x y : Rat) : Option Val :=
  match op with
  | .Add => some (.dec (x + y))
  | .Sub => some (.dec (x - y))
  | .Mul => some (.dec (x * y))
  | .Lt => some (.bool (decide (x < y)))
  | .Le => some (.bool (decide (x ≤ y)))
  | .Gt => some (.bool (decide (y < x)))
  | .Ge => some (.bool (decide (y ≤ x)))
  | .Eq => some (.bool (decide (x = y)))
  | .Ne => some (.bool (decide (x ≠ y)))
  | .And | .Or | .Div | .Pow | .Earlier | .Later => none

/-- An operator on the values of both sides. -/
def valOp (op : BinaryOp) : Val → Val → Option Val
  | .int x, .int y => intOp op x y
  | .int x, .dec y => decOp op x y
  | .dec x, .int y => decOp op x y
  | .dec x, .dec y => decOp op x y
  | .bool x, .bool y => boolOp op x y
  | .text x, .text y => otherOp op (.text x) (.text y)
  | .enum x, .enum y => otherOp op (.enum x) (.enum y)
  | .time x, .time y => timeOp op x y
  | _, _ => none

/-- A binary operator. `and` and `or` read their right side only when the
left does not decide, as generated code does: `the number of the readings is
0 or the last of the readings is at most 5` holds of an empty list. -/
def binop (op : BinaryOp) (a b : Option Val) : Option Val :=
  match op, a with
  | .And, some (.bool false) => some (.bool false)
  | .Or, some (.bool true) => some (.bool true)
  | _, _ => match a, b with
    | some x, some y => valOp op x y
    | _, _ => none

/-- Whether a text has a shape (`QedRules`, shared with generated rules). -/
def textShape : TextShape → String → Bool
  | .CapitalFirst, s => QedRules.capitalFirst s
  | .LowercaseFirst, s => QedRules.lowercaseFirst s
  | .LettersAndDigits, s => QedRules.lettersAndDigits s
  | .DigitFirst, s => QedRules.digitFirst s

/-- `n` rounds of `f` from `x`: what a value computed in rounds reaches. -/
def rounds (f : Val → Option Val) : Nat → Val → Option Val
  | 0, x => some x
  | n + 1, x => (f x).bind (rounds f n)

/-- A round reaches a value it stays at: then every later round stays. -/
theorem rounds_fix {f : Val → Option Val} {x : Val} (h : f x = some x) :
    ∀ n, rounds f n x = some x
  | 0 => rfl
  | n + 1 => by simp only [rounds, h, Option.bind_some]; exact rounds_fix h n

/-- `f` of each value, when it has one for every value. -/
def evalEach (f : Val → Option Val) : List Val → Option (List Val)
  | [] => some []
  | x :: xs => (f x).bind fun y => (evalEach f xs).map (y :: ·)

theorem evalEach_length {f : Val → Option Val} :
    ∀ (xs ys : List Val), evalEach f xs = some ys → ys.length = xs.length
  | [], ys, h => by simp [evalEach] at h; subst h; rfl
  | x :: xs, ys, h => by
    simp only [evalEach, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨y, _, zs, hzs, rfl⟩ := h
    simp [evalEach_length xs zs hzs]

theorem evalEach_mem {f : Val → Option Val} :
    ∀ (xs ys : List Val), evalEach f xs = some ys → ∀ y ∈ ys, ∃ x ∈ xs, f x = some y
  | [], ys, h, y, hy => by simp [evalEach] at h; subst h; cases hy
  | x :: xs, ys, h, y, hy => by
    simp only [evalEach, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    cases hy with
    | head => exact ⟨x, List.mem_cons_self .., hz⟩
    | tail _ hy =>
      obtain ⟨x', hx', h'⟩ := evalEach_mem xs zs hzs y hy
      exact ⟨x', List.mem_cons_of_mem _ hx', h'⟩

/-- The texts made for each character and its position, one after the other
(`(the concatenation, for each character …)`, step 35e). -/
def spellEach (f : Char → Int → Option String) : List (Char × Nat) → Option String
  | [] => some ""
  | (c, k) :: r => (f c k).bind fun x => (spellEach f r).map (x ++ ·)

/-- The text a value gives, if it gives one. -/
def asText : Option Val → Option String
  | some (.text s) => some s
  | _ => none

/-- The truth value a value gives, if it gives one. -/
def asBool : Option Val → Option Bool
  | some (.bool b) => some b
  | _ => none

theorem asBool_some {o : Option Val} {b : Bool} (h : asBool o = some b) : o = some (.bool b) := by
  unfold asBool at h
  split at h
  · cases h; rfl
  · cases h

/-- The value of an expression in a state: none where it has none (an
optional value not given, the last of an empty list) or where the gate does
not model it. -/
def eval : Env → Expr → Option Val
  | _, .IntLit v => some (.int v)
  | _, .BoolLit b => some (.bool b)
  | _, .StringLit s => some (.text s)
  | _, .EnumLit l => some (.enum l)
  | _, .DecimalLit s => (parseDecimal s).map fun d => .dec d.val
  | _, .DerivedRef _ => none
  -- A call of an operation that calls itself: known by its contract only
  -- (others are expanded into their cases before the gate).
  | ρ, .Invoke o args => ρ.call o args
  -- Another object of the population (step 28d): the one object at a far
  -- end, none when the end holds no object.
  | ρ, .Member x a =>
    match eval ρ x with
    | some (.obj o) => ρ.objAttr o a
    | _ => none
  | ρ, .Linked e =>
    match ρ.link e with
    | [o] => some (.obj o)
    | _ => none
  | ρ, .LinkedFrom x e =>
    match eval ρ x with
    | some (.obj o) =>
      match ρ.objLink o e with
      | [p] => some (.obj p)
      | _ => none
    | _ => none
  -- The objects of a far end holding a list.
  | ρ, .LinkedCount e => some (.int (ρ.link e).length)
  | ρ, .LinkedEach all v e b =>
    let holds := fun o => asBool (eval (ρ.bind v (.obj o)) b)
    (if all then seqAll holds (ρ.link e) else seqAny holds (ρ.link e)).map .bool
  | ρ, .LinkedSum v e b =>
    (evalEach (fun x => eval (ρ.bind v x) b) ((ρ.link e).map .obj)).bind fun ys =>
      (sumVals ys).map .int
  -- An optional value is given when it has a value; a new object's optional
  -- value without an initial value is absent. A value of another object is
  -- given when that object is there and has it.
  | ρ, .Presence (.Member x a) p =>
    match eval ρ x with
    | some (.obj o) => some (.bool ((ρ.objAttr o a).isSome == p))
    | _ => none
  | ρ, .Presence (.AttrRef a) p => some (.bool ((ρ.attr a).isSome == p))
  | ρ, .Presence (.ParamRef q) p => some (.bool ((ρ.param q).isSome == p))
  | ρ, .Presence (.Linked e) p => some (.bool ((!(ρ.link e).isEmpty) == p))
  | ρ, .Presence (.LinkedFrom x e) p =>
    match eval ρ x with
    | some (.obj o) => some (.bool ((!(ρ.objLink o e).isEmpty) == p))
    | _ => none
  -- Whether a calculation has a value is not said here.
  | _, .Presence _ _ => none
  -- Another object's list: unknown here, like its values.
  | _, .ElementsOf _ _ _ _ _ => none
  | _, .Parts _ _ _ _ => none
  -- Lists of objects are not in the gate's environment.
  | _, .Reachable _ _ _ _ _ => none
  | _, .Distinct _ _ _ _ _ => none
  | _, .AllDistinct _ => none
  -- Undecided as well, like `are distinct` (step 28c): qed's own rules
  -- use them, and generated code decides them.
  | _, .Consecutive _ _ _ _ => none
  | _, .EachWord _ _ _ _ => none
  | _, .OneOf _ _ _ => none
  -- The kind of another object: unknown here, like its lists (step 58).
  | _, .KindTest _ _ => none
  | ρ, .TextTest t sh =>
    match eval ρ t with
    | some (.text s) => some (.bool (textShape sh s))
    | _ => none
  | ρ, .AttrRef a => ρ.attr a
  | ρ, .ParamRef p => ρ.param p
  | ρ, .Before a => ρ.pre a
  | ρ, .Unary .Neg e =>
    match eval ρ e with
    | some (.int v) => some (.int (-v))
    | some (.dec q) => some (.dec (-q))
    | _ => none
  | ρ, .Unary .Not e =>
    match eval ρ e with
    | some (.bool b) => some (.bool (!b))
    | _ => none
  | ρ, .Binary op l r => binop op (eval ρ l) (eval ρ r)
  | ρ, .Count a => (ρ.list a).map fun xs => .int xs.length
  | ρ, .Sum a => (ρ.list a).bind fun xs => (sumVals xs).map .int
  | ρ, .Extreme a w k =>
    (ρ.list a).bind fun xs => (extremeVals (w == .Largest) k xs).map .int
  -- No element of an empty list: the gate accepts `the first of` only where
  -- a condition shows the list is not empty (step 27).
  | ρ, .EndOf a w =>
    (ρ.list a).bind fun xs => if w == .First then xs.head? else xs.getLast?
  | ρ, .Length e =>
    match eval ρ e with
    | some (.text s) => some (.int s.length)
    | _ => none
  -- A negative exponent has no integer power: no value.
  | ρ, .PowerOfTwo e =>
    match eval ρ e with
    | some (.int n) => if 0 ≤ n then some (.int (2 ^ n.toNat)) else none
    | _ => none
  -- A conversion: the value times its factor (`lean/Qed/Gate/Units.lean`
  -- checks the factor).
  | ρ, .Convert e _ f =>
    match eval ρ e with
    | some (.int n) => some (.int (n * f))
    | _ => none
  -- A formula (step 57) is its body. The floor and the ceiling of a
  -- quotient of integers are integers; the absolute value, minimum and
  -- maximum of several are expanded before the gate. The rest is decimal.
  | ρ, .Formula e => eval ρ e
  | ρ, .Apply .Floor (.Binary .Div l r) .nil =>
    match eval ρ l, eval ρ r with
    | some (.int a), some (.int b) => if b = 0 then none else some (.int (Int.fdiv a b))
    | _, _ => none
  | ρ, .Apply .Ceiling (.Binary .Div l r) .nil =>
    match eval ρ l, eval ρ r with
    | some (.int a), some (.int b) => if b = 0 then none else some (.int (-Int.fdiv (-a) b))
    | _, _ => none
  -- The floor and ceiling of `x` by `d`, as `⌊x / k⌋` is expanded
  -- (`qed_model::formulas`).
  | ρ, .Apply .Floor x (.cons d .nil) =>
    match eval ρ x, eval ρ d with
    | some (.int a), some (.int b) => if b = 0 then none else some (.int (Int.fdiv a b))
    | _, _ => none
  | ρ, .Apply .Ceiling x (.cons d .nil) =>
    match eval ρ x, eval ρ d with
    | some (.int a), some (.int b) => if b = 0 then none else some (.int (-Int.fdiv (-a) b))
    | _, _ => none
  | ρ, .Apply .Abs x .nil =>
    match eval ρ x with
    | some (.int a) => some (.int a.natAbs)
    | _ => none
  | ρ, .Apply .Floor x .nil | ρ, .Apply .Ceiling x .nil | ρ, .Apply .Min x .nil
  | ρ, .Apply .Max x .nil =>
    match eval ρ x with
    | some (.int a) => some (.int a)
    | _ => none
  | _, .Apply _ _ _ => none
  | ρ, .Contains t p =>
    match eval ρ t, eval ρ p with
    | some (.text a), some (.text b) => some (.bool (QedRules.contains a b))
    | _, _ => none
  -- Texts made from texts (step 35e).
  | ρ, .Concat a b =>
    match eval ρ a, eval ρ b with
    | some (.text x), some (.text y) => some (.text (x ++ y))
    | _, _ => none
  | ρ, .Slice t s e =>
    match eval ρ t, eval ρ s, eval ρ e with
    | some (.text x), some (.int i), some (.int j) => some (.text (QedRules.slice x i j))
    | _, _, _ => none
  | ρ, .Lowercase t =>
    match eval ρ t with
    | some (.text x) => some (.text (QedRules.lowercase x))
    | _ => none
  -- A text made character by character: the value for each character (a
  -- text of one character) and its position, counted from 1.
  | ρ, .Spell v i t b =>
    match eval ρ t with
    | some (.text x) =>
      (spellEach (fun c k => asText (eval ((ρ.bind v (.text (String.singleton c))).bind i (.int k)) b))
        (x.toList.zipIdx 1)).map .text
    | _ => none
  | ρ, .Exists v a b =>
    (ρ.list a).bind fun xs => (seqAny (fun x => asBool (eval (ρ.bind v x) b)) xs).map .bool
  | ρ, .ForAll v a b =>
    (ρ.list a).bind fun xs => (seqAll (fun x => asBool (eval (ρ.bind v x) b)) xs).map .bool
  | ρ, .Choice c a b =>
    match eval ρ c with
    | some (.bool true) => eval ρ a
    | some (.bool false) => eval ρ b
    | _ => none
  -- A sum over a list: of the value of each element.
  | ρ, .Accumulate v a b =>
    (ρ.list a).bind fun xs =>
      (evalEach (fun x => eval (ρ.bind v x) b) xs).bind fun ys => (sumVals ys).map .int
  -- A value computed in rounds: each round, an integer stays once the stop
  -- condition holds, else becomes the step.
  | ρ, .Repeat v s st u n =>
    (eval ρ s).bind (rounds (fun x =>
      match x with
      | .int _ =>
        match eval (ρ.bind v x) u with
        | some (.bool true) => some x
        | some (.bool false) => eval (ρ.bind v x) st
        | _ => none
      | _ => none) n.toNat)

/-- One round of a value computed in rounds (`eval` of `Repeat`). -/
def roundStep (ρ : Env) (v : String) (st u : Expr) : Val → Option Val
  | .int a =>
    match eval (ρ.bind v (.int a)) u with
    | some (.bool true) => some (.int a)
    | some (.bool false) => eval (ρ.bind v (.int a)) st
    | _ => none
  | _ => none

theorem eval_repeat {ρ : Env} {v : String} {s st u : Expr} {n : Int} :
    eval ρ (.Repeat v s st u n) = (eval ρ s).bind (rounds (roundStep ρ v st u) n.toNat) := by
  simp only [eval]
  congr
  funext x
  cases x <;> rfl

/-! ## Operators -/

/-- Two values and the operator on them, unless `and` or `or` stops at its
left side. -/
theorem binop_some {op : BinaryOp} {a b : Option Val} {w : Val} (h : binop op a b = some w) :
    (op = .And ∧ a = some (.bool false) ∧ w = .bool false)
    ∨ (op = .Or ∧ a = some (.bool true) ∧ w = .bool true)
    ∨ ∃ x y, a = some x ∧ b = some y ∧ valOp op x y = some w := by
  unfold binop at h
  split at h
  next => simp only [Option.some.injEq] at h; exact .inl ⟨rfl, rfl, h.symm⟩
  next => simp only [Option.some.injEq] at h; exact .inr (.inl ⟨rfl, rfl, h.symm⟩)
  next =>
    split at h
    next x y _ _ => exact .inr (.inr ⟨x, y, rfl, rfl, h⟩)
    next => cases h

theorem binop_vals {op : BinaryOp} {x y : Val} (h1 : op ≠ .And) (h2 : op ≠ .Or) :
    binop op (some x) (some y) = valOp op x y := by
  cases op <;> first | rfl | exact absurd rfl h1 | exact absurd rfl h2

theorem binop_strict {op : BinaryOp} {a b : Option Val} {w : Val} (h1 : op ≠ .And) (h2 : op ≠ .Or)
    (h : binop op a b = some w) : ∃ x y, a = some x ∧ b = some y ∧ valOp op x y = some w := by
  rcases binop_some h with ⟨h, _⟩ | ⟨h, _⟩ | h
  · exact absurd h h1
  · exact absurd h h2
  · exact h

@[simp] theorem binop_ints (op : BinaryOp) (x y : Int) :
    binop op (some (.int x)) (some (.int y)) = intOp op x y := by
  cases op <;> rfl

theorem binop_and {a b : Option Val} (h : binop .And a b = some (.bool true)) :
    a = some (.bool true) ∧ b = some (.bool true) := by
  rcases binop_some h with ⟨_, _, h⟩ | ⟨h, _⟩ | ⟨x, y, rfl, rfl, h⟩
  · cases h
  · cases h
  · cases x <;> cases y <;> simp_all [valOp, intOp, decOp, boolOp, otherOp, timeOp]

theorem binop_or_false {a b : Option Val} (h : binop .Or a b = some (.bool false)) :
    a = some (.bool false) ∧ b = some (.bool false) := by
  rcases binop_some h with ⟨h, _⟩ | ⟨_, _, h⟩ | ⟨x, y, rfl, rfl, h⟩
  · cases h
  · cases h
  · cases x <;> cases y <;> simp_all [valOp, intOp, decOp, boolOp, otherOp, timeOp]

/-- Operators whose value on two numbers is a comparison. -/
def isCmp : BinaryOp → Bool
  | .Lt | .Le | .Gt | .Ge | .Eq | .Ne => true
  | _ => false

/-- A comparison of two numbers, whole or decimal, is one of fractions. -/
theorem valOp_num {op : BinaryOp} (hop : isCmp op = true) {x y : Val} {p q : Rat}
    (hx : x.num = some p) (hy : y.num = some q) : valOp op x y = decOp op p q := by
  cases x <;> cases y <;> simp only [Val.num, Option.some.injEq, reduceCtorEq] at hx hy <;>
    subst hx <;> subst hy <;> try rfl
  cases op <;> simp [isCmp] at hop <;>
    simp [valOp, intOp, decOp, Rat.intCast_lt_intCast, Rat.intCast_le_intCast]

/-- An order holds of two numbers only. -/
theorem valOp_order {op : BinaryOp} (hop : op = .Lt ∨ op = .Le ∨ op = .Gt ∨ op = .Ge) {x y w : Val}
    (h : valOp op x y = some w) : ∃ p q, x.num = some p ∧ y.num = some q := by
  rcases hop with rfl | rfl | rfl | rfl <;> cases x <;> cases y <;>
    simp [valOp, boolOp, otherOp, timeOp] at h <;> exact ⟨_, _, rfl, rfl⟩

/-- A number equals or differs from numbers only. -/
theorem valOp_num_l {op : BinaryOp} {x y w : Val} {p : Rat} (hx : x.num = some p)
    (h : valOp op x y = some w) : ∃ q, y.num = some q := by
  cases x <;> simp [Val.num] at hx <;> cases y <;> simp [valOp] at h <;> exact ⟨_, rfl⟩

theorem valOp_num_r {op : BinaryOp} {x y w : Val} {q : Rat} (hy : y.num = some q)
    (h : valOp op x y = some w) : ∃ p, x.num = some p := by
  cases y <;> simp [Val.num] at hy <;> cases x <;> simp [valOp] at h <;> exact ⟨_, rfl⟩

/-- The sum, the difference or the product. -/
def arithOf (op : BinaryOp) (p q : Rat) : Rat :=
  match op with
  | .Add => p + q
  | .Sub => p - q
  | _ => p * q

/-- Sums, differences and products are of numbers, and give their sum,
difference or product. -/
theorem valOp_arith {op : BinaryOp} (hop : op = .Add ∨ op = .Sub ∨ op = .Mul) {x y w : Val}
    (h : valOp op x y = some w) :
    ∃ p q r, x.num = some p ∧ y.num = some q ∧ w.num = some r
      ∧ r = arithOf op p q := by
  rcases hop with rfl | rfl | rfl <;> cases x <;> cases y <;>
    simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, reduceCtorEq] at h <;>
    subst h <;> exact ⟨_, _, _, rfl, rfl, rfl, by simp [arithOf]⟩

end Qed.Ranges
