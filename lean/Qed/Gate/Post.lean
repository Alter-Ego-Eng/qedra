/-
Postconditions: `afterwards …` on a transition states what holds after the
event, reading `the X before the event` for the values before it (OCL's
`@pre`). The gate proves each one from the transition's condition and
effects, and refuses what it cannot prove (`P.Unproved`).

The state after a transition is `after ρ t`: each attribute an effect sets
has the effect's value, computed from the values before the event (`ρ`); the
others keep theirs. `wp` replaces, in the postcondition, each attribute the
transition sets by the effect's value, and each value from before the event
by the attribute: `wp_sound` proves that the result means, before the event,
what the postcondition means after it. The prover `proves` then shows the
result true in every state that respects the ranges and the condition:
linear arithmetic with cancellation (`lin`, `norm`) on whole numbers and
decimals alike, the intervals of the ranges narrowed by the condition (`tiv`,
`tivDec`), comparisons of literals and of a
value with itself, and the condition's own parts. `proves_sound` proves it.
-/
import Qed.Gate.Post.Before

namespace Qed.Post
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions Qed.Ranges

/-! ## Linear forms -/

/-- A sum of terms `c × e`. -/
abbrev Terms := List (Expr × Int)

/-- The number an expression gives, whole or decimal. -/
def numOf (ρ : Env) (e : Expr) : Option Rat := (eval ρ e).bind Val.num

def tval (ρ : Env) : Terms → Option Rat
  | [] => some 0
  | (a, c) :: ts =>
    match numOf ρ a, tval ρ ts with
    | some x, some s => some (c * x + s)
    | _, _ => none

theorem tval_cons {ρ : Env} {a : Expr} {c : Int} {s : Rat} {ts : Terms}
    (h : tval ρ ((a, c) :: ts) = some s) :
    ∃ x s', numOf ρ a = some x ∧ tval ρ ts = some s' ∧ s = c * x + s' := by
  simp only [tval] at h
  split at h
  next x s' hx hs =>
    simp only [Option.some.injEq] at h
    exact ⟨x, s', hx, hs, h.symm⟩
  next => cases h

/-- Add `c × a` to a sum, merging it with a term on the same `a`, and
dropping a term whose coefficient becomes 0. -/
def insert (a : Expr) (c : Int) : Terms → Terms
  | [] => if c = 0 then [] else [(a, c)]
  | (b, d) :: ts =>
    if a = b then (if c + d = 0 then ts else (b, c + d) :: ts)
    else (b, d) :: insert a c ts

