/-
The target gate: properties every target model (`model/targets/*.tuml`) must
have. Target models state the conventions a cartridge follows: the type that
stores an integer, the words a language reserves, and the results of an event.
Checking them here proves these conventions once for every model, instead of
trusting tables hard-coded in each cartridge.

Each rule has a specification (a Prop), a checker that reports every
violation, and a soundness theorem; `target_gate_sound` ties them together.
`choose_sound` and `choose_total` state what a cartridge relies on: the type it
picks for a range holds every value of that range, and there always is one
for a range within 32 bits.
-/
import QedSelf.Target
import Qed.Report
import Qed.Model

namespace Qed.TargetGate
open Qed.Diagnostics (TargetRule)
open Qed Qed.Target
open Qed.IR (Diagnostic)

def int32Min : Int := -2147483648
def int32Max : Int := 2147483647

def types (t : Target) : List StorageType := t.types.toList
def reserved (t : Target) : List String := t.reserved.toList
def statuses (t : Target) : List Status := t.statuses.toList

/-- Elements are named after the target: `C.uint8_t`, `C.OUT_OF_RANGE`. -/
def at_ (t : Target) (name : String) : String := s!"{t.name}.{name}"

/-! ## T.TypeRange: a type's range is exactly what its bits hold -/

/-- The range `bits` hold, signed (two's complement) or unsigned. -/
def bitsMin (signed : Bool) (bits : Nat) : Int := if signed then -(2 ^ (bits - 1)) else 0
def bitsMax (signed : Bool) (bits : Nat) : Int :=
  if signed then 2 ^ (bits - 1) - 1 else 2 ^ bits - 1

def TypeOk (ty : StorageType) : Prop :=
  1 ≤ ty.bits ∧ ty.min = bitsMin ty.signed ty.bits.toNat ∧ ty.max = bitsMax ty.signed ty.bits.toNat

instance (ty : StorageType) : Decidable (TypeOk ty) := by unfold TypeOk; infer_instance

/-- The rule "a type holds what its bits hold" of `model/self/target.tuml`
(`2 to the power of …`, step 28c) states the range the bits hold. -/
theorem typeOk_of_rule {ty : StorageType} (h : StorageType.aTypeHoldsWhatItsBitsHold ty) :
    TypeOk ty := by
  obtain ⟨⟨h1, hmin⟩, hmax⟩ := h
  have hk : (ty.bits - 1).toNat = ty.bits.toNat - 1 := by omega
  refine ⟨h1, ?_, ?_⟩
  · rw [hmin, hk]; unfold bitsMin; cases ty.signed <;> rfl
  · rw [hmax, hk]; unfold bitsMax; cases ty.signed <;> rfl

def typeOk (t : Target) (ty : StorageType) : Option Diagnostic :=
  require (TypeOk ty)
    (err (at_ t ty.name) TargetRule.TTypeRange
      s!"{ty.name} is stated to hold {ty.min} to {ty.max}, which is not what \
        {if ty.signed then "signed" else "unsigned"} {ty.bits} bits hold \
        ({bitsMin ty.signed ty.bits.toNat} to {bitsMax ty.signed ty.bits.toNat})"
      "state the range the type's bits hold")

/-- The rule decides; the types it rejects are what the diagnostics name. -/
def typeRangeReport (t : Target) : List Diagnostic :=
  if ∀ ty ∈ types t, StorageType.aTypeHoldsWhatItsBitsHold ty then [] else report (types t) (typeOk t)

/-! ## T.Covers: every 32-bit range has a type (first-type storage) -/

def Covers (ty : StorageType) : Prop := ty.min ≤ int32Min ∧ int32Max ≤ ty.max

instance (ty : StorageType) : Decidable (Covers ty) := by
  unfold Covers; infer_instance

def CoversOk (t : Target) : Prop := t.storage = .FirstType → ∃ ty ∈ types t, Covers ty

instance (t : Target) : Decidable (CoversOk t) := by unfold CoversOk; infer_instance

/-- The rule "a type holds every integer the gate accepts" of
`model/self/target.tuml` decides it (step 28c). -/
theorem covers_iff (t : Target) : Target.aTypeHoldsEveryIntegerTheGateAccepts t ↔ CoversOk t := by
  unfold Target.aTypeHoldsEveryIntegerTheGateAccepts CoversOk Covers types int32Min int32Max
  constructor
  · rintro (h | ⟨ty, hty, h1, h2⟩) hf
    · exact absurd hf h
    · exact ⟨ty, hty, h1, h2⟩
  · intro h
    by_cases hf : t.storage = .FirstType
    · obtain ⟨ty, hty, h1, h2⟩ := h hf
      exact .inr ⟨ty, hty, h1, h2⟩
    · exact .inl hf

def coversOk (t : Target) : Option Diagnostic :=
  require (Target.aTypeHoldsEveryIntegerTheGateAccepts t)
    (err t.name TargetRule.TCovers
      "no type holds every 32-bit integer, so some ranges the gate accepts have no type"
      "add a type that holds -2147483648 to 2147483647, last")

/-! ## T.Exact: registers of their own width need no type list -/

def ExactOk (t : Target) : Prop := t.storage ≠ .FirstType → types t = []

instance (t : Target) : Decidable (ExactOk t) := by unfold ExactOk; infer_instance

/-- An array of no elements, as generated rules count (`the number of the
types is equal to 0`). -/
theorem noneListed {α : Type} (xs : Array α) : ((xs.size : Int) = 0) ↔ xs.toList = [] := by
  rw [← Array.length_toList]
  constructor
  · intro h; exact List.eq_nil_of_length_eq_zero (by omega)
  · intro h; simp [h]

/-- The rule "registers of their own width list no types" decides it. -/
theorem exact_iff (t : Target) : Target.registersOfTheirOwnWidthListNoTypes t ↔ ExactOk t := by
  unfold Target.registersOfTheirOwnWidthListNoTypes ExactOk types
  rw [noneListed]
  constructor
  · rintro (h | h) hf
    · exact absurd h hf
    · exact h
  · intro h
    by_cases hf : t.storage = .FirstType
    · exact .inl hf
    · exact .inr (h hf)

def exactOk (t : Target) : Option Diagnostic :=
  require (Target.registersOfTheirOwnWidthListNoTypes t)
    (err t.name TargetRule.TExact
      "integers are not stored in the first type that holds them, yet types are listed"
      "remove the types, or store integers in the first type that holds them")

/-! ## T.Unique: names are not declared twice

Types are names of the language, so they may also be reserved words (`u8` in
WIT). Statuses become identifiers of generated code, so they share one
namespace with the reserved words. -/

def once (xs : List String) (x : String) : Prop := (xs.filter (· == x)).length = 1

instance (xs : List String) (x : String) : Decidable (once xs x) := by
  unfold once; infer_instance

def typeNames (t : Target) : List String := (types t).map (·.name)

/-- The words generated names must be told apart from: statuses and reserved words. -/
def words (t : Target) : List String := (statuses t).map (·.name) ++ reserved t

def uniqueTypeOk (t : Target) (n : String) : Option Diagnostic :=
  require (once (typeNames t) n)
    (err (at_ t n) TargetRule.TUnique s!"the type {n} is listed more than once"
      "list each type once")

/-- No duplicates: each member is there once. -/
theorem once_of_pairwise {xs : List String} (h : xs.Pairwise (· ≠ ·)) {n : String}
    (hn : n ∈ xs) : once xs n := by
  unfold once
  rw [← List.count_eq_length_filter, List.Nodup.count h]
  simp [hn]

/-- The rule "types are listed once" decides; the names it finds twice are
what the diagnostics name. -/
theorem types_once {t : Target} (h : Target.typesAreListedOnce t) :
    ∀ n ∈ typeNames t, once (typeNames t) n := by
  intro n hn
  apply once_of_pairwise _ hn
  unfold typeNames types
  exact List.pairwise_map.mpr h

def uniqueTypes (t : Target) : List Diagnostic :=
  if Target.typesAreListedOnce t then [] else report (typeNames t).eraseDups (uniqueTypeOk t)

/-- The rule "statuses and reserved words are declared once" (`… are
distinct`) decides; the words found twice are what the diagnostics name. -/
theorem words_once {t : Target} (h : Target.statusesAndReservedWordsAreDeclaredOnce t) :
    ∀ n ∈ words t, once (words t) n :=
  fun _ hn => once_of_pairwise h hn

def uniqueWordOk (t : Target) (n : String) : Option Diagnostic :=
  require (once (words t) n)
    (err (at_ t n) TargetRule.TUnique s!"{n} is declared more than once as a status or reserved word"
      "statuses and reserved words share one namespace: keep one declaration")

def uniqueWords (t : Target) : List Diagnostic :=
  if Target.statusesAndReservedWordsAreDeclaredOnce t then []
  else report (words t).eraseDups (uniqueWordOk t)

/-! ## T.Escape: a reserved word used as a name is escaped, and stays unique

An escape has a non-empty prefix (`r#type`), suffix (`int_`), or both
(`«class»` in Lean). -/

def escape (t : Target) (w : String) : String :=
  t.escapePrefix.getD "" ++ w ++ t.escapeSuffix.getD ""

def EscapeOk (t : Target) : Prop :=
  reserved t ≠ [] →
    (t.escapePrefix.getD "" ≠ "" ∨ t.escapeSuffix.getD "" ≠ "")
    ∧ ∀ w ∈ reserved t, escape t w ∉ reserved t

instance (t : Target) : Decidable (EscapeOk t) := by unfold EscapeOk; infer_instance

theorem nonEmpty (s : String) : ((s.length : Int) > 0) ↔ s ≠ "" := by
  constructor
  · intro h he; subst he; simp at h
  · intro h
    have : s.length ≠ 0 := fun hz => h (String.length_eq_zero_iff.mp hz)
    omega

/-- The rule "reserved words are escaped" of `model/self/target.tuml`
decides it (step 28c). -/
theorem escape_iff (t : Target) : Target.reservedWordsAreEscaped t ↔ EscapeOk t := by
  unfold Target.reservedWordsAreEscaped EscapeOk reserved escape
  rw [noneListed, nonEmpty, nonEmpty]
  constructor
  · rintro (h | ⟨hp, hw⟩) hne
    · exact absurd h hne
    · exact ⟨hp, fun w hw' he => hw w hw' _ he rfl⟩
  · intro h
    by_cases hz : t.reserved.toList = []
    · exact .inl hz
    · obtain ⟨hp, hw⟩ := h hz
      exact .inr ⟨hp, fun w hw' o ho he => hw w hw' (he ▸ ho)⟩

def escapeOk (t : Target) : Option Diagnostic :=
  require (Target.reservedWordsAreEscaped t)
    (err t.name TargetRule.TEscape
      "a reserved word must be escaped with a non-empty prefix or suffix, \
        and an escaped word must not be reserved itself"
      "write the reserved words \"written with the prefix ...\" or \"... the suffix ...\"")

/-! ## T.Outcomes: every result a cartridge reports has a status, once -/

def required : List Outcome := [.OutOfRange, .NotAllowed, .Refused, .RuleBroken]

def meanings (t : Target) : List Outcome := (statuses t).map (·.meaning)

def OutcomeOk (t : Target) (o : Outcome) : Prop :=
  (meanings t ≠ [] → (∃ r ∈ required, r = o) → ∃ m ∈ meanings t, m = o)
  ∧ ((meanings t).filter (· == o)).length ≤ 1

instance (t : Target) (o : Outcome) : Decidable (OutcomeOk t o) := by
  unfold OutcomeOk; infer_instance

/-- Every outcome, as `model/self/target.tuml` lists them (generated). -/
def allOutcomes : List Outcome := Outcome.all

/-- An outcome as the target model writes it. -/
def outcomeWords : Outcome → String
  | .Ok => "ok"
  | .InvalidArgument => "invalid argument"
  | .OutOfRange => "out of range"
  | .NotAllowed => "not allowed"
  | .Refused => "refused"
  | .RuleBroken => "rule broken"

instance : LawfulBEq Outcome where
  eq_of_beq {a b} h := by
    cases a <;> cases b <;> first | rfl | exact absurd h (by decide)
  rfl {a} := by cases a <;> decide

/-- The rules "statuses cover what a cartridge reports" and "an outcome has
one status" decide every outcome at once. -/
theorem outcomes_of_rules {t : Target} (hc : Target.statusesCoverWhatACartridgeReports t)
    (h1 : Target.anOutcomeHasOneStatus t) : ∀ o ∈ allOutcomes, OutcomeOk t o := by
  intro o _
  have hnd : (meanings t).Nodup := by
    unfold meanings statuses
    exact List.pairwise_map.mpr h1
  refine ⟨?_, ?_⟩
  · intro hne hr
    unfold Target.statusesCoverWhatACartridgeReports at hc
    rcases hc with h0 | ⟨⟨⟨⟨s1, m1, e1⟩, ⟨s2, m2, e2⟩⟩, ⟨s3, m3, e3⟩⟩, ⟨s4, m4, e4⟩⟩
    · exact absurd ((noneListed _).mp h0) (by simpa [meanings, statuses] using hne)
    · obtain ⟨r, hr, rfl⟩ := hr
      simp only [required, List.mem_cons, List.not_mem_nil, or_false] at hr
      unfold meanings statuses
      rcases hr with rfl | rfl | rfl | rfl
      · exact ⟨_, List.mem_map.mpr ⟨s1, m1, rfl⟩, e1⟩
      · exact ⟨_, List.mem_map.mpr ⟨s2, m2, rfl⟩, e2⟩
      · exact ⟨_, List.mem_map.mpr ⟨s3, m3, rfl⟩, e3⟩
      · exact ⟨_, List.mem_map.mpr ⟨s4, m4, rfl⟩, e4⟩
  · have := List.Nodup.count (a := o) hnd
    rw [List.count_eq_length_filter] at this
    rw [this]; split <;> omega

def outcomeOk (t : Target) (o : Outcome) : Option Diagnostic :=
  require (OutcomeOk t o)
    (err t.name TargetRule.TOutcomes
      s!"the outcome \"{outcomeWords o}\" needs exactly one status (a target with statuses \
        has out of range, not allowed, refused and rule broken; the others are optional)"
      "list one status per outcome")

def outcomes (t : Target) : List Diagnostic :=
  if Target.statusesCoverWhatACartridgeReports t ∧ Target.anOutcomeHasOneStatus t then []
  else report allOutcomes (outcomeOk t)

/-! ## T.Refuses: what fixed-width storage cannot hold is refused, once

Every fixed-width target refuses integers without a range and ranges wider
than 32 bits:
together with `choose_total`, every integer a cartridge stores has a type.
No construct is refused twice (one reason each). -/

/-- Fixed-size targets lower values into bounded procedures, which have no
calls: an operation that calls itself is refused too (step 35b). -/
def mustRefuse : List Construct := [.UnrangedInteger, .WideRange, .Recursion]

def allConstructs : List Construct :=
  [.UnrangedInteger, .WideRange, .MissingInitialValue, .Decimal, .Text, .Identifier,
   .Reference, .OptionalValue, .SeveralValues, .UnboundedList, .Association, .Hierarchy,
   .Bridge, .Recursion, .Rounds, .Time, .ContainedObject]

def refused (t : Target) : List Construct := t.refuses.toList.map (·.construct)

def RefusesOk (t : Target) (c : Construct) : Prop :=
  (t.storage ≠ .Unbounded → (∃ m ∈ mustRefuse, m = c) → ∃ r ∈ refused t, r = c)
  ∧ ((refused t).filter (· == c)).length ≤ 1

instance (t : Target) (c : Construct) : Decidable (RefusesOk t c) := by
  unfold RefusesOk; infer_instance

/-- A construct as target models write it. -/
def constructWords : Construct → String
  | .UnrangedInteger => "an integer without a range"
  | .WideRange => "a range wider than 32 bits"
  | .MissingInitialValue => "a value without an initial value"
  | .Decimal => "a decimal"
  | .Text => "text"
  | .Identifier => "an identifier"
  | .Reference => "a reference to an object"
  | .OptionalValue => "an optional value"
  | .SeveralValues => "several values"
  | .UnboundedList => "a list without a maximum"
  | .Association => "an association"
  | .Hierarchy => "a class hierarchy"
  | .Bridge => "a call to an operation"
  | .Recursion => "a recursive operation"
  | .Rounds => "a value computed in rounds"
  | .Time => "a moment or a date"
  | .ContainedObject => "a contained object"

def refusesOk (t : Target) (c : Construct) : Option Diagnostic :=
  require (RefusesOk t c)
    (err t.name TargetRule.TRefuses
      s!"\"{constructWords c}\" must be refused exactly once (integers without a range, \
        ranges wider than 32 bits and recursive operations are always refused by fixed-size \
        targets; the others at most once)"
      "state it once under \"Refused:\"")

/-! ## T.Emulation: a rewrite is stated once, and what it needs holds

A target that unrolls lists (step 21d) stores a list of at most N as N
values and a count: it must accept lists with a maximum (not refuse
"several values") and refuse lists without one, which have no N. -/

def allRewrites : List Rewrite := Rewrite.all

def emulated (t : Target) : List Rewrite := t.emulations.toList.map (·.rewrite)

def Needs (t : Target) : Rewrite → Prop
  | .UnrolledLists =>
    (∀ r ∈ refused t, r ≠ .SeveralValues) ∧ ∃ r ∈ refused t, r = .UnboundedList
  -- A loop runs to the list's maximum: lists without one are refused.
  | .QuantifiersAsLoops => ∃ r ∈ refused t, r = .UnboundedList

instance (t : Target) (r : Rewrite) : Decidable (Needs t r) := by
  cases r <;> unfold Needs <;> infer_instance

def EmulationOk (t : Target) (r : Rewrite) : Prop :=
  ((emulated t).filter (· == r)).length ≤ 1 ∧ ((∃ x ∈ emulated t, x = r) → Needs t r)

instance (t : Target) (r : Rewrite) : Decidable (EmulationOk t r) := by
  unfold EmulationOk; infer_instance

def rewriteWords : Rewrite → String
  | .UnrolledLists => "lists unrolled"
  | .QuantifiersAsLoops => "quantifiers as loops"

def emulationOk (t : Target) (r : Rewrite) : Option Diagnostic :=
  require (EmulationOk t r)
    (err t.name TargetRule.TEmulation
      s!"\"{rewriteWords r}\" is stated more than once, or what it needs does not hold \
        (lists unrolled: lists with a maximum are not refused, lists without one are; \
        quantifiers as loops: lists without a maximum are refused)"
      "state the rewrite once under \"Emulated:\"; refuse \"a list without a maximum\" and not \"several values\"")

/-! ## T.Fact: each language fact states one thing, once

Decided by the rules "each fact states one thing" and "each thing is stated
once" of `model/self/target.tuml` (step 28c); `OnceKey` only says which
thing is stated twice.

A fact (step 20b) sets exactly one of typing, absence, unsigned overflow,
signed overflow and errors; no two facts are about the same thing. -/

def facts (t : Target) : List LanguageFact := t.facts.toList

/-- What a fact is about, for each attribute it sets. -/
def keys (f : LanguageFact) : List String :=
  (if f.typing.isSome then ["typing"] else [])
  ++ (if f.absence.isSome then ["absence"] else [])
  ++ (if f.unsignedOverflow.isSome then ["unsigned overflow"] else [])
  ++ (if f.signedOverflow.isSome then ["signed overflow"] else [])
  ++ (if f.errors.isSome then ["errors"] else [])

def allKeys : List String := ["typing", "absence", "unsigned overflow", "signed overflow", "errors"]

def factKeys (t : Target) : List String := (facts t).flatMap keys

/-- Generated from the rule "each fact states one thing". -/
abbrev FactOk := Target.eachFactStatesOneThing

def factOk (t : Target) (f : LanguageFact) : Option Diagnostic :=
  require (FactOk t f)
    (err t.name TargetRule.TFact
      s!"a language fact states {(keys f).length} things ({", ".intercalate (keys f)}): each states one"
      "write one fact per line under \"Language:\"")

def OnceKey (t : Target) (k : String) : Prop := ((factKeys t).filter (· == k)).length ≤ 1

instance (t : Target) (k : String) : Decidable (OnceKey t k) := by unfold OnceKey; infer_instance

def onceKeyOk (t : Target) (k : String) : Option Diagnostic :=
  require (OnceKey t k)
    (err t.name TargetRule.TFact s!"the {k} is stated more than once"
      "keep one fact about it")

/-! ## T.Overflow: overflow cannot happen exactly when integers are unbounded

An unbounded integer never leaves its type; a fixed-width one can, and the
language says what happens then (wraps, is undefined, traps, saturates). -/

def overflows (t : Target) : List Overflow :=
  (facts t).flatMap fun f => f.unsignedOverflow.toList ++ f.signedOverflow.toList

def OverflowOk (t : Target) (o : Overflow) : Prop := (o = .Impossible ↔ t.storage = .Unbounded)

instance (t : Target) (o : Overflow) : Decidable (OverflowOk t o) := by
  unfold OverflowOk; infer_instance

def overflowOk (t : Target) (o : Overflow) : Option Diagnostic :=
  require (OverflowOk t o)
    (err t.name TargetRule.TOverflow
      (if t.storage = .Unbounded then
        "integers are stored as unbounded integers, so overflow cannot happen"
      else "integers have a fixed width, so a calculation can leave its type: overflow can happen")
      (if t.storage = .Unbounded then "write \"overflow cannot happen\""
      else "say what the language does then: wraps, is undefined, traps or saturates"))

/-! ## T.Spelling: another name of a type names that type only

Lifters read code through the spellings (`int` for `int32_t`): each must
resolve to one type. -/

def spellings (t : Target) : List String := (types t).flatMap (·.spellings.toList)

def allNames (t : Target) : List String := typeNames t ++ spellings t

def spellingOk (t : Target) (n : String) : Option Diagnostic :=
  require (once (allNames t) n)
    (err (at_ t n) TargetRule.TSpelling
      s!"{n} names more than one type, or one type twice"
      "keep each name, and each other spelling, on one type")

/-- The rule "a name in code stands for one type" (`… are distinct`)
decides; the spellings found twice are what the diagnostics name. -/
theorem spellings_once {t : Target} (h : Target.aNameInCodeStandsForOneType t) :
    ∀ n ∈ spellings t, once (allNames t) n :=
  fun _ hn => once_of_pairwise h (List.mem_append_right _ hn)

def spellingReport (t : Target) : List Diagnostic :=
  if Target.aNameInCodeStandsForOneType t then []
  else report (spellings t).eraseDups (spellingOk t)

/-- The type a name in code stands for: its name or another spelling. -/
def lookup (t : Target) (n : String) : Option StorageType :=
  (types t).find? fun ty => ty.name == n || ty.spellings.contains n

/-- What a lifter relies on: the type found is one of the target's, the
name is its name or a spelling of it, and its range is what its bits hold. -/
theorem lookup_sound (t : Target) (hs : (∀ ty ∈ types t, TypeOk ty)) {n : String}
    {ty : StorageType} (h : lookup t n = some ty) :
    ty ∈ types t ∧ (ty.name = n ∨ n ∈ ty.spellings.toList) ∧ TypeOk ty := by
  have hmem : ty ∈ types t := List.mem_of_find?_eq_some h
  have hp := List.find?_some h
  simp only [Bool.or_eq_true, beq_iff_eq, Array.contains_iff_mem] at hp
  refine ⟨hmem, ?_, hs ty hmem⟩
  rcases hp with hp | hp
  · exact Or.inl hp
  · exact Or.inr (Array.mem_toList_iff.mpr hp)

/-! ## T.Idiom: an idiom is listed once, and its construct has one form

Iterators are how a language reads a whole list (step 20c): a target that
writes quantifiers or sums as iterators does not also rewrite them as loops
or unroll its lists, which would give the printer two forms of one
construct. -/

/-- Every idiom, as `model/self/target.tuml` lists them (generated). -/
def allIdioms : List Idiom := Idiom.all

def idioms (t : Target) : List Idiom := t.idioms.toList.map (·.idiom)

def iterates : Idiom → Bool
  | .IteratorQuantifiers | .IteratorSums => true
  | _ => false

def IdiomOk (t : Target) (i : Idiom) : Prop :=
  ((idioms t).filter (· == i)).length ≤ 1
  ∧ ((∃ x ∈ idioms t, x = i) → iterates i = true →
      ∀ r ∈ emulated t, r ≠ .QuantifiersAsLoops ∧ r ≠ .UnrolledLists)

instance (t : Target) (i : Idiom) : Decidable (IdiomOk t i) := by
  unfold IdiomOk; infer_instance

def idiomWords : Idiom → String
  | .CompoundAssignments => "compound assignments"
  | .NamedConstants => "named constants"
  | .IteratorQuantifiers => "quantifiers as iterators"
  | .IteratorSums => "sums as iterators"
  | .Selections => "choices as selections"

def idiomOk (t : Target) (i : Idiom) : Option Diagnostic :=
  require (IdiomOk t i)
    (err t.name TargetRule.TIdiom
      s!"\"{idiomWords i}\" is listed more than once, or the same construct is also \
        rewritten (quantifiers as loops, lists unrolled)"
      "list the idiom once under \"Idioms:\", and keep one form for each construct")

/-! ## Rules of `model/self/target.tuml` (step 28c)

The generated rules decide `T.Refuses`, `T.Emulation`, `T.Overflow` and
`T.Idiom`; each theorem proves they imply the specification, and the
per-element report only names what is wrong when a rule fails. -/

instance : LawfulBEq Construct where
  eq_of_beq {a b} h := by
    cases a <;> cases b <;> first | rfl | exact absurd h (by decide)
  rfl {a} := by cases a <;> decide

instance : LawfulBEq Rewrite where
  eq_of_beq {a b} h := by
    cases a <;> cases b <;> first | rfl | exact absurd h (by decide)
  rfl {a} := by cases a <;> decide

instance : LawfulBEq Idiom where
  eq_of_beq {a b} h := by
    cases a <;> cases b <;> first | rfl | exact absurd h (by decide)
  rfl {a} := by cases a <;> decide

/-- No duplicates: at most one of each. -/
theorem count_le_one {α : Type} [BEq α] [LawfulBEq α] {l : List α} (h : l.Nodup) (a : α) :
    (l.filter (· == a)).length ≤ 1 := by
  have := List.Nodup.count (a := a) h
  rw [List.count_eq_length_filter] at this
  rw [this]; split <;> omega

theorem refuses_of_rules {t : Target} (h1 : Target.fixedWidthsRefuseWhatTheyCannotHold t)
    (h2 : Target.aConstructIsRefusedOnce t) : ∀ c ∈ allConstructs, RefusesOk t c := by
  intro c _
  have hnd : (refused t).Nodup := by unfold refused; exact List.pairwise_map.mpr h2
  refine ⟨?_, count_le_one hnd c⟩
  intro hu hm
  unfold Target.fixedWidthsRefuseWhatTheyCannotHold at h1
  rcases h1 with h | ⟨⟨⟨r1, m1, e1⟩, ⟨r2, m2, e2⟩⟩, ⟨r3, m3, e3⟩⟩
  · exact absurd h hu
  · obtain ⟨m, hm, rfl⟩ := hm
    simp only [mustRefuse, List.mem_cons, List.not_mem_nil, or_false] at hm
    unfold refused
    rcases hm with rfl | rfl | rfl
    · exact ⟨_, List.mem_map.mpr ⟨r1, m1, rfl⟩, e1⟩
    · exact ⟨_, List.mem_map.mpr ⟨r2, m2, rfl⟩, e2⟩
    · exact ⟨_, List.mem_map.mpr ⟨r3, m3, rfl⟩, e3⟩

def refusals (t : Target) : List Diagnostic :=
  if Target.fixedWidthsRefuseWhatTheyCannotHold t ∧ Target.aConstructIsRefusedOnce t then []
  else report allConstructs (refusesOk t)

theorem emulations_of_rules {t : Target} (h1 : Target.aRewriteIsStatedOnce t)
    (h2 : ∀ e ∈ t.emulations.toList, Target.emulationsHaveWhatTheyNeed t e) :
    ∀ r ∈ allRewrites, EmulationOk t r := by
  intro r _
  have hnd : (emulated t).Nodup := by unfold emulated; exact List.pairwise_map.mpr h1
  refine ⟨count_le_one hnd r, ?_⟩
  rintro ⟨x, hx, rfl⟩
  obtain ⟨e, he, rfl⟩ := List.mem_map.mp hx
  have h2 := h2 e he
  unfold Target.emulationsHaveWhatTheyNeed at h2
  obtain ⟨hu, hq⟩ := h2
  cases hr : e.rewrite with
  | UnrolledLists =>
    rcases hu with hu | ⟨hall, ⟨f, hf, ef⟩⟩
    · exact absurd hr hu
    · refine ⟨?_, ⟨_, List.mem_map.mpr ⟨f, hf, rfl⟩, ef⟩⟩
      intro r' hr'
      obtain ⟨g, hg, rfl⟩ := List.mem_map.mp hr'
      exact hall g hg
  | QuantifiersAsLoops =>
    rcases hq with hq | ⟨f, hf, ef⟩
    · exact absurd hr hq
    · exact ⟨_, List.mem_map.mpr ⟨f, hf, rfl⟩, ef⟩

def emulationReport (t : Target) : List Diagnostic :=
  if Target.aRewriteIsStatedOnce t
      ∧ ∀ e ∈ t.emulations.toList, Target.emulationsHaveWhatTheyNeed t e then []
  else report allRewrites (emulationOk t)

/-- One overflow of a fact, read by the rule. -/
theorem overflow_case {o : Overflow} {v : Option Overflow} {s : Storage} (hv : v = some o)
    (h : (v.isNone = true ∨ (Option.any (fun w => decide (w = Overflow.Impossible)) v = true
        ∧ s = Storage.Unbounded))
      ∨ (Option.any (fun w => decide (w ≠ Overflow.Impossible)) v = true
        ∧ s ≠ Storage.Unbounded)) : (o = .Impossible ↔ s = .Unbounded) := by
  subst hv
  simp only [Option.isNone_some, Option.any_some, decide_eq_true_eq] at h
  rcases h with (h | ⟨h1, h2⟩) | ⟨h1, h2⟩
  · exact absurd h (by decide)
  · exact ⟨fun _ => h2, fun _ => h1⟩
  · exact ⟨fun e => absurd e h1, fun e => absurd e h2⟩

theorem overflows_of_rule {t : Target}
    (h : ∀ f ∈ t.facts.toList, Target.overflowIsImpossibleExactlyWithoutBounds t f) :
    ∀ o ∈ overflows t, OverflowOk t o := by
  intro o ho
  unfold overflows facts at ho
  obtain ⟨f, hf, ho⟩ := List.mem_flatMap.mp ho
  have h := h f hf
  unfold Target.overflowIsImpossibleExactlyWithoutBounds at h
  obtain ⟨hu, hs⟩ := h
  unfold OverflowOk
  rcases List.mem_append.mp ho with ho | ho
  · exact overflow_case (Option.mem_toList.mp ho) hu
  · exact overflow_case (Option.mem_toList.mp ho) hs

def overflowReport (t : Target) : List Diagnostic :=
  if ∀ f ∈ t.facts.toList, Target.overflowIsImpossibleExactlyWithoutBounds t f then []
  else report (overflows t) (overflowOk t)

theorem idioms_of_rules {t : Target} (h1 : Target.anIdiomIsStatedOnce t)
    (h2 : ∀ u ∈ t.idioms.toList, Target.iteratorIdiomsAreNotEmulated t u) :
    ∀ i ∈ allIdioms, IdiomOk t i := by
  intro i _
  have hnd : (idioms t).Nodup := by unfold idioms; exact List.pairwise_map.mpr h1
  refine ⟨count_le_one hnd i, ?_⟩
  rintro ⟨x, hx, rfl⟩ hit r hr
  obtain ⟨u, hu, rfl⟩ := List.mem_map.mp hx
  have h2 := h2 u hu
  unfold Target.iteratorIdiomsAreNotEmulated at h2
  rcases h2 with ⟨n1, n2⟩ | hall
  · exfalso
    revert hit
    cases hi : u.idiom <;> simp_all [iterates]
  · unfold emulated at hr
    obtain ⟨e, he, rfl⟩ := List.mem_map.mp hr
    exact hall e he

def idiomReport (t : Target) : List Diagnostic :=
  if Target.anIdiomIsStatedOnce t
      ∧ ∀ u ∈ t.idioms.toList, Target.iteratorIdiomsAreNotEmulated t u then []
  else report allIdioms (idiomOk t)

/-! ## T.Values: each kind of value has one spelling, with its type held

A generator writes the type of a value from `Values are written:`. The
spelling of a form that holds another value (optional values, lists, a value
of its own kind) has one `{}`, which stands for the type held; the others
have none, so a printer substitutes exactly where the target says. -/

def holdsAValue : ValueKind → Bool
  | .OptionalValues | .Lists | .OwnKind => true
  | _ => false

/-- How many times `{}` appears in a spelling. -/
def holes (s : String) : Nat := (s.splitOn "{}").length - 1

def valueKinds (t : Target) : List ValueKind := t.values.toList.map (·.kind)

def valueWords : ValueKind → String
  | .TruthValues => "truth values"
  | .Integers => "integers"
  | .Decimals => "decimals"
  | .Texts => "text"
  | .Identifiers => "identifiers"
  | .Moments => "moments"
  | .Dates => "dates"
  | .OptionalValues => "optional values"
  | .Lists => "lists"
  | .OwnKind => "values of their own kind"

/-- The rules "a kind of value is spelled once" and "a spelling marks the
value it holds" of `model/self/target.tuml` decide (step 28c); `ValuesOk`
only says which spelling breaks them. -/
def ValuesRules (t : Target) : Prop :=
  Target.aKindOfValueIsSpelledOnce t
  ∧ ∀ v ∈ t.values.toList, Target.aSpellingMarksTheValueItHolds t v

instance (t : Target) : Decidable (ValuesRules t) := by unfold ValuesRules; infer_instance

def ValuesOk (t : Target) (v : TypeSpelling) : Prop :=
  ((valueKinds t).filter (· == v.kind)).length ≤ 1
  ∧ holes v.spelling = (if holdsAValue v.kind then 1 else 0)

instance (t : Target) (v : TypeSpelling) : Decidable (ValuesOk t v) := by
  unfold ValuesOk; infer_instance

def valuesOk (t : Target) (v : TypeSpelling) : Option Diagnostic :=
  require (ValuesOk t v)
    (err (at_ t (valueWords v.kind)) TargetRule.TValues
      (if ((valueKinds t).filter (· == v.kind)).length > 1 then
        s!"\"{valueWords v.kind}\" is spelled more than once"
      else
        s!"the spelling \"{v.spelling}\" of \"{valueWords v.kind}\" has {holes v.spelling} \
          \"\{}\" where it needs {if holdsAValue v.kind then 1 else 0}")
      "spell each kind of value once under \"Values are written:\"; write \"{}\" for the \
        type held by optional values, lists and values of their own kind, and nowhere else")

/-! ## The target gate -/

def Spec (t : Target) : Prop :=
  (∀ ty ∈ types t, TypeOk ty)
  ∧ CoversOk t
  ∧ ExactOk t
  ∧ (∀ n ∈ typeNames t, once (typeNames t) n)
  ∧ (∀ n ∈ words t, once (words t) n)
  ∧ EscapeOk t
  ∧ (∀ o ∈ allOutcomes, OutcomeOk t o)
  ∧ (∀ c ∈ allConstructs, RefusesOk t c)
  ∧ (∀ r ∈ allRewrites, EmulationOk t r)
  ∧ (∀ f ∈ facts t, FactOk t f)
  ∧ Target.eachThingIsStatedOnce t
  ∧ (∀ o ∈ overflows t, OverflowOk t o)
  ∧ (∀ n ∈ spellings t, once (allNames t) n)
  ∧ (∀ i ∈ allIdioms, IdiomOk t i)
  ∧ ValuesRules t

/-- Every violation. -/
def gate (t : Target) : List Diagnostic :=
  typeRangeReport t
  ++ report [t] coversOk
  ++ report [t] exactOk
  ++ uniqueTypes t
  ++ uniqueWords t
  ++ report [t] escapeOk
  ++ outcomes t
  ++ refusals t
  ++ emulationReport t
  ++ report (facts t) (factOk t)
  ++ byRule (Target.eachThingIsStatedOnce t) (report allKeys (onceKeyOk t))
      (err t.name TargetRule.TFact "a language fact is stated more than once"
        "keep one fact about it")
  ++ overflowReport t
  ++ spellingReport t
  ++ idiomReport t
  ++ byRule (ValuesRules t) (report t.values.toList (valuesOk t))
      (err t.name TargetRule.TValues "a kind of value is spelled more than once, or without its \"{}\""
        "spell each kind once, with one \"{}\" where it holds a value")

theorem target_gate_sound (t : Target) (h : gate t = []) : Spec t := by
  unfold gate at h
  simp only [List.append_eq_nil_iff] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨hType, hCov⟩, hExact⟩, hUniqT⟩, hUniqW⟩, hEsc⟩, hOut⟩, hRef⟩, hEm⟩,
    hFact⟩, hKey⟩, hOver⟩, hSpell⟩, hIdiom⟩, hValues⟩ := h
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · unfold typeRangeReport at hType
    split at hType
    next hr => exact fun ty hty => typeOk_of_rule (hr ty hty)
    next => exact fun ty hty => require_sound (report_sound hType ty hty)
  · exact (covers_iff t).mp (require_sound (report_sound hCov t (List.mem_singleton.mpr rfl)))
  · exact (exact_iff t).mp (require_sound (report_sound hExact t (List.mem_singleton.mpr rfl)))
  · unfold uniqueTypes at hUniqT
    split at hUniqT
    next hr => exact types_once hr
    next => exact fun n hn => require_sound (report_sound hUniqT n (List.mem_eraseDups.mpr hn))
  · unfold uniqueWords at hUniqW
    split at hUniqW
    next hr => exact words_once hr
    next => exact fun n hn => require_sound (report_sound hUniqW n (List.mem_eraseDups.mpr hn))
  · exact (escape_iff t).mp (require_sound (report_sound hEsc t (List.mem_singleton.mpr rfl)))
  · unfold outcomes at hOut
    split at hOut
    next hr => exact outcomes_of_rules hr.1 hr.2
    next => exact fun o ho => require_sound (report_sound hOut o ho)
  · unfold refusals at hRef
    split at hRef
    next hr => exact refuses_of_rules hr.1 hr.2
    next => exact fun c hc => require_sound (report_sound hRef c hc)
  · unfold emulationReport at hEm
    split at hEm
    next hr => exact emulations_of_rules hr.1 hr.2
    next => exact fun r hr => require_sound (report_sound hEm r hr)
  · exact fun f hf => require_sound (report_sound hFact f hf)
  · exact byRule_sound hKey
  · unfold overflowReport at hOver
    split at hOver
    next hr => exact overflows_of_rule hr
    next => exact fun o ho => require_sound (report_sound hOver o ho)
  · unfold spellingReport at hSpell
    split at hSpell
    next hr => exact spellings_once hr
    next => exact fun n hn => require_sound (report_sound hSpell n (List.mem_eraseDups.mpr hn))
  · unfold idiomReport at hIdiom
    split at hIdiom
    next hr => exact idioms_of_rules hr.1 hr.2
    next => exact fun i hi => require_sound (report_sound hIdiom i hi)
  · exact byRule_sound hValues

/-! ## What cartridges rely on -/

/-- The storage of a range `lo..hi`: the first type that holds it. -/
def choose (t : Target) (lo hi : Int) : Option StorageType :=
  (types t).find? fun ty => decide (ty.min ≤ lo ∧ hi ≤ ty.max)

/-- The chosen type is one of the target's types, its stated range is what its
bits hold, and every value of the range is within it. -/
theorem choose_sound (t : Target) (hs : Spec t) {lo hi : Int} {ty : StorageType}
    (h : choose t lo hi = some ty) :
    ty ∈ types t ∧ TypeOk ty ∧ ∀ v : Int, lo ≤ v → v ≤ hi → ty.min ≤ v ∧ v ≤ ty.max := by
  have hmem : ty ∈ types t := List.mem_of_find?_eq_some h
  have hp := List.find?_some h
  simp only [decide_eq_true_eq] at hp
  refine ⟨hmem, hs.1 ty hmem, ?_⟩
  intro v hlo hhi
  exact ⟨Int.le_trans hp.1 hlo, Int.le_trans hhi hp.2⟩

/-- With first-type storage, every range within 32 bits has a type. -/
theorem choose_total (t : Target) (hs : Spec t) (hf : t.storage = .FirstType) {lo hi : Int}
    (hlo : int32Min ≤ lo) (hhi : hi ≤ int32Max) : (choose t lo hi).isSome := by
  obtain ⟨ty, hty, hc⟩ := hs.2.1 hf
  unfold choose
  cases hfind : (types t).find? (fun ty => decide (ty.min ≤ lo ∧ hi ≤ ty.max)) with
  | some _ => rfl
  | none =>
    have := (List.find?_eq_none.mp hfind) ty hty
    simp only [decide_eq_true_eq] at this
    exact absurd ⟨Int.le_trans hc.1 hlo, Int.le_trans hhi hc.2⟩ this

end Qed.TargetGate
