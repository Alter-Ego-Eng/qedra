/-
The bounds the declared ranges give (`Bounds`, `Fits`), and the length of
texts (`lengthBound`, step 35e: texts joined, cut, lowercased and made
character by character), with its soundness proof.
-/
import Qed.Gate.Ranges.Eval

namespace Qed.Ranges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-! ## Bounds from declared ranges (checker) -/

/-- The declared (or narrowed) interval of each attribute and parameter, of
the number of elements and the elements of each list, and of the length of
each text. -/
structure Bounds where
  attr : Id → Option Iv
  param : String → Option Iv
  count : Id → Option Iv
  elem : Id → Option Iv
  len : Id → Option Iv
  plen : String → Option Iv
  /-- Intervals of whole expressions that a condition bounds: `the delivered
  plus the remaining is at most 5000` bounds that sum, which the intervals of
  its terms alone do not. -/
  exprs : List (Expr × Iv)
  /-- The range of the result of each operation: what a call left after
  expansion gives (step 35b). -/
  result : Id → Option Iv := fun _ => none
  /-- The range of each attribute of other objects (step 28d): every
  object of the population keeps its attributes within their ranges. -/
  member : Id → Option Iv := fun _ => none
  /-- The length of each text attribute of other objects, likewise. -/
  memberLen : Id → Option Iv := fun _ => none
  /-- The values each decimal attribute, parameter, element of a list and
  result of an operation may take. A decimal is never among the intervals of
  whole numbers above: `from 0.5 to 1.5` holds more than 1. -/
  dattr : Id → Option DIv := fun _ => none
  dparam : String → Option DIv := fun _ => none
  delem : Id → Option DIv := fun _ => none
  dresult : Id → Option DIv := fun _ => none

/-- The value is a whole number in the interval. -/
def Val.isIn (w : Val) (i : Iv) : Prop := ∃ v, w = .int v ∧ i.has v

/-- The value is a number, whole or decimal, in the interval of decimals. -/
def Val.isWithin (w : Val) (i : DIv) : Prop := ∃ q, w.num = some q ∧ i.has q

/-- A state respects the bounds: every value with a bound is a number within
it (a whole number for an interval of whole numbers, a number for an interval
of decimals), every bounded list and text has a size within its interval,
and the elements of a bounded list are numbers within theirs. -/
structure Fits (B : Bounds) (ρ : Env) : Prop where
  attr : ∀ a i w, B.attr a = some i → ρ.attr a = some w → w.isIn i
  param : ∀ p i w, B.param p = some i → ρ.param p = some w → w.isIn i
  count : ∀ a i xs, B.count a = some i → ρ.list a = some xs → i.has xs.length
  elem : ∀ a i xs, B.elem a = some i → ρ.list a = some xs → ∀ w ∈ xs, w.isIn i
  len : ∀ a i s, B.len a = some i → ρ.attr a = some (.text s) → i.has s.length
  plen : ∀ p i s, B.plen p = some i → ρ.param p = some (.text s) → i.has s.length
  exprs : ∀ e i w, (e, i) ∈ B.exprs → eval ρ e = some w → w.isIn i
  result : ∀ o args i w, B.result o = some i → ρ.call o args = some w → w.isIn i
  member : ∀ o a i w, B.member a = some i → ρ.objAttr o a = some w → w.isIn i
  memberLen : ∀ o a i s, B.memberLen a = some i → ρ.objAttr o a = some (.text s) → i.has s.length
  dattr : ∀ a i w, B.dattr a = some i → ρ.attr a = some w → w.isWithin i
  dparam : ∀ p i w, B.dparam p = some i → ρ.param p = some w → w.isWithin i
  delem : ∀ a i xs, B.delem a = some i → ρ.list a = some xs → ∀ w ∈ xs, w.isWithin i
  dresult : ∀ o args i w, B.dresult o = some i → ρ.call o args = some w → w.isWithin i

/-- The bounds with a new name `v`, of these bounds, hiding any parameter
named so. What a condition established of whole expressions is dropped: it
may read the name for something else. -/
def Bounds.name (B : Bounds) (v : String) (i : Option Iv := none) (l : Option Iv := none)
    (d : Option DIv := none) : Bounds :=
  { B with param := fun p => if p = v then i else B.param p,
           plen := fun p => if p = v then l else B.plen p,
           dparam := fun p => if p = v then d else B.dparam p,
           exprs := [] }

