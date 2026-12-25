/-
The interval of each expression from declared ranges (`bound`), narrowed by
what a true or false condition establishes (`refine`, `refineFalse`), with
their soundness proofs.
-/
import Qed.Gate.Ranges.Lengths

namespace Qed.Ranges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions


/-- Narrow an interval by `v op k` (the variable on the left). -/
def narrow (op : BinaryOp) (k : Int) (i : Iv) : Iv :=
  match op with
  | .Lt => ⟨i.lo, min i.hi (k - 1)⟩
  | .Le => ⟨i.lo, min i.hi k⟩
  | .Gt => ⟨max i.lo (k + 1), i.hi⟩
  | .Ge => ⟨max i.lo k, i.hi⟩
  | .Eq => ⟨max i.lo k, min i.hi k⟩
  -- Different from an end of the interval: that end is left out (`the n is
  -- equal to 0` false, for an n from 0 to 100, leaves 1 to 100).
  | .Ne => if i.lo = k then ⟨k + 1, i.hi⟩ else if i.hi = k then ⟨i.lo, k - 1⟩ else i
  | _ => i

/-- `k op v` is `v (flip op) k`. -/
def flip : BinaryOp → BinaryOp
  | .Lt => .Gt
  | .Le => .Ge
  | .Gt => .Lt
  | .Ge => .Le
  | op => op

def Comparison (op : BinaryOp) : Prop := op = .Lt ∨ op = .Le ∨ op = .Gt ∨ op = .Ge ∨ op = .Eq

instance (op : BinaryOp) : Decidable (Comparison op) := by unfold Comparison; infer_instance

theorem narrow_sound {op : BinaryOp} {x k : Int} {i : Iv} (hi : i.has x)
    (h : intOp op x k = some (.bool true)) : (narrow op k i).has x := by
  unfold Iv.has at *
  cases op <;> simp [intOp, narrow] at h ⊢ <;> (try split) <;> (try split) <;> simp_all <;> omega

theorem flip_sound {op : BinaryOp} {x k : Int} (h : intOp op k x = some (.bool true)) :
    intOp (flip op) x k = some (.bool true) := by
  cases op <;> simp [intOp, flip] at h ⊢ <;> omega

def setAttr (B : Bounds) (a : Id) (f : Iv → Iv) : Bounds :=
  { B with attr := fun x => if x = a then (B.attr a).map f else B.attr x }

def setParam (B : Bounds) (p : String) (f : Iv → Iv) : Bounds :=
  { B with param := fun x => if x = p then (B.param p).map f else B.param x }

def setCount (B : Bounds) (a : Id) (f : Iv → Iv) : Bounds :=
  { B with count := fun x => if x = a then (B.count a).map f else B.count x }

theorem setAttr_sound {B : Bounds} {ρ : Env} {a : Id} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i v, ρ.attr a = some (.int v) → i.has v → (f i).has v) : Fits (setAttr B a f) ρ := by
  refine ⟨?_, hB.param, hB.count, hB.elem, hB.len, hB.plen, hB.exprs, hB.result, hB.member, hB.memberLen⟩
  intro x i v hx hv
  simp only [setAttr] at hx
  split at hx
  next he =>
    subst he
    simp only [Option.map_eq_some_iff] at hx
    obtain ⟨j, hj, rfl⟩ := hx
    exact hf j v hv (hB.attr x j v hj hv)
  next => exact hB.attr x i v hx hv

theorem setParam_sound {B : Bounds} {ρ : Env} {p : String} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i v, ρ.param p = some (.int v) → i.has v → (f i).has v) :
    Fits (setParam B p f) ρ := by
  refine ⟨hB.attr, ?_, hB.count, hB.elem, hB.len, hB.plen, hB.exprs, hB.result, hB.member, hB.memberLen⟩
  intro x i v hx hv
  simp only [setParam] at hx
  split at hx
  next he =>
    subst he
    simp only [Option.map_eq_some_iff] at hx
    obtain ⟨j, hj, rfl⟩ := hx
    exact hf j v hv (hB.param x j v hj hv)
  next => exact hB.param x i v hx hv

