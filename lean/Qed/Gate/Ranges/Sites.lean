/-
Where calculations run: the arithmetic of an expression (`arithTerms`), and
the conditions and values it reads for each element, word, character or
round, each with the bounds of the state it is read in (`bodies`).

`Runs ρ e ρ' n` says what that must cover, without naming either function:
evaluating `e` in the state `ρ` may evaluate `n` in `ρ'`. `runs_covered`
proves that what runs is in the expression itself or in one of its `bodies`,
with bounds that hold where it runs; `arith_here`, that a calculation there is
one the gate checks. The calls (`Qed.Calls`) and the ends of lists
(`Qed.Ends`) use the same theorem. Each case is written out: a new kind of expression
does not compile until it says what it evaluates. (A last case `_ => []`
once left out the inside of `⌊ ⌋` and of `2 to the power of`.)
-/
import Qed.Gate.Ranges.Bounds

namespace Qed.Ranges
open Qed Qed.IR Qed.Expressions

/-- A calculation whose result a target computes in 32 bits. -/
def isArithNode : Expr → Bool
  | .Unary .Neg _ | .Binary .Add _ _ | .Binary .Sub _ _ | .Binary .Mul _ _
  | .Count _ | .Sum _ | .Length _ | .Convert _ _ _ | .Accumulate _ _ _ | .PowerOfTwo _ => true
  | _ => false

/-- The expression itself, when it is a calculation. -/
def here (e : Expr) : List Expr := if isArithNode e then [e] else []

mutual
/-- The intermediate results of an expression: its arithmetic nodes and its
aggregates (`the number of`, `the sum of`, `the length of`). What it reads
for each element, word, character or round is a site of its own (`bodies`). -/
def arithTerms : Expr → List Expr
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .DerivedRef _ | .Extreme _ _ _ | .EndOf _ _ | .AllDistinct _
  | .Linked _ | .LinkedCount _ => []
  | .Count a => [.Count a]
  | .Sum a => [.Sum a]
  | .Unary op e => here (.Unary op e) ++ arithTerms e
  | .Binary op l r => here (.Binary op l r) ++ arithTerms l ++ arithTerms r
  | .Length e => [.Length e] ++ arithTerms e
  | .Convert e u f => [.Convert e u f] ++ arithTerms e
  | .PowerOfTwo e => [.PowerOfTwo e] ++ arithTerms e
  | .Contains t p => arithTerms t ++ arithTerms p
  | .Choice c a b => arithTerms c ++ arithTerms a ++ arithTerms b
  | .Member o _ | .Presence o _ | .TextTest o _ | .KindTest o _ | .LinkedFrom o _
  | .Lowercase o | .Formula o => arithTerms o
  | .Reachable v o _ _ _ | .OneOf v o _ | .Concat v o => arithTerms v ++ arithTerms o
  | .Slice t s e => arithTerms t ++ arithTerms s ++ arithTerms e
  | .Invoke _ args => arithArgs args
  | .Apply _ x others => arithTerms x ++ arithArgs others
  -- The sum itself; the value of each element is a site of its own.
  | .Accumulate v a b => [.Accumulate v a b]
  -- The step and the stop condition are sites of their own.
  | .Repeat _ s _ _ _ => arithTerms s
  | .Spell _ _ t _ | .EachWord _ _ t _ => arithTerms t
  | .ElementsOf _ _ o _ _ | .Parts _ _ o _ => arithTerms o
  | .Exists _ _ _ | .ForAll _ _ _ | .Consecutive _ _ _ _ | .Distinct _ _ _ _ _
  | .LinkedEach _ _ _ _ | .LinkedSum _ _ _ => []
def arithArgs : ExprList → List Expr
  | .nil => []
  | .cons h t => arithTerms h ++ arithArgs t
end

