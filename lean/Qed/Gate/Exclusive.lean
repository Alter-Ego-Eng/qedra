/-
Exclusive conditions: two transitions from the same state on the same event
must not both be able to happen. `SM.Deterministic` (in `Qed.Spec`) refuses an
unguarded transition with a rival; this pass looks at guarded rivals. Their
conditions exclude each other when one conjunct of each compares the same
calculation with numbers that no value satisfies together (`the remaining is
greater than 100` and `the remaining is at most 100`), or compares the same
value with two different enumeration values. `exclusive_sound` proves that
such conditions are never both true. A number between two whole numbers is no
whole number: `is greater than 0` and `is less than 1` exclude each other for
an integer, by its type (`typed_sound`), not for a decimal.

What this pass cannot show is not refused: conditions may still exclude each
other for reasons it does not see. It is a warning (`SM.Exclusive`), outside
`Qed.Spec`, and `advice_sound` states what an empty list of warnings means.
-/
import Qed.Gate.Ranges
import Qed.Gate.Ranges.Typed

namespace Qed.Exclusive
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Ranges

/-- The parts of a condition joined by `and`. -/
def conjuncts : Expr → List Expr
  | .Binary .And l r => conjuncts l ++ conjuncts r
  | e => [e]

theorem conjuncts_true {ρ : Env} : ∀ (g : Expr), eval ρ g = some (.bool true) →
    ∀ c ∈ conjuncts g, eval ρ c = some (.bool true) := by
  intro g
  induction g using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro hg c hc
    cases op with
    | And =>
      simp only [eval] at hg
      obtain ⟨hl, hr⟩ := binop_and hg
      simp only [conjuncts, List.mem_append] at hc
      rcases hc with hc | hc
      · exact ihl hl c hc
      · exact ihr hr c hc
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | Or | Div | Pow | Earlier | Later =>
      simp only [conjuncts, List.mem_singleton] at hc; subst hc; exact hg
  | _ => intro hg c hc; simp only [conjuncts, List.mem_singleton] at hc; subst hc; exact hg

/-! ## Comparisons with a number -/

/-- A comparison of a calculation with a number, the number on the right. -/
def cmp : Expr → Option (Expr × BinaryOp × Int)
  | .Binary op e (.IntLit k) => if Comparison op ∨ op = .Ne then some (e, op, k) else none
  | .Binary op (.IntLit k) e => if Comparison op ∨ op = .Ne then some (e, flip op, k) else none
  | _ => none