theorem insert_sound {ρ : Env} {a : Expr} {c : Int} {x : Rat} (hx : numOf ρ a = some x) :
    ∀ (ts : Terms) (s : Rat), tval ρ ts = some s → tval ρ (insert a c ts) = some (c * x + s) := by
  intro ts
  induction ts with
  | nil =>
    intro s h
    simp only [tval, Option.some.injEq] at h
    subst h
    simp only [insert]
    split
    next hc => subst hc; simp [tval, Rat.add_zero]
    next => simp [tval, hx]
  | cons p ts ih =>
    intro s h
    obtain ⟨b, d⟩ := p
    obtain ⟨y, s', hy, hs', rfl⟩ := tval_cons h
    simp only [insert]
    split
    next hab =>
      subst hab
      rw [hx] at hy
      simp only [Option.some.injEq] at hy
      subst hy
      have hsum : ((c + d : Int) : Rat) = c + d := Rat.intCast_add c d
      split
      next hcd =>
        rw [hs']
        have h0 : (c : Rat) + d = 0 := by rw [← hsum, hcd]; rfl
        have : (c : Rat) * x + d * x = 0 := by rw [← Rat.add_mul, h0, Rat.zero_mul]
        simp only [Option.some.injEq]
        grind
      next =>
        simp only [tval, hx, hs', Option.some.injEq]
        rw [hsum, Rat.add_mul]
        grind
    next =>
      simp only [tval, hy, ih s' hs', Option.some.injEq]
      grind

/-- The sum with the terms on the same expression merged. -/
def norm : Terms → Terms
  | [] => []
  | (a, c) :: ts => insert a c (norm ts)

theorem norm_sound {ρ : Env} : ∀ (ts : Terms) (s : Rat), tval ρ ts = some s → tval ρ (norm ts) = some s := by
  intro ts
  induction ts with
  | nil => intro s h; exact h
  | cons p ts ih =>
    intro s h
    obtain ⟨a, c⟩ := p
    obtain ⟨x, s', hx, hs', rfl⟩ := tval_cons h
    exact insert_sound hx _ _ (ih s' hs')

theorem tval_append {ρ : Env} : ∀ (xs ys : Terms) (a b : Rat),
    tval ρ xs = some a → tval ρ ys = some b → tval ρ (xs ++ ys) = some (a + b) := by
  intro xs
  induction xs with
  | nil =>
    intro ys a b ha hb
    simp only [tval, Option.some.injEq] at ha
    subst ha
    simp [hb, Rat.zero_add]
  | cons p xs ih =>
    intro ys a b ha hb
    obtain ⟨e, c⟩ := p
    obtain ⟨x, s', hx, hs', rfl⟩ := tval_cons ha
    simp only [List.cons_append, tval, hx, ih ys s' b hs' hb, Option.some.injEq]
    grind

def negTerms (ts : Terms) : Terms := ts.map fun p => (p.1, -p.2)

theorem tval_neg {ρ : Env} : ∀ (ts : Terms) (a : Rat), tval ρ ts = some a → tval ρ (negTerms ts) = some (-a) := by
  intro ts
  induction ts with
  | nil =>
    intro a h
    simp only [tval, Option.some.injEq] at h
    subst h
    rfl
  | cons p ts ih =>
    intro a h
    obtain ⟨e, c⟩ := p
    obtain ⟨x, s', hx, hs', rfl⟩ := tval_cons h
    have hn := ih s' hs'
    simp only [negTerms, List.map_cons] at hn ⊢
    simp only [tval, hx, hn, Option.some.injEq, Rat.intCast_neg, Rat.neg_mul]
    grind

/-- A linear form: terms and a constant. -/
structure Lin where
  terms : Terms
  const : Int

def Lin.add (p q : Lin) : Lin := ⟨p.terms ++ q.terms, p.const + q.const⟩
def Lin.neg (p : Lin) : Lin := ⟨negTerms p.terms, -p.const⟩
def atom (e : Expr) : Lin := ⟨[(e, 1)], 0⟩

def lval (ρ : Env) (p : Lin) : Option Rat := (tval ρ p.terms).map (· + (p.const : Rat))

/-- A calculation as a linear form: sums, differences and negations
of terms. Anything else is one term. -/
def lin : Expr → Lin
  | .IntLit v => ⟨[], v⟩
  | .Unary .Neg e => (lin e).neg
  | .Binary .Add l r => (lin l).add (lin r)
  | .Binary .Sub l r => (lin l).add (lin r).neg
  | e => atom e

theorem atom_sound {ρ : Env} {e : Expr} {v : Rat} (h : numOf ρ e = some v) :
    lval ρ (atom e) = some v := by
  simp [lval, atom, tval, h, Rat.add_zero]

theorem lval_add {ρ : Env} {p q : Lin} {a b : Rat} (hp : lval ρ p = some a) (hq : lval ρ q = some b) :
    lval ρ (p.add q) = some (a + b) := by
  simp only [lval, Option.map_eq_some_iff] at hp hq
  obtain ⟨s, hs, rfl⟩ := hp
  obtain ⟨t, ht, rfl⟩ := hq
  simp only [lval, Lin.add, tval_append _ _ s t hs ht, Option.map_some, Option.some.injEq,
    Rat.intCast_add]
  grind

theorem lval_neg {ρ : Env} {p : Lin} {a : Rat} (hp : lval ρ p = some a) :
    lval ρ p.neg = some (-a) := by
  simp only [lval, Option.map_eq_some_iff] at hp
  obtain ⟨s, hs, rfl⟩ := hp
  simp only [lval, Lin.neg, tval_neg _ s hs, Option.map_some, Option.some.injEq, Rat.intCast_neg]
  grind

/-- The number a sum, a difference or a product gives, from its sides'. -/
theorem numOf_arith {ρ : Env} {op : BinaryOp} (hop : op = .Add ∨ op = .Sub ∨ op = .Mul)
    {l r : Expr} {v : Rat} (h : numOf ρ (.Binary op l r) = some v) :
    ∃ p q, numOf ρ l = some p ∧ numOf ρ r = some q
      ∧ v = arithOf op p q := by
  simp only [numOf, eval, Option.bind_eq_some_iff] at h
  obtain ⟨w, hw, hv⟩ := h
  have h1 : op ≠ .And := by rcases hop with rfl | rfl | rfl <;> decide
  have h2 : op ≠ .Or := by rcases hop with rfl | rfl | rfl <;> decide
  obtain ⟨x, y, hx, hy, hxy⟩ := binop_strict h1 h2 hw
  obtain ⟨p, q, r', hp, hq, hr, he⟩ := valOp_arith hop hxy
  rw [hv] at hr; cases hr
  exact ⟨p, q, by simp only [numOf, hx, Option.bind_some, hp], by simp only [numOf, hy, Option.bind_some, hq], he⟩

theorem lin_sound (ρ : Env) : ∀ (e : Expr) (v : Rat), numOf ρ e = some v → lval ρ (lin e) = some v := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | IntLit k =>
    intro v h
    simp only [numOf, eval, Option.bind_some, Val.num, Option.some.injEq] at h
    subst h
    simp [lin, lval, tval, Rat.zero_add]
  | Unary op x ih =>
    intro v h
    cases op with
    | Neg =>
      simp only [lin]
      have : ∃ u, numOf ρ x = some u ∧ v = -u := by
        simp only [numOf, eval] at h ⊢
        cases hx : eval ρ x with
        | none => simp [hx] at h
        | some w =>
          rw [hx] at h
          cases w <;> simp only [Option.bind_some, Option.bind_none, Val.num, Option.some.injEq,
            reduceCtorEq] at h ⊢ <;> subst h
          · exact ⟨_, rfl, Rat.intCast_neg _⟩
          · exact ⟨_, rfl, rfl⟩
      obtain ⟨u, hu, rfl⟩ := this
      exact lval_neg (ih u hu)
    | Not => simp only [lin]; exact atom_sound h
  | Binary op l r ihl ihr =>
    intro v h
    cases op with
    | Add =>
      obtain ⟨x, y, hx, hy, rfl⟩ := numOf_arith (.inl rfl) h
      simp only [lin]
      exact lval_add (ihl x hx) (ihr y hy)
    | Sub =>
      obtain ⟨x, y, hx, hy, rfl⟩ := numOf_arith (.inr (.inl rfl)) h
      simp only [lin]
      simp only [arithOf, Rat.sub_eq_add_neg]
      exact lval_add (ihl x hx) (lval_neg (ihr y hy))
    | Mul | Lt | Le | Gt | Ge | Eq | Ne | And | Or | Div | Pow | Earlier | Later =>
      simp only [lin]; exact atom_sound h
  | _ => intros; rename_i v h; simp only [lin]; exact atom_sound h

/-! ## Intervals of linear forms -/

def tiv (B : Bounds) : Terms → Option Iv
  | [] => some ⟨0, 0⟩
  | (a, c) :: ts =>
    match bound B a, tiv B ts with
    | some i, some j => some (addIv (mulIv ⟨c, c⟩ i) j)
    | _, _ => none

/-- A sum of whole numbers with intervals is a whole number in its interval. -/
theorem tiv_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) :
    ∀ (ts : Terms) (i : Iv) (s : Rat), tiv B ts = some i → tval ρ ts = some s →
      ∃ v : Int, s = v ∧ i.has v := by
  intro ts
  induction ts with
  | nil =>
    intro i s hi hs
    simp only [tiv, Option.some.injEq] at hi
    simp only [tval, Option.some.injEq] at hs
    subst hi; subst hs
    exact ⟨0, rfl, Int.le_refl _, Int.le_refl _⟩
  | cons p ts ih =>
    intro i s hi hs
    obtain ⟨a, c⟩ := p
    obtain ⟨x, s', hx, hs', rfl⟩ := tval_cons hs
    simp only [tiv] at hi
    split at hi
    next ia j hia hj =>
      simp only [Option.some.injEq] at hi
      subst hi
      simp only [numOf, Option.bind_eq_some_iff] at hx
      obtain ⟨w, hw, hn⟩ := hx
      obtain ⟨u, rfl, h1⟩ := bound_sound hB a ia w hia hw
      cases hn
      obtain ⟨v, rfl, h3⟩ := ih j s' hj hs'
      have h2 := mulIv_sound (i := ⟨c, c⟩) (x := c) ⟨Int.le_refl _, Int.le_refl _⟩ h1
      refine ⟨c * u + v, by rw [Rat.intCast_add, Rat.intCast_mul], ?_⟩
      unfold addIv Iv.has at *
      simp only at *
      generalize c * u = cx at *
      omega
    next => cases hi

/-- The interval of a sum of decimals. -/
def tivDec (B : Bounds) : Terms → Option DIv
  | [] => some (.point (.ofInt 0))
  | (a, c) :: ts =>
    match decBound B a, tivDec B ts with
    | some i, some j =>
      some ((if c = 1 then i else if c = -1 then i.neg else (DIv.point (.ofInt c)).mul i).add j)
    | _, _ => none

theorem tivDec_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) :
    ∀ (ts : Terms) (i : DIv) (s : Rat), tivDec B ts = some i → tval ρ ts = some s → i.has s := by
  intro ts
  induction ts with
  | nil =>
    intro i s hi hs
    simp only [tivDec, Option.some.injEq] at hi
    simp only [tval, Option.some.injEq] at hs
    subst hi; subst hs
    exact point_sound (.ofInt 0)
  | cons p ts ih =>
    intro i s hi hs
    obtain ⟨a, c⟩ := p
    obtain ⟨x, s', hx, hs', rfl⟩ := tval_cons hs
    simp only [tivDec] at hi
    split at hi
    next ia j hia hj =>
      simp only [Option.some.injEq] at hi
      subst hi
      simp only [numOf, Option.bind_eq_some_iff] at hx
      obtain ⟨w, hw, hn⟩ := hx
      obtain ⟨q, hq, h1⟩ := decBound_sound hB a ia w hia hw
      rw [hn] at hq; cases hq
      refine add_sound ?_ (ih j s' hj hs')
      split
      next hc => subst hc; rw [Rat.intCast_one, Rat.one_mul]; exact h1
      next =>
        split
        next hc => subst hc; rw [Rat.intCast_neg, Rat.neg_mul, Rat.intCast_one, Rat.one_mul]; exact neg_sound h1
        next =>
          have := point_sound (.ofInt c)
          rw [val_ofInt] at this
          exact mul_sound this h1
    next => cases hi

