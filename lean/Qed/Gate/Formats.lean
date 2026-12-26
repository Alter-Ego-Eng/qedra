/-
Text formats and the bounds of texts and lists (`A RunId is text written as an
uppercase letter then "-" then 2 digits.`, `text of at least 3 and at most 40
characters written as a RunId`, `list of at least 1 and at most 20`):

- S.Format: a format's pattern is well formed (a text in quotes or a list of
  characters is not empty; a repetition comes from 0 times or more to at most
  1 time or more, never fewer than its minimum, and is not exactly once; a
  sequence or a choice has two parts or more), and the format's name is given
  to no class, enumeration or other format of the model.
- S.Identifier: a format's name is an identifier.
- R.Format: `written as` is on a text and names a format of the model, and
  the format can be met within the text's lengths: the shortest text the
  pattern matches is not above the maximum length, and the longest, when
  there is one, not below the minimum. The two numbers are computed from the
  pattern; a pattern whose lengths have gaps is not refused (sound, not
  complete).
- R.Kind: a value of a kind of text (`email address`, step 59) has what the
  kind says wherever it does not state its own: the expansion made when the
  model is read is checked, not trusted. A kind itself obeys R.TextBounds
  and R.Format: some text can be of it.
- R.TextBounds: a minimum length is on a text, at least 1, and not above the
  maximum length.
- R.ListMinimum: the fewest values of a list parameter are at least 1 and
  not above its maximum, which it has.

Formats are regular patterns without back references or look-around: the
generators give each target the same pattern in its own notation.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions.Context
import Qed.Naming

namespace Qed.FormatGate
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR
open Qed.Types (PatternList)
open Qed.Expressions (textT)

/-! ## Patterns -/

mutual
/-- Every part of the pattern is well formed (S.Format). -/
def wellFormed : Pattern → Bool
  | .PatternText t => !t.isEmpty
  | .PatternCharacters ks o =>
    (ks.size > 0 || o.isSome) && (match o with | some s => !s.isEmpty | none => true)
  | .PatternRepeat p lo hi =>
    decide (0 ≤ lo)
      && (match hi with | some h => decide (1 ≤ h ∧ lo ≤ h ∧ ¬(lo = 1 ∧ h = 1)) | none => true)
      && wellFormed p
  | .PatternSequence ps => decide (2 ≤ count ps) && wellFormedList ps
  | .PatternChoice cs => decide (2 ≤ count cs) && wellFormedList cs
def wellFormedList : PatternList → Bool
  | .nil => true
  | .cons h t => wellFormed h && wellFormedList t
/-- How many parts or alternatives. -/
def count : PatternList → Nat
  | .nil => 0
  | .cons _ t => count t + 1
end

mutual
/-- The fewest characters a text the pattern matches has. -/
def shortest : Pattern → Int
  | .PatternText t => t.length
  | .PatternCharacters _ _ => 1
  | .PatternRepeat p lo _ => max lo 0 * shortest p
  | .PatternSequence ps => shortestSum ps
  | .PatternChoice cs => shortestMin cs
def shortestSum : PatternList → Int
  | .nil => 0
  | .cons h t => shortest h + shortestSum t
def shortestMin : PatternList → Int
  | .nil => 0
  | .cons h .nil => shortest h
  | .cons h t => min (shortest h) (shortestMin t)
end

mutual
/-- The most characters a text the pattern matches has; none: no limit. -/
def longest : Pattern → Option Int
  | .PatternText t => some t.length
  | .PatternCharacters _ _ => some 1
  | .PatternRepeat p _ hi =>
    match hi, longest p with
    | _, some 0 => some 0
    | some h, some l => some (max h 0 * l)
    | _, _ => none
  | .PatternSequence ps => longestSum ps
  | .PatternChoice cs => longestMax cs
def longestSum : PatternList → Option Int
  | .nil => some 0
  | .cons h t =>
    match longest h, longestSum t with
    | some a, some b => some (a + b)
    | _, _ => none
