/-
The grammar gate (step 54a): a grammar in plain BNF (`qed grammar KIND
--format bnf`, `model/self/grammars.tuml`) starts from a rule it defines,
derives only terminals and rules it defines, never uses a name as both, lists
the uses of rules its productions make, and reaches every rule from its
start. Rules that derive no text and choices the next word does not decide
are found by qed and proved by Englib (step 54f), not here.

Each rule has a specification, generated from the metamodel's rules, and a
checker; `grammar_gate_sound` ties them together.
-/
import QedSelf.Grammars
import Qed.Report
import Qed.Model

namespace Qed.GrammarGate
open Qed.Diagnostics (GrammarRule)
open Qed Qed.IR
open Qed.Grammars (BnfGrammar Production)

instance : Rule GrammarRule := ⟨GrammarRule.name⟩

/-- Each symbol of each production, with its production. -/
def symbolsOf (g : BnfGrammar) : List (Production × String) :=
  g.productions.toList.flatMap fun p => p.rhs.toList.map (p, ·)

def Spec (g : BnfGrammar) : Prop :=
  BnfGrammar.theStartIsARule g
    ∧ (∀ q ∈ symbolsOf g, BnfGrammar.everySymbolIsDefined g q.1 q.2)
    ∧ (∀ p ∈ g.productions.toList, BnfGrammar.terminalsAreNotRules g p)
    ∧ BnfGrammar.usesAreThoseOfTheProductions g
    ∧ (∀ p ∈ g.productions.toList, BnfGrammar.everyRuleIsReachable g p)

def startOk (g : BnfGrammar) : Option Diagnostic :=
  require (BnfGrammar.theStartIsARule g) (err g.name GrammarRule.GStart
    s!"the grammar {g.name} starts from {g.start}, which no production defines"
    "start from a rule of the grammar")

def definedOk (g : BnfGrammar) (q : Production × String) : Option Diagnostic :=
  require (BnfGrammar.everySymbolIsDefined g q.1 q.2) (err q.1.lhs GrammarRule.GUndefined
    s!"a production of {q.1.lhs} derives {q.2}, which is neither a terminal nor a rule"
    "define the rule, or declare the symbol as a terminal")

def terminalOk (g : BnfGrammar) (p : Production) : Option Diagnostic :=
  require (BnfGrammar.terminalsAreNotRules g p) (err p.lhs GrammarRule.GTerminal
    s!"{p.lhs} is both a terminal and a rule"
    "rename the rule, or remove the terminal")

def usesOk (g : BnfGrammar) : Option Diagnostic :=
  require (BnfGrammar.usesAreThoseOfTheProductions g) (err g.name GrammarRule.GUses
    s!"the uses of the grammar {g.name} are not the rules its productions name"
    "list one use for each rule a production names, and no other")

/-- The rules reached from the start, searched once for the whole grammar:
deciding `everyRuleIsReachable` production by production would search
again for each (seconds on qed's model grammar). -/
def reached (g : BnfGrammar) : List String :=
  QedRules.reach (g.uses.toList.map fun e => (e.user, e.used)) g.start

def reachableOk (r : List String) (g : BnfGrammar) (p : Production) : Option Diagnostic :=
  if p.lhs ∈ r then none
  else some (err p.lhs GrammarRule.GUnreachable
    s!"{p.lhs} cannot be reached from {g.start}"
    "use the rule from a reachable one, or remove it")

theorem reachableOk_sound {g : BnfGrammar} {p : Production}
    (h : reachableOk (reached g) g p = none) : BnfGrammar.everyRuleIsReachable g p := by
  unfold reachableOk at h
  by_cases hp : p.lhs ∈ reached g
  · unfold BnfGrammar.everyRuleIsReachable
    exact QedRules.reach_sound hp
  · simp [hp] at h

def gate (g : BnfGrammar) : List Diagnostic :=
  (startOk g).toList ++ report (symbolsOf g) (definedOk g)
    ++ report g.productions.toList (terminalOk g) ++ (usesOk g).toList
    ++ report g.productions.toList (reachableOk (reached g) g)

theorem grammar_gate_sound (g : BnfGrammar) (h : gate g = []) : Spec g := by
  unfold gate at h
  have h1 := append_eq_nil_left (append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h)))
  have h2 := append_eq_nil_right (append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h)))
  have h3 := append_eq_nil_right (append_eq_nil_left (append_eq_nil_left h))
  have h4 := append_eq_nil_right (append_eq_nil_left h)
  have h5 := append_eq_nil_right h
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · cases hs : startOk g with
    | none => exact require_sound hs
    | some d => simp [hs] at h1
  · exact fun q hq => require_sound (report_sound h2 q hq)
  · exact fun p hp => require_sound (report_sound h3 p hp)
  · cases hu : usesOk g with
    | none => exact require_sound hu
    | some d => simp [hu] at h4
  · exact fun p hp => reachableOk_sound (report_sound h5 p hp)

end Qed.GrammarGate