/-- The comparison `op` of a value with 0 holds for every value in `i`. -/
def ivOk : BinaryOp → Iv → Bool
  | .Lt, i => decide (i.hi < 0)
  | .Le, i => decide (i.hi ≤ 0)
  | .Gt, i => decide (0 < i.lo)
  | .Ge, i => decide (0 ≤ i.lo)
  | .Eq, i => decide (i.lo = 0 ∧ i.hi = 0)
  | .Ne, i => decide (i.hi < 0 ∨ 0 < i.lo)
  | _, _ => false

theorem ivOk_sound {op : BinaryOp} {i : Iv} {x y : Rat} {v : Int} {b : Bool} (hok : ivOk op i = true)
    (hv : x - y = v) (hi : i.has v) (h : decOp op x y = some (.bool b)) : b = true := by
  unfold Iv.has at hi
  have h1 : v < 0 → (v : Rat) < 0 := fun h => Rat.intCast_lt_intCast.mpr h
  have h2 : v ≤ 0 → (v : Rat) ≤ 0 := fun h => Rat.intCast_le_intCast.mpr h
  have h3 : 0 < v → (0 : Rat) < v := fun h => Rat.intCast_lt_intCast.mpr h
  have h4 : 0 ≤ v → (0 : Rat) ≤ v := fun h => Rat.intCast_le_intCast.mpr h
  cases op <;>
    simp only [ivOk, decide_eq_true_eq, Bool.false_eq_true] at hok <;>
    simp only [decOp, Option.some.injEq, Val.bool.injEq] at h <;> subst h <;>
    simp only [decide_eq_true_eq]
  · have h5 : (v : Rat) = 0 := by have : v = 0 := by omega
                                  rw [this]; rfl
    grind
  · rcases hok with hok | hok
    · have := h1 (by omega); grind
    · have := h3 (by omega); grind
  · have := h1 (by omega); grind
  · have := h2 (by omega); grind
  · have := h3 (by omega); grind
  · have := h4 (by omega); grind

