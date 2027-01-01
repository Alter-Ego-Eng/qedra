/-
The texts a pattern matches (`Matches`), and their lengths: at least
`shortest`, at most `longest` (`matches_lengths`). So when R.Format refuses a
text for its lengths, no text of the format fits them: the rule gives no
false alarm. (It may accept one that none fits: a pattern whose lengths have
gaps.)
-/
import Qed.Gate.Formats

namespace Qed.FormatGate
open Qed Qed.IR
open Qed.Types (PatternList CharacterKind)
open Qed.Expressions (textT)

/-- A character is of a kind. -/
def OfKind (c : Char) : CharacterKind → Prop
  | .Digit => c.isDigit = true
  | .Letter => c.isAlpha = true
  | .Uppercase => c.isUpper = true
  | .Lowercase => c.isLower = true
  | .Any => c ≠ '\n'

mutual
/-- The pattern matches the characters, all of them. -/
inductive Matches : Pattern → List Char → Prop
  | text {t : String} : Matches (.PatternText t) t.toList
  | character {ks : Array CharacterKind} {o : Option String} {c : Char} :
      ((∃ k ∈ ks, OfKind c k) ∨ ∃ s, o = some s ∧ c ∈ s.toList) → Matches (.PatternCharacters ks o) [c]
  | times {p : Pattern} {lo : Int} {hi : Option Int} {n : Nat} {s : List Char} :
      Times p n s → lo ≤ n → (∀ h, hi = some h → (n : Int) ≤ h) → Matches (.PatternRepeat p lo hi) s
  | sequence {ps : PatternList} {s : List Char} : MatchesAll ps s → Matches (.PatternSequence ps) s
  | choice {cs : PatternList} {s : List Char} : MatchesOne cs s → Matches (.PatternChoice cs) s
/-- So many times the pattern, one after the other. -/
inductive Times : Pattern → Nat → List Char → Prop
  | none {p : Pattern} : Times p 0 []
  | more {p : Pattern} {n : Nat} {s r : List Char} : Matches p s → Times p n r → Times p (n + 1) (s ++ r)
/-- The parts, one after the other. -/
inductive MatchesAll : PatternList → List Char → Prop
  | nil : MatchesAll .nil []
  | cons {p : Pattern} {ps : PatternList} {s r : List Char} :
      Matches p s → MatchesAll ps r → MatchesAll (.cons p ps) (s ++ r)
/-- One of the alternatives. -/
inductive MatchesOne : PatternList → List Char → Prop
  | head {p : Pattern} {ps : PatternList} {s : List Char} : Matches p s → MatchesOne (.cons p ps) s
  | tail {p : Pattern} {ps : PatternList} {s : List Char} : MatchesOne ps s → MatchesOne (.cons p ps) s
end

/-- Between the shortest and the longest. -/
def Between (lo : Int) (hi : Option Int) (n : Int) : Prop := lo ≤ n ∧ ∀ h, hi = some h → n ≤ h

theorem times_length {lo : Int} {hi : Option Int} {k n : Int} {j : Nat}
    (hk : Between (j * lo) (hi.map (j * ·)) k) (hn : Between lo hi n) :
    Between ((j + 1 : Nat) * lo) (hi.map (((j + 1 : Nat) : Int) * ·)) (n + k) := by
  obtain ⟨k1, k2⟩ := hk
  obtain ⟨n1, n2⟩ := hn
  constructor
  · have : ((j + 1 : Nat) : Int) * lo = j * lo + lo := by rw [Int.natCast_add, Int.add_mul]; simp
    omega
  · intro h hh
    cases hi with
    | none => cases hh
    | some u =>
      simp only [Option.map_some, Option.some.injEq] at hh k2 n2
      have h1 := k2 _ rfl
      have h2 := n2 _ rfl
      have : ((j + 1 : Nat) : Int) * u = j * u + u := by rw [Int.natCast_add, Int.add_mul]; simp
      omega

mutual
theorem shortest_nonneg : ∀ p : Pattern, 0 ≤ shortest p
  | .PatternText t => by unfold shortest; omega
  | .PatternCharacters _ _ => by unfold shortest; omega
  | .PatternRepeat p lo _ => by
    unfold shortest; exact Int.mul_nonneg (Int.le_max_right _ _) (shortest_nonneg p)
  | .PatternSequence ps => by unfold shortest; exact shortestSum_nonneg ps
  | .PatternChoice cs => by unfold shortest; exact shortestMin_nonneg cs
