/-
Which rules each part of the gate reports, and as what: every diagnostic of
`Qed.gate` is an error of one of the rules its part lists, except the warning
I.Unevaluated. So a model that is accepted (no error, warnings or not) has no
diagnostic of any other rule (`accepted_silent`), and a diagnostic of a rule
comes from the parts that list it: what `Qed.Proofs` needs to say what each
rule guarantees.
-/
import Qed.Run

namespace Qed.Proofs
open Qed Qed.IR
open Qed.Diagnostics (ModelRule)

/-- The diagnostic is an error of one of the rules. -/
def Told (rs : List ModelRule) (d : Diagnostic) : Prop :=
  d.severity = .Error ∧ ∃ r ∈ rs, d.rule = Rule.code r

/-- Every diagnostic is an error of one of the rules. -/
def Tells (rs : List ModelRule) (ds : List Diagnostic) : Prop := ∀ d ∈ ds, Told rs d

theorem tells_nil (rs : List ModelRule) : Tells rs [] := by intro d h; cases h

theorem tells_append {rs : List ModelRule} {a b : List Diagnostic} (ha : Tells rs a)
    (hb : Tells rs b) : Tells rs (a ++ b) := by
  intro d h
  rcases List.mem_append.mp h with h | h
  · exact ha d h
  · exact hb d h

theorem tells_report {α : Type} {rs : List ModelRule} {xs : List α} {check : α → Option Diagnostic}
    (h : ∀ x d, check x = some d → Told rs d) : Tells rs (report xs check) := by
  intro d hd
  obtain ⟨x, _, hx⟩ := List.mem_filterMap.mp hd
  exact h x d hx

theorem tells_flatMap {α : Type} {rs : List ModelRule} {xs : List α} {f : α → List Diagnostic}
    (h : ∀ x, Tells rs (f x)) : Tells rs (xs.flatMap f) := by
  intro d hd
  obtain ⟨x, _, hx⟩ := List.mem_flatMap.mp hd
  exact h x d hx

theorem tells_ite {P : Prop} [Decidable P] {rs : List ModelRule} {a b : List Diagnostic}
    (ha : Tells rs a) (hb : Tells rs b) : Tells rs (if P then a else b) := by
  split
  · exact ha
  · exact hb

/-- The diagnostics of a check function, by its definition: each is made by
`err` with one of the rules. -/
syntax "tells" "[" ident,* "]" : tactic
macro_rules
  | `(tactic| tells [$fs,*]) => `(tactic| (
      intro x d h
      simp only [$[$fs:ident],*, require] at h
      repeat' split at h
      all_goals first
        | (cases h; done)
        | (simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, _, by simp, rfl⟩)))

open Qed.Diagnostics.ModelRule

theorem require_some {P : Prop} [Decidable P] {d e : Diagnostic} (h : require P d = some e) : d = e := by
  unfold require at h
  split at h
  · cases h
  · cases h; rfl

theorem names_tells (m : Model) : Tells [SIdentifier, SSynonym] (Names.check m) :=
  tells_append (tells_report (by tells [Names.nameOk])) (tells_report (by tells [Names.synonymOk]))

theorem structure_tells (m : Model) : Tells [SUniqueId, SSuperclass, STypeResolves, SMultiplicity,
    SAssociationEnds, SAssociationEnd, SInheritance] (Structure.check m) := by
  unfold Structure.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append ?_ ?_) ?_) ?_) ?_) ?_
  · exact tells_ite (tells_nil _) (tells_report (by tells [Structure.uniqueId]))
  · exact tells_report (by tells [Structure.superclassResolves])
  · refine tells_report ?_
    intro a d h
    unfold Structure.attributeOk at h
    split at h
    next e he => cases h; rw [← require_some he]; exact ⟨rfl, STypeResolves, by simp, rfl⟩
    next => rw [← require_some h]; exact ⟨rfl, SMultiplicity, by simp, rfl⟩
  · exact tells_report (by tells [Structure.associationEnds])
  · exact tells_report (by tells [Structure.endOk])
  · exact tells_report (by tells [Structure.inheritanceOk])