theorem setCount_sound {B : Bounds} {ρ : Env} {a : Id} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i xs, ρ.list a = some xs → i.has xs.length → (f i).has xs.length) :
    Fits (setCount B a f) ρ := by
  refine ⟨hB.attr, hB.param, ?_, hB.elem, hB.len, hB.plen, hB.exprs, hB.result, hB.member, hB.memberLen⟩
  intro x i xs hx hxs
  simp only [setCount] at hx
  split at hx
  next he =>
    subst he
    simp only [Option.map_eq_some_iff] at hx
    obtain ⟨j, hj, rfl⟩ := hx
    exact hf j xs hxs (hB.count x j xs hj hxs)
  next => exact hB.count x i xs hx hxs

/-- `v op k` is false exactly when `v (negOp op) k` is true. -/
def negOp : BinaryOp → Option BinaryOp
  | .Lt => some .Ge
  | .Le => some .Gt
  | .Gt => some .Le
  | .Ge => some .Lt
  | .Eq => some .Ne
  | .Ne => some .Eq
  | _ => none

theorem negOp_sound {op n : BinaryOp} (hn : negOp op = some n) {a b : Option Val}
    (h : binop op a b = some (.bool false)) : binop n a b = some (.bool true) := by
  match a, b with
  | some (.int x), some (.int y) =>
    cases op <;> cases hn <;> simp only [binop, intOp, Option.some.injEq, Val.bool.injEq,
      decide_eq_false_iff_not, decide_eq_true_eq] at h ⊢ <;> omega
  | some (.bool x), some (.bool y) => cases op <;> cases hn <;> simp_all [binop, boolOp]
  | some (.text x), some (.text y) => cases op <;> cases hn <;> simp_all [binop, otherOp]
  | some (.enum x), some (.enum y) => cases op <;> cases hn <;> simp_all [binop, otherOp]
  | none, _ => simp [binop] at h
  | some (.int _), none | some (.bool _), none | some (.text _), none
  | some (.enum _), none => simp [binop] at h
  | some (.int _), some (.bool _) | some (.int _), some (.text _)
  | some (.int _), some (.enum _) | some (.bool _), some (.int _)
  | some (.bool _), some (.text _) | some (.bool _), some (.enum _)
  | some (.text _), some (.int _) | some (.text _), some (.bool _)
  | some (.text _), some (.enum _) | some (.enum _), some (.int _)
  | some (.enum _), some (.bool _) | some (.enum _), some (.text _) => simp [binop] at h

theorem binop_or_false {a b : Option Val} (h : binop .Or a b = some (.bool false)) :
    a = some (.bool false) ∧ b = some (.bool false) := by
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

/-- One comparison of a variable or a count with a number: what a
conditional value's condition establishes for its branches (the facts
about whole calculations, which need `bound`, are left out). -/
def simpleFact (B : Bounds) (op : BinaryOp) : Expr → Expr → Bounds
  | .AttrRef a, .IntLit k => setAttr B a (narrow op k)
  | .ParamRef p, .IntLit k => setParam B p (narrow op k)
  | .IntLit k, .AttrRef a => setAttr B a (narrow (flip op) k)
  | .IntLit k, .ParamRef p => setParam B p (narrow (flip op) k)
  | .Count a, .IntLit k => setCount B a (narrow op k)
  | .IntLit k, .Count a => setCount B a (narrow (flip op) k)
  | _, _ => B