/-- A value bound to a new name fits the bounds given for the name. -/
theorem name_fits {B : Bounds} {ρ : Env} (hB : Fits B ρ) {v : String} {x : Val}
    {i l : Option Iv} {d : Option DIv} (hi : ∀ j, i = some j → x.isIn j)
    (hl : ∀ j s, l = some j → x = .text s → j.has s.length)
    (hd : ∀ j, d = some j → x.isWithin j) : Fits (B.name v i l d) (ρ.bind v x) :=
  { hB with
    param := by
      intro p j w hp hw
      simp only [Bounds.name, Env.bind] at hp hw
      by_cases h : p = v
      · simp only [h, ↓reduceIte, Option.some.injEq] at hp hw; subst hw; exact hi j hp
      · simp only [h, ↓reduceIte] at hp hw; exact hB.param p j w hp hw
    plen := by
      intro p j s hp hs
      simp only [Bounds.name, Env.bind] at hp hs
      by_cases h : p = v
      · simp only [h, ↓reduceIte, Option.some.injEq] at hp hs; exact hl j s hp hs
      · simp only [h, ↓reduceIte] at hp hs; exact hB.plen p j s hp hs
    dparam := by
      intro p j w hp hw
      simp only [Bounds.name, Env.bind] at hp hw
      by_cases h : p = v
      · simp only [h, ↓reduceIte, Option.some.injEq] at hp hw; subst hw; exact hd j hp
      · simp only [h, ↓reduceIte] at hp hw; exact hB.dparam p j w hp hw
    exprs := by intro e j w he; simp [Bounds.name] at he }

def lift2 (f : Iv → Iv → Iv) : Option Iv → Option Iv → Option Iv
  | some i, some j => some (f i j)
  | _, _ => none

theorem lift2_some' {f : Iv → Iv → Iv} {a b : Option Iv} {i : Iv} (h : lift2 f a b = some i) :
    ∃ x y, a = some x ∧ b = some y ∧ i = f x y := by
  match a, b with
  | some x, some y => simp [lift2] at h; exact ⟨x, y, rfl, rfl, h.symm⟩

/-- The sum of `k` elements each in `e`, for `k` in `c` (never negative):
between `k` times the smallest and `k` times the largest element. -/
def sumIv (c e : Iv) : Iv := ⟨(mulIv c ⟨e.lo, e.lo⟩).lo, (mulIv c ⟨e.hi, e.hi⟩).hi⟩

/-- The bounds the value made for each character sees (step 35e): the
character, a text of one character, and its position, unbounded. -/
def Bounds.spell (B : Bounds) (v i : String) : Bounds :=
  (B.name v (l := some ⟨1, 1⟩)).name i

/-- The length of a text made character by character: at most the number of
characters times the longest text made for one. -/
def spellIv (t e : Iv) : Iv := ⟨0, max t.hi 0 * max e.hi 0⟩

/-- The length of a text: of a text attribute or parameter with a stated
length, of a literal, and of texts made from these (step 35e). -/
def lengthBound (B : Bounds) : Expr → Option Iv
  | .AttrRef a => B.len a
  | .ParamRef p => B.plen p
  | .Member _ a => B.memberLen a
  | .StringLit s => some ⟨s.length, s.length⟩
  | .Concat a b => lift2 addIv (lengthBound B a) (lengthBound B b)
  | .Slice t _ _ => (lengthBound B t).map fun j => ⟨0, j.hi⟩
  | .Lowercase t => (lengthBound B t).map fun j => ⟨0, j.hi⟩
  | .Choice _ a b =>
    lift2 (fun i j => ⟨min i.lo j.lo, max i.hi j.hi⟩) (lengthBound B a) (lengthBound B b)
  | .Spell v i t b => lift2 spellIv (lengthBound B t) (lengthBound (B.spell v i) b)
  | _ => none

theorem spell_fits {B : Bounds} {ρ : Env} (hB : Fits B ρ) (v i : String) (c : Char) (k : Int) :
    Fits (B.spell v i) ((ρ.bind v (.text (String.singleton c))).bind i (.int k)) := by
  refine name_fits (name_fits hB (fun _ h => by cases h) ?_ (fun _ h => by cases h))
    (fun _ h => by cases h) (fun _ _ h => by cases h) (fun _ h => by cases h)
  intro j s hj hs
  cases hj; cases hs
  simp [Iv.has]

theorem asText_some {o : Option Val} {x : String} (h : asText o = some x) : o = some (.text x) := by
  unfold asText at h
  split at h
  · cases h; rfl
  · cases h