theorem machines_tells (m : Model) : Tells [SMInitial, SMEndpoints, SMReachable, SMFinalNoExit,
    SMDeterministic] (StateMachines.check m) := by
  unfold StateMachines.check
  refine tells_append (tells_append (tells_append (tells_append ?_ ?_) ?_) ?_) ?_
  · exact tells_report (by tells [StateMachines.initialExists])
  · exact tells_report (by tells [StateMachines.endpoints])
  · exact tells_report (by tells [StateMachines.reachable])
  · exact tells_report (by tells [StateMachines.noExitFromFinal])
  · refine tells_flatMap fun sm => ?_
    unfold StateMachines.deterministic
    refine tells_ite (tells_nil _) ?_
    simp only
    split
    · intro d h; rw [List.mem_singleton] at h; subst h; exact ⟨rfl, _, by simp, rfl⟩
    · intro d h
      obtain ⟨u, _, rfl⟩ := List.mem_map.mp h
      exact ⟨rfl, _, by simp, rfl⟩

/-- The rule of an ill-typed condition is one of kinds, or the one given. -/
theorem blame_rule (Γ : Expressions.Ctx) : ∀ e r, (Expressions.blame Γ e).1 = some r →
    r = EKindRead ∨ r = EKindTest := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) generalizing Γ with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Unary op x ih =>
    intro r h
    simp only [Expressions.blame] at h
    repeat' split at h
    all_goals first | (cases h; done) | exact ih Γ r h
  | Binary op l r ihl ihr =>
    intro r h
    simp only [Expressions.blame] at h
    repeat' split at h
    all_goals first | (cases h; done) | exact ihl _ r h | exact ihr _ r h
  | Choice c a b ihc iha ihb =>
    intro r h
    simp only [Expressions.blame] at h
    repeat' split at h
    all_goals first | (cases h; done) | exact ihc _ r h | exact iha _ r h | exact ihb _ r h
  | Presence v p ih => intro r h; exact ih _ r h
  | Member o a ih =>
    intro r h
    simp only [Expressions.blame] at h
    repeat' split at h
    all_goals first
      | (cases h; done) | exact ih _ r h | (cases h; exact .inl rfl)
  | KindTest v k ih =>
    intro r h
    simp only [Expressions.blame] at h
    repeat' split at h
    all_goals first
      | (cases h; done) | exact ih _ r h | (cases h; exact .inr rfl)
  | _ => intro r h; simp [Expressions.blame] at h

theorem ruleOf_rule (Γ : Expressions.Ctx) (e : Expr) (dflt : ModelRule) :
    Expressions.ruleOf Γ e dflt ∈ [dflt, EKindRead, EKindTest] := by
  unfold Expressions.ruleOf
  split
  · cases h : (Expressions.blame Γ e).1 with
    | none => simp
    | some r => rcases blame_rule Γ e r h with rfl | rfl <;> simp
  · simp

theorem expressions_tells (m : Model) : Tells [ERuleType, EGuardType, EAssignTarget, EAssignType,
    EKindRead, EKindTest] (Expressions.check m) := by
  have kinds : ∀ {Γ e dflt a b c}, dflt ∈ [ERuleType, EGuardType] →
      Told [ERuleType, EGuardType, EAssignTarget, EAssignType, EKindRead, EKindTest]
        (err a (Expressions.ruleOf Γ e dflt) b c) := by
    intro Γ e dflt a b c h
    refine ⟨rfl, _, ?_, rfl⟩
    have := ruleOf_rule Γ e dflt
    simp only [List.mem_cons, List.not_mem_nil, or_false] at this h ⊢
    rcases this with this | this | this <;> rw [this]
    · rcases h with h | h <;> rw [h] <;> simp
    · simp
    · simp
  unfold Expressions.check
  refine tells_append (tells_append (tells_append ?_ ?_) ?_) ?_
  · refine tells_report ?_
    intro p d h
    simp only [Expressions.invariantOk, Expressions.invariantCheck] at h
    split at h
    · cases h
    · simp only [Option.some.injEq] at h; subst h; exact kinds (by simp)
  · refine tells_report ?_
    intro p d h
    simp only [Expressions.guardOk] at h
    repeat' split at h
    · cases h
    · cases h
    · simp only [Option.some.injEq] at h; subst h; exact kinds (by simp)
  · exact tells_report (by tells [Expressions.assignOk, Expressions.assignCheck])
  · exact tells_report (by tells [Expressions.setOnce])

