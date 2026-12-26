/-
The interval of each expression from declared ranges (`bound`), narrowed by
what a true or false condition establishes (`refine`, `refineFalse`), with
their soundness proofs.
-/
import Qed.Gate.Ranges.Narrow

namespace Qed.Ranges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-- The smallest interval holding both. -/
def hullIv (i j : Iv) : Iv := ⟨min i.lo j.lo, max i.hi j.hi⟩

/-- Both intervals hold. -/
def meet (i j : Iv) : Iv := ⟨max i.lo j.lo, min i.hi j.hi⟩

/-- `base`, narrowed by what a condition established about `e` as a whole. -/
def known (B : Bounds) (e : Expr) (base : Option Iv) : Option Iv :=
  match B.exprs.find? (fun p => decide (p.1 = e)) with
  | some p => some (match base with
    | some b => meet b p.2
    | none => p.2)
  | none => base

/-! ## Values computed in rounds -/

/-- The bounds within a round: the variable in `S`. -/
def Bounds.enter (B : Bounds) (v : String) (S : Iv) : Bounds := B.name v (i := some S)

theorem enter_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {S : Iv} {a : Int}
    (hx : S.has a) : Fits (B.enter v S) (ρ.bind v (.int a)) :=
  name_fits hB (fun j h => by cases h; exact ⟨a, rfl, hx⟩) (fun _ _ h => by cases h)
    (fun _ h => by cases h)

/-- The interval of the variable in bounds, `S` when they have none. -/
def varIv (B : Bounds) (v : String) (S : Iv) : Iv := (B.param v).getD S

theorem varIv_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {S : Iv} {w : Int}
    (hρ : ρ.param v = some (.int w)) (hS : S.has w) : (varIv B v S).has w := by
  unfold varIv
  cases h : B.param v with
  | none => exact hS
  | some i => obtain ⟨u, hu, hi⟩ := hB.param v i _ h hρ; cases hu; exact hi

