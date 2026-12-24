/-
The language gate: properties of the words of qed's language
(`model/self/language.tuml`; `qed language` computes them from the grammar).
Editor support is generated from these words, so checking them here proves,
for every editor file generated from them:
- every word is spelled once, in one canonical form, and only capitalised
  words open declarations (so a declaration is recognised by its first word);
- each word belongs to at least one kind of text, each kind listed once;
- the type words are exactly the IR's built-in types, and the value words
  exactly `true` and `false`: the language and the IR agree;
- each tolerated phrase is listed once and differs from its canonical
  phrase, and every canonical phrase is made of words of the language, so
  tolerant reading only ever writes the language's own words.

Each rule has a specification, a checker that reports every violation, and a
soundness theorem; `language_gate_sound` ties them together.
-/
import QedSelf.Language
import QedSelf.IR
import Qed.Report
import Qed.Model

namespace Qed.LanguageGate
open Qed.Diagnostics (LanguageRule)
open Qed Qed.Language
open Qed.IR (Diagnostic PrimType)

def words (l : Language) : List Word := l.words.toList
def spellings (l : Language) : List String := (words l).map (·.spelling)

def once (xs : List String) (x : String) : Prop := (xs.filter (· == x)).length = 1

instance (xs : List String) (x : String) : Decidable (once xs x) := by
  unfold once; infer_instance

/-- No duplicates: each member is there once. -/
theorem once_of_pairwise {xs : List String} (h : xs.Pairwise (· ≠ ·)) {n : String}
    (hn : n ∈ xs) : once xs n := by
  unfold once
  rw [← List.count_eq_length_filter, List.Nodup.count h]
  simp [hn]

/-- Words are named after the language: `qed.becomes`. -/
def at_ (l : Language) (w : String) : String := s!"{l.name}.{w}"

/-! ## L.Unique: every word is listed once -/

/-- The rule "a word is listed once" decides; the spellings found twice
are what the diagnostics name. -/
theorem spellings_once {l : Language} (h : Language.aWordIsListedOnce l) :
    ∀ s ∈ spellings l, once (spellings l) s := by
  intro s hs
  apply once_of_pairwise _ hs
  unfold spellings words
  exact List.pairwise_map.mpr h

def uniqueOk (l : Language) (s : String) : Option Diagnostic :=
  require (once (spellings l) s)
    (err (at_ l s) LanguageRule.LUnique s!"the word {s} is listed more than once"
      "list each word once, with one role")

/-! ## L.Spelling: one canonical spelling; openers and only openers capitalised -/

/-- Letters and digits, starting with a capital letter for an opener and a
lowercase letter otherwise: the rule "a word is spelled canonically" of
`model/self/language.tuml` (step 28c), generated. -/
abbrev SpellingOk := Word.aWordIsSpelledCanonically

def spellingOk (l : Language) (w : Word) : Option Diagnostic :=
  require (SpellingOk w)
    (err (at_ l w.spelling) LanguageRule.LSpelling
      s!"the word \"{w.spelling}\" is not spelled canonically: a word is letters and digits, \
        starting with a letter, capitalised exactly when it opens a declaration or operation"
      "spell the word in lower case, or make it an opener")

/-! ## L.Grammars: every word is used, in kinds of text listed once -/

/-- Generated from the rule "a word is used by a kind of text" of
`model/self/language.tuml` (step 28c). -/
abbrev GrammarsOk := Word.aWordIsUsedByAKindOfText

def grammarsOk (l : Language) (w : Word) : Option Diagnostic :=
  require (GrammarsOk w)
    (err (at_ l w.spelling) LanguageRule.LGrammars
      s!"the word {w.spelling} must be used in at least one kind of text, each listed once"
      "list the kinds of text (models, patches, targets) that use the word, once each")

/-! ## L.Types and L.Values: the language and the IR agree -/

/-- The word for each built-in type of the IR. -/
def primWord : PrimType → String
  | .Bool => "boolean"
  | .Int => "integer"
  | .Decimal => "decimal"
  | .String => "text"
  | .Id => "identifier"
  | .Moment => "moment"
  | .Date => "date"

