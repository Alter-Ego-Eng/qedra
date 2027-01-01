/-
Refinement (step 21e): procedures mean what the model's transitions mean.

Two semantics of an event, on an object and the event's arguments:
- `fire`, the model's: the parameters' ranges are checked; the first
  transition on the event, in the machine's order, whose source is the
  object's state and whose guard holds is taken; otherwise the event is
  refused when every transition from that state has a guard, and not
  allowed when none leaves it;
- `perform`, the procedure's: the arguments' ranges, then the first branch
  whose source is the state and whose condition holds, otherwise refused in
  the refused states and not allowed elsewhere.

`refines` proves they agree, for every object, arguments and outside world
(the operations a call invokes, the room in each list, the rules checked on
the result), for the procedure `Qed.Procedures.procedure` makes of an
event. With the procedure gate (`Qed.Procedures.check`), which compares
the procedures qed makes with these, an event run as its procedure does
what the model says.

Values are those of the expressions the gate types (integers, booleans,
enumeration values, texts and lists); decimals are not modelled here and
evaluate to nothing on both sides alike. `and` and `or` read their right
side only when needed, and values computed in rounds and sums over lists
are computed (step 56e: the simulator runs back to back with these
definitions, `Qed.Interpret`, and agrees with them on every model).
-/
import Qed.Procedures

namespace Qed.Refinement
open Qed Qed.IR Qed.Procedures
open Qed.Procedure (Value Branch Procedure Operator)

/-! ## Values and objects -/

inductive Val where
  | int (n : Int)
  | bool (b : Bool)
  | lit (id : Id)
  | text (s : String)
  | list (xs : List Val)
  deriving Repr, Inhabited

mutual
/-- Two values are the same. Written out, for the equality Lean derives for a
type that holds lists of itself is opaque: a proof about scenarios, which
compare values, would say nothing of it. -/
def Val.same : Val → Val → Bool
  | .int a, .int b => a == b
  | .bool a, .bool b => a == b
  | .lit a, .lit b => a == b
  | .text a, .text b => a == b
  | .list xs, .list ys => Val.sameAll xs ys
  | _, _ => false

def Val.sameAll : List Val → List Val → Bool
  | [], [] => true
  | x :: xs, y :: ys => Val.same x y && Val.sameAll xs ys
  | _, _ => false
end

instance : BEq Val := ⟨Val.same⟩

/-- An object: its state and the value of each attribute. -/
structure Obj where
  state : Id
  get : Id → Option Val

/-- The names in scope: the event's arguments and quantified elements,
innermost first. -/
abbrev Env := List (String × Val)

def lookup (env : Env) (n : String) : Option Val := (env.find? (·.1 == n)).map (·.2)

def isTrue : Option Val → Bool
  | some (.bool true) => true
  | _ => false

/-- The truth value a value gives, if it gives one. -/
def asBool : Option Val → Option Bool
  | some (.bool b) => some b
  | _ => none

/-- The operators, shared by both semantics. -/
def op1 : Operator → Val → Option Val
  | .Not, .bool b => some (.bool !b)
  | .Neg, .int n => some (.int (-n))
  | _, _ => none

def op2 : Operator → Val → Val → Option Val
  | .Add, .int a, .int b => some (.int (a + b))
  | .Sub, .int a, .int b => some (.int (a - b))
  | .Mul, .int a, .int b => some (.int (a * b))
  | .Eq, .int a, .int b => some (.bool (decide (a = b)))
  | .Eq, .bool a, .bool b => some (.bool (decide (a = b)))
  | .Eq, .lit a, .lit b => some (.bool (decide (a = b)))
  | .Eq, .text a, .text b => some (.bool (decide (a = b)))
  | .Ne, .int a, .int b => some (.bool (decide (a ≠ b)))
  | .Ne, .bool a, .bool b => some (.bool (decide (a ≠ b)))
  | .Ne, .lit a, .lit b => some (.bool (decide (a ≠ b)))
  | .Ne, .text a, .text b => some (.bool (decide (a ≠ b)))
  | .Lt, .int a, .int b => some (.bool (decide (a < b)))
  | .Le, .int a, .int b => some (.bool (decide (a ≤ b)))
  | .Gt, .int a, .int b => some (.bool (decide (a > b)))
  | .Ge, .int a, .int b => some (.bool (decide (a ≥ b)))
  | .And, .bool a, .bool b => some (.bool (a && b))
  | .Or, .bool a, .bool b => some (.bool (a || b))
  | _, _, _ => none