theorem simpleFact_sound {B : Bounds} {ρ : Env} {op : BinaryOp} {l r : Expr} (hB : Fits B ρ)
    (h : binop op (eval ρ l) (eval ρ r) = some (.bool true)) : Fits (simpleFact B op l r) ρ := by
  unfold simpleFact
  split
  next a k =>
    obtain ⟨x, hx, ht⟩ := binop_intR (k := k) h
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at hx; rw [hx] at hv; cases hv; exact narrow_sound hi ht
  next p k =>
    obtain ⟨x, hx, ht⟩ := binop_intR (k := k) h
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at hx; rw [hx] at hv; cases hv; exact narrow_sound hi ht
  next k a =>
    obtain ⟨y, hy, ht⟩ := binop_intL (k := k) h
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at hy; rw [hy] at hv; cases hv; exact narrow_sound hi (flip_sound ht)
  next k p =>
    obtain ⟨y, hy, ht⟩ := binop_intL (k := k) h
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at hy; rw [hy] at hv; cases hv; exact narrow_sound hi (flip_sound ht)
  next a k =>
    obtain ⟨x, hx, ht⟩ := binop_intR (k := k) h
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, Option.some.injEq, Val.int.injEq] at hx
      subst hx; exact narrow_sound hi ht
  next k a =>
    obtain ⟨y, hy, ht⟩ := binop_intL (k := k) h
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, Option.some.injEq, Val.int.injEq] at hy
      subst hy; exact narrow_sound hi (flip_sound ht)
  next => exact hB

/-- What a true condition establishes, through `and`, with `simpleFact`. -/
def assume (B : Bounds) : Expr → Bounds
  | .Binary .And l r => assume (assume B l) r
  | .Binary op l r => if Comparison op then simpleFact B op l r else B
  | _ => B

/-- What a false condition establishes, through `or`, with `simpleFact`. -/
def assumeNot (B : Bounds) : Expr → Bounds
  | .Binary .Or l r => assumeNot (assumeNot B l) r
  | .Binary op l r =>
    match negOp op with
    | some n => simpleFact B n l r
    | none => B
  | _ => B

theorem assume_sound {ρ : Env} : ∀ (g : Expr) (B : Bounds), Fits B ρ →
    eval ρ g = some (.bool true) → Fits (assume B g) ρ := by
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
      simp only [assume]
      split
      · exact simpleFact_sound hB hg
      · exact hB
  | _ => intro B hB _; simp only [assume]; exact hB

theorem assumeNot_sound {ρ : Env} : ∀ (g : Expr) (B : Bounds), Fits B ρ →
    eval ρ g = some (.bool false) → Fits (assumeNot B g) ρ := by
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
      simp only [assumeNot]
      split
      next n hn =>
        simp only [eval] at hg
        exact simpleFact_sound hB (negOp_sound hn hg)
      next => exact hB
  | _ => intro B hB _; simp only [assumeNot]; exact hB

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

/-- The bounds within a round: the variable in `S`. Facts about whole
expressions are dropped, since they may read the variable, and so is a
text length its name had. -/
def Bounds.enter (B : Bounds) (v : String) (S : Iv) : Bounds :=
  { B with param := fun p => if p = v then some S else B.param p,
           plen := fun p => if p = v then none else B.plen p,
           exprs := [] }

theorem enter_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {S : Iv} {x : Val}
    (hx : ∀ w, x = .int w → S.has w) : Fits (B.enter v S) (ρ.bind v x) := by
  refine ⟨hB.attr, ?_, hB.count, hB.elem, hB.len, ?_, ?_, hB.result, hB.member, hB.memberLen⟩
  · intro p i w hp hw
    simp only [Bounds.enter, Env.bind] at hp hw
    split at hp
    next h => cases hp; simp [h] at hw; exact hx w (by simp_all)
    next hne => simp [hne] at hw; exact hB.param p i w hp hw
  · intro p i s hp hs
    simp only [Bounds.enter, Env.bind] at hp hs
    split at hp
    next => cases hp
    next hne => simp [hne] at hs; exact hB.plen p i s hp hs
  · intro e i w he; simp [Bounds.enter] at he

/-- The interval of the variable in bounds, `S` when they have none. -/
def varIv (B : Bounds) (v : String) (S : Iv) : Iv := (B.param v).getD S

theorem varIv_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {S : Iv} {w : Int}
    (hρ : ρ.param v = some (.int w)) (hS : S.has w) : (varIv B v S).has w := by
  unfold varIv
  cases h : B.param v with
  | none => exact hS
  | some i => exact hB.param v i w h hρ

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

