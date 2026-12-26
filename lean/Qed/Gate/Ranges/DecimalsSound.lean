/-
What the decimals of `Qed.Gate.Ranges.Decimals` mean: each decimal is a
fraction (`Dec.val`), an interval holds the fractions between its ends
(`DIv.has`), and the calculations on intervals hold every value the
calculation can give: a sum, a difference, a product, a choice. So a value
whose interval lies within a range lies within it (`within_sound`).
-/
import Qed.Gate.Ranges.Decimals

namespace Qed.Ranges
open Qed Qed.IR

/-! ## A decimal is a fraction -/

/-- The number a decimal is: `n` divided by 10 to the power `k`. -/
def Dec.val (a : Dec) : Rat := mkRat a.n (10 ^ a.k)

theorem ten_pow_ne (k : Nat) : (10 : Nat) ^ k ≠ 0 := Nat.ne_of_gt (Nat.pow_pos (by decide))

theorem val_eq (a : Dec) : a.val = (a.n : Rat) / ((10 ^ a.k : Nat) : Rat) := by
  unfold Dec.val; rw [Rat.mkRat_eq_div]

theorem ten_pos (k : Nat) : (0 : Rat) < ((10 ^ k : Nat) : Rat) :=
  Rat.natCast_pos.mpr (Nat.pow_pos (by decide))

theorem val_mul_ten (a : Dec) : a.val * ((10 ^ a.k : Nat) : Rat) = (a.n : Rat) := by
  rw [val_eq, Rat.div_mul_cancel (Rat.ne_of_gt (ten_pos a.k))]

theorem scaled (a : Dec) (k : Nat) :
    a.val * (((10 ^ a.k : Nat) : Rat) * ((10 ^ k : Nat) : Rat)) = ((a.n * 10 ^ k : Int) : Rat) := by
  rw [← Rat.mul_assoc, val_mul_ten, Rat.intCast_mul]
  congr 1

theorem le_iff (a b : Dec) : a.le b = true ↔ a.val ≤ b.val := by
  have hp : (0 : Rat) < ((10 ^ a.k : Nat) : Rat) * ((10 ^ b.k : Nat) : Rat) :=
    Rat.mul_pos (ten_pos _) (ten_pos _)
  unfold Dec.le
  rw [decide_eq_true_eq, ← Rat.intCast_le_intCast, ← scaled a b.k, ← scaled b a.k,
    Rat.mul_comm ((10 ^ b.k : Nat) : Rat) ((10 ^ a.k : Nat) : Rat)]
  exact ⟨fun h => Rat.le_of_mul_le_mul_right h hp,
    fun h => Rat.mul_le_mul_of_nonneg_right h (Rat.le_of_lt hp)⟩