/-- A binary operator on the values of its sides: `and` and `or` read
their right side only when the left does not decide, as C's `&&` and `||`
do and as the simulator does, so `the number of the readings is equal to 0
or the last of the readings is …` holds of an empty list. -/
def bin (op : Operator) (a b : Option Val) : Option Val :=
  match op, a with
  | .And, some (.bool false) => some (.bool false)
  | .Or, some (.bool true) => some (.bool true)
  | _, _ => match a, b with
    | some x, some y => op2 op x y
    | _, _ => none

/-- The sum of whole numbers, none when one is not. -/
def sumOf (vs : List (Option Val)) : Option Val :=
  (vs.mapM fun (v : Option Val) => match v with | some (.int n) => some n | _ => none).map
    fun (ns : List Int) => Val.int ns.sum

/-- A value computed in rounds: the variable stays once `stop` holds,
else becomes `step`, for at most so many rounds. -/
def rounds (stop : Val → Option Val) (step : Val → Option Val) : Nat → Val → Option Val
  | 0, x => some x
  | n + 1, .int x => match stop (.int x) with
    | some (.bool true) => some (.int x)
    | some (.bool false) => (step (.int x)).bind (rounds stop step n)
    | _ => none
  | _ + 1, _ => none

def count : Option Val → Option Val
  | some (.list xs) => some (.int xs.length)
  | _ => none

def total : Option Val → Option Val
  | some (.list xs) =>
    (xs.mapM fun (v : Val) => match v with | .int n => some n | _ => none).map fun (ns : List Int) => Val.int ns.sum
  | _ => none

/-- The first or last element of a list; none when it is empty, which the
gate rules out where the model reads it (rule R.ListEnd). -/
def item (last : Bool) : Option Val → Option Val
  | some (.list xs) => if last then xs.getLast? else xs.head?
  | _ => none

/-- The largest (smallest) of a list of integers, `empty` when it has none. -/
def pick (largest : Bool) (empty : Int) : Option Val → Option Val
  | some (.list xs) =>
    (xs.mapM fun (v : Val) => match v with | .int n => some n | _ => none).map fun ns =>
      match ns with
      | [] => Val.int empty
      | n :: rest => Val.int (rest.foldl (if largest then max else min) n)
  | _ => none

def length : Option Val → Option Val
  | some (.text s) => some (.int s.length)
  | _ => none

/-- A conditional value: the chosen one when the condition holds. -/
def choose : Option Val → Option Val → Option Val → Option Val
  | some (.bool true), a, _ => a
  | some (.bool false), _, b => b
  | _, _, _ => none

def contains : Option Val → Option Val → Option Val
  | some (.text s), some (.text p) => some (.bool (QedRules.contains s p))
  | _, _ => none

/-! ## The model's expressions and the procedures' values -/