/-- The upper end is below 0, or is 0 and left out. -/
def End.negative (e : End) : Bool :=
  match e.val with
  | some h => decide (h.n < 0) || (e.out && decide (h.n = 0))
  | none => false

/-- The lower end is above 0, or is 0 and left out. -/
def End.positive (e : End) : Bool :=
  match e.val with
  | some l => decide (0 < l.n) || (e.out && decide (l.n = 0))
  | none => false

def End.atMostZero (e : End) : Bool :=
  match e.val with
  | some h => decide (h.n ≤ 0)
  | none => false

def End.atLeastZero (e : End) : Bool :=
  match e.val with
  | some l => decide (0 ≤ l.n)
  | none => false

/-- The comparison with 0, for the values of an interval of decimals. -/
def divOk (op : BinaryOp) (i : DIv) : Bool :=
  match op with
  | .Lt => End.negative i.hi
  | .Le => End.atMostZero i.hi
  | .Gt => End.positive i.lo
  | .Ge => End.atLeastZero i.lo
  | .Eq => End.atMostZero i.hi && End.atLeastZero i.lo
  | .Ne => End.negative i.hi || End.positive i.lo
  | _ => false

theorem val_sign (d : Dec) : (d.n < 0 ↔ d.val < 0) ∧ (d.n = 0 ↔ d.val = 0) ∧ (0 < d.n ↔ 0 < d.val)
    ∧ (d.n ≤ 0 ↔ d.val ≤ 0) ∧ (0 ≤ d.n ↔ 0 ≤ d.val) := by
  have h1 := val_neg_iff d
  have h2 := val_zero_iff d
  have h3 : 0 < d.n ↔ 0 < d.val := by
    constructor
    · intro h
      have a := mt h1.mpr (by omega)
      have b := mt h2.mpr (by omega)
      grind
    · intro h
      have a := mt h1.mp (by grind)
      have b := mt h2.mp (by grind)
      omega
  refine ⟨h1, h2, h3, ?_, ?_⟩
  · constructor
    · intro h; have := mt h3.mpr (by omega); grind
    · intro h; have := mt h3.mp (by grind); omega
  · constructor
    · intro h; have := mt h1.mpr (by omega); grind
    · intro h; have := mt h1.mp (by grind); omega

theorem negative_sound {e : End} {q : Rat} (h : End.negative e = true) (he : e.over q) : q < 0 := by
  obtain ⟨d, o⟩ := e
  cases d with
  | none => cases h
  | some d =>
    obtain ⟨s1, s2, _⟩ := val_sign d
    obtain ⟨h1, h2⟩ : q ≤ d.val ∧ (o = true → q < d.val) := he
    simp only [End.negative, Bool.or_eq_true, decide_eq_true_eq, Bool.and_eq_true] at h
    rcases h with h | ⟨ho, h⟩
    · have := s1.mp h; grind
    · have := s2.mp h; have := h2 ho; grind