def allPrims : List PrimType := [.Bool, .Int, .Decimal, .String, .Id, .Moment, .Date]

def withRole (l : Language) (r : Role) : List String :=
  ((words l).filter (·.role == r)).map (·.spelling)

def typesOk (l : Language) : Option Diagnostic :=
  -- Generated from the rule "the type words are the types of the ir" (step 28c).
  require (Language.theTypeWordsAreTheTypesOfTheIr l)
    (err l.name LanguageRule.LTypes
      s!"the type words are {withRole l .TypeWord}, but the built-in types of the IR are \
        {allPrims.map primWord}"
      "give each built-in type of the IR exactly one type word")

def valuesOk (l : Language) : Option Diagnostic :=
  -- Generated from the rule "the value words are true and false" (step 28c).
  require (Language.theValueWordsAreTrueAndFalse l)
    (err l.name LanguageRule.LValues
      s!"the value words are {withRole l .Value}, not exactly true and false"
      "the boolean values are written true and false")

/-! ## L.Tolerated, L.Canonical: phrases rewritten to the language's own -/

def tolerances (l : Language) : List Tolerance := l.tolerances.toList
def writtens (l : Language) : List String := (tolerances l).map (·.written)

def TolOk (l : Language) (t : Tolerance) : Prop :=
  once (writtens l) t.written ∧ t.written ≠ t.canonical

instance (l : Language) (t : Tolerance) : Decidable (TolOk l t) := by
  unfold TolOk; infer_instance

/-- The rules "a tolerated phrase is listed once" and "a tolerated phrase is
not its own canonical phrase" decide it. -/
theorem tolerances_of_rules {l : Language} (h1 : Language.aToleratedPhraseIsListedOnce l)
    (h2 : ∀ t ∈ tolerances l, Tolerance.aToleratedPhraseIsNotItsOwnCanonicalPhrase t) :
    ∀ t ∈ tolerances l, TolOk l t := by
  intro t ht
  refine ⟨once_of_pairwise ?_ (List.mem_map.mpr ⟨t, ht, rfl⟩), h2 t ht⟩
  unfold writtens tolerances
  exact List.pairwise_map.mpr h1

def tolOk (l : Language) (t : Tolerance) : Option Diagnostic :=
  require (TolOk l t)
    (err (at_ l t.written) LanguageRule.LTolerated
      s!"the tolerated phrase \"{t.written}\" is listed more than once, or is its own canonical phrase"
      "list each tolerated phrase once, with a different canonical phrase")

/-- Generated from the rule "canonical phrases are made of words" of
`model/self/language.tuml` (step 28c): each word of the canonical phrase,
the parts between spaces, is the spelling of a word of the language. -/
abbrev CanonOk := Language.canonicalPhrasesAreMadeOfWords

def canonOk (l : Language) (t : Tolerance) : Option Diagnostic :=
  require (CanonOk l t)
    (err (at_ l t.written) LanguageRule.LCanonical
      s!"the canonical phrase \"{t.canonical}\" uses words that are not words of the language"
      "rewrite tolerated phrases only to phrases of the language")

/-- An accepted phrase is read as its canonical phrase wherever it stands
(step 29c): that phrase is no tolerated phrase, so one replacement reaches
the language and the reading never chains. -/
def AcceptedOk (l : Language) (t : Tolerance) : Prop :=
  t.accepted = true → t.canonical ∉ writtens l

instance (l : Language) (t : Tolerance) : Decidable (AcceptedOk l t) := by
  unfold AcceptedOk; infer_instance

/-- The rule "accepted phrases do not chain" decides it. -/
theorem accepted_of_rule {l : Language}
    (h : ∀ t ∈ tolerances l, Language.acceptedPhrasesDoNotChain l t) :
    ∀ t ∈ tolerances l, AcceptedOk l t := by
  intro t ht ha hin
  have h := h t ht
  unfold Language.acceptedPhrasesDoNotChain at h
  rcases h with hf | hall
  · rw [ha] at hf; exact absurd hf (by decide)
  · obtain ⟨o, ho, he⟩ := List.mem_map.mp hin
    exact hall o ho he