/-- An expression of the model on an object (`before`: the object before
the event, read by `the X before the event` in a postcondition). -/
def evalE (now : Obj) (before : Option Obj) (env : Env) : Expr → Option Val
  | .BoolLit b => some (.bool b)
  | .IntLit n => some (.int n)
  | .DecimalLit _ => none
  | .StringLit s => some (.text s)
  | .EnumLit l => some (.lit l)
  | .AttrRef a => now.get a
  | .ParamRef p => lookup env p
  -- Never reached: the gate reads models with derived values expanded.
  | .DerivedRef d => lookup env d
  -- Expanded into the operation's cases before the gate, as derived values.
  | .Invoke o _ => lookup env o
  -- A value computed in rounds, and a sum over a list (step 35c).
  | .Repeat v s st u n => (evalE now before env s).bind fun x =>
    rounds (fun y => evalE now before ((v, y) :: env) u)
      (fun y => evalE now before ((v, y) :: env) st) n.toNat x
  | .Accumulate v l b => match now.get l with
    | some (.list xs) => sumOf (xs.map fun x => evalE now before ((v, x) :: env) b)
    | _ => none
  -- Never reached either: fixed-size objects hold no other objects.
  | .Member _ a => lookup env a
  -- Never reached either: fixed-size targets refuse optional values.
  | .Presence _ _ => some (.bool false)
  | .ElementsOf _ _ _ _ _ => some (.bool false)
  | .Parts _ _ _ _ => some (.bool false)
  | .Reachable _ _ _ _ _ => some (.bool false)
  | .Distinct _ _ _ _ _ => some (.bool false)
  | .AllDistinct _ => some (.bool false)
  | .PowerOfTwo _ => some (.bool false)
  | .Linked _ | .LinkedFrom _ _ => some (.bool false)
  | .LinkedCount _ => some (.int 0)
  | .LinkedEach _ _ _ _ => some (.bool false)
  | .LinkedSum _ _ _ => some (.int 0)
  | .TextTest _ _ => some (.bool false)
  -- Never reached either: fixed-size targets refuse class hierarchies.
  | .KindTest _ _ => some (.bool false)
  -- Never reached either: fixed-size targets refuse texts made from texts.
  | .Concat _ _ | .Slice _ _ _ | .Lowercase _ | .Spell _ _ _ _ => some (.bool false)
  -- Never reached either: fixed-size targets refuse the next element, the
  -- words of a text and `is one of` (step 28c).
  | .Consecutive _ _ _ _ | .EachWord _ _ _ _ | .OneOf _ _ _ => some (.bool false)
  | .Unary op x => (evalE now before env x).bind (op1 (unary op))
  -- A formula means its body (step 57). Never reached either: quotients,
  -- powers and functions are expanded before the gate, or refused by
  -- fixed-size targets (`qed_model::formulas`).
  | .Formula e => evalE now before env e
  | .Binary .Div _ _ | .Binary .Pow _ _ => some (.bool false)
  | .Apply _ _ _ => some (.bool false)
  | .Binary op l r => bin (binary op) (evalE now before env l) (evalE now before env r)
  | .Count l => count (now.get l)
  | .Sum l => total (now.get l)
  | .Extreme l w k => pick (w == .Largest) k (now.get l)
  | .EndOf l w => item (w == .Last) (now.get l)
  | .Length t => length (evalE now before env t)
  -- A conversion: the value times its factor.
  | .Convert e _ f => match evalE now before env e with
    | some a => op2 (binary .Mul) a (.int f)
    | none => none
  | .Contains t p => contains (evalE now before env t) (evalE now before env p)
  | .Exists v l b => match now.get l with
    | some (.list xs) => (seqAny (fun x => asBool (evalE now before ((v, x) :: env) b)) xs).map .bool
    | _ => none
  | .ForAll v l b => match now.get l with
    | some (.list xs) => (seqAll (fun x => asBool (evalE now before ((v, x) :: env) b)) xs).map .bool
    | _ => none
  | .Before a => before.bind (·.get a)
  | .Choice c a b =>
    choose (evalE now before env c) (evalE now before env a) (evalE now before env b)

/-- A value of a procedure, read the same way. Values only rewrites make
(positions, choices, loops) are outside this semantics. -/
def evalV (now : Obj) (before : Option Obj) (env : Env) : Value → Option Val
  | .Truth b => some (.bool b)
  | .Constant n => some (.int n)
  | .Fraction _ => none
  | .Text s => some (.text s)
  | .Literal l => some (.lit l)
  | .Field a => now.get a
  | .Name p => lookup env p
  -- A call of an operation that calls itself, as `evalE` reads `Invoke`:
  -- fixed-size targets, whose procedures this gate compares, refuse them.
  | .Apply o _ => lookup env o
  | .Repeat v s st u n _ _ _ => (evalV now before env s).bind fun x =>
    rounds (fun y => evalV now before ((v, y) :: env) u)
      (fun y => evalV now before ((v, y) :: env) st) n.toNat x
  | .Accumulate v l b _ _ => match now.get l with
    | some (.list xs) => sumOf (xs.map fun x => evalV now before ((v, x) :: env) b)
    | _ => none
  | .Unary op x => (evalV now before env x).bind (op1 op)
  | .Binary op l r => bin op (evalV now before env l) (evalV now before env r)
  | .Count l => count (now.get l)
  | .Total l => total (now.get l)
  | .Pick l b k => pick b k (now.get l)
  | .Item l b => item b (now.get l)
  | .Length t => length (evalV now before env t)
  | .Contains t p => contains (evalV now before env t) (evalV now before env p)
  | .Exists v l b => match now.get l with
    | some (.list xs) => (seqAny (fun x => asBool (evalV now before ((v, x) :: env) b)) xs).map .bool
    | _ => none
  | .ForAll v l b => match now.get l with
    | some (.list xs) => (seqAll (fun x => asBool (evalV now before ((v, x) :: env) b)) xs).map .bool
    | _ => none
  | .Earlier a => before.bind (·.get a)
  | .Choice c a b =>
    choose (evalV now before env c) (evalV now before env a) (evalV now before env b)
  | .Element .. | .Loop .. => none

