/-
What each rule of the other gates guarantees, a theorem named after the rule:
platforms, targets, bounded views, traces, procedures, the language,
assemblies and grammars. See `Qed.Proofs`.
-/
import Qed.Proofs.Basic
import Qed.PlatformGate
import Qed.TargetGate
import Qed.ViewGate
import Qed.TraceGate
import Qed.Refinement
import Qed.LanguageGate
import Qed.AssemblyGate
import Qed.GrammarGate

namespace Qed.Proofs
open Qed Qed.IR
open Qed.Diagnostics

namespace Platform

/-- Every operation but the health check requires authentication. -/
theorem PAuth : Sound PlatformGate.gate PlatformRule.PAuth fun p =>
    ∀ op ∈ PlatformGate.operations p, PlatformGate.AuthOk op :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).1

/-- No setting holds a credential as a plain value. -/
theorem PSecretValue : Sound PlatformGate.gate PlatformRule.PSecretValue fun p =>
    Psm.Platform.credentialsAreNeverWritten p :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.2.2.2.2.2.2.1

/-- Every secret referred to is declared. -/
theorem PSecretRef : Sound PlatformGate.gate PlatformRule.PSecretRef fun p =>
    Psm.Platform.settingsNameDeclaredSecrets p :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.2.2.2.2.2.1

/-- A Kubernetes deployment uses TLS. -/
theorem PTls : Sound PlatformGate.gate PlatformRule.PTls fun p =>
    PlatformGate.TlsOk p :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.2.1

/-- No two operations share a method and a path. -/
theorem PRoute : Sound PlatformGate.gate PlatformRule.PRoute fun p =>
    Psm.Api.routesAreDistinct p.api :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.1

/-- Every table has a primary key. -/
theorem PPrimaryKey : Sound PlatformGate.gate PlatformRule.PPrimaryKey fun p =>
    ∀ t ∈ PlatformGate.tables p, PlatformGate.KeyOk t :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.2.2.1

/-- Every column is well formed. -/
theorem PColumn : Sound PlatformGate.gate PlatformRule.PColumn fun p =>
    ∀ c ∈ PlatformGate.columns p, PlatformGate.ColumnOk c :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.2.2.2.1

/-- Every foreign key joins what exists. -/
theorem PForeignKey : Sound PlatformGate.gate PlatformRule.PForeignKey fun p =>
    Psm.Platform.foreignKeysJoinWhatExists p :=
  fun _ h => (PlatformGate.platform_gate_sound _ h).2.2.2.2.2.1

/-- The services start within the scaling bounds. -/
theorem PReplicas : Sound PlatformGate.gate PlatformRule.PReplicas fun p =>
    PlatformGate.ScalingOk p ∧ Psm.Platform.servicesStartWithinTheScalingBounds p :=
  fun _ h => ⟨(PlatformGate.platform_gate_sound _ h).2.2.2.2.2.2.2.2.1, (PlatformGate.platform_gate_sound _ h).2.2.2.2.2.2.2.2.2⟩

end Platform

namespace Target

/-- A type's range is what its bits hold. -/
theorem TTypeRange : Sound TargetGate.gate TargetRule.TTypeRange fun t =>
    ∀ ty ∈ TargetGate.types t, TargetGate.TypeOk ty :=
  fun _ h => (TargetGate.target_gate_sound _ h).1

/-- Some type holds every 32-bit integer, so there is one for every range
(`TargetGate.choose_total`), which holds its values (`TargetGate.choose_sound`). -/
theorem TCovers : Sound TargetGate.gate TargetRule.TCovers fun t =>
    TargetGate.CoversOk t :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.1

/-- Only first-type storage lists types. -/
theorem TExact : Sound TargetGate.gate TargetRule.TExact fun t =>
    TargetGate.ExactOk t :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.1

/-- Types, statuses and reserved words are declared once. -/
theorem TUnique : Sound TargetGate.gate TargetRule.TUnique fun t =>
    (∀ n ∈ TargetGate.typeNames t, TargetGate.once (TargetGate.typeNames t) n)
    ∧ ∀ n ∈ TargetGate.words t, TargetGate.once (TargetGate.words t) n :=
  fun _ h => ⟨(TargetGate.target_gate_sound _ h).2.2.2.1, (TargetGate.target_gate_sound _ h).2.2.2.2.1⟩

/-- An escaped word is not reserved. -/
theorem TEscape : Sound TargetGate.gate TargetRule.TEscape fun t =>
    TargetGate.EscapeOk t :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.1

/-- Every outcome a cartridge reports has one status. -/
theorem TOutcomes : Sound TargetGate.gate TargetRule.TOutcomes fun t =>
    ∀ o ∈ TargetGate.allOutcomes, TargetGate.OutcomeOk t o :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.1

/-- A fixed-width target refuses what it cannot hold. -/
theorem TRefuses : Sound TargetGate.gate TargetRule.TRefuses fun t =>
    ∀ c ∈ TargetGate.allConstructs, TargetGate.RefusesOk t c :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.1