theorem roundsBound_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String}
    {step : Bounds → Option Iv} {st u : Expr}
    (hstep : ∀ (B' : Bounds) (ρ' : Env) (i : Iv) (w : Int), Fits B' ρ' → step B' = some i →
      eval ρ' st = some (.int w) → i.has w) :
    ∀ (k : Nat) (S R : Iv) (x : Val) (w : Int), (∀ a, x = .int a → S.has a) →
      roundsBound B v step u k S = some R → rounds (roundStep ρ v st u) k x = some (.int w) →
      R.has w := by
  intro k
  induction k with
  | zero =>
    intro S R x w hx hR hr
    simp only [roundsBound, Option.some.injEq] at hR
    simp only [rounds, Option.some.injEq] at hr
    subst hR; exact hx w hr
  | succ k ih =>
    intro S R x w hx hR hr
    simp only [rounds] at hr
    cases x with
    | int a =>
      have ha := hx a rfl
      have hB' := enter_sound (v := v) hB hx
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
            simp only [hfix, Option.bind_some, rounds_fix hfix k, Option.some.injEq,
              Val.int.injEq] at hr
            subst hr
            have hT := varIv_sound (assume_sound u _ hB' hu) hρ ha
            split at hR
            next => cases hR; exact hT
            next =>
              split at hR
              next h => unfold Iv.has at hT; omega
              next =>
                simp only [Option.map_eq_some_iff, Option.bind_eq_some_iff] at hR
                obtain ⟨R', _, rfl⟩ := hR
                unfold hullIv Iv.has at *; simp only at *; omega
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
              have hx'S : ∀ (S' : Iv), step (assumeNot (B.enter v S) u) = some S' →
                  ∀ b, x' = .int b → S'.has b := by
                intro S' hS' b hb
                subst hb
                exact hstep _ _ S' b (assumeNot_sound u _ hB' hu) hS' hx'
              split at hR
              next =>
                simp only [Option.bind_eq_some_iff] at hR
                obtain ⟨S', hS', hR⟩ := hR
                exact ih S' R x' w (hx'S S' hS') hR hr
              next =>
                simp only [Option.map_eq_some_iff, Option.bind_eq_some_iff] at hR
                obtain ⟨R', ⟨S', hS', hR'⟩, rfl⟩ := hR
                have := ih S' R' x' w (hx'S S' hS') hR' hr
                unfold hullIv Iv.has at *; simp only at *; omega
        | _ => simp [roundStep, hu] at hr
    | _ => simp [roundStep] at hr

/-- The bounds of the value of each element of a list in a sum: the
element named like a parameter, within the range of the list's elements. -/
def Bounds.elemOf (B : Bounds) (v : String) (a : Id) : Bounds :=
  { B with param := fun p => if p = v then B.elem a else B.param p,
           plen := fun p => if p = v then none else B.plen p,
           exprs := [] }

theorem elemOf_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {a : Id}
    {xs : List Val} {x : Val} (hxs : ρ.list a = some xs) (hx : x ∈ xs) :
    Fits (B.elemOf v a) (ρ.bind v x) := by
  refine ⟨hB.attr, ?_, hB.count, hB.elem, hB.len, ?_, ?_, hB.result, hB.member, hB.memberLen⟩
  · intro p i w hp hw
    simp only [Bounds.elemOf, Env.bind] at hp hw
    split at hp
    next h =>
      simp [h] at hw
      subst hw
      exact hB.elem a i xs hp hxs w hx
    next hne => simp [hne] at hw; exact hB.param p i w hp hw
  · intro p i s hp hs
    simp only [Bounds.elemOf, Env.bind] at hp hs
    split at hp
    next => cases hp
    next hne => simp [hne] at hs; exact hB.plen p i s hp hs
  · intro e i w he; simp [Bounds.elemOf] at he