/-- Lowering keeps the meaning of every expression. -/
theorem evalV_lower (now : Obj) (before : Option Obj) :
    ∀ (e : Expr) (env : Env), evalV now before env (lower e) = evalE now before env e := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | Unary op x ih => intro env; simp only [lower, evalV, evalE, ih]
  | Binary op l r ihl ihr =>
    intro env; cases op <;> simp only [lower, evalV, evalE, ihl, ihr]
  | Formula e ih => intro env; simp only [lower, evalE, ih]
  | Length t ih => intro env; simp only [lower, evalV, evalE, ih]
  | Convert e u f ih =>
    intro env; simp only [lower, evalV, evalE, ih]
    cases evalE now before env e <;> rfl
  | Contains t p iht ihp => intro env; simp only [lower, evalV, evalE, iht, ihp]
  | Exists v l b ih => intro env; simp only [lower, evalV, evalE, ih]
  | ForAll v l b ih => intro env; simp only [lower, evalV, evalE, ih]
  | Accumulate v l b ih => intro env; simp only [lower, evalV, evalE, ih]
  | Repeat v s st u n ihs ihst ihu => intro env; simp only [lower, evalV, evalE, ihs, ihst, ihu]
  | Choice c a b ihc iha ihb => intro env; simp only [lower, evalV, evalE, ihc, iha, ihb]
  | nil => trivial
  | cons _ _ _ _ => trivial
  | _ => intro env; rfl

/-! ## What an event does -/

inductive Outcome where
  | ok | outOfRange | notAllowed | refused | ruleBroken
  deriving Repr, BEq, DecidableEq, Inhabited

/-- What lies outside a procedure: the result of an operation called with
these arguments (`none`: it cannot be evaluated; `some none`: it refuses),
whether a list has room for one more, and whether the ranges and rules of
the model hold of an object. -/
structure World where
  call : Id → List Val → Option (Option Val)
  room : Id → Obj → Bool
  rules : Obj → Bool

def set (o : Obj) (a : Id) (v : Val) : Obj := { o with get := fun x => if x == a then some v else o.get x }

/-- New values, each computed on the object before the event, in the order
written: the last one written to an attribute stays (the gate accepts one per
attribute, `E.AssignTarget`). -/
def applyWrites (o : Obj) : List (Id × Option Val) → Option Obj
  | [] => some o
  | (a, some v) :: rest => applyWrites (set o a v) rest
  | (_, none) :: _ => none

/-- List changes, in the order written: a value added at the end when there
is room, or the list emptied. -/
def applyUpdates (w : World) (o : Obj) : List (Id × Option (Option Val)) → Option Obj
  | [] => some o
  | (l, none) :: rest => applyUpdates w (set o l (.list [])) rest
  | (l, some (some v)) :: rest =>
      match o.get l with
      | some (.list xs) =>
        if w.room l o then applyUpdates w (set o l (.list (xs ++ [v]))) rest else none
      | _ => none
  | (_, some none) :: _ => none

/-- Calls: each result written to its attribute; a refusal refuses the
event when the call says so. -/
def applyCalls (w : World) (o : Obj) : List (Id × Id × Option (List Val) × Bool) → Option Outcome × Obj
  | [] => (none, o)
  | (a, op, some args, refuse) :: rest =>
    let (r, n) := applyCalls w o rest
    match w.call op args with
    | some (some v) => (r, set n a v)
    | some none => (if refuse then some (r.getD .refused) else some .ruleBroken, n)
    | none => (some .ruleBroken, n)
  | (_, _, none, _) :: rest => (some .ruleBroken, (applyCalls w o rest).2)

/-- One transition or branch taken: writes, updates and calls, all reading
the object before the event, then the target state, the rules and the
postcondition on the result. Shared by both semantics: they differ only in
how they compute the values it is given. -/
def take (w : World) (o : Obj) (target : Id) (writes : List (Id × Option Val))
    (updates : List (Id × Option (Option Val))) (calls : List (Id × Id × Option (List Val) × Bool))
    (post : Obj → Bool) : Outcome × Obj :=
  match applyWrites o writes with
  | none => (.ruleBroken, o)
  | some n => match applyUpdates w n updates with
    | none => (.ruleBroken, o)
    | some n => match applyCalls w n calls with
      | (some r, _) => (r, o)
      | (none, n) =>
        let n := { n with state := target }
        if w.rules n && post n then (.ok, n) else (.ruleBroken, o)