def acceptedOk (l : Language) (t : Tolerance) : Option Diagnostic :=
  require (AcceptedOk l t)
    (err (at_ l t.written) LanguageRule.LAccepted
      s!"the accepted phrase \"{t.written}\" is read as \"{t.canonical}\", which is itself a tolerated phrase"
      "accept only phrases whose canonical phrase is a phrase of the language")

/-! ## The language gate -/

def Spec (l : Language) : Prop :=
  (∀ s ∈ spellings l, once (spellings l) s)
  ∧ (∀ w ∈ words l, SpellingOk w)
  ∧ (∀ w ∈ words l, GrammarsOk w)
  ∧ Language.theTypeWordsAreTheTypesOfTheIr l
  ∧ Language.theValueWordsAreTrueAndFalse l
  ∧ (∀ t ∈ tolerances l, TolOk l t)
  ∧ (∀ t ∈ tolerances l, CanonOk l t)
  ∧ (∀ t ∈ tolerances l, AcceptedOk l t)

/-- Every violation. -/
def uniques (l : Language) : List Diagnostic :=
  if Language.aWordIsListedOnce l then [] else report (spellings l).eraseDups (uniqueOk l)

def tolerated (l : Language) : List Diagnostic :=
  if Language.aToleratedPhraseIsListedOnce l
      ∧ ∀ t ∈ tolerances l, Tolerance.aToleratedPhraseIsNotItsOwnCanonicalPhrase t then []
  else report (tolerances l) (tolOk l)

def accepted (l : Language) : List Diagnostic :=
  if ∀ t ∈ tolerances l, Language.acceptedPhrasesDoNotChain l t then []
  else report (tolerances l) (acceptedOk l)

def gate (l : Language) : List Diagnostic :=
  uniques l
  ++ report (words l) (spellingOk l)
  ++ report (words l) (grammarsOk l)
  ++ report [l] typesOk
  ++ report [l] valuesOk
  ++ tolerated l
  ++ report (tolerances l) (canonOk l)
  ++ accepted l

theorem language_gate_sound (l : Language) (h : gate l = []) : Spec l := by
  unfold gate at h
  simp only [List.append_eq_nil_iff] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨hU, hS⟩, hG⟩, hT⟩, hV⟩, hTo⟩, hC⟩, hA⟩ := h
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · unfold uniques at hU
    split at hU
    next hr => exact spellings_once hr
    next => exact fun s hs => require_sound (report_sound hU s (List.mem_eraseDups.mpr hs))
  · exact fun w hw => require_sound (report_sound hS w hw)
  · exact fun w hw => require_sound (report_sound hG w hw)
  · exact require_sound (report_sound hT l (List.mem_singleton.mpr rfl))
  · exact require_sound (report_sound hV l (List.mem_singleton.mpr rfl))
  · unfold tolerated at hTo
    split at hTo
    next hr => exact tolerances_of_rules hr.1 hr.2
    next => exact fun t ht => require_sound (report_sound hTo t ht)
  · exact fun t ht => require_sound (report_sound hC t ht)
  · unfold accepted at hA
    split at hA
    next hr => exact accepted_of_rule hr
    next => exact fun t ht => require_sound (report_sound hA t ht)

/-- What the generated syntax colouring relies on: a capitalised word at the
start of a line is an opener, and no opener is a type or value word. -/
theorem opener_capitalised (l : Language) (hs : Spec l) (w : Word) (hw : w ∈ words l)
    (ho : w.role = .Opener) : QedRules.capitalFirst w.spelling = true := by
  obtain ⟨_, h | ⟨hn, _⟩⟩ := hs.2.1 w hw
  · exact h.2
  · exact absurd ho hn

end Qed.LanguageGate