/-- A comparison that holds compares a number. -/
theorem cmp_sound {ρ : Env} {c e : Expr} {op : BinaryOp} {k : Int}
    (h : cmp c = some (e, op, k)) (hc : eval ρ c = some (.bool true)) :
    ∃ w p, eval ρ e = some w ∧ w.num = some p ∧ decOp op p k = some (.bool true) := by
  have isC : ∀ {o : BinaryOp}, (Comparison o ∨ o = .Ne) → isCmp o = true ∧ o ≠ .And ∧ o ≠ .Or := by
    rintro o ((rfl | rfl | rfl | rfl | rfl) | rfl) <;> exact ⟨rfl, by decide, by decide⟩
  unfold cmp at h
  split at h
  next op' e' k' =>
    split at h
    next ho =>
      simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl, rfl⟩ := h
      obtain ⟨h0, h1, h2⟩ := isC ho
      simp only [eval] at hc
      obtain ⟨x, y, hx, hy, hv⟩ := binop_strict h1 h2 hc
      cases hy
      obtain ⟨p, hp⟩ := valOp_num_r (y := .int k') rfl hv
      exact ⟨x, p, hx, hp, (valOp_num h0 hp rfl).symm.trans hv⟩
    · cases h
  next op' k' e' _ =>
    split at h
    next ho =>
      simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl, rfl⟩ := h
      obtain ⟨h0, h1, h2⟩ := isC ho
      simp only [eval] at hc
      obtain ⟨x, y, hx, hy, hv⟩ := binop_strict h1 h2 hc
      cases hx
      obtain ⟨p, hp⟩ := valOp_num_l (x := .int k') rfl hv
      exact ⟨y, p, hy, hp, decOp_flip ((valOp_num h0 rfl hp).symm.trans hv)⟩
    · cases h
  next => cases h

/-- On a whole number, a comparison with a whole number is one of integers. -/
theorem decOp_int {op : BinaryOp} {x k : Int} (h : decOp op x k = some (.bool true)) :
    intOp op x k = some (.bool true) := by
  cases op <;> simp only [decOp, intOp, Option.some.injEq, Val.bool.injEq, reduceCtorEq,
    decide_eq_true_eq, Rat.intCast_lt_intCast, Rat.intCast_le_intCast, Rat.intCast_inj, ne_eq] at h ⊢ <;>
    exact h

/-- The least value a comparison allows, if it has one. -/
def lower (op : BinaryOp) (k : Int) : Option Int :=
  match op with
  | .Gt => some (k + 1)
  | .Ge => some k
  | .Eq => some k
  | _ => none

/-- The greatest value a comparison allows, if it has one. -/
def upper (op : BinaryOp) (k : Int) : Option Int :=
  match op with
  | .Lt => some (k - 1)
  | .Le => some k
  | .Eq => some k
  | _ => none

theorem lower_sound {op : BinaryOp} {x k l : Int} (h : intOp op x k = some (.bool true))
    (hl : lower op k = some l) : l ≤ x := by
  cases op <;> simp [intOp, lower] at h hl <;> omega

theorem upper_sound {op : BinaryOp} {x k u : Int} (h : intOp op x k = some (.bool true))
    (hu : upper op k = some u) : x ≤ u := by
  cases op <;> simp [intOp, upper] at h hu <;> omega

/-- No whole number satisfies both comparisons. -/
def apartWhole (o1 : BinaryOp) (k1 : Int) (o2 : BinaryOp) (k2 : Int) : Bool :=
  (match lower o1 k1, upper o2 k2 with
    | some l, some u => decide (u < l)
    | _, _ => false)
  || (match lower o2 k2, upper o1 k1 with
    | some l, some u => decide (u < l)
    | _, _ => false)
  || decide (k1 = k2 ∧ ((o1 = .Eq ∧ o2 = .Ne) ∨ (o1 = .Ne ∧ o2 = .Eq)))

theorem apartWhole_sound {o1 o2 : BinaryOp} {k1 k2 x : Int} (h : apartWhole o1 k1 o2 k2 = true)
    (h1 : intOp o1 x k1 = some (.bool true)) (h2 : intOp o2 x k2 = some (.bool true)) : False := by
  unfold apartWhole at h
  simp only [Bool.or_eq_true] at h
  rcases h with (h | h) | h
  · split at h
    next l u hl hu =>
      have := lower_sound h1 hl; have := upper_sound h2 hu
      simp only [decide_eq_true_eq] at h; omega
    next => cases h
  · split at h
    next l u hl hu =>
      have := lower_sound h2 hl; have := upper_sound h1 hu
      simp only [decide_eq_true_eq] at h; omega
    next => cases h
  · simp only [decide_eq_true_eq] at h
    obtain ⟨rfl, (⟨rfl, rfl⟩ | ⟨rfl, rfl⟩)⟩ := h <;>
      simp [intOp] at h1 h2 <;> omega

/-- `x o1 k1` and `x o2 k2` with `x` above the first number and below the
second, which is not above it. -/
def crossed (o1 : BinaryOp) (k1 : Int) (o2 : BinaryOp) (k2 : Int) : Bool :=
  match o1, o2 with
  | .Gt, .Lt | .Gt, .Le | .Gt, .Eq | .Ge, .Lt | .Eq, .Lt => decide (k2 ≤ k1)
  | .Ge, .Le | .Ge, .Eq | .Eq, .Le | .Eq, .Eq => decide (k2 < k1)
  | _, _ => false

/-- No number, whole or decimal, satisfies both comparisons. -/
def apart (o1 : BinaryOp) (k1 : Int) (o2 : BinaryOp) (k2 : Int) : Bool :=
  crossed o1 k1 o2 k2 || crossed o2 k2 o1 k1
  || decide (k1 = k2 ∧ ((o1 = .Eq ∧ o2 = .Ne) ∨ (o1 = .Ne ∧ o2 = .Eq)))

theorem crossed_sound {o1 o2 : BinaryOp} {k1 k2 : Int} {x : Rat} (h : crossed o1 k1 o2 k2 = true)
    (h1 : decOp o1 x k1 = some (.bool true)) (h2 : decOp o2 x k2 = some (.bool true)) : False := by
  unfold crossed at h
  split at h <;>
    simp only [decOp, Option.some.injEq, Val.bool.injEq, decide_eq_true_eq, Bool.false_eq_true] at h h1 h2
  all_goals
    first
      | (have := Rat.intCast_le_intCast.mpr h; grind)
      | (have := Rat.intCast_lt_intCast.mpr h; grind)

theorem apart_sound {o1 o2 : BinaryOp} {k1 k2 : Int} {x : Rat} (h : apart o1 k1 o2 k2 = true)
    (h1 : decOp o1 x k1 = some (.bool true)) (h2 : decOp o2 x k2 = some (.bool true)) : False := by
  unfold apart at h
  simp only [Bool.or_eq_true, decide_eq_true_eq] at h
  rcases h with (h | h) | ⟨rfl, (⟨rfl, rfl⟩ | ⟨rfl, rfl⟩)⟩
  · exact crossed_sound h h1 h2
  · exact crossed_sound h h2 h1
  · simp only [decOp, Option.some.injEq, Val.bool.injEq, decide_eq_true_eq] at h1 h2; exact h2 h1
  · simp only [decOp, Option.some.injEq, Val.bool.injEq, decide_eq_true_eq] at h1 h2; exact h1 h2

/-! ## Comparisons with an enumeration value -/

/-- `the X is V` for an enumeration value V. -/
def enumEq : Expr → Option (Expr × Id)
  | .Binary .Eq e (.EnumLit l) => some (e, l)
  | .Binary .Eq (.EnumLit l) e => some (e, l)
  | _ => none

theorem enum_eq_true {a : Option Val} {l : Id}
    (h : binop .Eq a (some (.enum l)) = some (.bool true)) : a = some (.enum l) := by
  obtain ⟨x, y, rfl, hy, hv⟩ := binop_strict (by decide) (by decide) h
  cases hy
  cases x <;> simp [valOp, otherOp] at hv
  rw [hv]

theorem enum_eq_true' {b : Option Val} {l : Id}
    (h : binop .Eq (some (.enum l)) b = some (.bool true)) : b = some (.enum l) := by
  obtain ⟨x, y, hx, rfl, hv⟩ := binop_strict (by decide) (by decide) h
  cases hx
  cases y <;> simp [valOp, otherOp] at hv
  rw [hv]

theorem enumEq_sound {ρ : Env} {c e : Expr} {l : Id} (h : enumEq c = some (e, l))
    (hc : eval ρ c = some (.bool true)) : eval ρ e = some (.enum l) := by
  unfold enumEq at h
  split at h
  next e' l' =>
    simp only [Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [eval] at hc
    exact enum_eq_true hc
  next l' e' _ =>
    simp only [Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [eval] at hc
    exact enum_eq_true' hc
  next => cases h

/-! ## Opposite quantifiers -/

theorem opposite_false {op n : BinaryOp} (hn : negOp op = some n) {a b : Option Val}
    (h1 : binop op a b = some (.bool true)) (h2 : binop n a b = some (.bool true)) : False := by
  have ho : op ≠ .And ∧ op ≠ .Or := by cases op <;> cases hn <;> exact ⟨by decide, by decide⟩
  have hm : n ≠ .And ∧ n ≠ .Or := by cases op <;> cases hn <;> exact ⟨by decide, by decide⟩
  obtain ⟨x, y, rfl, rfl, v1⟩ := binop_strict ho.1 ho.2 h1
  rw [binop_vals hm.1 hm.2] at h2
  clear h1
  cases x <;> cases y <;> try (simp [valOp] at v1; done)
  all_goals
    cases op <;> cases hn <;>
      simp only [valOp, intOp, decOp, boolOp, otherOp, Option.some.injEq, Val.bool.injEq,
        reduceCtorEq, decide_eq_true_eq, ne_eq] at v1 h2 <;>
      first | contradiction | omega | grind

/-- `there is an X of the L such that C` and `for each X of the L, not C`
(C a comparison, written with the opposite operator). -/
def oneSome (v : String) (a : Id) (op : BinaryOp) (l r : Expr)
    (w : String) (b : Id) (n : BinaryOp) (l' r' : Expr) : Bool :=
  decide (v = w ∧ a = b ∧ l = l' ∧ r = r' ∧ negOp op = some n)

def quantApart : Expr → Expr → Bool
  | .Exists v a (.Binary op l r), .ForAll w b (.Binary n l' r') => oneSome v a op l r w b n l' r'
  | .ForAll w b (.Binary n l' r'), .Exists v a (.Binary op l r) => oneSome v a op l r w b n l' r'
  | _, _ => false

theorem some_all_false {ρ : Env} {v : String} {a : Id} {op n : BinaryOp} {l r : Expr}
    (hn : negOp op = some n)
    (h1 : eval ρ (.Exists v a (.Binary op l r)) = some (.bool true))
    (h2 : eval ρ (.ForAll v a (.Binary n l r)) = some (.bool true)) : False := by
  simp only [eval, Option.map_eq_some_iff, Val.bool.injEq] at h1 h2
  obtain ⟨xs, hxs, hany⟩ := h1
  obtain ⟨ys, hys, hall⟩ := h2
  rw [hxs] at hys; cases hys
  simp only [List.any_eq_true, beq_iff_eq] at hany
  simp only [List.all_eq_true, beq_iff_eq] at hall
  obtain ⟨x, hx, hb⟩ := hany
  exact opposite_false hn hb (hall x hx)

theorem quantApart_sound {ρ : Env} {c1 c2 : Expr} (h : quantApart c1 c2 = true)
    (h1 : eval ρ c1 = some (.bool true)) (h2 : eval ρ c2 = some (.bool true)) : False := by
  unfold quantApart at h
  split at h
  next v a op l r w b n l' r' =>
    simp only [oneSome, decide_eq_true_eq] at h
    obtain ⟨rfl, rfl, rfl, rfl, hn⟩ := h
    exact some_all_false hn h1 h2
  next w b n l' r' v a op l r =>
    simp only [oneSome, decide_eq_true_eq] at h
    obtain ⟨rfl, rfl, rfl, rfl, hn⟩ := h
    exact some_all_false hn h2 h1
  next => cases h

/-! ## Conditions -/

/-- What is known of the expressions a predicate holds of: their values are
whole numbers. -/
def Whole (ρ : Env) (whole : Expr → Bool) : Prop :=
  ∀ e w, whole e = true → eval ρ e = some w → ∃ v, w = .int v

/-- The expressions of type integer. -/
def ofInt (Γ : Qed.Expressions.Ctx) (e : Expr) : Bool :=
  decide (Qed.Expressions.infer Γ e = some Qed.Expressions.intT)

/-- An expression of type integer has whole values, in a state whose values
have their types. -/
theorem ofInt_whole {isA : Nat → Id → Prop} {Γ : Qed.Expressions.Ctx} {ρ : Env}
    (hT : Typed isA Γ ρ) : Whole ρ (ofInt Γ) := by
  intro e w h hw
  exact typed_sound (Qed.Expressions.infer_sound Γ e _ (by simpa [ofInt] using h)) hT hw

/-- Two parts of conditions that are never both true. -/
def atomsApart (whole : Expr → Bool) (c1 c2 : Expr) : Bool :=
  (match cmp c1, cmp c2 with
    | some (e1, o1, k1), some (e2, o2, k2) =>
      decide (e1 = e2) && (apart o1 k1 o2 k2 || (apartWhole o1 k1 o2 k2 && whole e1))
    | _, _ => false)
  || (match enumEq c1, enumEq c2 with
    | some (e1, l1), some (e2, l2) => decide (e1 = e2) && decide (l1 ≠ l2)
    | _, _ => false)
  || quantApart c1 c2

theorem atomsApart_sound {ρ : Env} {whole : Expr → Bool} (hI : Whole ρ whole) {c1 c2 : Expr}
    (h : atomsApart whole c1 c2 = true)
    (h1 : eval ρ c1 = some (.bool true)) (h2 : eval ρ c2 = some (.bool true)) : False := by
  unfold atomsApart at h
  simp only [Bool.or_eq_true] at h
  rcases h with (h | h) | h
  · split at h
    next e1 o1 k1 e2 o2 k2 hc1 hc2 =>
      simp only [Bool.and_eq_true, decide_eq_true_eq, Bool.or_eq_true] at h
      obtain ⟨he, ha⟩ := h
      subst he
      obtain ⟨x, p, hx, hp, ht1⟩ := cmp_sound hc1 h1
      obtain ⟨y, q, hy, hq, ht2⟩ := cmp_sound hc2 h2
      rw [hx] at hy; cases hy
      rw [hp] at hq; cases hq
      rcases ha with ha | ⟨ha, hw⟩
      · exact apart_sound ha ht1 ht2
      · obtain ⟨v, rfl⟩ := hI _ _ hw hx
        cases hp
        exact apartWhole_sound ha (decOp_int ht1) (decOp_int ht2)
    next => cases h
  · split at h
    next e1 l1 e2 l2 hc1 hc2 =>
      simp only [Bool.and_eq_true, decide_eq_true_eq] at h
      obtain ⟨he, hl⟩ := h
      subst he
      have hx := enumEq_sound hc1 h1
      have hy := enumEq_sound hc2 h2
      rw [hx] at hy
      simp only [Option.some.injEq, Val.enum.injEq] at hy
      exact hl hy
    next => cases h
  · exact quantApart_sound h h1 h2

/-! ## A part `not (D₁ or … or Dₖ)` against a condition containing a `Dᵢ`

`… and not (A or B)` excludes any condition that has all the parts of `A`
(or of `B`): the form of "the first that applies", as timed transitions are
lowered (`qed_model::time`). -/

/-- The parts of a condition joined by `or`. -/
def disjuncts : Expr → List Expr
  | .Binary .Or l r => disjuncts l ++ disjuncts r
  | e => [e]

theorem disjuncts_false {ρ : Env} : ∀ (d : Expr), eval ρ d = some (.bool false) →
    ∀ D ∈ disjuncts d, eval ρ D = some (.bool false) := by
  intro d
  induction d using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro hd D hD
    cases op with
    | Or =>
      simp only [eval] at hd
      obtain ⟨hl, hr⟩ := binop_or_false hd
      simp only [disjuncts, List.mem_append] at hD
      rcases hD with hD | hD
      · exact ihl hl D hD
      · exact ihr hr D hD
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | And | Div | Pow | Earlier | Later =>
      simp only [disjuncts, List.mem_singleton] at hD; subst hD; exact hd
  | _ => intro hd D hD; simp only [disjuncts, List.mem_singleton] at hD; subst hD; exact hd

theorem conjuncts_all_true {ρ : Env} : ∀ (g : Expr),
    (∀ c ∈ conjuncts g, eval ρ c = some (.bool true)) → eval ρ g = some (.bool true) := by
  intro g
  induction g using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro h
    cases op with
    | And =>
      have hl := ihl fun c hc => h c (by simp only [conjuncts, List.mem_append]; exact .inl hc)
      have hr := ihr fun c hc => h c (by simp only [conjuncts, List.mem_append]; exact .inr hc)
      simp only [eval, hl, hr, binop, valOp, boolOp, Bool.and_self]
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | Or | Div | Pow | Earlier | Later =>
      exact h _ (by simp only [conjuncts, List.mem_singleton])
  | _ => intro h; exact h _ (by simp only [conjuncts, List.mem_singleton])

/-- A part `not d` of `g1` and a disjunct of `d` all of whose parts are
parts of `g2`. -/
def negApart (g1 g2 : Expr) : Bool :=
  (conjuncts g1).any fun c => match c with
    | .Unary .Not d => (disjuncts d).any fun D =>
        (conjuncts D).all fun x => (conjuncts g2).any fun y => decide (x = y)
    | _ => false

theorem negApart_sound {ρ : Env} {g1 g2 : Expr} (h : negApart g1 g2 = true)
    (h1 : eval ρ g1 = some (.bool true)) (h2 : eval ρ g2 = some (.bool true)) : False := by
  unfold negApart at h
  simp only [List.any_eq_true] at h
  obtain ⟨c, hc, hn⟩ := h
  have ht := conjuncts_true g1 h1 c hc
  split at hn
  next d =>
    simp only [List.any_eq_true, List.all_eq_true, decide_eq_true_eq] at hn
    obtain ⟨D, hD, hall⟩ := hn
    have hd : eval ρ d = some (.bool false) := by
      simp only [eval] at ht
      split at ht
      next b hb =>
        simp only [Option.some.injEq, Val.bool.injEq, Bool.not_eq_true'] at ht
        rw [hb, ht]
      next => cases ht
    have hf := disjuncts_false d hd D hD
    have htrue := conjuncts_all_true D fun x hx => by
      obtain ⟨y, hy, hxy⟩ := hall x hx
      subst hxy
      exact conjuncts_true g2 h2 x hy
    rw [hf] at htrue
    simp at htrue
  next => cases hn

/-- Some part of each condition excludes the other. -/
def exclusive (whole : Expr → Bool) (g1 g2 : Expr) : Bool :=
  ((conjuncts g1).any fun c1 => (conjuncts g2).any fun c2 => atomsApart whole c1 c2)
  || negApart g1 g2 || negApart g2 g1

theorem exclusive_sound {ρ : Env} {whole : Expr → Bool} (hI : Whole ρ whole) {g1 g2 : Expr}
    (h : exclusive whole g1 g2 = true)
    (h1 : eval ρ g1 = some (.bool true)) (h2 : eval ρ g2 = some (.bool true)) : False := by
  unfold exclusive at h
  simp only [Bool.or_eq_true] at h
  rcases h with (h | h) | h
  · simp only [List.any_eq_true] at h
    obtain ⟨c1, hc1, c2, hc2, ha⟩ := h
    exact atomsApart_sound hI ha (conjuncts_true g1 h1 c1 hc1) (conjuncts_true g2 h2 c2 hc2)
  · exact negApart_sound h h1 h2
  · exact negApart_sound h h2 h1

/-! ## Rival transitions -/

/-- A transition's condition holds (no condition always does). -/
def Holds (ρ : Env) : Option Expr → Prop
  | none => True
  | some g => eval ρ g = some (.bool true)

/-- Their conditions are never both true: no state of the class, whose
values have their types, lets both happen. -/
def Exclusive (Γ : Qed.Expressions.Ctx) (t u : Transition) : Prop :=
  ∀ isA ρ, Typed isA Γ ρ → ¬ (Holds ρ t.guard ∧ Holds ρ u.guard)

/-- Every ordered pair of transitions of a machine, with its class. -/
def pairs (m : Model) : List (Class × Transition × Transition) :=
  m.classes.toList.flatMap fun c =>
    match c.statemachine with
    | some sm => sm.transitions.toList.flatMap fun t => sm.transitions.toList.map fun u => (c, t, u)
    | none => []

/-- Rivals: the same source and event, each pair once. -/
def Rivals (t u : Transition) : Prop :=
  t.id < u.id ∧ t.source = u.source ∧ t.event.name = u.event.name

instance (t u : Transition) : Decidable (Rivals t u) := by
  unfold Rivals; infer_instance

/-- How many parts a condition has (none: zero). -/
def parts : Option Expr → Nat
  | none => 0
  | some g => (conjuncts g).length

/-- The warning goes on the transition with the fewer conditions (the one
more likely to be missing one), `u` if they have as many. -/
def warning (t u : Transition) : Diagnostic :=
  let (w, other) := if parts t.guard < parts u.guard then (t, u) else (u, t)
  { element := w.id, rule := Rule.code ModelRule.SMExclusive, severity := .Warning,
    message := s!"{sentence w} and {sentence other} may both be able to happen: no part of one condition is shown to exclude a part of the other",
    hint := some "add to one condition the opposite of a part of the other (\"the remaining is greater than 100\" against \"the remaining is at most 100\"), or compare the same value with two different values of an enumeration" }

def adviceFor (m : Model) (p : Class × Transition × Transition) : Option Diagnostic :=
  let t := p.2.1
  let u := p.2.2
  if Rivals t u then
    match t.guard, u.guard with
    | some g1, some g2 =>
      if exclusive (ofInt (Qed.Expressions.transitionCtx m (p.1, t))) g1 g2 then none
      else some (warning t u)
    -- Both without a condition: `SM.Deterministic` refuses them.
    | none, none => none
    -- One without a condition happens whenever the other can.
    | _, _ => some (warning t u)
  else none

/-- Warnings for guarded rivals whose conditions are not shown to exclude
each other. -/
def advice (m : Model) : List Diagnostic := report (pairs m) (adviceFor m)

theorem advice_sound (m : Model) (h : advice m = []) :
    ∀ p ∈ pairs m, Rivals p.2.1 p.2.2 → (p.2.1.guard.isSome ∨ p.2.2.guard.isSome) →
      Exclusive (Qed.Expressions.transitionCtx m (p.1, p.2.1)) p.2.1 p.2.2 := by
  intro p hp hr hs isA ρ hT ⟨e1, e2⟩
  have hn := report_sound h p hp
  unfold adviceFor at hn
  simp only [hr, ite_true] at hn
  split at hn
  next g1 g2 h1 h2 =>
    split at hn
    next hx =>
      simp only [Holds, h1, h2] at e1 e2
      exact exclusive_sound (ofInt_whole hT) hx e1 e2
    next => cases hn
  next h1 h2 =>
    -- Neither has a condition: `SM.Deterministic` refuses that pair.
    simp [h1, h2] at hs
  next => cases hn

end Qed.Exclusive