/-- The intervals of a value computed in rounds, round by round: the
variable's on entering the round, and where the step runs (the stop
condition false), as `roundsBound` follows them. None when the step is not
bounded: the variable may then be anything. -/
def roundIvs (B : Bounds) (v : String) (step : Bounds → Option Iv) (stop : Expr) :
    Nat → Iv → Option (List (Iv × Iv))
  | 0, _ => some []
  | k + 1, S =>
    let F := varIv (assumeNot (B.enter v S) stop) v S
    if F.hi < F.lo then some [(S, F)]
    else
      (step (assumeNot (B.enter v S) stop)).bind fun S' =>
        (roundIvs B v step stop k S').map ((S, F) :: ·)

/-- The smallest interval holding all, ignoring empty ones. -/
def hullAll : List Iv → Option Iv
  | [] => none
  | i :: is =>
    match hullAll is with
    | none => if i.hi < i.lo then none else some i
    | some j => if i.hi < i.lo then some j else some (hullIv i j)

/-- The bounds of the variable of a value computed in rounds, for the stop
condition and for the step: within the intervals it takes, or anything when
they are not known. -/
def roundBounds (B : Bounds) (v : String) (s st u : Expr) (n : Nat) : Bounds × Bounds :=
  let ivs := (bound B s).bind (roundIvs B v (fun B' => bound B' st) u n)
  (B.name v (i := (ivs.map (·.map (·.1))).bind hullAll),
   B.name v (i := (ivs.map (·.map (·.2))).bind hullAll))

mutual
/-- What an expression reads for each element of a list, word of a text,
character, object or round, with the bounds of the state it is read in: the
element is named like a parameter, within the range of the list's elements;
an object, a word or the element of another object's list has no interval. -/
def bodies (B : Bounds) : Expr → List (Bounds × Expr)
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .DerivedRef _ | .Extreme _ _ _ | .EndOf _ _ | .AllDistinct _
  | .Linked _ | .LinkedCount _ | .Count _ | .Sum _ => []
  | .Exists v a b | .ForAll v a b | .Accumulate v a b =>
    (B.elemOf v a, b) :: bodies (B.elemOf v a) b
  | .Consecutive v n a b =>
    let B' := (B.elemOf v a).elemOf n a
    (B', b) :: bodies B' b
  | .Distinct v o a f s =>
    let B1 := B.elemOf v a
    let B2 := B1.elemOf o a
    (B1, f) :: bodies B1 f ++ (B2, s) :: bodies B2 s
  | .EachWord _ v t b => bodies B t ++ (B.name v, b) :: bodies (B.name v) b
  | .ElementsOf _ v o _ b | .Parts _ v o b => bodies B o ++ (B.name v, b) :: bodies (B.name v) b
  | .LinkedEach _ v _ b | .LinkedSum v _ b => (B.name v, b) :: bodies (B.name v) b
  | .Spell v i t b => bodies B t ++ (B.spell v i, b) :: bodies (B.spell v i) b
  | .Repeat v s st u n =>
    let R := roundBounds B v s st u n.toNat
    bodies B s ++ (R.1, u) :: bodies R.1 u ++ (R.2, st) :: bodies R.2 st
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .LinkedFrom e _ | .Lowercase e | .Formula e => bodies B e
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .OneOf l r _ =>
    bodies B l ++ bodies B r
  | .Choice c a b | .Slice c a b => bodies B c ++ bodies B a ++ bodies B b
  | .Invoke _ args => bodiesOfArgs B args
  | .Apply _ x others => bodies B x ++ bodiesOfArgs B others
def bodiesOfArgs (B : Bounds) : ExprList → List (Bounds × Expr)
  | .nil => []
  | .cons h t => bodies B h ++ bodiesOfArgs B t
end

/-! ## What runs -/

/-- An argument of a call. -/
inductive Arg : Expr → ExprList → Prop
  | head {e : Expr} {t : ExprList} : Arg e (.cons e t)
  | tail {e h : Expr} {t : ExprList} : Arg e t → Arg e (.cons h t)

/-- The parts of an expression read in the state it is read in: a chosen
value only where its condition holds, the other where it fails, the right
side of `and` and `or` only where the left does not decide. -/
inductive Part (ρ : Env) : Expr → Expr → Prop
  | unary {op : UnaryOp} {e : Expr} : Part ρ (.Unary op e) e
  | left {op : BinaryOp} {l r : Expr} : Part ρ (.Binary op l r) l
  | right {op : BinaryOp} {l r : Expr} : (op = .And → eval ρ l = some (.bool true)) →
      (op = .Or → eval ρ l = some (.bool false)) → Part ρ (.Binary op l r) r
  | length {e : Expr} : Part ρ (.Length e) e
  | convert {e : Expr} {u : Qed.Types.Unit} {f : Int} : Part ρ (.Convert e u f) e
  | power {e : Expr} : Part ρ (.PowerOfTwo e) e
  | text {t p : Expr} : Part ρ (.Contains t p) t
  | part {t p : Expr} : Part ρ (.Contains t p) p
  | condition {c a b : Expr} : Part ρ (.Choice c a b) c
  | chosen {c a b : Expr} : eval ρ c = some (.bool true) → Part ρ (.Choice c a b) a
  | other {c a b : Expr} : eval ρ c = some (.bool false) → Part ρ (.Choice c a b) b
  | member {o : Expr} {a : Id} : Part ρ (.Member o a) o
  | presence {v : Expr} {p : Bool} : Part ρ (.Presence v p) v
  | textTest {t : Expr} {s : TextShape} : Part ρ (.TextTest t s) t
  | kindTest {v : Expr} {k : Id} : Part ρ (.KindTest v k) v
  | linkedFrom {o : Expr} {e : Id} : Part ρ (.LinkedFrom o e) o
  | lowercase {t : Expr} : Part ρ (.Lowercase t) t
  | formula {e : Expr} : Part ρ (.Formula e) e
  | reached {v o : Expr} {l s t : Id} : Part ρ (.Reachable v o l s t) v
  | origin {v o : Expr} {l s t : Id} : Part ρ (.Reachable v o l s t) o
  | among {v o : Expr} {ps : Array Collected} : Part ρ (.OneOf v o ps) v
  | collected {v o : Expr} {ps : Array Collected} : Part ρ (.OneOf v o ps) o
  | first {a b : Expr} : Part ρ (.Concat a b) a
  | second {a b : Expr} : Part ρ (.Concat a b) b
  | sliced {t s e : Expr} : Part ρ (.Slice t s e) t
  | start {t s e : Expr} : Part ρ (.Slice t s e) s
  | stop {t s e : Expr} : Part ρ (.Slice t s e) e
  | argument {o : Id} {args : ExprList} {e : Expr} : Arg e args → Part ρ (.Invoke o args) e
  | applied {f : Function} {x : Expr} {others : ExprList} : Part ρ (.Apply f x others) x
  | others {f : Function} {x e : Expr} {others : ExprList} :
      Arg e others → Part ρ (.Apply f x others) e
  | repeated {v : String} {s st u : Expr} {n : Int} : Part ρ (.Repeat v s st u n) s
  | spelled {v i : String} {t b : Expr} : Part ρ (.Spell v i t b) t
  | words {all : Bool} {v : String} {t b : Expr} : Part ρ (.EachWord all v t b) t
  | elementsOf {all : Bool} {v : String} {o b : Expr} {a : Id} : Part ρ (.ElementsOf all v o a b) o
  | partsOf {all : Bool} {v : String} {o b : Expr} : Part ρ (.Parts all v o b) o

/-- The second expression is evaluated by the first, in the same state. -/
inductive Here (ρ : Env) : Expr → Expr → Prop
  | self {e : Expr} : Here ρ e e
  | part {e p n : Expr} : Part ρ e p → Here ρ p n → Here ρ e n

/-- Evaluating the expression in the first state may evaluate the second
expression in the second state. -/
inductive Runs : Env → Expr → Env → Expr → Prop
  | self {ρ : Env} {e : Expr} : Runs ρ e ρ e
  | part {ρ ρ' : Env} {e p n : Expr} : Part ρ e p → Runs ρ p ρ' n → Runs ρ e ρ' n
  | exists_ {ρ ρ' : Env} {v : String} {a : Id} {b n : Expr} {xs : List Val} {x : Val} :
      ρ.list a = some xs → x ∈ xs → Runs (ρ.bind v x) b ρ' n → Runs ρ (.Exists v a b) ρ' n
  | forAll {ρ ρ' : Env} {v : String} {a : Id} {b n : Expr} {xs : List Val} {x : Val} :
      ρ.list a = some xs → x ∈ xs → Runs (ρ.bind v x) b ρ' n → Runs ρ (.ForAll v a b) ρ' n
  | accumulate {ρ ρ' : Env} {v : String} {a : Id} {b n : Expr} {xs : List Val} {x : Val} :
      ρ.list a = some xs → x ∈ xs → Runs (ρ.bind v x) b ρ' n → Runs ρ (.Accumulate v a b) ρ' n
  | consecutive {ρ ρ' : Env} {v w : String} {a : Id} {b n : Expr} {xs : List Val} {x y : Val} :
      ρ.list a = some xs → x ∈ xs → y ∈ xs → Runs ((ρ.bind v x).bind w y) b ρ' n →
      Runs ρ (.Consecutive v w a b) ρ' n
  | filter {ρ ρ' : Env} {v o : String} {a : Id} {f s n : Expr} {xs : List Val} {x : Val} :
      ρ.list a = some xs → x ∈ xs → Runs (ρ.bind v x) f ρ' n → Runs ρ (.Distinct v o a f s) ρ' n
  | same {ρ ρ' : Env} {v o : String} {a : Id} {f s n : Expr} {xs : List Val} {x y : Val} :
      ρ.list a = some xs → x ∈ xs → y ∈ xs → Runs ((ρ.bind v x).bind o y) s ρ' n →
      Runs ρ (.Distinct v o a f s) ρ' n
  /-- A word, whatever it is. -/
  | word {ρ ρ' : Env} {all : Bool} {v : String} {t b n : Expr} {x : Val} :
      Runs (ρ.bind v x) b ρ' n → Runs ρ (.EachWord all v t b) ρ' n
  /-- An element of another object's list, whatever it is. -/
  | element {ρ ρ' : Env} {all : Bool} {v : String} {o b n : Expr} {a : Id} {x : Val} :
      Runs (ρ.bind v x) b ρ' n → Runs ρ (.ElementsOf all v o a b) ρ' n
  | object {ρ ρ' : Env} {all : Bool} {v : String} {o b n : Expr} {x : Val} :
      Runs (ρ.bind v x) b ρ' n → Runs ρ (.Parts all v o b) ρ' n
  | linkedEach {ρ ρ' : Env} {all : Bool} {v : String} {e : Id} {b n : Expr} {x : Val} :
      Runs (ρ.bind v x) b ρ' n → Runs ρ (.LinkedEach all v e b) ρ' n
  | linkedSum {ρ ρ' : Env} {v : String} {e : Id} {b n : Expr} {x : Val} :
      Runs (ρ.bind v x) b ρ' n → Runs ρ (.LinkedSum v e b) ρ' n
  | character {ρ ρ' : Env} {v i : String} {t b n : Expr} {c : Char} {k : Int} :
      Runs ((ρ.bind v (.text (String.singleton c))).bind i (.int k)) b ρ' n →
      Runs ρ (.Spell v i t b) ρ' n
  /-- The stop condition, on the value a number of rounds reaches. -/
  | until_ {ρ ρ' : Env} {v : String} {s st u n : Expr} {k : Int} {j : Nat} {x y : Val} :
      eval ρ s = some x → j < k.toNat → rounds (roundStep ρ v st u) j x = some y →
      Runs (ρ.bind v y) u ρ' n → Runs ρ (.Repeat v s st u k) ρ' n
  /-- The step, where the stop condition does not hold. -/
  | step {ρ ρ' : Env} {v : String} {s st u n : Expr} {k : Int} {j : Nat} {x y : Val} :
      eval ρ s = some x → j < k.toNat → rounds (roundStep ρ v st u) j x = some y →
      eval (ρ.bind v y) u = some (.bool false) →
      Runs (ρ.bind v y) st ρ' n → Runs ρ (.Repeat v s st u k) ρ' n

/-! ## What runs is where the gate looks -/

theorem name_unknown {B : Bounds} {ρ : Env} (hB : Fits B ρ) (v : String) (x : Val) :
    Fits (B.name v) (ρ.bind v x) :=
  name_fits hB (fun _ h => by cases h) (fun _ _ h => by cases h) (fun _ h => by cases h)

/-- A value in one of the intervals is in their hull. -/
theorem hullAll_sound {i : Iv} {v : Int} (hv : i.has v) :
    ∀ (is : List Iv), i ∈ is → ∃ h, hullAll is = some h ∧ h.has v := by
  intro is
  induction is with
  | nil => intro h; cases h
  | cons j js ih =>
    intro hm
    have hne : ¬ i.hi < i.lo := by unfold Iv.has at hv; omega
    unfold hullAll
    cases hm with
    | head =>
      cases hullAll js with
      | none => exact ⟨i, by simp [hne], hv⟩
      | some h => exact ⟨hullIv i h, by simp [hne], by unfold hullIv Iv.has at *; simp only; omega⟩
    | tail _ hm =>
      obtain ⟨h, hh, hin⟩ := ih hm
      rw [hh]
      simp only
      split
      next => exact ⟨h, rfl, hin⟩
      next => exact ⟨hullIv j h, rfl, by unfold hullIv Iv.has at *; simp only; omega⟩

/-- The value each round enters lies in the interval of some round, and in
the interval of the step where the step runs. -/
theorem roundIvs_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {st u : Expr} :
    ∀ (k : Nat) (S : Iv) (ivs : List (Iv × Iv)),
      roundIvs B v (fun B' => bound B' st) u k S = some ivs →
      ∀ (a : Int), S.has a → ∀ (j : Nat), j < k → ∀ y, rounds (roundStep ρ v st u) j (.int a) = some y →
      ∃ b, y = .int b ∧ (∃ p ∈ ivs, p.1.has b)
        ∧ (eval (ρ.bind v y) u = some (.bool false) → ∃ p ∈ ivs, p.2.has b) := by
  intro k
  induction k with
  | zero => intro S ivs _ a _ j hj; omega
  | succ k ih =>
    intro S ivs h a ha j hj y hy
    have hB' := enter_sound (v := v) hB ha
    have hρ : (ρ.bind v (.int a)).param v = some (.int a) := by simp [Env.bind]
    -- The first round.
    have first : ∀ F, F = varIv (assumeNot (B.enter v S) u) v S → (S, F) ∈ ivs →
        ∃ b, Val.int a = .int b ∧ (∃ p ∈ ivs, p.1.has b)
          ∧ (eval (ρ.bind v (.int a)) u = some (.bool false) → ∃ p ∈ ivs, p.2.has b) := by
      intro F hF hm
      refine ⟨a, rfl, ⟨_, hm, ha⟩, fun hu => ⟨_, hm, ?_⟩⟩
      rw [hF]
      exact varIv_sound (assumeNot_sound u _ hB' hu) hρ ha
    -- A value the rounds stay at.
    have stays : roundStep ρ v st u (.int a) = some (.int a) →
        ∀ j y, rounds (roundStep ρ v st u) j (.int a) = some y → y = .int a := by
      intro hfix j y hy
      rw [rounds_fix hfix j] at hy
      simpa using hy.symm
    simp only [roundIvs] at h
    split at h
    next hF =>
      cases h
      -- The step never runs: the value stays.
      cases j with
      | zero =>
        simp only [rounds, Option.some.injEq] at hy
        subst hy; exact first _ rfl (List.mem_singleton_self _)
      | succ j =>
        have : y = .int a := by
          cases hu : eval (ρ.bind v (.int a)) u with
          | none => simp [rounds, roundStep, hu] at hy
          | some b =>
            cases b with
            | bool b =>
              cases b with
              | true => exact stays (by simp [roundStep, hu]) (j + 1) y hy
              | false =>
                have := varIv_sound (assumeNot_sound u _ hB' hu) hρ ha
                unfold Iv.has at this; omega
            | _ => simp [rounds, roundStep, hu] at hy
        subst this; exact first _ rfl (List.mem_singleton_self _)
    next hF =>
      simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
      obtain ⟨S', hS', rest, hrest, rfl⟩ := h
      cases j with
      | zero =>
        simp only [rounds, Option.some.injEq] at hy
        subst hy; exact first _ rfl (List.mem_cons_self ..)
      | succ j =>
        cases hu : eval (ρ.bind v (.int a)) u with
        | none => simp [rounds, roundStep, hu] at hy
        | some b =>
          cases b with
          | bool b =>
            cases b with
            | true =>
              have : y = .int a := stays (by simp [roundStep, hu]) (j + 1) y hy
              subst this; exact first _ rfl (List.mem_cons_self ..)
            | false =>
              have hst : roundStep ρ v st u (.int a) = eval (ρ.bind v (.int a)) st := by
                simp [roundStep, hu]
              simp only [rounds, hst, Option.bind_eq_some_iff] at hy
              obtain ⟨x', hx', hy⟩ := hy
              obtain ⟨c, rfl, hc⟩ := bound_sound (assumeNot_sound u _ hB' hu) st S' x' hS' hx'
              obtain ⟨b, hb, ⟨p, hp, h1⟩, h2⟩ := ih S' rest hrest c hc j (by omega) y hy
              exact ⟨b, hb, ⟨p, List.mem_cons_of_mem _ hp, h1⟩,
                fun hu => let ⟨q, hq, h⟩ := h2 hu; ⟨q, List.mem_cons_of_mem _ hq, h⟩⟩
          | _ => simp [rounds, roundStep, hu] at hy

/-- The bounds of a round's stop condition and step hold where they run. -/
theorem roundBounds_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {s st u : Expr}
    {k j : Nat} {x y : Val} (hs : eval ρ s = some x) (hj : j < k)
    (hy : rounds (roundStep ρ v st u) j x = some y) :
    Fits (roundBounds B v s st u k).1 (ρ.bind v y)
      ∧ (eval (ρ.bind v y) u = some (.bool false) →
          Fits (roundBounds B v s st u k).2 (ρ.bind v y)) := by
  unfold roundBounds
  simp only
  cases hS : bound B s with
  | none => exact ⟨name_unknown hB v y, fun _ => name_unknown hB v y⟩
  | some S =>
    cases hi : roundIvs B v (fun B' => bound B' st) u k S with
    | none =>
      simp only [Option.bind_some, hi, Option.map_none, Option.bind_none]
      exact ⟨name_unknown hB v y, fun _ => name_unknown hB v y⟩
    | some ivs =>
      obtain ⟨a, rfl, ha⟩ := bound_sound hB s S x hS hs
      obtain ⟨b, rfl, ⟨p, hp, h1⟩, h2⟩ := roundIvs_sound hB k S ivs hi a ha j hj y hy
      simp only [Option.bind_some, hi, Option.map_some]
      constructor
      · obtain ⟨h, hh, hin⟩ := hullAll_sound h1 _ (List.mem_map.mpr ⟨p, hp, rfl⟩)
        rw [hh]; exact enter_sound hB hin
      · intro hu
        obtain ⟨q, hq, h2⟩ := h2 hu
        obtain ⟨h, hh, hin⟩ := hullAll_sound h2 _ (List.mem_map.mpr ⟨q, hq, rfl⟩)
        rw [hh]; exact enter_sound hB hin

/-- The arithmetic of a part is arithmetic of the whole. -/
theorem arith_part {ρ : Env} {e p : Expr} (h : Part ρ e p) : ∀ n ∈ arithTerms p, n ∈ arithTerms e := by
  intro n hn
  have args : ∀ {a : Expr} {l : ExprList}, Arg a l → n ∈ arithTerms a → n ∈ arithArgs l := by
    intro a l ha hm
    induction ha with
    | head => simp only [arithArgs, List.mem_append]; exact .inl hm
    | tail _ ih => simp only [arithArgs, List.mem_append]; exact .inr ih
  cases h with
  | argument ha => simp only [arithTerms]; exact args ha hn
  | others ha => simp only [arithTerms, List.mem_append]; exact .inr (args ha hn)
  | _ => simp only [arithTerms, List.mem_append]; simp only [hn, or_true, true_or]

theorem bodies_part {ρ : Env} {B : Bounds} {e p : Expr} (h : Part ρ e p) :
    ∀ q ∈ bodies B p, q ∈ bodies B e := by
  intro q hq
  have args : ∀ {a : Expr} {l : ExprList}, Arg a l → q ∈ bodies B a → q ∈ bodiesOfArgs B l := by
    intro a l ha hm
    induction ha with
    | head => simp only [bodiesOfArgs, List.mem_append]; exact .inl hm
    | tail _ ih => simp only [bodiesOfArgs, List.mem_append]; exact .inr ih
  cases h with
  | argument ha => simp only [bodies]; exact args ha hq
  | others ha => simp only [bodies, List.mem_append]; exact .inr (args ha hq)
  | _ => simp only [bodies, List.mem_append]; simp only [hq, or_true, true_or]

/-- An expression that is a calculation is among its own. -/
theorem arith_self {n : Expr} (h : isArithNode n = true) : n ∈ arithTerms n := by
  cases n with
  | Unary op e => simp [arithTerms, here, h]
  | Binary op l r => simp [arithTerms, here, h]
  | Count _ | Sum _ | Length _ | Convert _ _ _ | Accumulate _ _ _ | PowerOfTwo _ =>
    simp [arithTerms]
  | _ => simp [isArithNode] at h

/-- Every calculation evaluated in the state of the expression is among its
own. -/
theorem arith_here {ρ : Env} {e n : Expr} (h : Here ρ e n) (hn : isArithNode n = true) :
    n ∈ arithTerms e := by
  induction h with
  | self => exact arith_self hn
  | part hp _ ih => exact arith_part hp _ (ih hn)

/-- **What runs is where the gate looks**: in the expression itself, in its
own state, or in one of its `bodies`, with bounds that hold in the state it
runs in. -/
theorem runs_covered {ρ ρ' : Env} {e n : Expr} (h : Runs ρ e ρ' n) :
    ∀ B, Fits B ρ → (ρ' = ρ ∧ Here ρ e n) ∨ ∃ p ∈ bodies B e, Fits p.1 ρ' ∧ Here ρ' p.2 n := by
  -- What a body runs is of the body or of its own bodies.
  have within : ∀ {ρ₁ : Env} {b : Expr} {B' : Bounds}, Fits B' ρ₁ →
      ((ρ' = ρ₁ ∧ Here ρ₁ b n) ∨ ∃ p ∈ bodies B' b, Fits p.1 ρ' ∧ Here ρ' p.2 n) →
      ∃ p ∈ (B', b) :: bodies B' b, Fits p.1 ρ' ∧ Here ρ' p.2 n := by
    rintro ρ₁ b B' hf (⟨rfl, hm⟩ | ⟨p, hp, hf', hm⟩)
    · exact ⟨_, List.mem_cons_self .., hf, hm⟩
    · exact ⟨p, List.mem_cons_of_mem _ hp, hf', hm⟩
  induction h with
  | self => intro B _; exact .inl ⟨rfl, .self⟩
  | part hp _ ih =>
    intro B hB
    rcases ih within B hB with ⟨rfl, hm⟩ | ⟨q, hq, hf, hm⟩
    · exact .inl ⟨rfl, .part hp hm⟩
    · exact .inr ⟨q, bodies_part hp q hq, hf, hm⟩
  | exists_ hl hx _ ih | forAll hl hx _ ih | accumulate hl hx _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (elemOf_sound hB hl hx)
    exact .inr ⟨q, by simpa only [bodies] using hq, h⟩
  | consecutive hl hx hy _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (elemOf_sound (elemOf_sound hB hl hx) (by exact hl) hy)
    exact .inr ⟨q, by simpa only [bodies] using hq, h⟩
  | filter hl hx _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (elemOf_sound hB hl hx)
    exact .inr ⟨q, by simp only [bodies, List.mem_append]; exact .inl hq, h⟩
  | same hl hx hy _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (elemOf_sound (elemOf_sound hB hl hx) (by exact hl) hy)
    exact .inr ⟨q, by simp only [bodies, List.mem_append]; exact .inr hq, h⟩
  | word _ ih | element _ ih | object _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (name_unknown hB _ _)
    exact .inr ⟨q, by simp only [bodies, List.mem_append]; exact .inr hq, h⟩
  | linkedEach _ ih | linkedSum _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (name_unknown hB _ _)
    exact .inr ⟨q, by simpa only [bodies] using hq, h⟩
  | character _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go (spell_fits hB _ _ _ _)
    exact .inr ⟨q, by simp only [bodies, List.mem_append]; exact .inr hq, h⟩
  | until_ hs hj hy _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go ((roundBounds_sound hB hs hj hy).1)
    exact .inr ⟨q, by simp only [bodies, List.mem_append]; exact .inl (.inr hq), h⟩
  | step hs hj hy hu _ ih =>
    intro B hB
    have go := fun {B'} hf => within hf (ih within B' hf)
    obtain ⟨q, hq, h⟩ := go ((roundBounds_sound hB hs hj hy).2 hu)
    exact .inr ⟨q, by simp only [bodies, List.mem_append]; exact .inr hq, h⟩

end Qed.Ranges