/-- A rewrite is stated once, and what it needs holds. -/
theorem TEmulation : Sound TargetGate.gate TargetRule.TEmulation fun t =>
    ∀ r ∈ TargetGate.allRewrites, TargetGate.EmulationOk t r :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.1

/-- A fact states one thing, once. -/
theorem TFact : Sound TargetGate.gate TargetRule.TFact fun t =>
    (∀ f ∈ TargetGate.facts t, TargetGate.FactOk t f) ∧ Target.Target.eachThingIsStatedOnce t :=
  fun _ h => ⟨(TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.2.1, (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.2.2.1⟩

/-- Overflow cannot happen exactly when integers are unbounded. -/
theorem TOverflow : Sound TargetGate.gate TargetRule.TOverflow fun t =>
    ∀ o ∈ TargetGate.overflows t, TargetGate.OverflowOk t o :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.2.2.2.1

/-- An idiom is listed once, and its construct has one form. -/
theorem TIdiom : Sound TargetGate.gate TargetRule.TIdiom fun t =>
    ∀ i ∈ TargetGate.allIdioms, TargetGate.IdiomOk t i :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.2.2.2.2.2.1

/-- A name in code stands for one type. -/
theorem TSpelling : Sound TargetGate.gate TargetRule.TSpelling fun t =>
    ∀ n ∈ TargetGate.spellings t, TargetGate.once (TargetGate.allNames t) n :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.2.2.2.2.1

/-- Every kind of value is spelled once. -/
theorem TValues : Sound TargetGate.gate TargetRule.TValues fun t =>
    TargetGate.ValuesRules t :=
  fun _ h => (TargetGate.target_gate_sound _ h).2.2.2.2.2.2.2.2.2.2.2.2.2.2

end Target

namespace View

/-- The bounded view is the model's. -/
theorem BFaithful : Sound (fun (x : Bounded.View × Model) => ViewGate.check x.1 x.2) ViewRule.BFaithful fun x =>
    ViewGate.viewOf x.2 x.1.target = some x.1 :=
  fun _ h => ViewGate.sound _ _ h

end View

namespace Trace

/-- The trace is of the model. -/
theorem XModel : Sound (fun (x : Trace.Trace × Model) => TraceGate.gate x.1 x.2) TraceRule.XModel fun x =>
    TraceGate.ModelOk x.1 x.2 :=
  fun _ h => (TraceGate.trace_gate_sound _ _ h).1

/-- Every span names an element of the model. -/
theorem XElement : Sound (fun (x : Trace.Trace × Model) => TraceGate.gate x.1 x.2) TraceRule.XElement fun x =>
    ∀ p ∈ TraceGate.spansOf x.1, TraceGate.ElementOk x.1 x.2 p :=
  fun _ h => (TraceGate.trace_gate_sound _ _ h).2.1

/-- Every span has lines. -/
theorem XLines : Sound (fun (x : Trace.Trace × Model) => TraceGate.gate x.1 x.2) TraceRule.XLines fun x =>
    ∀ p ∈ TraceGate.spansOf x.1, TraceGate.LinesOk p :=
  fun _ h => (TraceGate.trace_gate_sound _ _ h).2.2.1

/-- Each line has one element at most. -/
theorem XOrder : Sound (fun (x : Trace.Trace × Model) => TraceGate.gate x.1 x.2) TraceRule.XOrder fun x =>
    TraceGate.InOrder x.1 :=
  fun _ h => (TraceGate.trace_gate_sound _ _ h).2.2.2

end Trace

namespace Procedure

/-- The procedures are those of the model, each doing what the transitions of its
event do, for every object, arguments and world. -/
theorem PRefines : Sound (fun (x : Bounded.View × Model × Procedure.Procedures) => Procedures.check x.1 x.2.1 x.2.2) ProcedureRule.PRefines fun x =>
    ∀ mach ∈ x.2.2.machines, ∀ p ∈ mach.procedures,
      ∃ e : Bounded.Event, p = Procedures.procedure x.2.1 e ∧
        ∀ (w : Refinement.World) (o : Refinement.Obj) (env : Refinement.Env),
          Refinement.perform w p o env
            = Refinement.fire w (Procedures.moves x.2.1 e.transitions) o env :=
  fun x h => by
    show ∀ mach ∈ x.2.2.machines, _
    rw [show x.2.2 = _ from Procedures.sound _ _ _ h]
    exact Refinement.ofView_refines _ _

end Procedure

namespace Language

/-- Every word is listed once. -/
theorem LUnique : Sound LanguageGate.gate LanguageRule.LUnique fun l =>
    ∀ s ∈ LanguageGate.spellings l, LanguageGate.once (LanguageGate.spellings l) s :=
  fun _ h => (LanguageGate.language_gate_sound _ h).1

/-- Every word is spelled canonically. -/
theorem LSpelling : Sound LanguageGate.gate LanguageRule.LSpelling fun l =>
    ∀ w ∈ LanguageGate.words l, LanguageGate.SpellingOk w :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.1

/-- Every word is used by a kind of text. -/
theorem LGrammars : Sound LanguageGate.gate LanguageRule.LGrammars fun l =>
    ∀ w ∈ LanguageGate.words l, LanguageGate.GrammarsOk w :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.2.1

/-- The type words are the types of the IR. -/
theorem LTypes : Sound LanguageGate.gate LanguageRule.LTypes fun l =>
    Language.Language.theTypeWordsAreTheTypesOfTheIr l :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.2.2.1

/-- The value words are true and false. -/
theorem LValues : Sound LanguageGate.gate LanguageRule.LValues fun l =>
    Language.Language.theValueWordsAreTrueAndFalse l :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.2.2.2.1

/-- Every tolerated phrase is listed once, and is not its canonical phrase. -/
theorem LTolerated : Sound LanguageGate.gate LanguageRule.LTolerated fun l =>
    ∀ t ∈ LanguageGate.tolerances l, LanguageGate.TolOk l t :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.2.2.2.2.1

/-- Canonical phrases are made of words of the language. -/
theorem LCanonical : Sound LanguageGate.gate LanguageRule.LCanonical fun l =>
    ∀ t ∈ LanguageGate.tolerances l, LanguageGate.CanonOk l t :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.2.2.2.2.2.1

/-- Accepted phrases do not chain. -/
theorem LAccepted : Sound LanguageGate.gate LanguageRule.LAccepted fun l =>
    ∀ t ∈ LanguageGate.tolerances l, LanguageGate.AcceptedOk l t :=
  fun _ h => (LanguageGate.language_gate_sound _ h).2.2.2.2.2.2.2

end Language

namespace Assembly

/-- Every model has its own name. -/
theorem AUnique : Sound AssemblyGate.check AssemblyRule.AUnique fun ms =>
    ∀ m ∈ ms, AssemblyGate.UniqueOk ms m :=
  fun _ h => (AssemblyGate.assembly_gate_sound _ h).1

/-- Every model used is another of the assembly. -/
theorem AUses : Sound AssemblyGate.check AssemblyRule.AUses fun ms =>
    ∀ p ∈ AssemblyGate.usePairs ms, AssemblyGate.UsesOk ms p :=
  fun _ h => (AssemblyGate.assembly_gate_sound _ h).2.1

/-- No library is a model of the assembly. -/
theorem ALibrary : Sound AssemblyGate.check AssemblyRule.ALibrary fun ms =>
    ∀ p ∈ AssemblyGate.libraryPairs ms, AssemblyGate.LibraryOk ms p :=
  fun _ h => (AssemblyGate.assembly_gate_sound _ h).2.2

/-- The model depends on itself. -/
theorem ACycle : Finding AssemblyGate.advice AssemblyRule.ACycle fun ms d =>
    AssemblyGate.Reaches ms d.element d.element := by
  intro ms d hd _
  obtain ⟨t, rfl, h⟩ := AssemblyGate.advice_sound ms d hd
  exact h

end Assembly

namespace Grammar

/-- The start is a rule. -/
theorem GStart : Sound GrammarGate.gate GrammarRule.GStart fun g =>
    Grammars.BnfGrammar.theStartIsARule g :=
  fun _ h => (GrammarGate.grammar_gate_sound _ h).1

/-- Every symbol is a terminal or a rule. -/
theorem GUndefined : Sound GrammarGate.gate GrammarRule.GUndefined fun g =>
    ∀ q ∈ GrammarGate.symbolsOf g, Grammars.BnfGrammar.everySymbolIsDefined g q.1 q.2 :=
  fun _ h => (GrammarGate.grammar_gate_sound _ h).2.1

/-- No rule is a terminal. -/
theorem GTerminal : Sound GrammarGate.gate GrammarRule.GTerminal fun g =>
    ∀ p ∈ g.productions.toList, Grammars.BnfGrammar.terminalsAreNotRules g p :=
  fun _ h => (GrammarGate.grammar_gate_sound _ h).2.2.1

/-- The uses are those of the productions. -/
theorem GUses : Sound GrammarGate.gate GrammarRule.GUses fun g =>
    Grammars.BnfGrammar.usesAreThoseOfTheProductions g :=
  fun _ h => (GrammarGate.grammar_gate_sound _ h).2.2.2.1

/-- Every rule is reached from the start. -/
theorem GUnreachable : Sound GrammarGate.gate GrammarRule.GUnreachable fun g =>
    ∀ p ∈ g.productions.toList, Grammars.BnfGrammar.everyRuleIsReachable g p :=
  fun _ h => (GrammarGate.grammar_gate_sound _ h).2.2.2.2

end Grammar

end Qed.Proofs