/-- The powers of two of an interval of exponents: a negative exponent has
no power, so `2 ^ lo.toNat` is a lower bound whatever `lo` is. -/
def powIv (i : Iv) : Iv := ⟨2 ^ i.lo.toNat, 2 ^ i.hi.toNat⟩

theorem two_pow_mono {a b : Nat} (h : a ≤ b) : (2 : Int) ^ a ≤ 2 ^ b := by
  have := Nat.pow_le_pow_right (by decide : 0 < 2) h
  exact_mod_cast this

theorem powIv_sound {i : Iv} {n : Int} (hi : i.has n) (h0 : 0 ≤ n) :
    (powIv i).has (2 ^ n.toNat) := by
  unfold powIv Iv.has at *
  exact ⟨two_pow_mono (by omega), two_pow_mono (by omega)⟩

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
  | .PowerOfTwo e => (bound B e).map powIv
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
    | bool _ | text _ | enum _ | obj _ => simp [sumVals] at h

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
    | bool _ | text _ | enum _ | obj _ => simp [extFrom] at h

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
  | .bool _ :: _, h | .text _ :: _, h | .enum _ :: _, h => simp [extremeVals] at h

theorem known_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {e : Expr} {base : Option Iv}
    {i : Iv} {v : Int} (he : eval ρ e = some (.int v)) (hbase : ∀ j, base = some j → j.has v)
    (h : known B e base = some i) : i.has v := by
  unfold known at h
  split at h
  next p hp =>
    have hmem := List.mem_of_find?_eq_some hp
    have heq : p.1 = e := by simpa using List.find?_some hp
    have hpv : p.2.has v := hB.exprs p.1 p.2 v hmem (heq ▸ he)
    cases base with
    | none => simp only [Option.some.injEq] at h; subst h; exact hpv
    | some b =>
      simp only [Option.some.injEq] at h; subst h
      have := hbase b rfl
      unfold meet Iv.has at *; simp only at *; omega
  next => exact hbase i h