def runT (w : World) (o : Obj) (env : Env) (t : Transition) : Outcome × Obj :=
  take w o t.target
    (t.effect.toList.map fun a => (a.target, evalE o none env a.value))
    (t.updates.toList.map fun u => (u.target, u.value.map (evalE o none env)))
    (t.calls.toList.map fun c => (c.target, c.operation, c.args.toList.mapM (evalE o none env), c.refuse))
    (fun n => t.afterwards.all fun e => isTrue (evalE n (some o) env e))

def runB (w : World) (o : Obj) (env : Env) (b : Branch) : Outcome × Obj :=
  take w o b.target
    (b.writes.toList.map fun x => (x.«attribute», evalV o none env x.value))
    (b.updates.toList.map fun u => (u.list, u.value.map (evalV o none env)))
    (b.calls.toList.map fun c => (c.«attribute», c.operation, c.arguments.toList.mapM (evalV o none env), c.refuse))
    (fun n => b.afterwards.all fun v => isTrue (evalV n (some o) env v))

/-- A branch made from a transition does what the transition does. -/
theorem runB_branch (w : World) (o : Obj) (env : Env) (t : Transition) :
    runB w o env (branch t) = runT w o env t := by
  have hl : ∀ (n : Obj) (b : Option Obj) (env : Env), (fun e => evalV n b env (lower e)) = evalE n b env :=
    fun n b env => funext fun e => evalV_lower n b e env
  have hm : ∀ (xs : List Expr), xs.mapM (evalV o none env ∘ lower) = xs.mapM (evalE o none env) := by
    intro xs
    congr 1
    exact funext fun e => evalV_lower o none e env
  simp only [runB, runT, branch, Array.toList_map, List.map_map, Function.comp_def,
    evalV_lower, Option.map_map, Option.all]
  congr 1
  · congr 1
    funext c
    simp only [List.mapM_map, Function.comp_def, evalV_lower]
  · funext n
    cases t.afterwards <;> simp [evalV_lower]

/-! ## Events -/

def inRange (r : Option Range) (v : Option Val) : Bool :=
  match r, v with
  | some r, some (.int n) => decide (r.min ≤ n ∧ n ≤ r.max)
  | _, _ => true

def guardHolds (o : Obj) (env : Env) : Option Expr → Bool
  | none => true
  | some g => isTrue (evalE o none env g)

/-- The model's semantics of an event: `ts` are its transitions, in the
machine's order. -/
def fire (w : World) (ts : List Transition) (o : Obj) (env : Env) : Outcome × Obj :=
  let params := (ts.head?.map (·.event.params.toList)).getD []
  if !(params.all fun p => inRange p.range (lookup env p.name)) then (.outOfRange, o)
  else match ts.find? (fun t => t.source == o.state && guardHolds o env t.guard) with
    | some t => runT w o env t
    | none =>
      if (ts.any fun t => t.source == o.state && t.guard.isSome)
          && !(ts.any fun t => t.source == o.state && t.guard.isNone)
      then (.refused, o) else (.notAllowed, o)

def condHolds (o : Obj) (env : Env) (b : Branch) : Bool :=
  !b.guarded || b.condition.all fun c => isTrue (evalV o none env c)

/-- The procedure's semantics of an event. -/
def perform (w : World) (p : Procedure) (o : Obj) (env : Env) : Outcome × Obj :=
  if !(p.arguments.toList.all fun a =>
      inRange (a.range.map fun r =>
        { min := r.min, max := r.max, decimals := none, minExcluded := false, maxExcluded := false, unbounded := none })
        (lookup env a.name))
  then (.outOfRange, o)
  else match p.branches.toList.find? (fun b => b.source == o.state && condHolds o env b) with
    | some b => runB w o env b
    | none => if p.refused.contains o.state then (.refused, o) else (.notAllowed, o)

theorem condHolds_branch (o : Obj) (env : Env) (t : Transition) :
    condHolds o env (branch t) = guardHolds o env t.guard := by
  cases h : t.guard <;> simp [condHolds, branch, guardHolds, h, evalV_lower]