/-- The interval of a value computed in at most `k` more rounds from `S`:
round by round, the values the stop condition keeps (`T`), and the steps of
the others; when none goes on (`F` empty), the rounds end there. `step`
bounds the step within given bounds. -/
def roundsBound (B : Bounds) (v : String) (step : Bounds → Option Iv) (stop : Expr) :
    Nat → Iv → Option Iv
  | 0, S => some S
  | k + 1, S =>
    let B' := B.enter v S
    let T := varIv (assume B' stop) v S
    let F := varIv (assumeNot B' stop) v S
    if F.hi < F.lo then some T
    else
      let after := (step (assumeNot B' stop)).bind (roundsBound B v step stop k)
      if T.hi < T.lo then after else after.map (hullIv T)

theorem isIn_hull {w : Val} {i j : Iv} (h : w.isIn i ∨ w.isIn j) : w.isIn (hullIv i j) := by
  rcases h with ⟨v, rfl, h⟩ | ⟨v, rfl, h⟩ <;>
    exact ⟨v, rfl, by unfold hullIv Iv.has at *; simp only at *; omega⟩

theorem roundsBound_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String}
    {step : Bounds → Option Iv} {st u : Expr}
    (hstep : ∀ (B' : Bounds) (ρ' : Env) (i : Iv) (w : Val), Fits B' ρ' → step B' = some i →
      eval ρ' st = some w → w.isIn i) :
    ∀ (k : Nat) (S R : Iv) (a : Int) (w : Val), S.has a →
      roundsBound B v step u k S = some R →
      rounds (roundStep ρ v st u) k (.int a) = some w → w.isIn R := by
  intro k
  induction k with
  | zero =>
    intro S R a w ha hR hr
    simp only [roundsBound, Option.some.injEq] at hR
    simp only [rounds, Option.some.injEq] at hr
    subst hR; subst hr; exact ⟨a, rfl, ha⟩
  | succ k ih =>
    intro S R a w ha hR hr
    simp only [rounds] at hr
    have hB' := enter_sound (v := v) hB ha
    have hρ : (ρ.bind v (.int a)).param v = some (.int a) := by simp [Env.bind]
    simp only [roundsBound] at hR
    cases hu : eval (ρ.bind v (.int a)) u with
    | none => simp [roundStep, hu] at hr
    | some b =>
      cases b with
      | bool b =>
        cases b with
        | true =>
          have hfix : roundStep ρ v st u (.int a) = some (.int a) := by simp [roundStep, hu]
          simp only [hfix, Option.bind_some, rounds_fix hfix k, Option.some.injEq] at hr
          subst hr
          have hT := varIv_sound (assume_sound u _ hB' hu) hρ ha
          split at hR
          next => cases hR; exact ⟨a, rfl, hT⟩
          next =>
            split at hR
            next h => unfold Iv.has at hT; omega
            next =>
              simp only [Option.map_eq_some_iff, Option.bind_eq_some_iff] at hR
              obtain ⟨R', _, rfl⟩ := hR
              exact isIn_hull (.inl ⟨a, rfl, hT⟩)
        | false =>
          have hF := varIv_sound (assumeNot_sound u _ hB' hu) hρ ha
          have hst : roundStep ρ v st u (.int a) = eval (ρ.bind v (.int a)) st := by
            simp [roundStep, hu]
          rw [hst] at hr
          split at hR
          next h => unfold Iv.has at hF; omega
          next =>
            simp only [Option.bind_eq_some_iff] at hr
            obtain ⟨x', hx', hr⟩ := hr
            have hnext := fun S' hS' => hstep _ _ S' x' (assumeNot_sound u _ hB' hu) hS' hx'
            split at hR
            next =>
              simp only [Option.bind_eq_some_iff] at hR
              obtain ⟨S', hS', hR⟩ := hR
              obtain ⟨b, rfl, hb⟩ := hnext S' hS'
              exact ih S' R b w hb hR hr
            next =>
              simp only [Option.map_eq_some_iff, Option.bind_eq_some_iff] at hR
              obtain ⟨R', ⟨S', hS', hR'⟩, rfl⟩ := hR
              obtain ⟨b, rfl, hb⟩ := hnext S' hS'
              exact isIn_hull (.inr (ih S' R' b w hb hR' hr))
      | _ => simp [roundStep, hu] at hr

/-- The bounds of the condition or value read for each element of a list:
the element named like a parameter, within the range of the list's elements. -/
def Bounds.elemOf (B : Bounds) (v : String) (a : Id) : Bounds :=
  B.name v (i := B.elem a) (d := B.delem a)

theorem elemOf_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {a : Id}
    {xs : List Val} {x : Val} (hxs : ρ.list a = some xs) (hx : x ∈ xs) :
    Fits (B.elemOf v a) (ρ.bind v x) :=
  name_fits hB (fun j h => hB.elem a j xs h hxs x hx) (fun _ _ h => by cases h)
    (fun j h => hB.delem a j xs h hxs x hx)

/-- The powers of two of an interval of exponents: a negative exponent has
no power, so `2 ^ lo.toNat` is a lower bound whatever `lo` is. None for an
exponent above 64: the power is out of reach (`Ranges.fitsInt32` refuses it
by its exponent), and would be long to write. -/
def powIv (i : Iv) : Option Iv :=
  if i.lo ≤ 64 ∧ i.hi ≤ 64 then some ⟨2 ^ i.lo.toNat, 2 ^ i.hi.toNat⟩ else none

theorem two_pow_mono {a b : Nat} (h : a ≤ b) : (2 : Int) ^ a ≤ 2 ^ b := by
  have := Nat.pow_le_pow_right (by decide : 0 < 2) h
  exact_mod_cast this

theorem powIv_sound {i j : Iv} {n : Int} (hj : powIv i = some j) (hi : i.has n) (h0 : 0 ≤ n) :
    j.has (2 ^ n.toNat) := by
  unfold powIv at hj
  split at hj
  next => simp only [Option.some.injEq] at hj; subst hj; unfold Iv.has at *; exact ⟨two_pow_mono (by omega), two_pow_mono (by omega)⟩
  next => cases hj

/-- The interval of `x` divided by `k`, rounded down. -/
def divIv (k : Int) (i : Iv) : Iv := ⟨i.lo / k, i.hi / k⟩

/-- The bound of a floor or a ceiling by a positive whole number written
in the model (`⌊x / 4⌋`, expanded by `qed_model::formulas`), from the
bound of `x`; other functions have none. -/
def applyBound : Function → ExprList → Iv → Option Iv
  | .Floor, .cons (.IntLit k) .nil, i => if 0 < k then some (divIv k i) else none
  | .Ceiling, .cons (.IntLit k) .nil, i =>
    if 0 < k then some (negIv (divIv k (negIv i))) else none
  | _, _, _ => none

theorem fdiv_pos {a k : Int} (hk : 0 < k) : Int.fdiv a k = a / k := by
  rw [Int.fdiv_eq_ediv]; simp [Int.le_of_lt hk]

theorem divIv_sound {k : Int} {i : Iv} {a : Int} (hk : 0 < k) (h : i.has a) :
    (divIv k i).has (a / k) := by
  unfold Iv.has at *; unfold divIv
  exact ⟨Int.ediv_le_ediv hk h.1, Int.ediv_le_ediv hk h.2⟩


def bound (B : Bounds) : Expr → Option Iv
  | .IntLit v => some ⟨v, v⟩
  | .AttrRef a => B.attr a
  | .ParamRef p => B.param p
  | .Unary .Neg e => (bound B e).map negIv
  | .Binary .Add l r => known B (.Binary .Add l r) (lift2 addIv (bound B l) (bound B r))
  | .Binary .Sub l r => known B (.Binary .Sub l r) (lift2 subIv (bound B l) (bound B r))
  | .Binary .Mul l r => known B (.Binary .Mul l r) (lift2 mulIv (bound B l) (bound B r))
  | .Count a => B.count a
  | .Sum a => lift2 sumIv (B.count a) (B.elem a)
  | .Extreme a _ k => (B.elem a).map (hullIv · ⟨k, k⟩)
  | .EndOf a _ => B.elem a
  | .Length e => lengthBound B e
  | .PowerOfTwo e => (bound B e).bind powIv
  | .Convert e _ f => (bound B e).map (mulIv · ⟨f, f⟩)
  | .Choice c a b => lift2 hullIv (bound (assume B c) a) (bound (assumeNot B c) b)
  | .Invoke o _ => B.result o
  -- An attribute of another object: within its declared range.
  | .Member x a => known B (.Member x a) (B.member a)
  | .Accumulate v a b => lift2 sumIv (B.count a) (bound (B.elemOf v a) b)
  | .Repeat v s st u n =>
    (bound B s).bind (roundsBound B v (fun B' => bound B' st) u n.toNat)
  | .Apply f x o => (bound B x).bind (applyBound f o)
  | _ => none

theorem lift2_some {f : Iv → Iv → Iv} {a b : Option Iv} {i : Iv} (h : lift2 f a b = some i) :
    ∃ x y, a = some x ∧ b = some y ∧ i = f x y := by
  match a, b with
  | some x, some y => simp [lift2] at h; exact ⟨x, y, rfl, rfl, h.symm⟩
  | none, _ => simp [lift2] at h
  | some _, none => simp [lift2] at h

/-- A sum of `n` integers between `lo` and `hi` lies between `n * lo` and `n * hi`. -/
theorem sumVals_bounds {lo hi : Int} : ∀ (xs : List Val) (s : Int), sumVals xs = some s →
    (∀ v, Val.int v ∈ xs → lo ≤ v ∧ v ≤ hi) →
    (xs.length : Int) * lo ≤ s ∧ s ≤ (xs.length : Int) * hi := by
  intro xs
  induction xs with
  | nil =>
    intro s h _
    simp only [sumVals, Option.some.injEq] at h
    subst h
    simp
  | cons x xs ih =>
    intro s h hr
    cases x with
    | int v =>
      simp only [sumVals, Option.map_eq_some_iff] at h
      obtain ⟨t, ht, rfl⟩ := h
      have hv := hr v (List.mem_cons_self ..)
      have hxs := ih t ht fun w hw => hr w (List.mem_cons_of_mem _ hw)
      simp only [List.length_cons, Int.natCast_add, Int.natCast_one, Int.add_mul, Int.one_mul]
      generalize (xs.length : Int) * lo = a at *
      generalize (xs.length : Int) * hi = b at *
      omega
    | dec _ | bool _ | text _ | enum _ | obj _ | time _ => simp [sumVals] at h

theorem extFrom_bounds {lo hi : Int} (largest : Bool) : ∀ (xs : List Val) (m s : Int),
    extFrom largest m xs = some s → lo ≤ m ∧ m ≤ hi →
    (∀ v, Val.int v ∈ xs → lo ≤ v ∧ v ≤ hi) → lo ≤ s ∧ s ≤ hi := by
  intro xs
  induction xs with
  | nil =>
    intro m s h hm _
    simp only [extFrom, Option.some.injEq] at h
    subst h; exact hm
  | cons x xs ih =>
    intro m s h hm hr
    cases x with
    | int v =>
      simp only [extFrom] at h
      have hv := hr v (List.mem_cons_self ..)
      refine ih _ s h ?_ fun w hw => hr w (List.mem_cons_of_mem _ hw)
      cases largest <;> simp only [Bool.false_eq_true, ite_false, ite_true] <;> omega
    | dec _ | bool _ | text _ | enum _ | obj _ | time _ => simp [extFrom] at h

/-- The largest (smallest) of integers between `lo` and `hi`, or `k`, lies
between the smaller and the larger of `lo` and `k`, `hi` and `k`. -/
theorem extremeVals_bounds {lo hi : Int} (largest : Bool) (k : Int) (xs : List Val) (s : Int)
    (h : extremeVals largest k xs = some s) (hr : ∀ v, Val.int v ∈ xs → lo ≤ v ∧ v ≤ hi) :
    min lo k ≤ s ∧ s ≤ max hi k := by
  match xs, h with
  | [], h =>
    simp only [extremeVals, Option.some.injEq] at h
    subst h; omega
  | .int v :: xs, h =>
    simp only [extremeVals] at h
    have hv := hr v (List.mem_cons_self ..)
    have := extFrom_bounds largest xs v s h hv fun w hw => hr w (List.mem_cons_of_mem _ hw)
    omega
  | .dec _ :: _, h | .bool _ :: _, h | .text _ :: _, h | .enum _ :: _, h => simp [extremeVals] at h

theorem known_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {e : Expr} {base : Option Iv}
    {i : Iv} {w : Val} (he : eval ρ e = some w) (hbase : ∀ j, base = some j → w.isIn j)
    (h : known B e base = some i) : w.isIn i := by
  unfold known at h
  split at h
  next p hp =>
    have hmem := List.mem_of_find?_eq_some hp
    have heq : p.1 = e := by simpa using List.find?_some hp
    have hpv : w.isIn p.2 := hB.exprs p.1 p.2 w hmem (heq ▸ he)
    cases base with
    | none => simp only [Option.some.injEq] at h; subst h; exact hpv
    | some b =>
      simp only [Option.some.injEq] at h; subst h
      obtain ⟨v, rfl, h1⟩ := hpv
      obtain ⟨u, hu, h2⟩ := hbase b rfl
      cases hu
      exact ⟨v, rfl, by unfold meet Iv.has at *; simp only at *; omega⟩
  next => exact hbase i h

/-- An arithmetic operator on two bounded values: whole numbers, so its
value is their sum, difference or product. -/
theorem arith_ints {op : BinaryOp} (h1 : op ≠ .And) (h2 : op ≠ .Or) {a b : Option Val} {w : Val}
    {i j : Iv} (h : binop op a b = some w) (ha : ∀ x, a = some x → x.isIn i)
    (hb : ∀ y, b = some y → y.isIn j) :
    ∃ x y, i.has x ∧ j.has y ∧ intOp op x y = some w := by
  obtain ⟨x, y, rfl, rfl, hxy⟩ := binop_strict h1 h2 h
  obtain ⟨u, rfl, hu⟩ := ha x rfl
  obtain ⟨v, rfl, hv⟩ := hb y rfl
  exact ⟨u, v, hu, hv, hxy⟩

theorem sumVals_ints : ∀ (xs : List Val) (s : Int), sumVals xs = some s → ∀ x ∈ xs, ∃ v, x = .int v
  | [], _, _, _, hx => by cases hx
  | .int v :: xs, s, h, x, hx => by
    simp only [sumVals, Option.map_eq_some_iff] at h
    obtain ⟨t, ht, _⟩ := h
    cases hx with
    | head => exact ⟨v, rfl⟩
    | tail _ hx => exact sumVals_ints xs t ht x hx
  | .dec _ :: _, _, h, _, _ | .bool _ :: _, _, h, _, _ | .text _ :: _, _, h, _, _
  | .enum _ :: _, _, h, _, _ | .obj _ :: _, _, h, _, _ | .time _ :: _, _, h, _, _ => by simp [sumVals] at h

/-- The sum of a list whose length lies in `c` and whose elements lie in `e`. -/
theorem sum_sound {c e : Iv} {xs : List Val} {s : Int} (hs : sumVals xs = some s)
    (hn : c.has xs.length) (hel : ∀ x ∈ xs, x.isIn e) : (sumIv c e).has s := by
  have hb := sumVals_bounds xs s hs fun v hv => by
    obtain ⟨u, hu, h⟩ := hel _ hv; cases hu; exact h
  have hlo := mulIv_sound (j := ⟨e.lo, e.lo⟩) (y := e.lo) hn ⟨Int.le_refl _, Int.le_refl _⟩
  have hhi := mulIv_sound (j := ⟨e.hi, e.hi⟩) (y := e.hi) hn ⟨Int.le_refl _, Int.le_refl _⟩
  unfold sumIv Iv.has at *
  simp only at *
  omega

/-- Every value of an expression with an interval is a whole number in it. -/
theorem bound_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) :
    ∀ (e : Expr) (i : Iv) (w : Val), bound B e = some i → eval ρ e = some w → w.isIn i := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) generalizing B ρ with
  | nil => trivial
  | cons _ _ _ _ => trivial
  -- Formulas are expanded before the gate (`qed_model::formulas`): what
  -- is left has no interval.
  | Formula _ _ => intro i w hb _; simp [bound] at hb
  | Apply f x o ih _ =>
    intro i w hb he
    simp only [bound] at hb
    cases hx : bound B x with
    | none => simp [hx] at hb
    | some j =>
      simp only [hx, Option.bind] at hb
      unfold applyBound at hb
      split at hb
      next k =>
        split at hb
        next hk =>
          simp only [Option.some.injEq] at hb; subst hb
          simp only [eval] at he
          split at he
          next a b ha hb' =>
            simp only [Option.some.injEq, Val.int.injEq] at hb'
            subst hb'
            split at he
            next => omega
            next =>
              simp only [Option.some.injEq] at he; subst he
              rw [fdiv_pos hk]
              obtain ⟨u, hu, h⟩ := ih hB j _ hx ha
              cases hu
              exact ⟨_, rfl, divIv_sound hk h⟩
          next => cases he
        next => cases hb
      next k =>
        split at hb
        next hk =>
          simp only [Option.some.injEq] at hb; subst hb
          simp only [eval] at he
          split at he
          next a b ha hb' =>
            simp only [Option.some.injEq, Val.int.injEq] at hb'
            subst hb'
            split at he
            next => omega
            next =>
              simp only [Option.some.injEq] at he; subst he
              rw [fdiv_pos hk]
              obtain ⟨u, hu, h⟩ := ih hB j _ hx ha
              cases hu
              have hn : (negIv j).has (-a) := by unfold negIv Iv.has at *; simp only; omega
              have hd := divIv_sound hk hn
              exact ⟨_, rfl, by unfold negIv divIv Iv.has at *; simp only at *; omega⟩
          next => cases he
        next => cases hb
      next => cases hb
  | IntLit k =>
    intro i w hb he
    simp only [bound, Option.some.injEq] at hb
    simp only [eval, Option.some.injEq] at he
    subst hb; subst he
    exact ⟨k, rfl, Int.le_refl _, Int.le_refl _⟩
  | AttrRef a => intro i w hb he; exact hB.attr a i w hb he
  | DerivedRef _ => intro i w hb he; simp [eval] at he
  | Invoke o args _ => intro i w hb he; exact hB.result o args i w hb he
  | Accumulate x a b ih =>
    intro i w hb he
    simp only [bound] at hb
    obtain ⟨c, e, hc, he', rfl⟩ := lift2_some hb
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, ys, hys, s, hs, rfl⟩ := he
    refine ⟨s, rfl, sum_sound hs ?_ ?_⟩
    · rw [evalEach_length xs ys hys]; exact hB.count a c xs hc hxs
    · intro y hy
      obtain ⟨x', hx', hy'⟩ := evalEach_mem xs ys hys y hy
      exact ih (elemOf_sound hB hxs hx') e y he' hy'
  | Repeat x s st u n ihs ihst _ =>
    intro i w hb he
    simp only [bound, Option.bind_eq_some_iff] at hb
    obtain ⟨S, hS, hR⟩ := hb
    rw [eval_repeat] at he
    simp only [Option.bind_eq_some_iff] at he
    obtain ⟨x0, hx0, he⟩ := he
    obtain ⟨a, rfl, ha⟩ := ihs hB S x0 hS hx0
    exact roundsBound_sound hB (fun B' ρ' i w hB' h1 h2 => ihst hB' i w h1 h2) n.toNat S i a w
      ha hR he
  | Member x a _ =>
    intro i w hb he
    simp only [bound] at hb
    refine known_sound hB he (fun j hj => ?_) hb
    simp only [eval] at he
    split at he
    next o _ => exact hB.member o a j w hj he
    next => simp at he
  | ParamRef p => intro i w hb he; exact hB.param p i w hb he
  | Count a =>
    intro i w hb he
    simp only [bound] at hb
    simp only [eval, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, rfl⟩ := he
    exact ⟨_, rfl, hB.count a i xs hb hxs⟩
  | Sum a =>
    intro i w hb he
    simp only [bound] at hb
    obtain ⟨c, e, hc, he', rfl⟩ := lift2_some hb
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, s, hs, rfl⟩ := he
    exact ⟨s, rfl, sum_sound hs (hB.count a c xs hc hxs) (hB.elem a e xs he' hxs)⟩
  | Extreme a x k =>
    intro i w hb he
    simp only [bound, Option.map_eq_some_iff] at hb
    obtain ⟨e, he', rfl⟩ := hb
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, s, hs, rfl⟩ := he
    have := extremeVals_bounds _ k xs s hs fun v hv => by
      obtain ⟨u, hu, h⟩ := hB.elem a e xs he' hxs _ hv; cases hu; exact h
    exact ⟨s, rfl, by unfold hullIv Iv.has; simp only; omega⟩
  | EndOf a x =>
    intro i w hb he
    simp only [bound] at hb
    simp only [eval, Option.bind_eq_some_iff] at he
    obtain ⟨xs, hxs, hv⟩ := he
    apply hB.elem a i xs hb hxs
    split at hv
    · exact List.mem_of_mem_head? hv
    · exact List.mem_of_getLast? hv
  | Length e _ =>
    intro i w hb he
    simp only [bound] at hb
    simp only [eval] at he
    split at he
    next s hs =>
      simp only [Option.some.injEq] at he
      subst he
      exact ⟨_, rfl, lengthBound_sound hB hb hs⟩
    next => cases he
  | Choice c a b _ iha ihb =>
    intro i w hb he
    simp only [bound] at hb
    obtain ⟨x, y, hx, hy, rfl⟩ := lift2_some hb
    simp only [eval] at he
    split at he
    next hc => exact isIn_hull (.inl (iha (assume_sound c B hB hc) x w hx he))
    next hc => exact isIn_hull (.inr (ihb (assumeNot_sound c B hB hc) y w hy he))
    next => cases he
  | PowerOfTwo e ih =>
    intro i w hb he
    simp only [bound, Option.bind_eq_some_iff] at hb
    obtain ⟨j, hj, hp⟩ := hb
    simp only [eval] at he
    split at he
    next n hn =>
      split at he
      next h0 =>
        simp only [Option.some.injEq] at he
        subst he
        obtain ⟨u, hu, h⟩ := ih hB j _ hj hn
        cases hu
        exact ⟨_, rfl, powIv_sound hp h h0⟩
      next => cases he
    next => cases he
  | Convert e u f ih =>
    intro i w hb he
    simp only [bound, Option.map_eq_some_iff] at hb
    obtain ⟨j, hj, rfl⟩ := hb
    simp only [eval] at he
    split at he
    next n hn =>
      simp only [Option.some.injEq] at he
      subst he
      obtain ⟨u, hu, h⟩ := ih hB j _ hj hn
      cases hu
      exact ⟨_, rfl, mulIv_sound h (by unfold Iv.has; simp)⟩
    next => cases he
  | Unary op e ih =>
    intro i w hb he
    cases op with
    | Not => simp [bound] at hb
    | Neg =>
      simp only [bound, Option.map_eq_some_iff] at hb
      obtain ⟨j, hj, rfl⟩ := hb
      simp only [eval] at he
      cases hx : eval ρ e with
      | none => simp [hx] at he
      | some x =>
        obtain ⟨v, rfl, h⟩ := ih hB j x hj hx
        simp only [hx, Option.some.injEq] at he
        subst he
        exact ⟨_, rfl, by unfold negIv Iv.has at *; simp only at *; omega⟩
  | Binary op l r ihl ihr =>
    intro i w hb he
    have he0 := he
    simp only [eval] at he
    cases op with
    | Add =>
      simp only [bound] at hb
      refine known_sound hB he0 (fun j hj => ?_) hb
      obtain ⟨a, b, ha, hb', rfl⟩ := lift2_some hj
      obtain ⟨x, y, hx, hy, h⟩ := arith_ints (by decide) (by decide) he
        (fun x hx => ihl hB a x ha hx) (fun y hy => ihr hB b y hb' hy)
      simp only [intOp, Option.some.injEq] at h
      exact ⟨_, h.symm, by unfold addIv Iv.has at *; simp only at *; omega⟩
    | Sub =>
      simp only [bound] at hb
      refine known_sound hB he0 (fun j hj => ?_) hb
      obtain ⟨a, b, ha, hb', rfl⟩ := lift2_some hj
      obtain ⟨x, y, hx, hy, h⟩ := arith_ints (by decide) (by decide) he
        (fun x hx => ihl hB a x ha hx) (fun y hy => ihr hB b y hb' hy)
      simp only [intOp, Option.some.injEq] at h
      exact ⟨_, h.symm, by unfold subIv Iv.has at *; simp only at *; omega⟩
    | Mul =>
      simp only [bound] at hb
      refine known_sound hB he0 (fun j hj => ?_) hb
      obtain ⟨a, b, ha, hb', rfl⟩ := lift2_some hj
      obtain ⟨x, y, hx, hy, h⟩ := arith_ints (by decide) (by decide) he
        (fun x hx => ihl hB a x ha hx) (fun y hy => ihr hB b y hb' hy)
      simp only [intOp, Option.some.injEq] at h
      exact ⟨_, h.symm, mulIv_sound hx hy⟩
    | Lt | Le | Gt | Ge | Eq | Ne | And | Or | Div | Pow | Earlier | Later => simp [bound] at hb
  | _ => intros; rename_i hb _; simp [bound] at hb

/-! ## Decimals -/

/-- The interval of whole numbers, as an interval of decimals. -/
def DIv.ofIv (i : Iv) : DIv := ⟨⟨some (.ofInt i.lo), false⟩, ⟨some (.ofInt i.hi), false⟩⟩

theorem isWithin_ofIv {w : Val} {i : Iv} (h : w.isIn i) : w.isWithin (DIv.ofIv i) := by
  obtain ⟨v, rfl, h⟩ := h
  refine ⟨v, rfl, ⟨?_, fun h => by cases h⟩, ⟨?_, fun h => by cases h⟩⟩
  · rw [val_ofInt]; exact Rat.intCast_le_intCast.mpr h.1
  · rw [val_ofInt]; exact Rat.intCast_le_intCast.mpr h.2

/-- The values a number may take, whole or decimal: from the numbers
written, the ranges of the decimals it reads, sums, differences, products
and choices (step 49b), written as a formula or not; a whole number has the
interval `bound` gives. Its ends are exact; a product keeps its ends in, so
the interval is never narrower than the values. Conditions that compare an
attribute or a parameter with a number narrow it. -/
def decBound (B : Bounds) : Expr → Option DIv
  | .DecimalLit s => (parseDecimal s).map .point
  | .AttrRef a => (B.dattr a).or ((B.attr a).map .ofIv)
  | .ParamRef p => (B.dparam p).or ((B.param p).map .ofIv)
  | .EndOf a _ => (B.delem a).or ((B.elem a).map .ofIv)
  | .Invoke o _ => (B.dresult o).or ((B.result o).map .ofIv)
  | .Unary .Neg e => (decBound B e).map DIv.neg
  | .Binary .Add l r => do let i ← decBound B l; let j ← decBound B r; pure (i.add j)
  | .Binary .Sub l r => do let i ← decBound B l; let j ← decBound B r; pure (i.add j.neg)
  | .Binary .Mul l r => do let i ← decBound B l; let j ← decBound B r; pure (i.mul j)
  | .Choice _ a b => do let i ← decBound B a; let j ← decBound B b; pure (i.hull j)
  | .Formula e => decBound B e
  | e => (bound B e).map .ofIv

/-- A name bounded among the decimals, or among the whole numbers. -/
theorem or_sound {w : Val} {d : Option DIv} {n : Option Iv} {i : DIv}
    (h : d.or (n.map .ofIv) = some i) (hd : ∀ j, d = some j → w.isWithin j)
    (hn : ∀ j, n = some j → w.isIn j) : w.isWithin i := by
  cases d with
  | some j => simp only [Option.some_or, Option.some.injEq] at h; subst h; exact hd j rfl
  | none =>
    simp only [Option.none_or, Option.map_eq_some_iff] at h
    obtain ⟨j, hj, rfl⟩ := h
    exact isWithin_ofIv (hn j hj)

/-- Every value of an expression with an interval of decimals is a number
in it. -/
theorem decBound_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) :
    ∀ (e : Expr) (i : DIv) (w : Val), decBound B e = some i → eval ρ e = some w → w.isWithin i := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | DecimalLit s =>
    intro i w hb he
    simp only [decBound, Option.map_eq_some_iff] at hb
    obtain ⟨d, hd, rfl⟩ := hb
    simp only [eval, hd, Option.map_some, Option.some.injEq] at he
    subst he
    exact ⟨_, rfl, point_sound d⟩
  | AttrRef a =>
    intro i w hb he
    exact or_sound hb (fun j h => hB.dattr a j w h he) (fun j h => hB.attr a j w h he)
  | ParamRef p =>
    intro i w hb he
    exact or_sound hb (fun j h => hB.dparam p j w h he) (fun j h => hB.param p j w h he)
  | Invoke o args _ =>
    intro i w hb he
    exact or_sound hb (fun j h => hB.dresult o args j w h he) (fun j h => hB.result o args j w h he)
  | EndOf a x =>
    intro i w hb he
    simp only [eval, Option.bind_eq_some_iff] at he
    obtain ⟨xs, hxs, hv⟩ := he
    have hm : w ∈ xs := by
      split at hv
      · exact List.mem_of_mem_head? hv
      · exact List.mem_of_getLast? hv
    exact or_sound hb (fun j h => hB.delem a j xs h hxs w hm) (fun j h => hB.elem a j xs h hxs w hm)
  | Unary op e ih =>
    intro i w hb he
    cases op with
    | Not => simp [decBound, bound] at hb
    | Neg =>
      simp only [decBound, Option.map_eq_some_iff] at hb
      obtain ⟨j, hj, rfl⟩ := hb
      simp only [eval] at he
      cases hx : eval ρ e with
      | none => simp [hx] at he
      | some x =>
        obtain ⟨q, hq, h⟩ := ih j x hj hx
        rw [hx] at he
        cases x <;> simp only [Val.num, Option.some.injEq, reduceCtorEq] at hq he <;> subst hq <;>
          subst he
        · exact ⟨_, rfl, by rw [Rat.intCast_neg]; exact neg_sound h⟩
        · exact ⟨_, rfl, neg_sound h⟩
  | Binary op l r ihl ihr =>
    intro i w hb he
    cases op with
    | Add =>
      simp only [decBound, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
        Option.some.injEq] at hb
      obtain ⟨a, ha, b, hb, rfl⟩ := hb
      obtain ⟨x, y, hx, hy, h⟩ := binop_strict (by decide) (by decide) he
      obtain ⟨p, q, r, hp, hq, hr, rfl⟩ := valOp_arith (.inl rfl) h
      obtain ⟨p', hp', h1⟩ := ihl a x ha hx
      obtain ⟨q', hq', h2⟩ := ihr b y hb hy
      rw [hp] at hp'; rw [hq] at hq'; cases hp'; cases hq'
      exact ⟨_, hr, add_sound h1 h2⟩
    | Sub =>
      simp only [decBound, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
        Option.some.injEq] at hb
      obtain ⟨a, ha, b, hb, rfl⟩ := hb
      obtain ⟨x, y, hx, hy, h⟩ := binop_strict (by decide) (by decide) he
      obtain ⟨p, q, r, hp, hq, hr, rfl⟩ := valOp_arith (.inr (.inl rfl)) h
      obtain ⟨p', hp', h1⟩ := ihl a x ha hx
      obtain ⟨q', hq', h2⟩ := ihr b y hb hy
      rw [hp] at hp'; rw [hq] at hq'; cases hp'; cases hq'
      refine ⟨_, hr, ?_⟩
      simp only [arithOf, Rat.sub_eq_add_neg]
      exact add_sound h1 (neg_sound h2)
    | Mul =>
      simp only [decBound, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
        Option.some.injEq] at hb
      obtain ⟨a, ha, b, hb, rfl⟩ := hb
      obtain ⟨x, y, hx, hy, h⟩ := binop_strict (by decide) (by decide) he
      obtain ⟨p, q, r, hp, hq, hr, rfl⟩ := valOp_arith (.inr (.inr rfl)) h
      obtain ⟨p', hp', h1⟩ := ihl a x ha hx
      obtain ⟨q', hq', h2⟩ := ihr b y hb hy
      rw [hp] at hp'; rw [hq] at hq'; cases hp'; cases hq'
      exact ⟨_, hr, mul_sound h1 h2⟩
    | Lt | Le | Gt | Ge | Eq | Ne | And | Or | Div | Pow | Earlier | Later =>
      simp [decBound, bound] at hb
  | Choice c a b _ iha ihb =>
    intro i w hb he
    simp only [decBound, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
      Option.some.injEq] at hb
    obtain ⟨x, hx, y, hy, rfl⟩ := hb
    simp only [eval] at he
    split at he
    next => obtain ⟨q, hq, h⟩ := iha x w hx he; exact ⟨q, hq, hull_sound (.inl h)⟩
    next => obtain ⟨q, hq, h⟩ := ihb y w hy he; exact ⟨q, hq, hull_sound (.inr h)⟩
    next => cases he
  | Formula e ih => intro i w hb he; exact ih i w hb he
  | _ =>
    intros; rename_i i w hb he
    simp only [decBound, Option.map_eq_some_iff] at hb
    obtain ⟨j, hj, rfl⟩ := hb
    exact isWithin_ofIv (bound_sound hB _ j w hj he)

/-! ## A value within a range -/

/-- The value is a number of the type, within the range: a whole number for
an integer, a whole or decimal number for a decimal. -/
def InRange (t : TypeRef) (r : Range) (w : Val) : Prop :=
  if t = decT then w.isWithin (.ofRange r) else w.isIn (ofRange r)

/-- What the bounds say of a value set where a range is: that it is within
it, that they do not bound it, or what it may be instead, in words. -/
inductive Fit where
  | within
  | unbounded
  | outside (values : String)

/-- A number as the model writes it: `negative 40`. -/
def num (v : Int) : String := if v < 0 then s!"negative {-v}" else toString v

/-- Whether a value of type `t` stays within the range. -/
def fit (B : Bounds) (t : TypeRef) (r : Range) (e : Expr) : Fit :=
  if t = decT then
    match decBound B e with
    | none => .unbounded
    | some i => if i.within r then .within else .outside i.text
  else
    match bound B e with
    | none => .unbounded
    | some i => if i.within (ofRange r) then .within
      else .outside s!"anything from {num i.lo} to {num i.hi}"

theorem isIn_within {w : Val} {i j : Iv} (h : w.isIn i) (hw : i.within j) : w.isIn j := by
  obtain ⟨v, rfl, h⟩ := h
  exact ⟨v, rfl, by unfold Iv.within at hw; unfold Iv.has at *; omega⟩

/-- A value shown within a range is a number of the range, in every state
that fits the bounds. -/
theorem fit_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {t : TypeRef} {r : Range} {e : Expr}
    (h : fit B t r e = .within) {w : Val} (he : eval ρ e = some w) : InRange t r w := by
  unfold fit at h
  unfold InRange
  split at h
  next ht =>
    simp only [ht, ↓reduceIte]
    split at h
    · cases h
    next i hi =>
      split at h
      next hw =>
        obtain ⟨q, hq, hin⟩ := decBound_sound hB e i w hi he
        exact ⟨q, hq, within_sound hin hw⟩
      · cases h
  next ht =>
    simp only [ht, ↓reduceIte]
    split at h
    · cases h
    next i hi =>
      split at h
      next hw => exact isIn_within (bound_sound hB e i w hi he) hw
      · cases h

/-- Record that `e` lies in `f` of its current interval. -/
def addFact (B : Bounds) (e : Expr) (f : Iv → Iv) : Bounds :=
  match bound B e with
  | some i => { B with exprs := (e, f i) :: B.exprs }
  | none => B

/-- A calculation, or a value of another object (step 28d), whose interval a
condition can narrow as a whole. -/
def isArith : Expr → Bool
  | .Binary .Add _ _ | .Binary .Sub _ _ | .Binary .Mul _ _ | .Member _ _ => true
  | _ => false

/-- One comparison of a variable, a count or a calculation with a number. -/
def fact (B : Bounds) (op : BinaryOp) : Expr → Expr → Bounds
  | .AttrRef a, .IntLit k => setAttr B a (narrow op k)
  | .ParamRef p, .IntLit k => setParam B p (narrow op k)
  | .IntLit k, .AttrRef a => setAttr B a (narrow (flip op) k)
  | .IntLit k, .ParamRef p => setParam B p (narrow (flip op) k)
  | .Count a, .IntLit k => setCount B a (narrow op k)
  | .IntLit k, .Count a => setCount B a (narrow (flip op) k)
  | l, .IntLit k => if isArith l then addFact B l (narrow op k) else B
  | .IntLit k, r => if isArith r then addFact B r (narrow (flip op) k) else B
  | _, _ => B

/-- Narrow the bounds by what a true condition establishes: its comparisons of
an attribute or parameter with a number, through `and`. -/
def refine (B : Bounds) : Expr → Bounds
  | .Binary .And l r => refine (refine B l) r
  | .Binary op l r => if Comparison op then fact (decFact B op l r) op l r else B
  | _ => B

theorem addFact_sound {B : Bounds} {ρ : Env} {e : Expr} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i v, i.has v → eval ρ e = some (.int v) → (f i).has v) : Fits (addFact B e f) ρ := by
  unfold addFact
  split
  next i hi =>
    exact { hB with
      exprs := by
        intro e' j w hm hw
        simp only [List.mem_cons, Prod.mk.injEq] at hm
        rcases hm with ⟨rfl, rfl⟩ | hm
        · obtain ⟨v, rfl, h⟩ := bound_sound hB e' i w hi hw
          exact ⟨v, rfl, hf i v h hw⟩
        · exact hB.exprs _ _ _ hm hw }
  next => exact hB

theorem fact_sound {B : Bounds} {ρ : Env} {op : BinaryOp} {l r : Expr} (hB : Fits B ρ)
    (h : binop op (eval ρ l) (eval ρ r) = some (.bool true)) : Fits (fact B op l r) ρ := by
  unfold fact
  split
  next a k =>
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi h
  next p k =>
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi h
  next k a =>
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi (flip_sound h)
  next k p =>
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi (flip_sound h)
  next a k =>
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, binop_ints] at h; exact narrow_sound hi h
  next k a =>
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, binop_ints] at h; exact narrow_sound hi (flip_sound h)
  next =>
    split
    · exact addFact_sound hB fun i v hi hv => by
        rw [hv] at h; exact narrow_sound hi ((binop_ints _ _ _).symm.trans h)
    · exact hB
  next =>
    split
    · exact addFact_sound hB fun i v hi hv => by
        rw [hv] at h; exact narrow_sound hi (flip_sound ((binop_ints _ _ _).symm.trans h))
    · exact hB
  next => exact hB

theorem refine_sound {ρ : Env} : ∀ (g : Expr) (B : Bounds), Fits B ρ →
    eval ρ g = some (.bool true) → Fits (refine B g) ρ := by
  intro g
  induction g using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro B hB hg
    cases op with
    | And =>
      simp only [eval] at hg
      obtain ⟨hl, hr⟩ := binop_and hg
      exact ihr _ (ihl B hB hl) hr
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | Or | Div | Pow | Earlier | Later =>
      simp only [refine]
      split
      next hc => exact fact_sound (decFact_sound (comparison_isCmp hc) hB hg) hg
      next => exact hB
  | _ => intro B hB _; simp only [refine]; exact hB

/-! ## What a false condition establishes -/

/-- Narrow the bounds by what a false condition establishes: its negated
comparisons of an attribute or parameter with a number, through `or`. -/
def refineFalse (B : Bounds) : Expr → Bounds
  | .Binary .Or l r => refineFalse (refineFalse B l) r
  | .Binary op l r =>
    match negOp op with
    | some n => fact (decFact B n l r) n l r
    | none => B
  | _ => B

theorem refineFalse_sound {ρ : Env} : ∀ (g : Expr) (B : Bounds), Fits B ρ →
    eval ρ g = some (.bool false) → Fits (refineFalse B g) ρ := by
  intro g
  induction g using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro B hB hg
    cases op with
    | Or =>
      simp only [eval] at hg
      obtain ⟨hl, hr⟩ := binop_or_false hg
      exact ihr _ (ihl B hB hl) hr
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | And | Div | Pow | Earlier | Later =>
      simp only [refineFalse]
      split
      next n hn =>
        simp only [eval] at hg
        exact fact_sound (decFact_sound (negOp_isCmp hn) hB (negOp_sound hn hg)) (negOp_sound hn hg)
      next => exact hB
  | _ => intro B hB _; simp only [refineFalse]; exact hB

end Qed.Ranges