def longestMax : PatternList → Option Int
  | .nil => some 0
  | .cons h t =>
    match longest h, longestMax t with
    | some a, some b => some (max a b)
    | _, _ => none
end

/-! ## Where the rules apply -/

def formatIds (m : Model) : List Id := m.formats.toList.map (·.id)

def findFormat (m : Model) (id : Id) : Option TextFormat := m.formats.toList.find? (·.id == id)

/-- A text's bounds and format, wherever one is written: its element, what
it is in words, its type, its fewest and most characters, its format. -/
structure TextSite where
  element : Id
  what : String
  type : TypeRef
  least : Option Int
  most : Option Int
  format : Option Id
  mark : Option Sensitivity := none
  kind : Option Qed.Types.NamedKind := none
  /-- The length is the model's text maximum. -/
  default : Bool := false

def ofParam (element what : String) (p : Parameter) : TextSite :=
  ⟨element, what, p.type, p.minimumLength, p.length, p.format, p.sensitivity, p.namedKind, p.defaultLength⟩

def textSites (m : Model) : List TextSite :=
  (allAttrs m).map (fun a => ⟨a.id, s!"the {words a.name}", a.type, a.minimumLength, a.length, a.format,
    a.sensitivity, a.namedKind, a.defaultLength⟩)
  ++ m.operations.toList.flatMap (fun o =>
      o.params.toList.map (fun p => ofParam o.id s!"the parameter {words p.name}" p)
      ++ [ofParam o.id "the result" o.result])
  ++ (smTransitions m).flatMap (fun q =>
      q.2.event.params.toList.map (fun p => ofParam q.2.id s!"the parameter {words p.name}" p))
  ++ m.queries.toList.flatMap (fun q =>
      q.params.toList.map (fun p => ofParam q.id s!"the parameter {words p.name}" p))
  ++ m.classes.toList.flatMap (fun c => c.invariants.toList.flatMap fun i =>
      i.params.toList.map (fun p => ofParam i.id s!"the parameter {words p.name}" p))
  -- A kind of text itself: some text can be of it.
  ++ m.formats.toList.map (fun f =>
      { element := f.id, what := s!"the kind of text {f.name}", type := textT,
        least := f.minimumLength, most := f.length,
        format := if f.pattern.isSome then some f.id else none })

/-- The list parameters of operations, with their operation. -/
def listParams (m : Model) : List (Operation × Parameter) :=
  m.operations.toList.flatMap fun o => (o.params.toList ++ [o.result]).map (o, ·)

/-! ## Specification -/

def patternOk (f : TextFormat) : Bool := match f.pattern with
  | some p => wellFormed p
  | none => true

def FormatOk (m : Model) (f : TextFormat) : Prop :=
  patternOk f = true
  ∧ ((classIds m ++ enumIds m ++ formatIds m).filter (· == f.id)).length = 1

instance (m : Model) (f : TextFormat) : Decidable (FormatOk m f) := by
  unfold FormatOk; infer_instance

def BoundsOk (s : TextSite) : Prop :=
  ∀ k, s.least = some k → s.type = textT ∧ 1 ≤ k ∧ (∀ n, s.most = some n → k ≤ n)