theorem positive_sound {e : End} {q : Rat} (h : End.positive e = true) (he : e.under q) : 0 < q := by
  obtain ⟨d, o⟩ := e
  cases d with
  | none => cases h
  | some d =>
    obtain ⟨_, s2, s3, _⟩ := val_sign d
    obtain ⟨h1, h2⟩ : d.val ≤ q ∧ (o = true → d.val < q) := he
    simp only [End.positive, Bool.or_eq_true, decide_eq_true_eq, Bool.and_eq_true] at h
    rcases h with h | ⟨ho, h⟩
    · have := s3.mp h; grind
    · have := s2.mp h; have := h2 ho; grind

theorem atMostZero_sound {e : End} {q : Rat} (h : End.atMostZero e = true) (he : e.over q) : q ≤ 0 := by
  obtain ⟨d, o⟩ := e
  cases d with
  | none => cases h
  | some d =>
    have h1 : q ≤ d.val := he.1
    have := (val_sign d).2.2.2.1.mp (by simpa [End.atMostZero] using h)
    grind

theorem atLeastZero_sound {e : End} {q : Rat} (h : End.atLeastZero e = true) (he : e.under q) :
    0 ≤ q := by
  obtain ⟨d, o⟩ := e
  cases d with
  | none => cases h
  | some d =>
    have h1 : d.val ≤ q := he.1
    have := (val_sign d).2.2.2.2.mp (by simpa [End.atLeastZero] using h)
    grind

theorem divOk_sound {op : BinaryOp} {i : DIv} {x y : Rat} {b : Bool} (hok : divOk op i = true)
    (hi : i.has (x - y)) (h : decOp op x y = some (.bool b)) : b = true := by
  obtain ⟨hl, hh⟩ := hi
  unfold divOk at hok
  cases op <;> simp only [Bool.false_eq_true, Bool.or_eq_true, Bool.and_eq_true] at hok <;>
    simp only [decOp, Option.some.injEq, Val.bool.injEq] at h <;> subst h <;>
    simp only [decide_eq_true_eq]
  · have := atMostZero_sound hok.1 hh; have := atLeastZero_sound hok.2 hl; grind
  · rcases hok with hok | hok
    · have := negative_sound hok hh; grind
    · have := positive_sound hok hl; grind
  · have := negative_sound hok hh; grind
  · have := atMostZero_sound hok hh; grind
  · have := positive_sound hok hl; grind
  · have := atLeastZero_sound hok hl; grind

/-! ## Comparisons -/

/-- Expressions whose value, when they have one, is a number. -/
def isNum : Expr → Bool
  | .IntLit _ | .DecimalLit _ | .Count _ | .Sum _ | .Extreme _ _ _ | .Length _ | .PowerOfTwo _ => true
  | .Convert _ _ _ => true
  | .Unary .Neg _ => true
  | .Binary .Add _ _ | .Binary .Sub _ _ | .Binary .Mul _ _ => true
  | _ => false