theorem ranges_tells (m : Model) : Tells [RRangeType, RRangeBound, RRangeEmpty, RInitialType,
    RInitialRange, REffectRange, RAggregate, ROverflow] (Ranges.check m) := by
  unfold Ranges.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append ?_ ?_) ?_) ?_) ?_) ?_
  · exact tells_report (by tells [Ranges.rangeOk, Ranges.wellFormedCheck])
  · exact tells_report (by tells [Ranges.paramRangeOk, Ranges.wellFormedCheck])
  · exact tells_report (by tells [Ranges.initialOk, Ranges.initialCheck])
  · exact tells_report (by tells [Ranges.effectOk, Ranges.effectCheck])
  · exact tells_report (by tells [Ranges.effectOk, Ranges.effectCheck])
  · exact tells_report (by tells [Ranges.overflowOk, Ranges.overflowDiag])

theorem lists_tells (m : Model) : Tells [RLength, EUpdateTarget, EUpdateType, RListFull,
    RListEmptied, REffectRange, RTextLength] (Lists.check m) := by
  unfold Lists.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append (tells_append
    (tells_append (tells_append ?_ ?_) ?_) ?_) ?_) ?_) ?_) ?_) ?_
  · exact tells_report (by tells [Lists.attrLengthOk, Lists.lengthCheck])
  · exact tells_report (by tells [Lists.paramLengthOk, Lists.lengthCheck])
  · exact tells_report (by tells [Lists.updateOk, Lists.updateCheck])
  · exact tells_report (by tells [Lists.fullOk, Lists.fullCheck])
  · exact tells_report (by tells [Lists.emptiedOk])
  · exact tells_report (by tells [Lists.elementOk, Ranges.effectCheck])
  · exact tells_report (by tells [Lists.textOk, Lists.textCheck])
  · exact tells_report (by tells [Lists.addedTextOk])
  · exact tells_report (by tells [Lists.initialTextOk])

theorem bridges_tells (m : Model) : Tells [BContract, BCall, BRefusal, BPost, BPre]
    (Bridges.check m) := by
  unfold Bridges.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append (tells_append
    (tells_append (tells_append (tells_append (tells_append (tells_append ?_ ?_) ?_) ?_) ?_) ?_)
      ?_) ?_) ?_) ?_) ?_) ?_
  · exact tells_report (by tells [Bridges.boundedOk])
  · exact tells_report (by tells [Bridges.resultOneOk])
  · exact tells_report (by tells [Bridges.eventParamOk])
  · exact tells_report (by tells [Bridges.opFoundOk])
  · exact tells_report (by tells [Bridges.targetOk])
  · exact tells_report (by tells [Bridges.arityOk])
  · exact tells_report (by tells [Bridges.refusalOk])
  · exact tells_report (by tells [Bridges.postOk])
  · exact tells_report (by tells [Bridges.argTypeOk])
  · exact tells_report (by tells [Bridges.argRangeOk, Bridges.argRangeCheck])
  · exact tells_report (by tells [Bridges.argLengthOk, Bridges.argLengthCheck])
  · exact tells_report (by tells [Bridges.argListOk])

theorem library_tells (m : Model) : Tells [LBody, LCover, LMeets] (Library.check m) := by
  unfold Library.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append (tells_append
    (tells_append (tells_append ?_ ?_) ?_) ?_) ?_) ?_) ?_) ?_) ?_
  · exact tells_report (by tells [Library.paramOk])
  · exact tells_report (by tells [Library.conditionOk])
  · exact tells_report (by tells [Library.resultTypeOk])
  · exact tells_report (by tells [Library.refusalOk])
  · exact tells_report (by tells [Library.lastOk])
  · exact tells_report (by tells [Library.earlyOk])
  · exact tells_report (by tells [Library.rangeMeetsOk])
  · exact tells_report (by tells [Library.textMeetsOk])
  · exact tells_report (by tells [Library.kindOk])

theorem coherence_tells (m : Model) : Tells [RInitialRule] (Coherence.check m) :=
  tells_report (by tells [Coherence.initialRule])

theorem post_tells (m : Model) : Tells [PType, PUnsupported, PUnproved] (Post.check m) :=
  tells_report (by tells [Post.postCheck])

