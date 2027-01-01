/-
Whether a text matches a pattern, computed (step 65k). `isOne` is proved to
say exactly what `Matches` states, both ways (`isOne_iff`): an example of a
kind of text may say that a text is one, and that a text is not one.

`rests p s` are the ends of `s` that are left when `p` has matched what is
before them. A pattern that repeats is followed one round at a time, each round
keeping one of each end, so the work is bounded by the length of the text and
not by the ways to match it. Without a most, no more rounds are needed than the
least and one for each character (`Times.few`): a round that matches nothing
changes nothing.
-/
import Qed.Gate.Formats.Lengths

namespace Qed.FormatGate
open Qed Qed.IR
open Qed.Types (PatternList CharacterKind)

def ofKind (c : Char) : CharacterKind → Bool
  | .Digit => c.isDigit
  | .Letter => c.isAlpha
  | .Uppercase => c.isUpper
  | .Lowercase => c.isLower
  | .Any => c != '\n'

theorem ofKind_iff {c : Char} {k : CharacterKind} : ofKind c k = true ↔ OfKind c k := by
  cases k <;> simp [ofKind, OfKind]

def oneOf (ks : Array CharacterKind) (o : Option String) (c : Char) : Bool :=
  ks.toList.any (ofKind c) || (match o with | some s => s.toList.contains c | none => false)

theorem oneOf_iff {ks : Array CharacterKind} {o : Option String} {c : Char} :
    oneOf ks o c = true ↔ (∃ k ∈ ks, OfKind c k) ∨ ∃ s, o = some s ∧ c ∈ s.toList := by
  unfold oneOf
  rw [Bool.or_eq_true, List.any_eq_true]
  constructor
  · rintro (⟨k, hk, h⟩ | h)
    · exact .inl ⟨k, by simpa using hk, ofKind_iff.mp h⟩
    · cases o with
      | none => cases h
      | some s => exact .inr ⟨s, rfl, by simpa using h⟩
  · rintro (⟨k, hk, h⟩ | ⟨s, rfl, h⟩)
    · exact .inl ⟨k, by simpa using hk, ofKind_iff.mpr h⟩
    · exact .inr (by simpa using h)

abbrev Ends := List (List Char)

/-- So many rounds of `f`, from every end of `S`. -/
def rounds (f : List Char → Ends) : Nat → Ends → Ends
  | 0, S => S
  | n + 1, S => rounds f n (S.flatMap f).eraseDups

/-- Up to so many more rounds of `f`. -/
def upTo (f : List Char → Ends) : Nat → Ends → Ends
  | 0, S => S
  | n + 1, S => S ++ upTo f n (S.flatMap f).eraseDups

/-- The most rounds beyond the least that can matter. -/
def extra (lo : Nat) (hi : Option Int) (length : Nat) : Nat :=
  match hi with
  | some h => min (h.toNat - lo) length
  | none => length

/-- One character of these, and what is left. -/
def one (ks : Array CharacterKind) (o : Option String) : List Char → Ends
  | [] => []
  | c :: r => if oneOf ks o c then [r] else []

/-- Some number of times is no fewer than the least and no more than the most. -/
def possible (lo : Int) : Option Int → Bool
  | some h => decide (lo ≤ h ∧ 0 ≤ h)
  | none => true

theorem possible_iff {lo : Int} {hi : Option Int} :
    possible lo hi = true ↔ ∀ h, hi = some h → lo ≤ h ∧ 0 ≤ h := by
  cases hi <;> simp [possible]

/-- What `t` leaves of `s`, when `s` starts with it. -/
def after : List Char → List Char → Ends
  | [], s => [s]
  | _ :: _, [] => []
  | a :: t, c :: s => if a = c then after t s else []

mutual
def rests : Pattern → List Char → Ends
  | .PatternText t, s => after t.toList s
  | .PatternCharacters ks o, s => one ks o s
  | .PatternRepeat p lo hi, s =>
    if possible lo hi then
      upTo (rests p) (extra lo.toNat hi s.length) (rounds (rests p) lo.toNat [s])
    else []
  | .PatternSequence ps, s => restsAll ps s
  | .PatternChoice cs, s => restsOne cs s