theorem shortestSum_nonneg : ∀ ps : PatternList, 0 ≤ shortestSum ps
  | .nil => by unfold shortestSum; omega
  | .cons h t => by
    unfold shortestSum; have := shortest_nonneg h; have := shortestSum_nonneg t; omega
theorem shortestMin_nonneg : ∀ ps : PatternList, 0 ≤ shortestMin ps
  | .nil => by unfold shortestMin; omega
  | .cons h .nil => by unfold shortestMin; exact shortest_nonneg h
  | .cons h (.cons x t) => by
    unfold shortestMin; have := shortest_nonneg h; have := shortestMin_nonneg (.cons x t); omega
end

/-- The longest repetition: nothing repeated, or the most times the longest. -/
theorem longest_repeat {p : Pattern} {lo : Int} {hi : Option Int} {u : Int}
    (h : longest (.PatternRepeat p lo hi) = some u) :
    (longest p = some 0 ∧ u = 0) ∨ ∃ a b, hi = some a ∧ longest p = some b ∧ u = max a 0 * b := by
  unfold longest at h
  cases hp : longest p with
  | none => rw [hp] at h; cases hi <;> cases h
  | some b =>
    rw [hp] at h
    split at h
    next => simp only [Option.some.injEq] at h; exact .inl ⟨by simp_all, h.symm⟩
    next => simp only [Option.some.injEq] at h; exact .inr ⟨_, _, rfl, by simp_all, h.symm⟩
    next => cases h

mutual
theorem longest_nonneg : ∀ (p : Pattern) (l : Int), longest p = some l → 0 ≤ l
  | .PatternText t, l, h => by simp only [longest, Option.some.injEq] at h; omega
  | .PatternCharacters _ _, l, h => by simp only [longest, Option.some.injEq] at h; omega
  | .PatternRepeat p _ hi, l, h => by
    rcases longest_repeat h with ⟨_, h⟩ | ⟨a, b, _, hb, h⟩
    · omega
    · rw [h]; exact Int.mul_nonneg (Int.le_max_right _ _) (longest_nonneg p b hb)
  | .PatternSequence ps, l, h => by unfold longest at h; exact longestSum_nonneg ps l h
  | .PatternChoice cs, l, h => by unfold longest at h; exact longestMax_nonneg cs l h
theorem longestSum_nonneg : ∀ (ps : PatternList) (l : Int), longestSum ps = some l → 0 ≤ l
  | .nil, l, h => by simp only [longestSum, Option.some.injEq] at h; omega
  | .cons x t, l, h => by
    unfold longestSum at h
    split at h
    next a b ha hb =>
      have := longest_nonneg x a ha
      have := longestSum_nonneg t b hb
      simp only [Option.some.injEq] at h; omega
    next => cases h
theorem longestMax_nonneg : ∀ (ps : PatternList) (l : Int), longestMax ps = some l → 0 ≤ l
  | .nil, l, h => by simp only [longestMax, Option.some.injEq] at h; omega
  | .cons x t, l, h => by
    unfold longestMax at h
    split at h
    next a b ha hb =>
      have := longest_nonneg x a ha
      simp only [Option.some.injEq] at h; omega
    next => cases h
end