theorem isNum_sound {ρ : Env} {e : Expr} {v : Val} (hi : isNum e = true) (h : eval ρ e = some v) :
    ∃ q, v.num = some q := by
  cases e with
  | IntLit k => simp only [eval, Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
  | DecimalLit s =>
    simp only [eval, Option.map_eq_some_iff] at h
    obtain ⟨_, _, rfl⟩ := h
    exact ⟨_, rfl⟩
  | Count a =>
    simp only [eval, Option.map_eq_some_iff] at h
    obtain ⟨xs, _, rfl⟩ := h
    exact ⟨_, rfl⟩
  | Sum a | Extreme a _ _ =>
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨_, _, w, _, rfl⟩ := h
    exact ⟨_, rfl⟩
  | Length x | PowerOfTwo x | Convert x _ _ =>
    simp only [eval] at h
    repeat (split at h)
    all_goals first | (cases h; done) | (simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩)
  | Unary op x =>
    cases op with
    | Neg =>
      simp only [eval] at h
      split at h
      next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
      next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
      next => cases h
    | Not => simp [isNum] at hi
  | Binary op l r =>
    simp only [eval] at h
    cases op with
    | Add =>
      obtain ⟨x, y, _, _, hv⟩ := binop_strict (by decide) (by decide) h
      obtain ⟨_, _, r, _, _, hr, _⟩ := valOp_arith (.inl rfl) hv
      exact ⟨r, hr⟩
    | Sub =>
      obtain ⟨x, y, _, _, hv⟩ := binop_strict (by decide) (by decide) h
      obtain ⟨_, _, r, _, _, hr, _⟩ := valOp_arith (.inr (.inl rfl)) hv
      exact ⟨r, hr⟩
    | Mul =>
      obtain ⟨x, y, _, _, hv⟩ := binop_strict (by decide) (by decide) h
      obtain ⟨_, _, r, _, _, hr, _⟩ := valOp_arith (.inr (.inr rfl)) hv
      exact ⟨r, hr⟩
    | Lt | Le | Gt | Ge | Eq | Ne | And | Or | Div | Pow | Earlier | Later => simp [isNum] at hi
  | _ => simp [isNum] at hi

/-- The comparison reads numbers on both sides: an order, or an equality
with a calculation on one side. -/
def numCmp (op : BinaryOp) (l r : Expr) : Bool :=
  match op with
  | .Lt | .Le | .Gt | .Ge => true
  | .Eq | .Ne => isNum l || isNum r
  | _ => false

theorem numCmp_sound {ρ : Env} {op : BinaryOp} {l r : Expr} {b : Bool} (hc : numCmp op l r = true)
    (h : binop op (eval ρ l) (eval ρ r) = some (.bool b)) :
    ∃ x y, numOf ρ l = some x ∧ numOf ρ r = some y ∧ decOp op x y = some (.bool b) := by
  have h0 : isCmp op = true ∧ op ≠ .And ∧ op ≠ .Or := by
    cases op <;> first | exact ⟨rfl, by decide, by decide⟩ | simp [numCmp] at hc
  obtain ⟨x, y, hx, hy, hv⟩ := binop_strict h0.2.1 h0.2.2 h
  have nums : ∃ p q, x.num = some p ∧ y.num = some q := by
    cases op with
    | Lt => exact valOp_order (.inl rfl) hv
    | Le => exact valOp_order (.inr (.inl rfl)) hv
    | Gt => exact valOp_order (.inr (.inr (.inl rfl))) hv
    | Ge => exact valOp_order (.inr (.inr (.inr rfl))) hv
    | Eq | Ne =>
      simp only [numCmp, Bool.or_eq_true] at hc
      rcases hc with hc | hc
      · obtain ⟨p, hp⟩ := isNum_sound hc hx
        obtain ⟨q, hq⟩ := valOp_num_l hp hv
        exact ⟨p, q, hp, hq⟩
      · obtain ⟨q, hq⟩ := isNum_sound hc hy
        obtain ⟨p, hp⟩ := valOp_num_r hq hv
        exact ⟨p, q, hp, hq⟩
    | Add | Sub | Mul | And | Or | Div | Pow | Earlier | Later => simp [numCmp] at hc
  obtain ⟨p, q, hp, hq⟩ := nums
  exact ⟨p, q, by simp only [numOf, hx, Option.bind_some, hp],
    by simp only [numOf, hy, Option.bind_some, hq], (valOp_num h0.1 hp hq).symm.trans hv⟩

/-- `l op r` holds by linear arithmetic over the intervals of `B`. -/
def cmpOk (B : Bounds) (op : BinaryOp) (l r : Expr) : Bool :=
  let L := (lin l).add (lin r).neg
  let ts := norm L.terms
  match tiv B ts with
  | some i => ivOk op ⟨i.lo + L.const, i.hi + L.const⟩
  | none =>
    match tivDec B ts with
    | some i => divOk op (i.add (.point (.ofInt L.const)))
    | none => false

theorem cmpOk_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {op : BinaryOp} {l r : Expr}
    {x y : Rat} {b : Bool} (hok : cmpOk B op l r = true) (hx : numOf ρ l = some x)
    (hy : numOf ρ r = some y) (h : decOp op x y = some (.bool b)) : b = true := by
  have hL := lval_add (lin_sound ρ l x hx) (lval_neg (lin_sound ρ r y hy))
  simp only [lval, Option.map_eq_some_iff] at hL
  obtain ⟨s, hs, hsum⟩ := hL
  have hsub : x - y = s + (((lin l).add (lin r).neg).const : Rat) := by
    rw [hsum, Rat.sub_eq_add_neg]
  unfold cmpOk at hok
  simp only at hok
  split at hok
  next i hi =>
    obtain ⟨v, rfl, hin⟩ := tiv_sound hB _ i s hi (norm_sound _ s hs)
    refine ivOk_sound hok (v := v + ((lin l).add (lin r).neg).const)
      (by rw [hsub, Rat.intCast_add]) ?_ h
    unfold Iv.has at *
    simp only at *
    omega
  next =>
    split at hok
    next i hi =>
      have hin := tivDec_sound hB _ i s hi (norm_sound _ s hs)
      have hc := point_sound (.ofInt ((lin l).add (lin r).neg).const)
      rw [val_ofInt] at hc
      refine divOk_sound hok ?_ h
      rw [hsub]
      exact add_sound hin hc
    next => cases hok

/-- A literal's value. -/
def litVal : Expr → Option Val
  | .IntLit v => some (.int v)
  | .DecimalLit s => (parseDecimal s).map fun d => .dec d.val
  | .BoolLit b => some (.bool b)
  | .StringLit s => some (.text s)
  | .EnumLit l => some (.enum l)
  | _ => none

theorem litVal_eval {ρ : Env} {e : Expr} {v : Val} (h : litVal e = some v) : eval ρ e = some v := by
  cases e <;> first | exact h | simp [litVal] at h

/-- A comparison of two literals that holds. -/
def litOk (op : BinaryOp) (l r : Expr) : Bool :=
  match litVal l, litVal r with
  | some a, some b => decide (binop op (some a) (some b) = some (.bool true))
  | _, _ => false

/-- A value compared with itself by `=`, `≤` or `≥`. -/
def sameOk (op : BinaryOp) (l r : Expr) : Bool :=
  decide (l = r) && (decide (op = .Eq) || decide (op = .Le) || decide (op = .Ge))

theorem sameOk_sound {op : BinaryOp} {a : Option Val} {b : Bool}
    (hop : (decide (op = .Eq) || decide (op = .Le) || decide (op = .Ge)) = true)
    (h : binop op a a = some (.bool b)) : b = true := by
  simp only [Bool.or_eq_true, decide_eq_true_eq] at hop
  have h1 : op ≠ .And ∧ op ≠ .Or := by rcases hop with (rfl | rfl) | rfl <;> exact ⟨by decide, by decide⟩
  obtain ⟨x, y, hx, hy, hv⟩ := binop_strict h1.1 h1.2 h
  rw [hx] at hy; cases hy
  rcases hop with (rfl | rfl) | rfl <;> cases x <;>
    simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, Val.bool.injEq,
      reduceCtorEq, Int.le_refl, ge_iff_le, Rat.le_refl, decide_true] at hv <;> exact hv.symm