def restsAll : PatternList → List Char → Ends
  | .nil, s => [s]
  | .cons p ps, s => ((rests p s).flatMap (restsAll ps)).eraseDups
def restsOne : PatternList → List Char → Ends
  | .nil, _ => []
  | .cons p ps, s => rests p s ++ restsOne ps s
end

/-- The text matches the pattern, all of it. -/
def isOne (p : Pattern) (s : List Char) : Bool := (rests p s).contains []

/-! ## It is what `Matches` states -/

theorem after_iff {t s r : List Char} : r ∈ after t s ↔ s = t ++ r := by
  induction t generalizing s with
  | nil => simp [after, eq_comm]
  | cons a t ih =>
    cases s with
    | nil => simp [after]
    | cons c s =>
      by_cases h : a = c
      · subst h; simp [after, ih]
      · simp only [after, ite_eq_right h, List.not_mem_nil, List.cons_append, List.cons.injEq, false_iff]
        exact fun e => h e.1.symm

/-- `f` leaves what `p` leaves. -/
def Leaves (p : Pattern) (f : List Char → Ends) : Prop :=
  ∀ s r, r ∈ f s ↔ ∃ t, s = t ++ r ∧ Matches p t

theorem rounds_iff {p : Pattern} {f : List Char → Ends} (hf : Leaves p f) (n : Nat) :
    ∀ (S : Ends) (r : List Char),
      r ∈ rounds f n S ↔ ∃ s ∈ S, ∃ t, s = t ++ r ∧ Times p n t := by
  induction n with
  | zero =>
    intro S r
    constructor
    · exact fun h => ⟨r, h, [], rfl, .none⟩
    · rintro ⟨s, hs, t, rfl, ht⟩; cases ht; exact hs
  | succ n ih =>
    intro S r
    simp only [rounds, ih, List.mem_eraseDups, List.mem_flatMap]
    constructor
    · rintro ⟨s', ⟨s, hs, h⟩, t, rfl, ht⟩
      obtain ⟨t', rfl, ht'⟩ := (hf _ _).mp h
      exact ⟨_, hs, t' ++ t, (List.append_assoc ..).symm, .more ht' ht⟩
    · rintro ⟨s, hs, t, rfl, ht⟩
      cases ht with
      | @more _ _ a b ha hb =>
        exact ⟨b ++ r, ⟨_, hs, (hf _ _).mpr ⟨a, List.append_assoc .., ha⟩⟩, b, rfl, hb⟩

theorem upTo_iff {f : List Char → Ends} (n : Nat) :
    ∀ (S : Ends) (r : List Char), r ∈ upTo f n S ↔ ∃ k, k ≤ n ∧ r ∈ rounds f k S := by
  induction n with
  | zero =>
    intro S r
    constructor
    · exact fun h => ⟨0, Nat.le_refl _, h⟩
    · rintro ⟨k, hk, h⟩; obtain rfl := Nat.le_zero.mp hk; exact h
  | succ n ih =>
    intro S r
    simp only [upTo, List.mem_append, ih]
    constructor
    · rintro (h | ⟨k, hk, h⟩)
      · exact ⟨0, Nat.zero_le _, h⟩
      · exact ⟨k + 1, Nat.succ_le_succ hk, h⟩
    · rintro ⟨k, hk, h⟩
      cases k with
      | zero => exact .inl h
      | succ k => exact .inr ⟨k, Nat.le_of_succ_le_succ hk, h⟩

theorem Times.append {p : Pattern} {n m : Nat} {s r : List Char} (hs : Times p n s)
    (hr : Times p m r) : Times p (n + m) (s ++ r) := by
  induction n generalizing s with
  | zero => cases hs; simpa using hr
  | succ n ih =>
    cases hs with
    | more ha hb =>
      rw [List.append_assoc, Nat.succ_add]
      exact .more ha (ih hb)

theorem Times.split {p : Pattern} {n m : Nat} {s : List Char} (h : Times p (n + m) s) :
    ∃ a b, s = a ++ b ∧ Times p n a ∧ Times p m b := by
  induction n generalizing s with
  | zero => exact ⟨[], s, rfl, .none, by simpa using h⟩
  | succ n ih =>
    rw [Nat.succ_add] at h
    cases h with
    | more ha hb =>
      obtain ⟨a, b, rfl, h1, h2⟩ := ih hb
      exact ⟨_, b, (List.append_assoc ..).symm, .more ha h1, h2⟩