/-- The lengths of the texts a pattern matches lie between its shortest and
its longest. -/
theorem matches_lengths {p : Pattern} {s : List Char} (h : Matches p s) :
    Between (shortest p) (longest p) s.length := by
  induction h using Matches.rec
    (motive_2 := fun p n s _ => Between (n * shortest p) ((longest p).map ((n : Int) * ·)) s.length)
    (motive_3 := fun ps s _ => Between (shortestSum ps) (longestSum ps) s.length)
    (motive_4 := fun cs s _ => Between (shortestMin cs) (longestMax cs) s.length) with
  | text =>
    refine ⟨by simp [shortest, String.length_toList], fun h hh => ?_⟩
    simp only [longest, Option.some.injEq] at hh
    subst hh; simp [String.length_toList]
  | character _ =>
    refine ⟨by simp [shortest], fun h hh => ?_⟩
    simp only [longest, Option.some.injEq] at hh
    subst hh; simp
  | @times p lo hi n s _ hlo hhi ih =>
    obtain ⟨h1, h2⟩ := ih
    have h0 := shortest_nonneg p
    refine ⟨?_, fun u hu => ?_⟩
    · unfold shortest
      have : max lo 0 * shortest p ≤ n * shortest p :=
        Int.mul_le_mul_of_nonneg_right (by omega) h0
      omega
    · rcases longest_repeat hu with ⟨hz, rfl⟩ | ⟨a, b, ha, hb, rfl⟩
      · have := h2 _ (by rw [hz]; rfl)
        simpa using this
      · have h3 : (s.length : Int) ≤ n * b := h2 _ (by rw [hb]; rfl)
        have h4 := hhi a ha
        have : (n : Int) * b ≤ max a 0 * b :=
          Int.mul_le_mul_of_nonneg_right (by omega) (longest_nonneg p b hb)
        omega
  | sequence _ ih => simpa only [shortest, longest] using ih
  | choice _ ih => simpa only [shortest, longest] using ih
  | none => exact ⟨by simp, fun h hh => by simp only [Option.map_eq_some_iff] at hh; obtain ⟨_, _, rfl⟩ := hh; simp⟩
  | more _ _ ih1 ih2 =>
    rw [List.length_append, Int.natCast_add]
    exact times_length ih2 ih1
  | nil => exact ⟨by simp [shortestSum], fun h hh => by simp only [longestSum, Option.some.injEq] at hh; subst hh; simp⟩
  | cons _ _ ih1 ih2 =>
    rw [List.length_append, Int.natCast_add]
    obtain ⟨a1, a2⟩ := ih1
    obtain ⟨b1, b2⟩ := ih2
    refine ⟨by unfold shortestSum; omega, fun h hh => ?_⟩
    unfold longestSum at hh
    split at hh
    next a b ha hb => simp only [Option.some.injEq] at hh; subst hh; have := a2 a ha; have := b2 b hb; omega
    next => cases hh
  | @head p ps s _ ih =>
    obtain ⟨a1, a2⟩ := ih
    refine ⟨?_, fun h hh => ?_⟩
    · cases ps with
      | nil => unfold shortestMin; exact a1
      | cons _ _ => unfold shortestMin; omega
    · unfold longestMax at hh
      split at hh
      next a b ha hb => simp only [Option.some.injEq] at hh; subst hh; have := a2 a ha; omega
      next => cases hh
  | @tail p ps s ht ih =>
    obtain ⟨a1, a2⟩ := ih
    refine ⟨?_, fun h hh => ?_⟩
    · cases ps with
      | nil => cases ht
      | cons _ _ => unfold shortestMin; omega
    · unfold longestMax at hh
      split at hh
      next a b ha hb => simp only [Option.some.injEq] at hh; subst hh; have := a2 b hb; omega
      next => cases hh

/-- Some text of the site can be written: it is a text, of a format of the
model with a pattern, which matches a text of a length the site allows. -/
def Writable (m : Model) (s : TextSite) : Prop :=
  ∀ id, s.format = some id → s.type = textT ∧ ∃ f, findFormat m id = some f ∧
    ∃ p, f.pattern = some p ∧ ∃ t, Matches p t ∧ (∀ n, s.most = some n → (t.length : Int) ≤ n)
      ∧ ∀ k, s.least = some k → k ≤ t.length

/-- R.Format refuses only what no text can be. -/
theorem writtenCheck_true {m : Model} {s : TextSite} {d : Diagnostic}
    (h : writtenCheck m s = some d) : ¬ Writable m s := by
  intro hw
  unfold writtenCheck at h
  cases hf : s.format with
  | none => rw [hf] at h; cases h
  | some id =>
    obtain ⟨ht, f, hff, p, hp, t, hm, hmost, hleast⟩ := hw id hf
    obtain ⟨h1, h2⟩ := matches_lengths hm
    rw [hf] at h
    simp only [ht, ne_eq, not_true_eq_false, ↓reduceIte, hff, hp] at h
    cases hmo : s.most <;> cases hle : s.least <;> cases hlo : longest p <;>
      simp only [hmo, hle, hlo] at h <;> (repeat' split at h) <;> try (cases h; done)
    all_goals
      try simp only [hmo, Option.some.injEq, forall_eq'] at hmost
      try simp only [hle, Option.some.injEq, forall_eq'] at hleast
      try simp only [hlo, Option.some.injEq, forall_eq'] at h2
      omega

end Qed.FormatGate