/-! ## The prover -/

/-- A part of a postcondition that holds: `true`, a part of the condition,
or a comparison shown by the rules above. -/
def atomOk (B : Bounds) (facts : List Expr) (e : Expr) : Bool :=
  decide (e = .BoolLit true) || facts.any (fun f => decide (f = e)) ||
    match e with
    | .Binary op l r => litOk op l r || sameOk op l r || (numCmp op l r && cmpOk B op l r)
    | _ => false

def proves (B : Bounds) (facts : List Expr) : Expr → Bool
  | .Binary .And l r => proves B facts l && proves B facts r
  | .Binary .Or l r => proves B facts l || proves B facts r
  | e => atomOk B facts e

theorem atomOk_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {facts : List Expr}
    (hf : ∀ f ∈ facts, eval ρ f = some (.bool true)) {e : Expr} {b : Bool}
    (hok : atomOk B facts e = true) (h : eval ρ e = some (.bool b)) : b = true := by
  unfold atomOk at hok
  simp only [Bool.or_eq_true, decide_eq_true_eq] at hok
  rcases hok with (rfl | hm) | hc
  · simp only [eval, Option.some.injEq, Val.bool.injEq] at h; exact h.symm
  · simp only [List.any_eq_true, decide_eq_true_eq] at hm
    obtain ⟨f, hm, rfl⟩ := hm
    rw [hf f hm] at h; simp only [Option.some.injEq, Val.bool.injEq] at h; exact h.symm
  · split at hc
    next op l r =>
      simp only [eval] at h
      simp only [Bool.or_eq_true, Bool.and_eq_true] at hc
      rcases hc with (hlit | hsame) | ⟨hint, hcmp⟩
      · unfold litOk at hlit
        split at hlit
        next a c ha hc' =>
          rw [litVal_eval ha, litVal_eval hc'] at h
          simp only [decide_eq_true_eq] at hlit
          rw [hlit] at h
          simp only [Option.some.injEq, Val.bool.injEq] at h
          exact h.symm
        next => cases hlit
      · unfold sameOk at hsame
        simp only [Bool.and_eq_true, decide_eq_true_eq] at hsame
        obtain ⟨rfl, hop⟩ := hsame
        exact sameOk_sound hop h
      · obtain ⟨x, y, hx, hy, hxy⟩ := numCmp_sound hint h
        exact cmpOk_sound hB hcmp hx hy hxy
    next => cases hc

theorem proves_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {facts : List Expr}
    (hf : ∀ f ∈ facts, eval ρ f = some (.bool true)) :
    ∀ (e : Expr) (b : Bool), proves B facts e = true → eval ρ e = some (.bool b) → b = true := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro b hp h
    cases op with
    | And =>
      simp only [proves, Bool.and_eq_true] at hp
      simp only [eval] at h
      rcases binop_some h with ⟨_, hx, _⟩ | ⟨h', _⟩ | ⟨x, y, hx, hy, hv⟩
      · cases ihl false hp.1 hx
      · cases h'
      · cases x <;> cases y <;>
          simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, Val.bool.injEq,
            reduceCtorEq] at hv
        rw [← hv, ihl _ hp.1 hx, ihr _ hp.2 hy]; rfl
    | Or =>
      simp only [proves, Bool.or_eq_true] at hp
      simp only [eval] at h
      rcases binop_some h with ⟨h', _⟩ | ⟨_, _, hw⟩ | ⟨x, y, hx, hy, hv⟩
      · cases h'
      · simpa using hw
      · cases x <;> cases y <;>
          simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, Val.bool.injEq,
            reduceCtorEq] at hv
        rcases hp with hp | hp
        · rw [← hv, ihl _ hp hx]; rfl
        · rw [← hv, ihr _ hp hy, Bool.or_true]
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | Div | Pow | Earlier | Later =>
      simp only [proves] at hp; exact atomOk_sound hB hf hp h
  | BoolLit _ | IntLit _ | DecimalLit _ | StringLit _ | EnumLit _ | AttrRef _ | ParamRef _
  | Before _ | DerivedRef _ | Invoke _ _ _ | Repeat _ _ _ _ _ _ _ _ | Accumulate _ _ _ _ | Count _ | Sum _ | Extreme _ _ _ | Member _ _ _ | Linked _ | LinkedFrom _ _ _ | LinkedCount _ | LinkedEach _ _ _ _ _ | LinkedSum _ _ _ _ | Presence _ _ _
  | ElementsOf _ _ _ _ _ _ _ | Parts _ _ _ _ _ _ | Reachable _ _ _ _ _ _ _ | TextTest _ _ _ | KindTest _ _ _
  | Distinct _ _ _ _ _ _ _ | Concat _ _ _ _ | Slice _ _ _ _ _ _ | Lowercase _ _ | Spell _ _ _ _ _ _
  | EndOf _ _ | AllDistinct _ | Consecutive _ _ _ _ _ | EachWord _ _ _ _ _ _ | OneOf _ _ _ _ _ =>
    intro b hp h; simp only [proves] at hp; exact atomOk_sound hB hf hp h
  | Unary _ _ _ | Length _ _ | PowerOfTwo _ _ | Convert _ _ _ _ | Contains _ _ _ _
  | Exists _ _ _ _ | ForAll _ _ _ _ | Choice _ _ _ _ _ _ | Formula _ _ | Apply _ _ _ _ _ =>
    intro b hp h; simp only [proves] at hp; exact atomOk_sound hB hf hp h