/-- No more rounds are needed than the least and one for each character. -/
theorem Times.few {p : Pattern} {n : Nat} : ∀ {s : List Char} {lo : Nat}, Times p n s → lo ≤ n →
    ∃ k, lo ≤ k ∧ k ≤ n ∧ k ≤ lo + s.length ∧ Times p k s := by
  induction n with
  | zero => intro s lo h hl; exact ⟨0, hl, Nat.le_refl _, Nat.zero_le _, h⟩
  | succ n ih =>
    intro s lo h hl
    cases h with
    | @more _ _ a b ha hb =>
      cases lo with
      | zero =>
        obtain ⟨k, _, h2, h3, h4⟩ := ih hb (Nat.zero_le n)
        cases a with
        | nil => exact ⟨k, Nat.zero_le _, Nat.le_succ_of_le h2, h3, h4⟩
        | cons c a =>
          refine ⟨k + 1, Nat.zero_le _, Nat.succ_le_succ h2, ?_, .more ha h4⟩
          simp only [List.length_append, List.length_cons] at *
          omega
      | succ lo =>
        obtain ⟨k, h1, h2, h3, h4⟩ := ih hb (Nat.le_of_succ_le_succ hl)
        refine ⟨k + 1, Nat.succ_le_succ h1, Nat.succ_le_succ h2, ?_, .more ha h4⟩
        simp only [List.length_append] at *
        omega

theorem repeat_iff {p : Pattern} {f : List Char → Ends} (hf : Leaves p f) {lo : Int}
    {hi : Option Int} {s r : List Char}
    (hh : ∀ h, hi = some h → lo ≤ h ∧ 0 ≤ h) :
    r ∈ upTo f (extra lo.toNat hi s.length) (rounds f lo.toNat [s])
      ↔ ∃ t, s = t ++ r ∧ Matches (.PatternRepeat p lo hi) t := by
  rw [upTo_iff]
  constructor
  · rintro ⟨k, hk, h⟩
    obtain ⟨m, hm, b, rfl, hb⟩ := (rounds_iff hf _ _ _).mp h
    obtain ⟨s', hs', a, rfl, ha⟩ := (rounds_iff hf _ _ _).mp hm
    obtain rfl := List.mem_singleton.mp hs'
    refine ⟨a ++ b, (List.append_assoc ..).symm, .times (ha.append hb) (by omega) fun h e => ?_⟩
    subst e
    have := hh h rfl
    simp only [extra] at hk
    omega
  · rintro ⟨t, rfl, ht⟩
    cases ht with
    | @times _ _ _ n _ hn hlo hhi =>
      obtain ⟨k, h1, h2, h3, h4⟩ := hn.few (lo := lo.toNat) (by omega)
      obtain ⟨e, rfl⟩ := Nat.exists_eq_add_of_le h1
      obtain ⟨a, b, rfl, ha, hb⟩ := h4.split
      refine ⟨e, ?_, (rounds_iff hf _ _ _).mpr ⟨b ++ r, (rounds_iff hf _ _ _).mpr
        ⟨_, List.mem_singleton.mpr rfl, a, List.append_assoc .., ha⟩, b, rfl, hb⟩⟩
      simp only [List.length_append] at *
      cases hi with
      | none => simp only [extra]; omega
      | some h =>
        have := hhi h rfl
        have := hh h rfl
        simp only [extra]
        omega