theorem queries_tells (m : Model) : Tells [QThrough, QSource, QOrder, QType, QProjection, RRangeType,
    RRangeBound, RRangeEmpty, QPage, QWith] (Queries.check m) := by
  unfold Queries.check
  refine tells_append (tells_append (tells_append ?_ ?_) ?_) ?_
  · exact tells_report (by tells [Queries.queryOk])
  · exact tells_report (by tells [Queries.paramOk, Ranges.wellFormedCheck])
  · exact tells_report (by tells [Queries.pageCheck])
  · exact tells_report (by tells [Queries.withCheck])

theorem requirements_tells (m : Model) : Tells [RQName, RQUnique, RQElement, RQOrder]
    (Requirements.check m) := by
  unfold Requirements.check
  refine tells_append (tells_append (tells_append ?_ ?_) ?_) ?_
  · exact tells_report (by tells [Requirements.nameOk])
  · exact tells_report (by tells [Requirements.uniqueOk])
  · exact tells_report (by tells [Requirements.elementOk])
  · exact tells_report (by tells [Requirements.orderOk])

theorem ends_tells (m : Model) : Tells [RListEnd] (Ends.check m) := by
  unfold Ends.check
  refine tells_append (tells_report (by tells [Ends.endOk])) ?_
  intro d h
  unfold Ends.followedCheck at h
  simp only at h
  split at h
  · cases h
  · rw [List.mem_singleton] at h; subst h; exact ⟨rfl, _, by simp, rfl⟩

theorem units_tells (m : Model) : Tells [UConvert, USet, UMismatch] (UnitGate.check m) :=
  tells_report (by tells [UnitGate.taskCheck])

theorem preferences_tells (m : Model) : Tells [PName, PCondition, PWeight, PSource, PConflict, PFix]
    (PreferenceGate.check m) :=
  tells_report (by tells [PreferenceGate.taskCheck])

theorem formats_tells (m : Model) : Tells [SFormat, SIdentifier, RTextBounds, RFormat, RKind,
    RListMinimum] (FormatGate.check m) := by
  unfold FormatGate.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append ?_ ?_) ?_) ?_) ?_) ?_
  · exact tells_report (by tells [FormatGate.formatOk])
  · exact tells_report (by tells [FormatGate.nameOk])
  · exact tells_report (by tells [FormatGate.boundsOk])
  · exact tells_report (by tells [FormatGate.writtenCheck])
  · exact tells_report (by tells [FormatGate.kindOk])
  · exact tells_report (by tells [FormatGate.listMinimumOk])

theorem containment_tells (m : Model) : Tells [SContainment] (Containment.check m) :=
  tells_report (by tells [Containment.attrOk])

theorem owners_tells (m : Model) : Tells [SOwners, IOwner] (Owners.check m) :=
  tells_report (by tells [Owners.taskCheck])

theorem actors_tells (m : Model) : Tells [SCreator, SActor, SHolder, SRight] (Actors.check m) :=
  tells_report (by tells [Actors.taskCheck])

theorem sensitive_tells (m : Model) : Tells [SSensitive, RSecret] (Sensitive.check m) :=
  tells_report (by tells [Sensitive.taskCheck])

theorem scenarios_tells (m : Model) : Tells [SCName, SCClass, SCChecking, SCGiven, SCStep, SCExpect,
    SCHolds] (Scenarios.check m) := by
  unfold Scenarios.check
  refine tells_append (tells_append (tells_append (tells_append (tells_append (tells_append
    ?_ ?_) ?_) ?_) ?_) ?_) ?_
  · exact tells_report (by tells [Scenarios.nameCheck])
  · exact tells_report (by tells [Scenarios.classCheck])
  · exact tells_report (by tells [Scenarios.checkingCheck])
  · exact tells_report (by tells [Scenarios.givenCheck])
  · exact tells_report (by tells [Scenarios.stepCheck])
  · exact tells_report (by tells [Scenarios.expectCheck])
  · exact tells_report (by tells [Scenarios.holdsCheck])

theorem examples_tells (m : Model) : Tells [EXOf, EXChecking, EXValue, EXHolds] (Examples.check m) := by
  unfold Examples.check
  refine tells_append (tells_append (tells_append ?_ ?_) ?_) ?_
  · exact tells_report (by tells [Examples.ofCheck])
  · exact tells_report (by tells [Examples.checkingCheck])
  · exact tells_report (by tells [Examples.valueCheck])
  · exact tells_report (by tells [Examples.holdsCheck])

end Qed.Proofs