theorem bound_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) :
    ∀ (e : Expr) (i : Iv) (v : Int), bound B e = some i → eval ρ e = some (.int v) → i.has v := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) generalizing B ρ with
  | nil => trivial
  | cons _ _ _ _ => trivial
  -- Formulas are expanded before the gate (`qed_model::formulas`): what
  -- is left has no interval.
  | Formula _ _ => intro i v hb _; simp [bound] at hb
  | Apply f x o ih _ =>
    intro i v hb he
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
              simp only [Option.some.injEq, Val.int.injEq] at he; subst he
              rw [fdiv_pos hk]
              exact divIv_sound hk (ih hB j a hx ha)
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
              simp only [Option.some.injEq, Val.int.injEq] at he; subst he
              rw [fdiv_pos hk]
              have h := ih hB j a hx ha
              have hn : (negIv j).has (-a) := by unfold negIv Iv.has at *; simp only; omega
              have hd := divIv_sound hk hn
              unfold negIv divIv Iv.has at *; simp only at *; omega
          next => cases he
        next => cases hb
      next => cases hb
  | IntLit k =>
    intro i v hb he
    simp only [bound, Option.some.injEq] at hb
    simp only [eval, Option.some.injEq, Val.int.injEq] at he
    subst hb; subst he
    exact ⟨Int.le_refl _, Int.le_refl _⟩
  | AttrRef a => intro i v hb he; exact hB.attr a i v hb he
  | DerivedRef _ => intro i v hb he; simp [eval] at he
  | Invoke o args _ => intro i v hb he; exact hB.result o args i v hb he
  | Accumulate x a b ih =>
    intro i v hb he
    simp only [bound] at hb
    obtain ⟨c, e, hc, he', rfl⟩ := lift2_some hb
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, ys, hys, w, hw, hv⟩ := he
    have hwv : w = v := by injection hv
    rw [hwv] at hw
    have hn := hB.count a c xs hc hxs
    have hlen := evalEach_length xs ys hys
    have hel : ∀ u, Val.int u ∈ ys → e.lo ≤ u ∧ u ≤ e.hi := by
      intro u hu
      obtain ⟨x', hx', hy⟩ := evalEach_mem xs ys hys _ hu
      exact ih (elemOf_sound hB hxs hx') e u he' hy
    have hs := sumVals_bounds ys v hw hel
    rw [hlen] at hs
    have hlo := mulIv_sound (j := ⟨e.lo, e.lo⟩) (y := e.lo) hn ⟨Int.le_refl _, Int.le_refl _⟩
    have hhi := mulIv_sound (j := ⟨e.hi, e.hi⟩) (y := e.hi) hn ⟨Int.le_refl _, Int.le_refl _⟩
    unfold sumIv Iv.has at *
    simp only at *
    omega
  | Repeat x s st u n ihs ihst _ =>
    intro i v hb he
    simp only [bound, Option.bind_eq_some_iff] at hb
    obtain ⟨S, hS, hR⟩ := hb
    rw [eval_repeat] at he
    simp only [Option.bind_eq_some_iff] at he
    obtain ⟨x0, hx0, he⟩ := he
    exact roundsBound_sound hB (fun B' ρ' i w hB' h1 h2 => ihst hB' i w h1 h2) n.toNat S i x0 v
      (fun a ha => by subst ha; exact ihs hB S a hS hx0) hR he
  | Member x a _ =>
    intro i v hb he
    simp only [bound] at hb
    refine known_sound hB he (fun j hj => ?_) hb
    simp only [eval] at he
    split at he
    next o _ => exact hB.member o a j v hj he
    next => simp at he
  | Linked _ => intro i v hb he; simp [bound] at hb
  | LinkedFrom _ _ _ => intro i v hb he; simp [bound] at hb
  | LinkedCount _ => intro i v hb he; simp [bound] at hb
  | LinkedEach _ _ _ _ _ => intro i v hb he; simp [bound] at hb
  | LinkedSum _ _ _ _ => intro i v hb he; simp [bound] at hb
  | Presence x _ _ => intro i v hb he; simp [bound] at hb
  | ElementsOf _ _ _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | Parts _ _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | Reachable _ _ _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | Distinct _ _ _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | AllDistinct _ => intro i v hb he; simp [eval] at he
  | Consecutive _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | EachWord _ _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | OneOf _ _ _ _ _ => intro i v hb he; simp [eval] at he
  | KindTest _ _ _ => intro i v hb he; simp [eval] at he
  | TextTest t sh _ =>
    intro i v hb he
    simp only [eval] at he
    split at he <;> simp at he
  | ParamRef p => intro i v hb he; exact hB.param p i v hb he
  | Count a =>
    intro i v hb he
    simp only [bound] at hb
    simp only [eval, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, hv⟩ := he
    cases hv
    exact hB.count a i xs hb hxs
  | Sum a =>
    intro i v hb he
    simp only [bound] at hb
    obtain ⟨c, e, hc, he', rfl⟩ := lift2_some hb
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, w, hw, hv⟩ := he
    have hwv : w = v := by injection hv
    rw [hwv] at hw
    have hn := hB.count a c xs hc hxs
    have hs := sumVals_bounds xs v hw (hB.elem a e xs he' hxs)
    have hlo := mulIv_sound (j := ⟨e.lo, e.lo⟩) (y := e.lo) hn ⟨Int.le_refl _, Int.le_refl _⟩
    have hhi := mulIv_sound (j := ⟨e.hi, e.hi⟩) (y := e.hi) hn ⟨Int.le_refl _, Int.le_refl _⟩
    unfold sumIv Iv.has at *
    simp only at *
    omega
  | Extreme a w k =>
    intro i v hb he
    simp only [bound, Option.map_eq_some_iff] at hb
    obtain ⟨e, he', rfl⟩ := hb
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at he
    obtain ⟨xs, hxs, s, hs, hv⟩ := he
    have hsv : s = v := by injection hv
    rw [hsv] at hs
    have := extremeVals_bounds _ k xs v hs (hB.elem a e xs he' hxs)
    unfold hullIv Iv.has; simp only; omega
  | EndOf a w =>
    intro i v hb he
    simp only [bound] at hb
    simp only [eval, Option.bind_eq_some_iff] at he
    obtain ⟨xs, hxs, hv⟩ := he
    apply hB.elem a i xs hb hxs
    split at hv
    · exact List.mem_of_mem_head? hv
    · exact List.mem_of_getLast? hv
  | Length e _ =>
    intro i v hb he
    simp only [bound] at hb
    simp only [eval] at he
    split at he
    next s hs =>
      simp only [Option.some.injEq, Val.int.injEq] at he
      subst he
      exact lengthBound_sound hB hb hs
    next => cases he
  | Contains _ _ _ _ | Exists _ _ _ _ | ForAll _ _ _ _ =>
    intro i v hb _; simp [bound] at hb
  | Concat _ _ _ _ | Slice _ _ _ _ _ _ | Lowercase _ _ | Spell _ _ _ _ _ _ =>
    intro i v hb _; simp [bound] at hb
  | Choice c a b _ iha ihb =>
    intro i v hb he
    simp only [bound] at hb
    obtain ⟨x, y, hx, hy, rfl⟩ := lift2_some hb
    simp only [eval] at he
    split at he
    next hc =>
      have := iha (assume_sound c B hB hc) x v hx he
      unfold hullIv Iv.has at *; simp only at *; omega
    next hc =>
      have := ihb (assumeNot_sound c B hB hc) y v hy he
      unfold hullIv Iv.has at *; simp only at *; omega
    next => cases he
  | BoolLit _ | DecimalLit _ | StringLit _ | EnumLit _ | Before _ =>
    intro i v hb _; simp [bound] at hb
  | PowerOfTwo e ih =>
    intro i v hb he
    simp only [bound, Option.map_eq_some_iff] at hb
    obtain ⟨j, hj, rfl⟩ := hb
    simp only [eval] at he
    split at he
    next n hn =>
      split at he
      next h0 =>
        simp only [Option.some.injEq, Val.int.injEq] at he
        subst he
        exact powIv_sound (ih hB j n hj hn) h0
      next => cases he
    next => cases he
  | Convert e u f ih =>
    intro i v hb he
    simp only [bound, Option.map_eq_some_iff] at hb
    obtain ⟨j, hj, rfl⟩ := hb
    simp only [eval] at he
    split at he
    next n hn =>
      simp only [Option.some.injEq, Val.int.injEq] at he
      subst he
      exact mulIv_sound (ih hB j n hj hn) (by unfold Iv.has; simp)
    next => cases he
  | Unary op e ih =>
    intro i v hb he
    cases op with
    | Not => simp [bound] at hb
    | Neg =>
      simp only [bound, Option.map_eq_some_iff] at hb
      obtain ⟨j, hj, rfl⟩ := hb
      simp only [eval] at he
      split at he
      next w hw =>
        simp only [Option.some.injEq, Val.int.injEq] at he
        subst he
        have := ih hB j w hj hw
        unfold negIv Iv.has at *; simp only at *
        omega
      next => cases he
  | Binary op l r ihl ihr =>
    intro i v hb he
    have he0 := he
    simp only [eval] at he
    obtain ⟨x, y, hx, hy, hop⟩ := binop_int he
    cases op with
    | Add =>
      simp only [bound] at hb
      refine known_sound hB he0 (fun j hj => ?_) hb
      obtain ⟨a, b, ha, hb', rfl⟩ := lift2_some hj
      simp only [intOp, Option.some.injEq, Val.int.injEq] at hop
      have := ihl hB a x ha hx; have := ihr hB b y hb' hy
      subst hop; unfold addIv Iv.has at *; simp only at *; omega
    | Sub =>
      simp only [bound] at hb
      refine known_sound hB he0 (fun j hj => ?_) hb
      obtain ⟨a, b, ha, hb', rfl⟩ := lift2_some hj
      simp only [intOp, Option.some.injEq, Val.int.injEq] at hop
      have := ihl hB a x ha hx; have := ihr hB b y hb' hy
      subst hop; unfold subIv Iv.has at *; simp only at *; omega
    | Mul =>
      simp only [bound] at hb
      refine known_sound hB he0 (fun j hj => ?_) hb
      obtain ⟨a, b, ha, hb', rfl⟩ := lift2_some hj
      simp only [intOp, Option.some.injEq, Val.int.injEq] at hop
      subst hop
      exact mulIv_sound (ihl hB a x ha hx) (ihr hB b y hb' hy)
    | Lt | Le | Gt | Ge | Eq | Ne | And | Or | Div | Pow | Earlier | Later => simp [bound] at hb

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
  | .Binary op l r => if Comparison op then fact B op l r else B
  | _ => B

theorem addFact_sound {B : Bounds} {ρ : Env} {e : Expr} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i v, i.has v → eval ρ e = some (.int v) → (f i).has v) : Fits (addFact B e f) ρ := by
  unfold addFact
  split
  next i hi =>
    refine ⟨hB.attr, hB.param, hB.count, hB.elem, hB.len, hB.plen, ?_, hB.result, hB.member, hB.memberLen⟩
    intro e' j v hm hv
    simp only [List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hf i v (bound_sound hB e' i v hi hv) hv
    · exact hB.exprs _ _ _ hm hv
  next => exact hB

theorem fact_sound {B : Bounds} {ρ : Env} {op : BinaryOp} {l r : Expr} (hB : Fits B ρ)
    (h : binop op (eval ρ l) (eval ρ r) = some (.bool true)) : Fits (fact B op l r) ρ := by
  unfold fact
  split
  next a k =>
    obtain ⟨x, hx, ht⟩ := binop_intR (k := k) h
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at hx; rw [hx] at hv; cases hv; exact narrow_sound hi ht
  next p k =>
    obtain ⟨x, hx, ht⟩ := binop_intR (k := k) h
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at hx; rw [hx] at hv; cases hv; exact narrow_sound hi ht
  next k a =>
    obtain ⟨y, hy, ht⟩ := binop_intL (k := k) h
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at hy; rw [hy] at hv; cases hv; exact narrow_sound hi (flip_sound ht)
  next k p =>
    obtain ⟨y, hy, ht⟩ := binop_intL (k := k) h
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at hy; rw [hy] at hv; cases hv; exact narrow_sound hi (flip_sound ht)
  next a k =>
    obtain ⟨x, hx, ht⟩ := binop_intR (k := k) h
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, Option.some.injEq, Val.int.injEq] at hx
      subst hx; exact narrow_sound hi ht
  next k a =>
    obtain ⟨y, hy, ht⟩ := binop_intL (k := k) h
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, Option.some.injEq, Val.int.injEq] at hy
      subst hy; exact narrow_sound hi (flip_sound ht)
  next =>
    obtain ⟨x, hx, ht⟩ := binop_intR h
    split
    · exact addFact_sound hB fun i v hi hv => by
        rw [hx] at hv; cases hv; exact narrow_sound hi ht
    · exact hB
  next =>
    obtain ⟨y, hy, ht⟩ := binop_intL h
    split
    · exact addFact_sound hB fun i v hi hv => by
        rw [hy] at hv; cases hv; exact narrow_sound hi (flip_sound ht)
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
      · exact fact_sound hB hg
      · exact hB
  | _ => intro B hB _; simp only [refine]; exact hB

/-! ## What a false condition establishes -/

/-- Narrow the bounds by what a false condition establishes: its negated
comparisons of an attribute or parameter with a number, through `or`. -/
def refineFalse (B : Bounds) : Expr → Bounds
  | .Binary .Or l r => refineFalse (refineFalse B l) r
  | .Binary op l r =>
    match negOp op with
    | some n => fact B n l r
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
        exact fact_sound hB (negOp_sound hn hg)
      next => exact hB
  | _ => intro B hB _; simp only [refineFalse]; exact hB

end Qed.Ranges
