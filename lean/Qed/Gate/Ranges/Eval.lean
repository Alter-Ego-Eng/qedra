/-
Intervals of integers and the meaning of expressions (`eval`), on which the
range rules (`Qed.Gate.Ranges`) are proved sound.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions
import Qed.Gate.Ranges.Decimals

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
  | bool (b : Bool)
  | text (s : String)
  | enum (l : Id)
  /-- Another object of the population, by its number (step 28d). -/
  | obj (o : Nat)
  deriving DecidableEq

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

/-- Whether `part` occurs in `text`. -/
def textContains (text part : String) : Bool :=
  part.isEmpty || (text.splitOn part).length > 1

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
  -- Times are not integers.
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

def binop (op : BinaryOp) : Option Val → Option Val → Option Val
  | some (.int x), some (.int y) => intOp op x y
  | some (.bool x), some (.bool y) => boolOp op x y
  | some (.text x), some (.text y) => otherOp op (.text x) (.text y)
  | some (.enum x), some (.enum y) => otherOp op (.enum x) (.enum y)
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

/-- Integer, boolean, text and enumeration expressions. Decimals are not
evaluated here: ranges are integer ranges. -/
def eval : Env → Expr → Option Val
  | _, .IntLit v => some (.int v)
  | _, .BoolLit b => some (.bool b)
  | _, .StringLit s => some (.text s)
  | _, .EnumLit l => some (.enum l)
  | _, .DecimalLit _ => none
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
    let holds := fun o => eval (ρ.bind v (.obj o)) b == some (.bool true)
    some (.bool (if all then (ρ.link e).all holds else (ρ.link e).any holds))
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
  | ρ, .Presence v p => some (.bool ((eval ρ v).isSome == p))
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
    | some (.text a), some (.text b) => some (.bool (textContains a b))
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
    (ρ.list a).map fun xs => .bool (xs.any fun x => eval (ρ.bind v x) b == some (.bool true))
  | ρ, .ForAll v a b =>
    (ρ.list a).map fun xs => .bool (xs.all fun x => eval (ρ.bind v x) b == some (.bool true))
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

theorem binop_int {op : BinaryOp} {a b : Option Val} {v : Int}
    (h : binop op a b = some (.int v)) :
    ∃ x y, a = some (.int x) ∧ b = some (.int y) ∧ intOp op x y = some (.int v) := by
  match a, b with
  | some (.int x), some (.int y) => exact ⟨x, y, rfl, rfl, h⟩
  | some (.bool x), some (.bool y) => cases op <;> simp [binop, boolOp] at h
  | some (.text x), some (.text y) => cases op <;> simp [binop, otherOp] at h
  | some (.enum x), some (.enum y) => cases op <;> simp [binop, otherOp] at h
  | none, _ => simp [binop] at h
  | some (.int _), none | some (.bool _), none | some (.text _), none
  | some (.enum _), none => simp [binop] at h
  | some (.int _), some (.bool _) | some (.int _), some (.text _)
  | some (.int _), some (.enum _) | some (.bool _), some (.int _)
  | some (.bool _), some (.text _) | some (.bool _), some (.enum _)
  | some (.text _), some (.int _) | some (.text _), some (.bool _)
  | some (.text _), some (.enum _) | some (.enum _), some (.int _)
  | some (.enum _), some (.bool _) | some (.enum _), some (.text _) => simp [binop] at h

theorem binop_intR {op : BinaryOp} {a : Option Val} {k : Int} {t : Val}
    (h : binop op a (some (.int k)) = some t) :
    ∃ x, a = some (.int x) ∧ intOp op x k = some t := by
  match a with
  | some (.int x) => exact ⟨x, rfl, h⟩
  | none | some (.bool _) | some (.text _) | some (.enum _) => simp [binop] at h

theorem binop_intL {op : BinaryOp} {b : Option Val} {k : Int} {t : Val}
    (h : binop op (some (.int k)) b = some t) :
    ∃ y, b = some (.int y) ∧ intOp op k y = some t := by
  match b with
  | some (.int y) => exact ⟨y, rfl, h⟩
  | none | some (.bool _) | some (.text _) | some (.enum _) => simp [binop] at h

theorem binop_and {a b : Option Val} (h : binop .And a b = some (.bool true)) :
    a = some (.bool true) ∧ b = some (.bool true) := by
  match a, b with
  | some (.bool x), some (.bool y) =>
    cases x <;> cases y <;> simp [binop, boolOp] at h ⊢
  | some (.int x), some (.int y) => simp [binop, intOp] at h
  | some (.text x), some (.text y) => simp [binop, otherOp] at h
  | some (.enum x), some (.enum y) => simp [binop, otherOp] at h
  | none, _ => simp [binop] at h
  | some (.int _), none | some (.bool _), none | some (.text _), none
  | some (.enum _), none => simp [binop] at h
  | some (.int _), some (.bool _) | some (.int _), some (.text _)
  | some (.int _), some (.enum _) | some (.bool _), some (.int _)
  | some (.bool _), some (.text _) | some (.bool _), some (.enum _)
  | some (.text _), some (.int _) | some (.text _), some (.bool _)
  | some (.text _), some (.enum _) | some (.enum _), some (.int _)
  | some (.enum _), some (.bool _) | some (.enum _), some (.text _) => simp [binop] at h

end Qed.Ranges