mutual
theorem rests_iff : ∀ (p : Pattern), Leaves p (rests p)
  | .PatternText t, s, r => by
    rw [rests, after_iff]
    constructor
    · exact fun h => ⟨_, h, .text⟩
    · rintro ⟨_, h, ht⟩; cases ht; exact h
  | .PatternCharacters ks o, s, r => by
    rw [rests]
    constructor
    · intro h
      cases s with
      | nil => cases h
      | cons c s =>
        by_cases hc : oneOf ks o c = true
        · simp only [one, hc, ite_true, List.mem_singleton] at h
          subst h
          exact ⟨[c], rfl, .character (oneOf_iff.mp hc)⟩
        · simp [one, hc] at h
    · rintro ⟨_, rfl, ht⟩
      cases ht with
      | character hc => simp [one, oneOf_iff.mpr hc]
  | .PatternRepeat p lo hi, s, r => by
    rw [rests]
    by_cases hh : ∀ h, hi = some h → lo ≤ h ∧ 0 ≤ h
    · simp only [possible_iff.mpr hh, ↓reduceIte]
      exact repeat_iff (rests_iff p) hh
    · rw [Bool.eq_false_iff.mpr fun e => hh (possible_iff.mp e)]
      constructor
      · exact fun h => by simp at h
      · rintro ⟨t, _, ht⟩
        cases ht with
        | times _ hlo hhi =>
          exact absurd (fun h e => ⟨Int.le_trans hlo (hhi h e), by have := hhi h e; omega⟩) hh
  | .PatternSequence ps, s, r => by
    rw [rests, restsAll_iff ps s r]
    constructor
    · rintro ⟨t, h, ht⟩; exact ⟨t, h, .sequence ht⟩
    · rintro ⟨t, h, ht⟩; cases ht with | sequence ht => exact ⟨t, h, ht⟩
  | .PatternChoice cs, s, r => by
    rw [rests, restsOne_iff cs s r]
    constructor
    · rintro ⟨t, h, ht⟩; exact ⟨t, h, .choice ht⟩
    · rintro ⟨t, h, ht⟩; cases ht with | choice ht => exact ⟨t, h, ht⟩
theorem restsAll_iff : ∀ (ps : PatternList) (s r : List Char),
    r ∈ restsAll ps s ↔ ∃ t, s = t ++ r ∧ MatchesAll ps t
  | .nil, s, r => by
    rw [restsAll]
    constructor
    · intro h; exact ⟨[], (List.mem_singleton.mp h).symm, .nil⟩
    · rintro ⟨_, h, ht⟩; cases ht; exact List.mem_singleton.mpr h.symm
  | .cons p ps, s, r => by
    rw [restsAll, List.mem_eraseDups, List.mem_flatMap]
    constructor
    · rintro ⟨m, hm, h⟩
      obtain ⟨a, rfl, ha⟩ := (rests_iff p _ _).mp hm
      obtain ⟨b, rfl, hb⟩ := (restsAll_iff ps _ _).mp h
      exact ⟨a ++ b, (List.append_assoc ..).symm, .cons ha hb⟩
    · rintro ⟨_, rfl, ht⟩
      cases ht with
      | @cons _ _ a b ha hb =>
        exact ⟨b ++ r, (rests_iff p _ _).mpr ⟨a, List.append_assoc .., ha⟩,
          (restsAll_iff ps _ _).mpr ⟨b, rfl, hb⟩⟩
theorem restsOne_iff : ∀ (ps : PatternList) (s r : List Char),
    r ∈ restsOne ps s ↔ ∃ t, s = t ++ r ∧ MatchesOne ps t
  | .nil, s, r => by
    rw [restsOne]
    exact ⟨fun h => (by cases h), fun ⟨_, _, ht⟩ => (by cases ht)⟩
  | .cons p ps, s, r => by
    rw [restsOne, List.mem_append, rests_iff p s r, restsOne_iff ps s r]
    constructor
    · rintro (⟨t, h, ht⟩ | ⟨t, h, ht⟩)
      · exact ⟨t, h, .head ht⟩
      · exact ⟨t, h, .tail ht⟩
    · rintro ⟨t, h, ht⟩
      cases ht with
      | head ht => exact .inl ⟨t, h, ht⟩
      | tail ht => exact .inr ⟨t, h, ht⟩
end

theorem isOne_iff {p : Pattern} {s : List Char} : isOne p s = true ↔ Matches p s := by
  rw [isOne, List.contains_iff_mem, rests_iff p]
  constructor
  · rintro ⟨t, h, ht⟩; rw [List.append_nil] at h; exact h ▸ ht
  · exact fun h => ⟨s, (List.append_nil s).symm, h⟩

instance (p : Pattern) (s : List Char) : Decidable (Matches p s) :=
  decidable_of_iff _ isOne_iff

end Qed.FormatGate