instance (s : TextSite) : Decidable (BoundsOk s) := by
  unfold BoundsOk
  cases s.least with
  | none => exact isTrue (fun _ h => by cases h)
  | some k =>
    cases s.most with
    | none =>
      exact if h : s.type = textT ∧ 1 ≤ k then
        isTrue (fun k' hk => by cases hk; exact ⟨h.1, h.2, fun _ hn => by cases hn⟩)
      else isFalse (fun H => h (let r := H k rfl; ⟨r.1, r.2.1⟩))
    | some n =>
      exact if h : s.type = textT ∧ 1 ≤ k ∧ k ≤ n then
        isTrue (fun k' hk => by cases hk; exact ⟨h.1, h.2.1, fun n' hn => by cases hn; exact h.2.2⟩)
      else isFalse (fun H => h (let r := H k rfl; ⟨r.1, r.2.1, r.2.2 n rfl⟩))

/-- The format is the model's, on a text, and some text within the lengths
can be of its pattern's length: none when so, otherwise the problem. -/
def writtenCheck (m : Model) (s : TextSite) : Option Diagnostic :=
  match s.format with
  | none => none
  | some id =>
    if s.type ≠ textT then
      some (err s.element ModelRule.RFormat s!"{s.what} is written as {id} but is not a text"
        "only texts are written as a format: remove \"written as\"")
    else match findFormat m id with
    | none => some (err s.element ModelRule.RFormat s!"{s.what} is written as {id}, which the model does not declare"
        s!"declare \"A {id} is text written as ...\", or name a format of the model")
    | some f => match f.pattern with
    | none => some (err s.element ModelRule.RFormat s!"{s.what} is written as {id}, a kind of text without a pattern"
        s!"write \"{words (Qed.Naming.camel id)}\" as the type")
    | some pattern =>
      match s.most with
      | some n =>
        if shortest pattern ≤ n then
          match s.least, longest pattern with
          | some k, some l =>
            if k ≤ l then none
            else some (err s.element ModelRule.RFormat
              s!"{s.what} has at least {k} characters, but a text written as {id} has at most {l}"
              s!"lower the minimum length to {l} or less, or change the format")
          | _, _ => none
        else some (err s.element ModelRule.RFormat
          s!"{s.what} has at most {n} characters, but a text written as {id} has at least {shortest pattern}"
          s!"raise the maximum length to {shortest pattern} or more, or change the format")
      | none =>
        match s.least, longest pattern with
        | some k, some l =>
          if k ≤ l then none
          else some (err s.element ModelRule.RFormat
            s!"{s.what} has at least {k} characters, but a text written as {id} has at most {l}"
            s!"lower the minimum length to {l} or less, or change the format")
        | _, _ => none

/-- A value of a kind of text is a text of a kind of the model, and has the
kind's length, format and mark wherever it does not state its own. -/
def KindOk (m : Model) (s : TextSite) : Prop :=
  ∀ k, s.kind = some k → s.type = textT ∧ ∃ f, findFormat m k.kind = some f
    ∧ (k.ownLength = false → s.default = true ∨ s.most = f.length)
    ∧ (k.ownMinimum = false → s.least = f.minimumLength)
    ∧ (k.ownFormat = false → s.format = if f.pattern.isSome then some f.id else none)
    ∧ (k.ownMark = false → s.mark = f.sensitivity)

instance (m : Model) (s : TextSite) : Decidable (KindOk m s) := by
  unfold KindOk
  cases s.kind with
  | none => exact isTrue (fun _ h => by cases h)
  | some k =>
    cases hf : findFormat m k.kind with
    | none => exact isFalse (fun H => by obtain ⟨_, f, h, _⟩ := H k rfl; rw [hf] at h; cases h)
    | some f =>
      exact if h : s.type = textT
          ∧ (k.ownLength = false → s.default = true ∨ s.most = f.length)
          ∧ (k.ownMinimum = false → s.least = f.minimumLength)
          ∧ (k.ownFormat = false → s.format = if f.pattern.isSome then some f.id else none)
          ∧ (k.ownMark = false → s.mark = f.sensitivity) then
        isTrue (fun k' hk => by cases hk; exact ⟨h.1, f, hf, h.2⟩)
      else isFalse (fun H => h (by
        obtain ⟨ht, g, hg, hrest⟩ := H k rfl
        rw [hf] at hg; cases hg; exact ⟨ht, hrest⟩))

/-- A length that is the model's text maximum (`A text has at most 200
characters unless it says otherwise.`) is on a text, and is that one. -/
def DefaultOk (m : Model) (s : TextSite) : Prop :=
  s.default = true → s.type = textT ∧ m.textMaximum.isSome = true ∧ s.most = m.textMaximum

instance (m : Model) (s : TextSite) : Decidable (DefaultOk m s) := by
  unfold DefaultOk; infer_instance

/-- A list parameter that holds at least some values holds at least one,
and no more than its maximum. Generated from the rule "a list parameter
holds at least one value and at most its maximum" of
`model/self/types.tuml` (step 56f). -/
abbrev ListMinimumOk := Qed.Types.Parameter.aListParameterHoldsAtLeastOneValueAndAtMostItsMaximum

def Spec (m : Model) : Prop :=
  (∀ f ∈ m.formats.toList, FormatOk m f)
  ∧ (∀ f ∈ m.formats.toList, f.theNameOfATextFormatIsAnIdentifier)
  ∧ (∀ s ∈ textSites m, BoundsOk s)
  ∧ (∀ s ∈ textSites m, writtenCheck m s = none)
  ∧ (∀ s ∈ textSites m, KindOk m s ∧ DefaultOk m s)
  ∧ (∀ q ∈ listParams m, ListMinimumOk q.2)

/-! ## Checks -/

def formatOk (m : Model) (f : TextFormat) : Option Diagnostic :=
  require (FormatOk m f) (err f.id ModelRule.SFormat
    (if patternOk f then s!"the name {f.name} is given to another type of the model"
     else s!"the pattern of {f.name} is malformed: an empty text, a repetition that is not at least 0 and at most 1 or more times, or a group of fewer than two parts")
    (if patternOk f then "give the format a name of its own"
     else "write the format again, as `qed fmt` prints it"))

def nameOk (f : TextFormat) : Option Diagnostic :=
  require f.theNameOfATextFormatIsAnIdentifier (err f.id ModelRule.SIdentifier
    s!"the name {f.name} of a text format is not an identifier"
    "write a name with a capital letter first, then letters and digits")

def boundsOk (s : TextSite) : Option Diagnostic :=
  require (BoundsOk s) (err s.element ModelRule.RTextBounds
    s!"{s.what} has a minimum length that is not on a text, below 1, or above its maximum length"
    "write \"text of at least N and at most M characters\" with 1 ≤ N < M, or \"exactly N\"")

def kindOk (m : Model) (s : TextSite) : Option Diagnostic :=
  require (KindOk m s ∧ DefaultOk m s) (err s.element ModelRule.RKind
    s!"{s.what} does not have what its kind of text says: the kind is not in the model, or its length, format or mark differs and is not stated as its own, or its length is not the model's text maximum"
    "print the model again from its text (`qed parse`): qed fills in what a kind says")

def listMinimumOk (q : Operation × Parameter) : Option Diagnostic :=
  require (ListMinimumOk q.2) (err q.1.id ModelRule.RListMinimum
    s!"the parameter {words q.2.name} holds at least some values, but not at least 1 and at most its maximum"
    "write \"list of at least N and at most M\" with 1 ≤ N < M, or \"list of exactly N\"")

def check (m : Model) : List Diagnostic :=
  report m.formats.toList (formatOk m)
  ++ report m.formats.toList nameOk
  ++ report (textSites m) boundsOk
  ++ report (textSites m) (writtenCheck m)
  ++ report (textSites m) (kindOk m)
  ++ report (listParams m) listMinimumOk

/-! ## Soundness -/

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h6 := append_eq_nil_right h
  have hk := append_eq_nil_right (append_eq_nil_left h)
  have h := append_eq_nil_left (append_eq_nil_left h)
  have h4 := append_eq_nil_right h
  have h3 := append_eq_nil_right (append_eq_nil_left h)
  have h2 := append_eq_nil_right (append_eq_nil_left (append_eq_nil_left h))
  have h1 := append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h))
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro f hf; exact require_sound (report_sound h1 f hf)
  · intro f hf; exact require_sound (report_sound h2 f hf)
  · intro s hs; exact require_sound (report_sound h3 s hs)
  · intro s hs; exact report_sound h4 s hs
  · intro s hs; exact require_sound (report_sound hk s hs)
  · intro q hq; exact require_sound (report_sound h6 q hq)

end Qed.FormatGate