theorem lt_iff (a b : Dec) : a.lt b = true ↔ a.val < b.val := by
  have h : a.lt b = !b.le a := by
    unfold Dec.lt Dec.le
    by_cases h : a.n * 10 ^ b.k < b.n * 10 ^ a.k
    · simp [h]
    · simp [h, Int.not_lt.mp h]
  rw [h, Bool.not_eq_true', ← Bool.not_eq_true, le_iff, Rat.not_le]

theorem val_ofInt (v : Int) : (Dec.ofInt v).val = (v : Rat) := by
  exact Rat.mkRat_self (v : Rat)

theorem val_neg (a : Dec) : a.neg.val = -a.val := by
  unfold Dec.val Dec.neg; rw [Rat.neg_mkRat]

theorem val_mul (a b : Dec) : (a.mul b).val = a.val * b.val := by
  unfold Dec.val Dec.mul; rw [Rat.mkRat_mul_mkRat, Nat.pow_add]

theorem val_add (a b : Dec) : (a.add b).val = a.val + b.val := by
  unfold Dec.val Dec.add
  rw [Rat.mkRat_add_mkRat _ _ (ten_pow_ne _) (ten_pow_ne _), Nat.pow_add]
  simp

theorem val_neg_iff (a : Dec) : a.n < 0 ↔ a.val < 0 := by
  have h := val_mul_ten a
  have hp := ten_pos a.k
  rw [← Rat.mul_neg_iff_of_pos_right hp, h]
  exact (Rat.intCast_lt_intCast (a := a.n) (b := 0)).symm

theorem val_zero_iff (a : Dec) : a.n = 0 ↔ a.val = 0 := by
  unfold Dec.val; exact (Rat.mkRat_eq_zero (ten_pow_ne _)).symm

/-! ## Intervals -/

/-- The end is below the number, as a lower end is. -/
def End.under (e : End) (q : Rat) : Prop :=
  match e.val with
  | none => True
  | some d => d.val ≤ q ∧ (e.out = true → d.val < q)

/-- The end is above the number, as an upper end is. -/
def End.over (e : End) (q : Rat) : Prop :=
  match e.val with
  | none => True
  | some d => q ≤ d.val ∧ (e.out = true → q < d.val)

/-- The number lies in the interval. -/
def DIv.has (i : DIv) (q : Rat) : Prop := i.lo.under q ∧ i.hi.over q

theorem point_sound (d : Dec) : (DIv.point d).has d.val :=
  ⟨⟨Rat.le_refl, fun h => by cases h⟩, ⟨Rat.le_refl, fun h => by cases h⟩⟩

theorem neg_sound {i : DIv} {q : Rat} (h : i.has q) : i.neg.has (-q) := by
  obtain ⟨⟨lo, lout⟩, ⟨hi, hout⟩⟩ := i
  obtain ⟨h1, h2⟩ := h
  constructor
  · cases hi with
    | none => trivial
    | some d =>
      refine ⟨?_, fun ho => ?_⟩
      · rw [val_neg]; exact Rat.neg_le_neg h2.1
      · rw [val_neg]; exact Rat.neg_lt_neg (h2.2 ho)
  · cases lo with
    | none => trivial
    | some d =>
      refine ⟨?_, fun ho => ?_⟩
      · rw [val_neg]; exact Rat.neg_le_neg h1.1
      · rw [val_neg]; exact Rat.neg_lt_neg (h1.2 ho)

theorem add_sound {i j : DIv} {p q : Rat} (hp : i.has p) (hq : j.has q) : (i.add j).has (p + q) := by
  obtain ⟨⟨a, ao⟩, ⟨b, bo⟩⟩ := i
  obtain ⟨⟨c, co⟩, ⟨d, dO⟩⟩ := j
  obtain ⟨h1, h2⟩ := hp
  obtain ⟨h3, h4⟩ := hq
  constructor
  · cases a with
    | none => trivial
    | some a =>
      cases c with
      | none => trivial
      | some c =>
        simp only [End.under] at h1 h3
        show End.under ⟨some (a.add c), ao || co⟩ _
        simp only [End.under, val_add, Bool.or_eq_true]
        obtain ⟨h1, h1'⟩ := h1
        obtain ⟨h3, h3'⟩ := h3
        refine ⟨by grind, ?_⟩
        rintro (ho | ho)
        · have := h1' ho; grind
        · have := h3' ho; grind
  · cases b with
    | none => trivial
    | some b =>
      cases d with
      | none => trivial
      | some d =>
        simp only [End.over] at h2 h4
        show End.over ⟨some (b.add d), bo || dO⟩ _
        simp only [End.over, val_add, Bool.or_eq_true]
        obtain ⟨h2, h2'⟩ := h2
        obtain ⟨h4, h4'⟩ := h4
        refine ⟨by grind, ?_⟩
        rintro (ho | ho)
        · have := h2' ho; grind
        · have := h4' ho; grind

theorem lowest_sound {a b : End} {q : Rat} (h : a.under q ∨ b.under q) : (lowest a b).under q := by
  obtain ⟨a, ao⟩ := a
  obtain ⟨b, bo⟩ := b
  cases a with
  | none => simp [lowest, End.under]
  | some a =>
    cases b with
    | none => simp [lowest, End.under]
    | some b =>
      simp only [End.under, lowest] at h ⊢
      by_cases h1 : a.lt b = true
      · have := (lt_iff a b).mp h1
        simp only [h1, ↓reduceIte]
        rcases h with h | h
        · exact h
        · exact ⟨by grind, fun _ => by grind⟩
      · by_cases h2 : b.lt a = true
        · have := (lt_iff b a).mp h2
          simp only [h1, h2, Bool.false_eq_true, ↓reduceIte]
          rcases h with h | h
          · exact ⟨by grind, fun _ => by grind⟩
          · exact h
        · have e1 : ¬ a.val < b.val := fun h => h1 ((lt_iff a b).mpr h)
          have e2 : ¬ b.val < a.val := fun h => h2 ((lt_iff b a).mpr h)
          have e : a.val = b.val := by grind
          simp only [h1, h2, Bool.false_eq_true, ↓reduceIte, Bool.and_eq_true]
          rcases h with h | h
          · exact ⟨h.1, fun ho => h.2 ho.1⟩
          · exact ⟨e ▸ h.1, fun ho => e ▸ h.2 ho.2⟩

theorem highest_sound {a b : End} {q : Rat} (h : a.over q ∨ b.over q) : (highest a b).over q := by
  obtain ⟨a, ao⟩ := a
  obtain ⟨b, bo⟩ := b
  cases a with
  | none => simp [highest, End.over]
  | some a =>
    cases b with
    | none => simp [highest, End.over]
    | some b =>
      simp only [End.over, highest] at h ⊢
      by_cases h1 : b.lt a = true
      · have := (lt_iff b a).mp h1
        simp only [h1, ↓reduceIte]
        rcases h with h | h
        · exact h
        · exact ⟨by grind, fun _ => by grind⟩
      · by_cases h2 : a.lt b = true
        · have := (lt_iff a b).mp h2
          simp only [h1, h2, Bool.false_eq_true, ↓reduceIte]
          rcases h with h | h
          · exact ⟨by grind, fun _ => by grind⟩
          · exact h
        · have e1 : ¬ a.val < b.val := fun h => h2 ((lt_iff a b).mpr h)
          have e2 : ¬ b.val < a.val := fun h => h1 ((lt_iff b a).mpr h)
          have e : a.val = b.val := by grind
          simp only [h1, h2, Bool.false_eq_true, ↓reduceIte, Bool.and_eq_true]
          rcases h with h | h
          · exact ⟨h.1, fun ho => h.2 ho.1⟩
          · exact ⟨e ▸ h.1, fun ho => e ▸ h.2 ho.2⟩

/-- A choice between two values lies in the interval holding both. -/
theorem hull_sound {i j : DIv} {q : Rat} (h : i.has q ∨ j.has q) : (i.hull j).has q :=
  ⟨lowest_sound (h.imp (·.1) (·.1)), highest_sound (h.imp (·.2) (·.2))⟩

/-- The larger lower end: one left out where both are at one value. -/
def innerLo (a b : End) : End :=
  match a.val, b.val with
  | none, _ => b
  | _, none => a
  | some x, some y => if x.lt y then b else if y.lt x then a else ⟨some x, a.out || b.out⟩

def innerHi (a b : End) : End :=
  match a.val, b.val with
  | none, _ => b
  | _, none => a
  | some x, some y => if x.lt y then a else if y.lt x then b else ⟨some x, a.out || b.out⟩

theorem same_val {x y : Dec} (h1 : ¬ x.lt y = true) (h2 : ¬ y.lt x = true) : x.val = y.val := by
  have e1 : ¬ x.val < y.val := fun h => h1 ((lt_iff x y).mpr h)
  have e2 : ¬ y.val < x.val := fun h => h2 ((lt_iff y x).mpr h)
  grind

theorem innerLo_sound {a b : End} {q : Rat} (ha : a.under q) (hb : b.under q) :
    (innerLo a b).under q := by
  obtain ⟨a, ao⟩ := a
  obtain ⟨b, bo⟩ := b
  cases a with
  | none => exact hb
  | some a =>
    cases b with
    | none => exact ha
    | some b =>
      simp only [innerLo]
      split
      next => exact hb
      next h1 =>
        split
        next => exact ha
        next h2 =>
          have e := same_val h1 h2
          refine ⟨ha.1, fun ho => ?_⟩
          simp only [Bool.or_eq_true] at ho
          rcases ho with ho | ho
          · exact ha.2 ho
          · rw [e]; exact hb.2 ho

theorem innerHi_sound {a b : End} {q : Rat} (ha : a.over q) (hb : b.over q) :
    (innerHi a b).over q := by
  obtain ⟨a, ao⟩ := a
  obtain ⟨b, bo⟩ := b
  cases a with
  | none => exact hb
  | some a =>
    cases b with
    | none => exact ha
    | some b =>
      simp only [innerHi]
      split
      next => exact ha
      next h1 =>
        split
        next => exact hb
        next h2 =>
          have e := same_val h1 h2
          refine ⟨ha.1, fun ho => ?_⟩
          simp only [Bool.or_eq_true] at ho
          rcases ho with ho | ho
          · exact ha.2 ho
          · rw [e]; exact hb.2 ho

/-! ## Products -/

def Ext.under : Ext → Rat → Prop
  | .below, _ => True
  | .num x, q => x.val ≤ q
  | .above, _ => False

def Ext.over : Ext → Rat → Prop
  | .below, _ => False
  | .num x, q => q ≤ x.val
  | .above, _ => True

/-- A lower end, as the products read it. -/
def lowerExt (e : End) : Ext := match e.val with | some x => .num x | none => .below
def upperExt (e : End) : Ext := match e.val with | some x => .num x | none => .above

theorem sign_num (x : Dec) :
    (x.val < 0 ∧ (Ext.num x).sign = -1) ∨ (x.val = 0 ∧ (Ext.num x).sign = 0)
      ∨ (0 < x.val ∧ (Ext.num x).sign = 1) := by
  have h1 := val_neg_iff x
  have h2 := val_zero_iff x
  simp only [Ext.sign]
  by_cases hn : x.n < 0
  · exact .inl ⟨h1.mp hn, by simp [hn]⟩
  · by_cases hz : x.n = 0
    · exact .inr (.inl ⟨h2.mp hz, by simp [hz]⟩)
    · refine .inr (.inr ⟨?_, by simp [hn, hz]⟩)
      have a := mt h1.mpr hn
      have b := mt h2.mpr hz
      grind

theorem num_mul_below (a : Dec) :
    (a.val < 0 ∧ (Ext.num a).mul .below = .above) ∨ (a.val = 0 ∧ (Ext.num a).mul .below = .num (Dec.ofInt 0))
      ∨ (0 < a.val ∧ (Ext.num a).mul .below = .below) := by
  rcases sign_num a with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
  · exact .inl ⟨h, by simp only [Ext.mul, e]; rfl⟩
  · exact .inr (.inl ⟨h, by simp only [Ext.mul, e]; rfl⟩)
  · exact .inr (.inr ⟨h, by simp only [Ext.mul, e]; rfl⟩)

theorem num_mul_above (a : Dec) :
    (a.val < 0 ∧ (Ext.num a).mul .above = .below) ∨ (a.val = 0 ∧ (Ext.num a).mul .above = .num (Dec.ofInt 0))
      ∨ (0 < a.val ∧ (Ext.num a).mul .above = .above) := by
  rcases sign_num a with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
  · exact .inl ⟨h, by simp only [Ext.mul, e]; rfl⟩
  · exact .inr (.inl ⟨h, by simp only [Ext.mul, e]; rfl⟩)
  · exact .inr (.inr ⟨h, by simp only [Ext.mul, e]; rfl⟩)

theorem below_mul_num (a : Dec) : Ext.mul .below (.num a) = (Ext.num a).mul .below := by
  simp only [Ext.mul, Int.mul_comm]

theorem above_mul_num (a : Dec) : Ext.mul .above (.num a) = (Ext.num a).mul .above := by
  simp only [Ext.mul, Int.mul_comm]

theorem zero_under {q : Rat} (h : 0 ≤ q) : (Ext.num (Dec.ofInt 0)).under q := by
  simp only [Ext.under, val_ofInt]; exact h

theorem zero_over {q : Rat} (h : q ≤ 0) : (Ext.num (Dec.ofInt 0)).over q := by
  simp only [Ext.over, val_ofInt]; exact h

/-- `a × y` is at least the product of `a` with one end of `y`'s interval. -/
theorem corner_under (a : Dec) {c d : End} {y : Rat} (hc : c.under y) (hd : d.over y) :
    ((Ext.num a).mul (lowerExt c)).under (a.val * y) ∨ ((Ext.num a).mul (upperExt d)).under (a.val * y) := by
  obtain ⟨c, co⟩ := c
  obtain ⟨d, dO⟩ := d
  by_cases ha : 0 ≤ a.val
  · left
    cases c with
    | none =>
      simp only [lowerExt]
      rcases num_mul_below a with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · grind
      · rw [e, h, Rat.zero_mul]; exact zero_under Rat.le_refl
      · rw [e]; trivial
    | some c =>
      simp only [lowerExt, Ext.mul, Ext.under, val_mul]
      exact Rat.mul_le_mul_of_nonneg_left hc.1 ha
  · right
    have ha : a.val < 0 := Rat.not_le.mp ha
    cases d with
    | none =>
      simp only [upperExt]
      rcases num_mul_above a with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · rw [e]; trivial
      · grind
      · grind
    | some d =>
      simp only [upperExt, Ext.mul, Ext.under, val_mul]
      have h := Rat.mul_le_mul_of_nonneg_left (c := -a.val) hd.1 (by grind)
      rw [Rat.neg_mul, Rat.neg_mul] at h
      exact Rat.neg_le_neg_iff.mp h

theorem corner_over (a : Dec) {c d : End} {y : Rat} (hc : c.under y) (hd : d.over y) :
    ((Ext.num a).mul (lowerExt c)).over (a.val * y) ∨ ((Ext.num a).mul (upperExt d)).over (a.val * y) := by
  obtain ⟨c, co⟩ := c
  obtain ⟨d, dO⟩ := d
  by_cases ha : 0 ≤ a.val
  · right
    cases d with
    | none =>
      simp only [upperExt]
      rcases num_mul_above a with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · grind
      · rw [e, h, Rat.zero_mul]; exact zero_over Rat.le_refl
      · rw [e]; trivial
    | some d =>
      simp only [upperExt, Ext.mul, Ext.over, val_mul]
      exact Rat.mul_le_mul_of_nonneg_left hd.1 ha
  · left
    have ha : a.val < 0 := Rat.not_le.mp ha
    cases c with
    | none =>
      simp only [lowerExt]
      rcases num_mul_below a with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · rw [e]; trivial
      · grind
      · grind
    | some c =>
      simp only [lowerExt, Ext.mul, Ext.over, val_mul]
      have h := Rat.mul_le_mul_of_nonneg_left (c := -a.val) hc.1 (by grind)
      rw [Rat.neg_mul, Rat.neg_mul] at h
      exact Rat.neg_le_neg_iff.mp h

theorem under_mono {e : Ext} {p q : Rat} (h : e.under p) (hpq : p ≤ q) : e.under q := by
  cases e with
  | below => trivial
  | num x => exact Rat.le_trans h hpq
  | above => exact h

theorem over_mono {e : Ext} {p q : Rat} (h : e.over p) (hpq : q ≤ p) : e.over q := by
  cases e with
  | below => exact h
  | num x => exact Rat.le_trans hpq h
  | above => trivial

theorem mul_le_right {x b y : Rat} (h : x ≤ b) (hy : y ≤ 0) : b * y ≤ x * y := by
  have := Rat.mul_le_mul_of_nonneg_right (c := -y) h (by grind)
  rw [Rat.mul_neg, Rat.mul_neg] at this
  exact Rat.neg_le_neg_iff.mp this

/-- The four products of the ends of two intervals. -/
def corners (i j : DIv) : List Ext :=
  [(lowerExt i.lo).mul (lowerExt j.lo), (lowerExt i.lo).mul (upperExt j.hi),
   (upperExt i.hi).mul (lowerExt j.lo), (upperExt i.hi).mul (upperExt j.hi)]

theorem above_corner {c : End} {y : Rat} (hc : c.under y) (hy : y < 0) :
    Ext.mul .above (lowerExt c) = .below := by
  obtain ⟨c, co⟩ := c
  cases c with
  | none => rfl
  | some c =>
    have h1 : c.val ≤ y := hc.1
    simp only [lowerExt, above_mul_num]
    rcases num_mul_above c with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
    · exact e
    · grind
    · grind

theorem below_corner {d : End} {y : Rat} (hd : d.over y) (hy : 0 < y) :
    Ext.mul .below (upperExt d) = .below := by
  obtain ⟨d, dO⟩ := d
  cases d with
  | none => rfl
  | some d =>
    have h1 : y ≤ d.val := hd.1
    simp only [upperExt, below_mul_num]
    rcases num_mul_below d with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
    · grind
    · grind
    · exact e

theorem above_corner' {d : End} {y : Rat} (hd : d.over y) (hy : 0 < y) :
    Ext.mul .above (upperExt d) = .above := by
  obtain ⟨d, dO⟩ := d
  cases d with
  | none => rfl
  | some d =>
    have h1 : y ≤ d.val := hd.1
    simp only [upperExt, above_mul_num]
    rcases num_mul_above d with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
    · grind
    · grind
    · exact e

theorem below_corner' {c : End} {y : Rat} (hc : c.under y) (hy : y < 0) :
    Ext.mul .below (lowerExt c) = .above := by
  obtain ⟨c, co⟩ := c
  cases c with
  | none => rfl
  | some c =>
    have h1 : c.val ≤ y := hc.1
    simp only [lowerExt, below_mul_num]
    rcases num_mul_below c with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
    · exact e
    · grind
    · grind

theorem inf_zero_corner {c d : End} {e : Ext} (he : e = .below ∨ e = .above) (hc : c.under 0)
    (hd : d.over 0) : (e.mul (lowerExt c)).under 0 ∨ (e.mul (upperExt d)).under 0 := by
  obtain ⟨c, co⟩ := c
  obtain ⟨d, dO⟩ := d
  rcases he with rfl | rfl
  · right
    cases d with
    | none => trivial
    | some d =>
      have h1 : (0 : Rat) ≤ d.val := hd.1
      simp only [upperExt, below_mul_num]
      rcases num_mul_below d with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · grind
      · rw [e]; exact zero_under Rat.le_refl
      · rw [e]; trivial
  · left
    cases c with
    | none => trivial
    | some c =>
      have h1 : c.val ≤ 0 := hc.1
      simp only [lowerExt, above_mul_num]
      rcases num_mul_above c with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · rw [e]; trivial
      · rw [e]; exact zero_under Rat.le_refl
      · grind

theorem inf_zero_corner' {c d : End} {e : Ext} (he : e = .below ∨ e = .above) (hc : c.under 0)
    (hd : d.over 0) : (e.mul (lowerExt c)).over 0 ∨ (e.mul (upperExt d)).over 0 := by
  obtain ⟨c, co⟩ := c
  obtain ⟨d, dO⟩ := d
  rcases he with rfl | rfl
  · left
    cases c with
    | none => trivial
    | some c =>
      have h1 : c.val ≤ 0 := hc.1
      simp only [lowerExt, below_mul_num]
      rcases num_mul_below c with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · rw [e]; trivial
      · rw [e]; exact zero_over Rat.le_refl
      · grind
  · right
    cases d with
    | none => trivial
    | some d =>
      have h1 : (0 : Rat) ≤ d.val := hd.1
      simp only [upperExt, above_mul_num]
      rcases num_mul_above d with ⟨h, e⟩ | ⟨h, e⟩ | ⟨h, e⟩
      · grind
      · rw [e]; exact zero_over Rat.le_refl
      · rw [e]; trivial

/-- Some product of the ends is at most the product of the values. -/
theorem corners_under {i j : DIv} {x y : Rat} (hx : i.has x) (hy : j.has y) :
    ∃ p ∈ corners i j, p.under (x * y) := by
  obtain ⟨a, b⟩ := i
  obtain ⟨c, d⟩ := j
  obtain ⟨ha, hb⟩ := hx
  obtain ⟨hc, hd⟩ := hy
  simp only [corners, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]
  simp only at ha hb hc hd
  by_cases h0 : y = 0
  · subst h0
    rw [Rat.mul_zero]
    obtain ⟨a, ao⟩ := a
    cases a with
    | none =>
      rcases inf_zero_corner (e := .below) (.inl rfl) hc hd with h | h
      · exact .inl h
      · exact .inr (.inl h)
    | some a =>
      have := corner_under a hc hd
      rw [Rat.mul_zero] at this
      rcases this with h | h
      · exact .inl h
      · exact .inr (.inl h)
  · by_cases hy0 : 0 < y
    · obtain ⟨a, ao⟩ := a
      cases a with
      | none => exact .inr (.inl (by simp only [lowerExt]; rw [below_corner hd hy0]; trivial))
      | some a =>
        have hle : a.val * y ≤ x * y := Rat.mul_le_mul_of_nonneg_right ha.1 (Rat.le_of_lt hy0)
        rcases corner_under a hc hd with h | h
        · exact .inl (under_mono h hle)
        · exact .inr (.inl (under_mono h hle))
    · have hyn : y < 0 := by grind
      obtain ⟨b, bo⟩ := b
      cases b with
      | none => exact .inr (.inr (.inl (by simp only [upperExt]; rw [above_corner hc hyn]; trivial)))
      | some b =>
        have hle : b.val * y ≤ x * y := mul_le_right hb.1 (Rat.le_of_lt hyn)
        rcases corner_under b hc hd with h | h
        · exact .inr (.inr (.inl (under_mono h hle)))
        · exact .inr (.inr (.inr (under_mono h hle)))

/-- Some product of the ends is at least the product of the values. -/
theorem corners_over {i j : DIv} {x y : Rat} (hx : i.has x) (hy : j.has y) :
    ∃ p ∈ corners i j, p.over (x * y) := by
  obtain ⟨a, b⟩ := i
  obtain ⟨c, d⟩ := j
  obtain ⟨ha, hb⟩ := hx
  obtain ⟨hc, hd⟩ := hy
  simp only [corners, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]
  simp only at ha hb hc hd
  by_cases h0 : y = 0
  · subst h0
    rw [Rat.mul_zero]
    obtain ⟨a, ao⟩ := a
    cases a with
    | none =>
      rcases inf_zero_corner' (e := .below) (.inl rfl) hc hd with h | h
      · exact .inl h
      · exact .inr (.inl h)
    | some a =>
      have := corner_over a hc hd
      rw [Rat.mul_zero] at this
      rcases this with h | h
      · exact .inl h
      · exact .inr (.inl h)
  · by_cases hy0 : 0 < y
    · obtain ⟨b, bo⟩ := b
      cases b with
      | none => exact .inr (.inr (.inr (show Ext.over (Ext.mul .above (upperExt d)) _ by rw [above_corner' hd hy0]; trivial)))
      | some b =>
        have hle : x * y ≤ b.val * y := Rat.mul_le_mul_of_nonneg_right hb.1 (Rat.le_of_lt hy0)
        rcases corner_over b hc hd with h | h
        · exact .inr (.inr (.inl (over_mono h hle)))
        · exact .inr (.inr (.inr (over_mono h hle)))
    · have hyn : y < 0 := by grind
      obtain ⟨a, ao⟩ := a
      cases a with
      | none => exact .inl (show Ext.over (Ext.mul .below (lowerExt c)) _ by rw [below_corner' hc hyn]; trivial)
      | some a =>
        have hle : x * y ≤ a.val * y := mul_le_right ha.1 (Rat.le_of_lt hyn)
        rcases corner_over a hc hd with h | h
        · exact .inl (over_mono h hle)
        · exact .inr (.inl (over_mono h hle))

/-- `m` is not after `x`. -/
theorem under_of_not_lt {m x : Ext} {q : Rat} (h : x.lt m = false) (hx : x.under q) : m.under q := by
  cases m <;> cases x <;> simp_all [Ext.lt, Ext.under]
  next a b =>
    have : ¬ b.val < a.val := fun hl => by rw [(lt_iff b a).mpr hl] at h; cases h
    grind

theorem over_of_not_lt {m x : Ext} {q : Rat} (h : m.lt x = false) (hx : x.over q) : m.over q := by
  cases m <;> cases x <;> simp_all [Ext.lt, Ext.over]
  next a b =>
    have : ¬ a.val < b.val := fun hl => by rw [(lt_iff a b).mpr hl] at h; cases h
    grind

theorem least_under {q : Rat} : ∀ (ps : List Ext) (m : Ext), (m.under q ∨ ∃ p ∈ ps, p.under q) →
    (ps.foldl (fun m x => if x.lt m then x else m) m).under q
  | [], m, h => by
    rcases h with h | ⟨p, hp, _⟩
    · exact h
    · cases hp
  | x :: ps, m, h => by
    simp only [List.foldl_cons]
    apply least_under ps
    by_cases hl : x.lt m = true
    · simp only [hl, ↓reduceIte]
      rcases h with h | ⟨p, hp, hu⟩
      · refine .inl (under_of_not_lt (x := m) ?_ h)
        cases m <;> cases x <;> simp_all [Ext.lt]
        next a b =>
          have := (lt_iff b a).mp hl
          have h' : ¬ a.lt b = true := fun h => by have := (lt_iff a b).mp h; grind
          simpa using h'
      · cases hp with
        | head => exact .inl hu
        | tail _ hp => exact .inr ⟨p, hp, hu⟩
    · simp only [hl, Bool.false_eq_true, ↓reduceIte]
      rcases h with h | ⟨p, hp, hu⟩
      · exact .inl h
      · cases hp with
        | head => exact .inl (under_of_not_lt (by simpa using hl) hu)
        | tail _ hp => exact .inr ⟨p, hp, hu⟩

theorem most_over {q : Rat} : ∀ (ps : List Ext) (m : Ext), (m.over q ∨ ∃ p ∈ ps, p.over q) →
    (ps.foldl (fun m x => if m.lt x then x else m) m).over q
  | [], m, h => by
    rcases h with h | ⟨p, hp, _⟩
    · exact h
    · cases hp
  | x :: ps, m, h => by
    simp only [List.foldl_cons]
    apply most_over ps
    by_cases hl : m.lt x = true
    · simp only [hl, ↓reduceIte]
      rcases h with h | ⟨p, hp, hu⟩
      · refine .inl (over_of_not_lt (x := m) ?_ h)
        cases m <;> cases x <;> simp_all [Ext.lt]
        next a b =>
          have := (lt_iff a b).mp hl
          have h' : ¬ b.lt a = true := fun h => by have := (lt_iff b a).mp h; grind
          simpa using h'
      · cases hp with
        | head => exact .inl hu
        | tail _ hp => exact .inr ⟨p, hp, hu⟩
    · simp only [hl, Bool.false_eq_true, ↓reduceIte]
      rcases h with h | ⟨p, hp, hu⟩
      · exact .inl h
      · cases hp with
        | head => exact .inl (over_of_not_lt (by simpa using hl) hu)
        | tail _ hp => exact .inr ⟨p, hp, hu⟩

theorem mul_sound {i j : DIv} {x y : Rat} (hx : i.has x) (hy : j.has y) : (i.mul j).has (x * y) := by
  have hl := least_under (corners i j) ((lowerExt i.lo).mul (lowerExt j.lo)) (.inr (corners_under hx hy))
  have hm := most_over (corners i j) ((lowerExt i.lo).mul (lowerExt j.lo)) (.inr (corners_over hx hy))
  constructor
  · show End.under ⟨(match (corners i j).foldl (fun m x => if x.lt m then x else m)
        ((lowerExt i.lo).mul (lowerExt j.lo)) with | .num d => some d | _ => none), false⟩ _
    revert hl
    cases (corners i j).foldl (fun m x => if x.lt m then x else m)
        ((lowerExt i.lo).mul (lowerExt j.lo)) with
    | num d => intro hl; exact ⟨hl, fun h => by cases h⟩
    | _ => intro _; trivial
  · show End.over ⟨(match (corners i j).foldl (fun m x => if m.lt x then x else m)
        ((lowerExt i.lo).mul (lowerExt j.lo)) with | .num d => some d | _ => none), false⟩ _
    revert hm
    cases (corners i j).foldl (fun m x => if m.lt x then x else m)
        ((lowerExt i.lo).mul (lowerExt j.lo)) with
    | num d => intro hm; exact ⟨hm, fun h => by cases h⟩
    | _ => intro _; trivial

/-- An interval within a range holds only values of the range. -/
theorem within_sound {i : DIv} {r : Range} {q : Rat} (hi : i.has q) (h : i.within r = true) :
    (DIv.ofRange r).has q := by
  obtain ⟨⟨a, ao⟩, ⟨b, bo⟩⟩ := i
  obtain ⟨h1, h2⟩ := hi
  unfold DIv.within at h
  simp only [Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at h
  obtain ⟨hl, hh⟩ := h
  constructor
  · simp only [DIv.ofRange]
    by_cases hr : r.hasMin = true
    · simp only [hr, Bool.true_eq_false, false_or, ↓reduceIte] at hl ⊢
      cases a with
      | none => simp at hl
      | some a =>
        simp only [End.under] at h1 ⊢
        by_cases he : r.minExcluded = true
        · simp only [he, ↓reduceIte] at hl
          simp only [Bool.or_eq_true, Bool.and_eq_true] at hl
          rcases hl with hl | ⟨hl, ho⟩
          · have := (lt_iff _ _).mp hl; exact ⟨by grind, fun _ => by grind⟩
          · have := (le_iff _ _).mp hl; have := h1.2 ho; exact ⟨by grind, fun _ => by grind⟩
        · simp only [he, Bool.false_eq_true, ↓reduceIte] at hl
          have := (le_iff _ _).mp hl
          exact ⟨by grind, fun h => absurd h he⟩
    · simp [hr, End.under]
  · simp only [DIv.ofRange]
    by_cases hr : r.hasMax = true
    · simp only [hr, ↓reduceIte, Bool.true_eq_false, false_or] at hh ⊢
      cases b with
      | none => simp at hh
      | some b =>
        simp only [End.over] at h2 ⊢
        by_cases he : r.maxExcluded = true
        · simp only [he, ↓reduceIte] at hh
          simp only [Bool.or_eq_true, Bool.and_eq_true] at hh
          rcases hh with hh | ⟨hh, ho⟩
          · have := (lt_iff _ _).mp hh; exact ⟨by grind, fun _ => by grind⟩
          · have := (le_iff _ _).mp hh; have := h2.2 ho; exact ⟨by grind, fun _ => by grind⟩
        · simp only [he, Bool.false_eq_true, ↓reduceIte] at hh
          have := (le_iff _ _).mp hh
          exact ⟨by grind, fun h => absurd h he⟩
    · simp [hr, End.over]

/-- `Range.holds` decides that a decimal lies in the range. -/
theorem holds_iff (r : Range) (x : Dec) : r.holds x = true ↔ (DIv.ofRange r).has x.val := by
  unfold Qed.Types.Range.holds DIv.has DIv.ofRange End.under End.over
  simp only [Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true']
  constructor
  · rintro ⟨h1, h2⟩
    constructor
    · by_cases hr : r.hasMin = true
      · simp only [hr, Bool.true_eq_false, false_or, ↓reduceIte] at h1 ⊢
        split at h1
        next he => have := (lt_iff _ _).mp h1; exact ⟨by grind, fun _ => this⟩
        next he => exact ⟨(le_iff _ _).mp h1, fun h => absurd h he⟩
      · simp [hr]
    · by_cases hr : r.hasMax = true
      · simp only [hr, Bool.true_eq_false, false_or, ↓reduceIte] at h2 ⊢
        split at h2
        next he => have := (lt_iff _ _).mp h2; exact ⟨by grind, fun _ => this⟩
        next he => exact ⟨(le_iff _ _).mp h2, fun h => absurd h he⟩
      · simp [hr]
  · rintro ⟨h1, h2⟩
    constructor
    · by_cases hr : r.hasMin = true
      · right
        simp only [hr, ↓reduceIte] at h1
        split
        next he => exact (lt_iff _ _).mpr (h1.2 he)
        next => exact (le_iff _ _).mpr h1.1
      · left; simpa using hr
    · by_cases hr : r.hasMax = true
      · right
        simp only [hr, ↓reduceIte] at h2
        split
        next he => exact (lt_iff _ _).mpr (h2.2 he)
        next => exact (le_iff _ _).mpr h2.1
      · left; simpa using hr

end Qed.Ranges