/-! ## Specification -/

/-- Each transition's postcondition, with its class. -/
def classPosts (m : Model) : List (Class × Transition × Expr) :=
  (classTransitions m).filterMap fun p => p.2.afterwards.map (p.1, p.2, ·)

/-- What a postcondition sees: the transition's context, and the values
before the event. -/
def postCtx (m : Model) (p : Class × Transition) : Ctx := { transitionCtx m p with post := true }

def Spec (m : Model) : Prop :=
  ∀ q ∈ classPosts m,
    HasType (postCtx m (q.1, q.2.1)) q.2.2 boolT
    ∧ ∀ ρ, Fits (ctxBounds (transitionCtx m (q.1, q.2.1))) ρ → GuardHolds ρ q.2.1.guard →
      ∀ b, eval (after ρ q.2.1) q.2.2 = some (.bool b) → b = true

/-! ## Checks -/

def facts : Option Expr → List Expr
  | some g => Exclusive.conjuncts g
  | none => []

theorem facts_sound {ρ : Env} {g : Option Expr} (hg : GuardHolds ρ g) :
    ∀ f ∈ facts g, eval ρ f = some (.bool true) := by
  cases g with
  | none => intro f hf; simp [facts] at hf
  | some g => exact Exclusive.conjuncts_true g hg

def postCheck (m : Model) (q : Class × Transition × Expr) : Option Diagnostic :=
  let t := q.2.1
  if infer (postCtx m (q.1, t)) q.2.2 = some boolT then
    match wp t q.2.2 with
    | none => some (err t.id ModelRule.PUnsupported
        "the postcondition reads an attribute that an operation's result sets, a list the transition changes more than once, or a list through \"there is\" or \"for each\": the gate cannot prove it"
        "state the postcondition on the other attributes, or remove it")
    | some e =>
      if proves (refineOpt (ctxBounds (transitionCtx m (q.1, t))) t.guard) (facts t.guard) e then none
      else some (err t.id ModelRule.PUnproved
        "the gate cannot prove the postcondition from the condition, the effects and the ranges"
        "check the effects against it, or add to the condition (\"if …\") what it needs; the gate proves sums and differences over the ranges")
  else some (err t.id ModelRule.PType
    "the postcondition is not a true/false condition on the attributes, the event's parameters and the values before the event"
    "write a condition such as \"afterwards the delivered is at most 5000\"")

def check (m : Model) : List Diagnostic := report (classPosts m) (postCheck m)

theorem sound (m : Model) (h : check m = []) : Spec m := by
  intro q hq
  have hc := report_sound h q hq
  unfold postCheck at hc
  simp only at hc
  split at hc
  next hty =>
    refine ⟨infer_sound _ _ _ hty, ?_⟩
    intro ρ hB hg b hb
    split at hc
    · cases hc
    next e he =>
      split at hc
      next hp =>
        have hb' := wp_sound ρ q.2.1 q.2.2 e he _ hb
        exact proves_sound (refineOpt_sound hB hg) (facts_sound hg) e b hp hb'
      · cases hc
  · cases hc

end Qed.Post