theorem spellEach_len {f : Char → Int → Option String} {h : Int} (hh : 0 ≤ h) :
    ∀ (l : List (Char × Nat)) (s : String),
      (∀ p ∈ l, ∀ x, f p.1 p.2 = some x → (x.length : Int) ≤ h) →
      spellEach f l = some s → (s.length : Int) ≤ l.length * h
  | [], s, _, hs => by
    simp only [spellEach, Option.some.injEq] at hs
    subst hs; simp
  | (c, k) :: r, s, hf, hs => by
    simp only [spellEach, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hs
    obtain ⟨x, hx, y, hy, rfl⟩ := hs
    have h1 := hf (c, k) List.mem_cons_self x hx
    have h2 := spellEach_len hh r y (fun p hp => hf p (List.mem_cons_of_mem _ hp)) hy
    simp only [String.length_append, List.length_cons, Int.natCast_add, Int.natCast_one,
      Int.add_mul, Int.one_mul]
    omega

theorem lengthBound_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {e : Expr} {i : Iv} {s : String}
    (hb : lengthBound B e = some i) (hs : eval ρ e = some (.text s)) : i.has s.length := by
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True)
    generalizing B ρ i s with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | AttrRef a => exact hB.len a i s hb hs
  | ParamRef p => exact hB.plen p i s hb hs
  | Member x a _ =>
    simp only [lengthBound] at hb
    simp only [eval] at hs
    split at hs
    next o _ => exact hB.memberLen o a i s hb hs
    next => cases hs
  | StringLit s0 =>
    simp only [lengthBound, Option.some.injEq] at hb
    simp only [eval, Option.some.injEq, Val.text.injEq] at hs
    subst hb; subst hs
    exact ⟨Int.le_refl _, Int.le_refl _⟩
  | Concat a b iha ihb =>
    simp only [lengthBound] at hb
    obtain ⟨x, y, hx, hy, rfl⟩ := lift2_some' hb
    simp only [eval] at hs
    split at hs
    next u w hu hw =>
      simp only [Option.some.injEq, Val.text.injEq] at hs
      subst hs
      have h1 := iha hB hx hu; have h2 := ihb hB hy hw
      unfold addIv Iv.has at *; simp only [String.length_append, Int.natCast_add] at *; omega
    next => cases hs
  | Slice t a b iht _ _ =>
    simp only [lengthBound, Option.map_eq_some_iff] at hb
    obtain ⟨j, hj, rfl⟩ := hb
    simp only [eval] at hs
    split at hs
    next x m n hx _ _ =>
      simp only [Option.some.injEq, Val.text.injEq] at hs
      subst hs
      have h1 := iht hB hj hx
      have h2 : (QedRules.slice x m n).length ≤ x.length := by
        unfold QedRules.slice
        simp only [String.length_ofList]
        have := List.length_filterMap_le
          (fun (p : Char × Nat) => if m ≤ (p.2 : Int) ∧ (p.2 : Int) ≤ n then some p.1 else none)
          (x.toList.zipIdx 1)
        simpa [String.length_toList] using this
      unfold Iv.has at *; simp only at *; omega
    next => cases hs
  | Lowercase t iht =>
    simp only [lengthBound, Option.map_eq_some_iff] at hb
    obtain ⟨j, hj, rfl⟩ := hb
    simp only [eval] at hs
    split at hs
    next x hx =>
      simp only [Option.some.injEq, Val.text.injEq] at hs
      subst hs
      have h1 := iht hB hj hx
      have h2 : (QedRules.lowercase x).length = x.length := by
        simp [QedRules.lowercase, String.length_toList]
      unfold Iv.has at *; simp only [h2] at *; omega
    next => cases hs
  | Choice c a b _ iha ihb =>
    simp only [lengthBound] at hb
    obtain ⟨x, y, hx, hy, rfl⟩ := lift2_some' hb
    simp only [eval] at hs
    split at hs
    next => have := iha hB hx hs; unfold Iv.has at *; simp only at *; omega
    next => have := ihb hB hy hs; unfold Iv.has at *; simp only at *; omega
    next => cases hs
  | Spell v k t b iht ihb =>
    simp only [lengthBound] at hb
    obtain ⟨x, y, hx, hy, rfl⟩ := lift2_some' hb
    simp only [eval] at hs
    split at hs
    next u hu =>
      simp only [Option.map_eq_some_iff] at hs
      obtain ⟨w, hw, hws⟩ := hs
      simp only [Val.text.injEq] at hws
      subst hws
      have h1 := iht hB hx hu
      have hmax : 0 ≤ max y.hi 0 := Int.le_max_right _ _
      have h2 := spellEach_len hmax _ w (fun p _ z hz => by
        have := ihb (spell_fits hB v k p.1 p.2) hy (asText_some hz)
        unfold Iv.has at this
        have := Int.le_max_left y.hi 0
        omega) hw
      simp only [List.length_zipIdx, String.length_toList] at h2
      have h3 : (u.length : Int) ≤ max x.hi 0 := by
        unfold Iv.has at h1; have := Int.le_max_left x.hi 0; omega
      have h4 := Int.mul_le_mul_of_nonneg_right h3 hmax
      unfold spellIv Iv.has; simp only
      omega
    next => cases hs
  | _ => simp [lengthBound] at hb


end Qed.Ranges