/-- The refused states of a procedure are exactly the states from which
every transition on the event has a guard. -/
theorem mem_refused (ts : List Transition) (s : Id) :
    s ∈ refused ts ↔
      ((ts.any fun t => t.source == s && t.guard.isSome)
        && !(ts.any fun t => t.source == s && t.guard.isNone)) = true := by
  unfold refused
  rw [List.mem_eraseDups]
  simp only [List.mem_map, List.mem_filter, Bool.and_eq_true, Bool.not_eq_true',
    List.any_eq_false, List.any_eq_true, beq_iff_eq, Option.isSome_iff_ne_none,
    Option.isNone_iff_eq_none, ne_eq]
  constructor
  · rintro ⟨t, ⟨ht, hg, hno⟩, rfl⟩
    exact ⟨⟨t, ht, rfl, hg⟩, fun o ho ⟨hs, hn⟩ => hno o ho ⟨hs, hn⟩⟩
  · rintro ⟨⟨t, ht, hs, hg⟩, hno⟩
    exact ⟨t, ⟨ht, hg, fun o ho ⟨hs', hn⟩ => hno o ho ⟨hs'.trans hs, hn⟩⟩, hs⟩

/-- **Refinement**: the procedure of an event does what the model's
transitions on it do, for every object, arguments and world. -/
theorem refines (w : World) (m : Model) (e : Qed.Bounded.Event) (o : Obj) (env : Env) :
    perform w (procedure m e) o env = fire w (moves m e.transitions) o env := by
  -- The arguments are the parameters, with the same ranges.
  have hargs : ∀ (ts : List Transition) (ps : List Parameter),
      ((ps.map (argument ts)).all fun a =>
        inRange (a.range.map fun r => ({ min := r.min, max := r.max, decimals := none, minExcluded := false, maxExcluded := false, unbounded := none } : Range))
          (lookup env a.name))
      = ps.all fun p => inRange p.range (lookup env p.name) := by
    intro ts ps
    induction ps with
    | nil => rfl
    | cons p ps ih =>
      simp only [List.map_cons, List.all_cons, ih, argument, Option.map_map]
      congr 1
      -- `inRange` reads the bounds alone.
      cases p.range with
      | none => rfl
      | some r =>
        cases lookup env p.name with
        | none => rfl
        | some v => cases v <;> rfl
  -- The first branch taken is made from the first transition taken.
  have hfind : ∀ (ts : List Transition),
      (ts.map branch).find? (fun b => b.source == o.state && condHolds o env b)
      = (ts.find? fun t => t.source == o.state && guardHolds o env t.guard).map branch := by
    intro ts
    rw [List.find?_map]
    congr 2
    funext t
    show ((branch t).source == o.state && condHolds o env (branch t)) = _
    rw [condHolds_branch]
    rfl
  -- The refused states are those of the model.
  have hrefused : ∀ (ts : List Transition) (s : Id),
      (refused ts).toArray.contains s =
        ((ts.any fun t => t.source == s && t.guard.isSome)
          && !(ts.any fun t => t.source == s && t.guard.isNone)) := by
    intro ts s
    rw [Bool.eq_iff_iff, Array.contains_iff_mem, List.mem_toArray]
    exact mem_refused ts s
  simp only [perform, fire, procedure, List.toList_toArray, hargs, hfind,
    hrefused]
  split
  · rfl
  · cases (moves m e.transitions).find? (fun t => t.source == o.state && guardHolds o env t.guard) with
    | some t => simp only [Option.map_some, runB_branch]
    | none => rfl

/-- Every procedure the transformation makes from a bounded view is the
procedure of one of its events, and does what the model's transitions on
that event do. With `Qed.Procedures.sound`, this is what the procedure gate
guarantees of the procedures qed makes. -/
theorem ofView_refines (v : Qed.Bounded.View) (m : Model) :
    ∀ mach ∈ (ofView v m).machines, ∀ p ∈ mach.procedures,
      ∃ e : Qed.Bounded.Event, p = procedure m e ∧
        ∀ (w : World) (o : Obj) (env : Env),
          perform w p o env = fire w (moves m e.transitions) o env := by
  intro mach hm p hp
  simp only [ofView, List.mem_toArray, List.mem_filterMap, Option.map_eq_some_iff] at hm
  obtain ⟨c, _, id, _, rfl⟩ := hm
  simp only [machine, Array.mem_map] at hp
  obtain ⟨e, _, rfl⟩ := hp
  exact ⟨e, rfl, fun w o env => refines w m e o env⟩

end Qed.Refinement
