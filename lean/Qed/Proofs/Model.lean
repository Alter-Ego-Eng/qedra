/-
What each rule of the model gate guarantees (`ModelRule`), a theorem named
after the rule: see `Qed.Proofs`.
-/
import Qed.Proofs.Lemmas
import Qed.Nested

namespace Qed.Proofs.Model
open Qed Qed.IR
open Qed.Diagnostics (ModelRule)

/-- Every name that reaches generated code is an identifier. -/
theorem SIdentifier : Exact errors ModelRule.SIdentifier fun m =>
    (∀ n ∈ Names.named m, Names.ValidName n)
    ∧ ∀ f ∈ m.formats.toList, f.theNameOfATextFormatIsAnIdentifier :=
  ⟨fun _ h => ⟨(gate_accepted h).1.1, (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.1⟩,
    exact_SIdentifier⟩

/-- No synonym has the fault `synonymFault` finds. -/
theorem SSynonym : Sound errors ModelRule.SSynonym fun m =>
    Names.SynonymSpec m :=
  fun _ h => (gate_accepted h).1.2

/-- Every id is used once. -/
theorem SUniqueId : Exact errors ModelRule.SUniqueId fun m =>
    ∀ x ∈ allIds m, (allIds m).count x = 1 :=
  ⟨fun _ h => (gate_accepted h).2.1.1,
    exact_SUniqueId⟩

/-- A superclass is a class. -/
theorem SSuperclass : Exact errors ModelRule.SSuperclass fun m =>
    ∀ c ∈ m.classes.toList, Model.aSuperclassIsAClass m c :=
  ⟨fun _ h => (gate_accepted h).2.1.2.1,
    exact_SSuperclass⟩

/-- No class is a kind of itself. -/
theorem SInheritance : Exact errors ModelRule.SInheritance fun m =>
    ∀ c ∈ m.classes.toList, Model.inheritanceHasNoCircles m c :=
  ⟨fun _ h => (gate_accepted h).2.1.2.2.2.2.2,
    exact_SInheritance⟩

/-- Every attribute's type is one of the model's. -/
theorem STypeResolves : Exact errors ModelRule.STypeResolves fun m =>
    ∀ a ∈ allAttrs m, Structure.TypeRefResolves m a.type :=
  ⟨fun _ h => fun a ha => ((gate_accepted h).2.1.2.2.1 a ha).1,
    exact_STypeResolves⟩

/-- Every multiplicity is a range. -/
theorem SMultiplicity : Exact errors ModelRule.SMultiplicity fun m =>
    ∀ a ∈ allAttrs m, Structure.MultiplicityOk a.multiplicity :=
  ⟨fun _ h => fun a ha => ((gate_accepted h).2.1.2.2.1 a ha).2,
    exact_SMultiplicity⟩

/-- Every association has two ends. -/
theorem SAssociationEnds : Exact errors ModelRule.SAssociationEnds fun m =>
    ∀ x ∈ m.associations.toList, Association.anAssociationHasTwoEnds x :=
  ⟨fun _ h => (gate_accepted h).2.1.2.2.2.1,
    exact_SAssociationEnds⟩

/-- Every end names a class, with a multiplicity that is a range. -/
theorem SAssociationEnd : Exact errors ModelRule.SAssociationEnd fun m =>
    ∀ x ∈ m.associations.toList, ∀ e ∈ x.ends.toList,
    Model.associationEndsNameClasses m x e ∧ Structure.MultiplicityOk e.multiplicity :=
  ⟨fun _ h => (gate_accepted h).2.1.2.2.2.2.1,
    exact_SAssociationEnd⟩

/-- The initial state is a state. -/
theorem SMInitial : Exact errors ModelRule.SMInitial fun m =>
    ∀ sm ∈ machines m, StateMachines.InitialOk sm :=
  ⟨fun _ h => (gate_accepted h).2.2.1.1,
    exact_SMInitial⟩

/-- Transitions join states. -/
theorem SMEndpoints : Exact errors ModelRule.SMEndpoints fun m =>
    ∀ p ∈ smTransitions m, StateMachines.EndpointsOk p.1 p.2 :=
  ⟨fun _ h => (gate_accepted h).2.2.1.2.1,
    exact_SMEndpoints⟩

/-- Some sequence of transitions leads to every state. -/
theorem SMReachable : Exact errors ModelRule.SMReachable fun m =>
    ∀ p ∈ smStates m, StateMachines.Reachable p.1 p.2.id :=
  ⟨fun _ h => (gate_accepted h).2.2.1.2.2.1,
    exact_SMReachable⟩

/-- Nothing leaves a final state. -/
theorem SMFinalNoExit : Exact errors ModelRule.SMFinalNoExit fun m =>
    ∀ p ∈ smTransitions m, StateMachines.NoExitFromFinal p.1 p.2 :=
  ⟨fun _ h => (gate_accepted h).2.2.1.2.2.2.1,
    exact_SMFinalNoExit⟩

/-- No two transitions without a condition compete. -/
theorem SMDeterministic : Exact errors ModelRule.SMDeterministic fun m =>
    ∀ sm ∈ machines m, StateMachines.Deterministic sm :=
  ⟨fun _ h => (gate_accepted h).2.2.1.2.2.2.2,
    exact_SMDeterministic⟩

/-- Every rule is a well-typed condition (`Ranges.typed_sound`: its value is a truth value). -/
theorem ERuleType : Sound errors ModelRule.ERuleType fun m =>
    (∀ p ∈ Expressions.classInvariants m,
      Expressions.HasType (Expressions.classCtx m p.1 p.2.params.toList) p.2.expr Expressions.boolT) :=
  fun _ h => (gate_accepted h).2.2.2.1.1

/-- Every condition of a transition is a well-typed one. -/
theorem EGuardType : Sound errors ModelRule.EGuardType fun m =>
    (∀ p ∈ Expressions.classTransitions m, ∀ g, p.2.guard = some g →
      Expressions.HasType (Expressions.transitionCtx m p) g Expressions.boolT) :=
  fun _ h => (gate_accepted h).2.2.2.1.2.1

/-- Every condition is well typed, its kind tests included. -/
theorem EKindTest : Sound errors ModelRule.EKindTest fun m =>
    (∀ p ∈ Expressions.classInvariants m,
      Expressions.HasType (Expressions.classCtx m p.1 p.2.params.toList) p.2.expr Expressions.boolT)
    ∧ (∀ p ∈ Expressions.classTransitions m, ∀ g, p.2.guard = some g →
      Expressions.HasType (Expressions.transitionCtx m p) g Expressions.boolT) :=
  fun _ h => ⟨(gate_accepted h).2.2.2.1.1, (gate_accepted h).2.2.2.1.2.1⟩

/-- Every condition is well typed, the attributes read of a kind included. -/
theorem EKindRead : Sound errors ModelRule.EKindRead fun m =>
    (∀ p ∈ Expressions.classInvariants m,
      Expressions.HasType (Expressions.classCtx m p.1 p.2.params.toList) p.2.expr Expressions.boolT)
    ∧ (∀ p ∈ Expressions.classTransitions m, ∀ g, p.2.guard = some g →
      Expressions.HasType (Expressions.transitionCtx m p) g Expressions.boolT) :=
  fun _ h => ⟨(gate_accepted h).2.2.2.1.1, (gate_accepted h).2.2.2.1.2.1⟩

/-- Every effect sets a single attribute of the class, once. -/
theorem EAssignTarget : Sound errors ModelRule.EAssignTarget fun m =>
    (∀ q ∈ Expressions.classAssignments m, ∃ τ,
      (Expressions.transitionCtx m (q.1, q.2.1)).attrType q.2.2.target = some τ)
    ∧ ∀ p ∈ Expressions.classTransitions m, Transition.anAttributeIsSetOnce p.2 :=
  fun _ h => ⟨fun q hq => let ⟨τ, _, h, _⟩ := (gate_accepted h).2.2.2.1.2.2.1 q hq; ⟨τ, h⟩, (gate_accepted h).2.2.2.1.2.2.2⟩

/-- Every value set fits the type of its attribute. -/
theorem EAssignType : Sound errors ModelRule.EAssignType fun m =>
    ∀ q ∈ Expressions.classAssignments m, ∃ τ σ,
    (Expressions.transitionCtx m (q.1, q.2.1)).attrType q.2.2.target = some τ
    ∧ Expressions.HasType (Expressions.transitionCtx m (q.1, q.2.1)) q.2.2.value σ
    ∧ Expressions.Assignable τ σ :=
  fun _ h => (gate_accepted h).2.2.2.1.2.2.1

/-- Only numbers have ranges. -/
theorem RRangeType : Sound errors ModelRule.RRangeType fun m =>
    (∀ a ∈ allAttrs m, ∀ r, a.range = some r → Qed.Types.numeric a.type = true)
    ∧ ∀ q ∈ Ranges.eventParams m, ∀ r, q.2.range = some r → Qed.Types.numeric q.2.type = true :=
  fun _ h => ⟨fun a ha r hr => bounded_numeric ((gate_accepted h).2.2.2.2.1.1 a ha r hr).1,
    fun q hq r hr => bounded_numeric ((gate_accepted h).2.2.2.2.1.2.1 q hq r hr).1⟩

/-- An integer's range has whole bounds, both in it. -/
theorem RRangeBound : Sound errors ModelRule.RRangeBound fun m =>
    (∀ a ∈ allAttrs m, ∀ r, a.range = some r → Ranges.Bounded a.type r)
    ∧ ∀ q ∈ Ranges.eventParams m, ∀ r, q.2.range = some r → Ranges.Bounded q.2.type r :=
  fun _ h => ⟨fun a ha r hr => ((gate_accepted h).2.2.2.2.1.1 a ha r hr).1, fun q hq r hr => ((gate_accepted h).2.2.2.2.1.2.1 q hq r hr).1⟩

/-- A range holds a value. -/
theorem RRangeEmpty : Sound errors ModelRule.RRangeEmpty fun m =>
    (∀ a ∈ allAttrs m, ∀ r, a.range = some r → Ranges.NotEmpty r)
    ∧ ∀ q ∈ Ranges.eventParams m, ∀ r, q.2.range = some r → Ranges.NotEmpty r :=
  fun _ h => ⟨fun a ha r hr => ((gate_accepted h).2.2.2.2.1.1 a ha r hr).2, fun q hq r hr => ((gate_accepted h).2.2.2.2.1.2.1 q hq r hr).2⟩

/-- An initial value is a literal of the attribute's type. -/
theorem RInitialType : Sound errors ModelRule.RInitialType fun m =>
    ∀ a ∈ allAttrs m, ∀ e, a.initial = some e → Ranges.IsLiteral e ∧ a.multiplicity.upper = some 1
    ∧ ∃ σ, Expressions.HasType (Ranges.literalCtx m) e σ ∧ Expressions.Assignable a.type σ :=
  fun _ h => fun a ha e he => let ⟨h1, h2, h3, _⟩ := (gate_accepted h).2.2.2.2.1.2.2.1 a ha e he; ⟨h1, h2, h3⟩

/-- An initial value lies within the range. -/
theorem RInitialRange : Sound errors ModelRule.RInitialRange fun m =>
    ∀ a ∈ allAttrs m, ∀ e, a.initial = some e → ∀ r, a.range = some r → Ranges.LiteralIn r e :=
  fun _ h => fun a ha e he => ((gate_accepted h).2.2.2.2.1.2.2.1 a ha e he).2.2.2

/-- Every value an effect sets, or adds to a list, lies within the range, in every
state where the transition can happen. -/
theorem REffectRange : Sound errors ModelRule.REffectRange fun m =>
    (∀ q ∈ Expressions.classAssignments m, ∀ t r,
      Ranges.rangeFor (Expressions.transitionCtx m (q.1, q.2.1)) q.2.2.target = some (t, r) →
      ∀ ρ, Ranges.Fits (Ranges.ctxBounds (Expressions.transitionCtx m (q.1, q.2.1))) ρ →
      Ranges.GuardHolds ρ q.2.1.guard →
      ∀ w, Ranges.eval ρ q.2.2.value = some w → Ranges.InRange t r w)
    ∧ ∀ q ∈ Lists.classUpdates m, ∀ v t r, q.2.2.op = .Append → q.2.2.value = some v →
      Ranges.rangeFor (Lists.updateCtx m q) q.2.2.target = some (t, r) →
      ∀ ρ, Ranges.Fits (Ranges.ctxBounds (Lists.updateCtx m q)) ρ → Ranges.GuardHolds ρ q.2.1.guard →
      ∀ w, Ranges.eval ρ v = some w → Ranges.InRange t r w :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.1.2.2.2.1, (gate_accepted h).2.2.2.2.2.1.2.2.2.2.2.1⟩

/-- Every calculation that runs, wherever in an expression, fits 32 bits when the
ranges bound it. -/
theorem ROverflow : Sound errors ModelRule.ROverflow fun m =>
    ∀ s ∈ Ranges.baseSites m, ∀ ρ, Ranges.Fits s.bounds ρ → Ranges.GuardHolds ρ s.guard →
    ∀ ρ' n, Ranges.Runs ρ s.expr ρ' n → Ranges.isArithNode n = true →
    ∃ s' ∈ Ranges.sites m, Ranges.Fits (Ranges.refineOpt s'.bounds s'.guard) ρ'
      ∧ n ∈ Ranges.arithTerms s'.expr
      ∧ ∀ i, Ranges.bound (Ranges.refineOpt s'.bounds s'.guard) n = some i →
        ∀ w, Ranges.eval ρ' n = some w → w.isIn Ranges.int32 :=
  fun _ h => (gate_accepted h).2.2.2.2.1.2.2.2.2

/-- So does every count, sum and length. -/
theorem RAggregate : Sound errors ModelRule.RAggregate fun m =>
    ∀ s ∈ Ranges.baseSites m, ∀ ρ, Ranges.Fits s.bounds ρ → Ranges.GuardHolds ρ s.guard →
    ∀ ρ' n, Ranges.Runs ρ s.expr ρ' n → Ranges.isArithNode n = true →
    ∃ s' ∈ Ranges.sites m, Ranges.Fits (Ranges.refineOpt s'.bounds s'.guard) ρ'
      ∧ n ∈ Ranges.arithTerms s'.expr
      ∧ ∀ i, Ranges.bound (Ranges.refineOpt s'.bounds s'.guard) n = some i →
        ∀ w, Ranges.eval ρ' n = some w → w.isIn Ranges.int32 :=
  fun _ h => (gate_accepted h).2.2.2.2.1.2.2.2.2

/-- A new object breaks no rule of its class. -/
theorem RInitialRule : Exact errors ModelRule.RInitialRule fun m =>
    Coherence.Spec m :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.1,
    exact_RInitialRule⟩

/-- Every postcondition is a well-typed condition. -/
theorem PType : Sound errors ModelRule.PType fun m =>
    ∀ q ∈ Post.classPosts m,
    Expressions.HasType (Post.postCtx m (q.1, q.2.1)) q.2.2 Expressions.boolT :=
  fun _ h => fun q hq => ((gate_accepted h).2.2.2.2.2.2.2.2.2.1 q hq).1

/-- Every postcondition holds after its transition. -/
theorem PUnproved : Sound errors ModelRule.PUnproved fun m =>
    ∀ q ∈ Post.classPosts m, ∀ ρ,
    Ranges.Fits (Ranges.ctxBounds (Expressions.transitionCtx m (q.1, q.2.1))) ρ →
    Ranges.GuardHolds ρ q.2.1.guard →
    ∀ b, Ranges.eval (Post.after ρ q.2.1) q.2.2 = some (.bool b) → b = true :=
  fun _ h => fun q hq => ((gate_accepted h).2.2.2.2.2.2.2.2.2.1 q hq).2

/-- Every postcondition is one the gate proves. -/
theorem PUnsupported : Sound errors ModelRule.PUnsupported fun m =>
    ∀ q ∈ Post.classPosts m, ∀ ρ,
    Ranges.Fits (Ranges.ctxBounds (Expressions.transitionCtx m (q.1, q.2.1))) ρ →
    Ranges.GuardHolds ρ q.2.1.guard →
    ∀ b, Ranges.eval (Post.after ρ q.2.1) q.2.2 = some (.bool b) → b = true :=
  fun _ h => fun q hq => ((gate_accepted h).2.2.2.2.2.2.2.2.2.1 q hq).2

/-- Only texts have lengths, of at least one character. -/
theorem RLength : Sound errors ModelRule.RLength fun m =>
    (∀ a ∈ allAttrs m, ∀ n, a.length = some n → Lists.LengthOk a.type n)
    ∧ ∀ q ∈ Lists.eventParams m, ∀ n, q.2.length = some n → Lists.LengthOk q.2.type n :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.2.1.1, (gate_accepted h).2.2.2.2.2.1.2.1⟩

/-- An update changes a list of the class, with a value of its elements' type. -/
theorem EUpdateTarget : Sound errors ModelRule.EUpdateTarget fun m =>
    ∀ q ∈ Lists.classUpdates m, Lists.UpdateTyped (Lists.updateCtx m q) q.2.2 :=
  fun _ h => (gate_accepted h).2.2.2.2.2.1.2.2.1

/-- An update changes a list of the class, with a value of its elements' type. -/
theorem EUpdateType : Sound errors ModelRule.EUpdateType fun m =>
    ∀ q ∈ Lists.classUpdates m, Lists.UpdateTyped (Lists.updateCtx m q) q.2.2 :=
  fun _ h => (gate_accepted h).2.2.2.2.2.1.2.2.1

/-- Adding never exceeds the maximum of the list. -/
theorem RListFull : Sound errors ModelRule.RListFull fun m =>
    ∀ q ∈ Lists.classUpdates m, q.2.2.op = .Append → ∀ x n,
    (Lists.updateCtx m q).listAttr q.2.2.target = some x → Lists.maxOf x = some n →
    ∀ ρ, Ranges.Fits (Ranges.ctxBounds (Lists.updateCtx m q)) ρ → Ranges.GuardHolds ρ q.2.1.guard →
    ∀ xs, ρ.list q.2.2.target = some xs → (xs.length : Int) + Lists.adds q.2.1 q.2.2.target ≤ n :=
  fun _ h => (gate_accepted h).2.2.2.2.2.1.2.2.2.1

/-- A cleared list holds again as many values as it always does. -/
theorem RListEmptied : Sound errors ModelRule.RListEmptied fun m =>
    ∀ q ∈ Lists.classUpdates m, ∀ x k,
    (Lists.updateCtx m q).listAttr q.2.2.target = some x →
    Lists.refilled q.2.2.target q.2.1.updates.toList = some k → x.multiplicity.lower ≤ k :=
  fun _ h => (gate_accepted h).2.2.2.2.2.1.2.2.2.2.1

/-- A text set, added or initial fits its length. -/
theorem RTextLength : Sound errors ModelRule.RTextLength fun m =>
    (∀ q ∈ Expressions.classAssignments m, ∀ n,
      Lists.lengthOf (Expressions.transitionCtx m (q.1, q.2.1)) q.2.2.target = some n →
      ∀ ρ, Ranges.Fits (Ranges.ctxBounds (Expressions.transitionCtx m (q.1, q.2.1))) ρ →
      Ranges.GuardHolds ρ q.2.1.guard →
      ∀ s, Ranges.eval ρ q.2.2.value = some (.text s) → (s.length : Int) ≤ n)
    ∧ (∀ q ∈ Lists.classUpdates m, ∀ v n, q.2.2.op = .Append → q.2.2.value = some v →
      Lists.lengthOf (Lists.updateCtx m q) q.2.2.target = some n →
      ∀ ρ, Ranges.Fits (Ranges.ctxBounds (Lists.updateCtx m q)) ρ → Ranges.GuardHolds ρ q.2.1.guard →
      ∀ s, Ranges.eval ρ v = some (.text s) → (s.length : Int) ≤ n)
    ∧ ∀ a ∈ allAttrs m, ∀ n s, a.length = some n → a.initial = some (.StringLit s) →
      (s.length : Int) ≤ n :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.2.1.2.2.2.2.2.2.1, (gate_accepted h).2.2.2.2.2.1.2.2.2.2.2.2.2.1, (gate_accepted h).2.2.2.2.2.1.2.2.2.2.2.2.2.2⟩

/-- A contract bounds what it takes and gives. -/
theorem BContract : Sound errors ModelRule.BContract fun m =>
    (∀ q ∈ Bridges.opParams m, Bridges.Bounded q.2)
    ∧ (∀ o ∈ Bridges.operations m, o.result.capacity = none)
    ∧ ∀ q ∈ Ranges.eventParams m, q.2.capacity = none :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.2.2.1.1, (gate_accepted h).2.2.2.2.2.2.1.2.1, (gate_accepted h).2.2.2.2.2.2.1.2.2.1⟩

/-- A call names an operation, passes a value of its type for each parameter, and
sets an attribute that nothing else sets. -/
theorem BCall : Sound errors ModelRule.BCall fun m =>
    (∀ q ∈ Bridges.classCalls m, (Bridges.opOf m q.2.2.operation).isSome)
    ∧ (∀ s ∈ Bridges.callSites m, Bridges.TargetOk s ∧ s.call.args.size = s.op.params.size)
    ∧ ∀ a ∈ Bridges.argSites m, a.param.capacity = none →
      ∃ σ, Expressions.HasType a.site.ctx a.arg σ ∧ Expressions.Assignable a.param.type σ :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.2.2.1.2.2.2.1, fun s hs => ⟨(gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.1 s hs,
    (gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.1 s hs⟩,
    (gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.2.2.2.1⟩

/-- Every value passed meets the preconditions of its parameter. -/
theorem BPre : Sound errors ModelRule.BPre fun m =>
    (∀ a ∈ Bridges.argSites m, ∀ ρ, Ranges.Fits (Ranges.ctxBounds a.site.ctx) ρ →
      Ranges.GuardHolds ρ a.site.trans.guard → a.param.capacity = none →
      ∀ x, Bridges.evalArg ρ a.param a.arg = some x → Bridges.ArgPre a.param x)
    ∧ ∀ a ∈ Bridges.argSites m, ∀ c, a.param.capacity = some c →
      Bridges.ListArgOk a.site.ctx a.param c a.arg :=
  fun _ h => ⟨fun a ha _ hB hg hc _ hx => Bridges.arg_meets_pre hc
    ((gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.2.2.2.2.1 a ha hc)
    ((gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.2.2.2.2.2.1 a ha hc) hB hg hx,
    (gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.2.2.2.2.2.2⟩

/-- Every result the contract allows fits the attribute it is set to. -/
theorem BPost : Sound errors ModelRule.BPost fun m =>
    ∀ s ∈ Bridges.callSites m, ∀ v, Bridges.Allowed s.op v →
    ∀ t r, Ranges.rangeFor s.ctx s.call.target = some (t, r) → Ranges.InRange t r v :=
  fun _ h => fun s hs _ hv _ _ hr => Bridges.result_fits ((gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.2.2.1 s hs) hv hr

/-- A refusal is handled exactly where it can happen. -/
theorem BRefusal : Sound errors ModelRule.BRefusal fun m =>
    ∀ s ∈ Bridges.callSites m, s.call.refuse = s.op.refuses :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.1.2.2.2.2.2.2.1

/-- The cases of a body are well typed, and refuse only where the contract does. -/
theorem LBody : Sound errors ModelRule.LBody fun m =>
    (∀ q ∈ Library.libraryParams m, q.2.capacity = none)
    ∧ (∀ s ∈ Library.caseSites m,
        Bridges.OptAll (fun g => Expressions.HasType s.ctx g Expressions.boolT) s.case.condition
        ∧ Bridges.OptAll (fun e => ∃ σ, Expressions.HasType s.ctx e σ
            ∧ Expressions.Assignable s.op.result.type σ) s.case.result
        ∧ (s.case.result = none → s.op.refuses = true)
        ∧ ∀ k, s.case.kind = some k → Library.kindFits m s.op k = true) :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.2.2.2.1.1, fun s hs => ⟨(gate_accepted h).2.2.2.2.2.2.2.1.2.1 s hs,
    (gate_accepted h).2.2.2.2.2.2.2.1.2.2.1 s hs,
    (gate_accepted h).2.2.2.2.2.2.2.1.2.2.2.1 s hs,
    (gate_accepted h).2.2.2.2.2.2.2.1.2.2.2.2.2.2.2.2 s hs⟩⟩

/-- The last case of a body, and only the last, always decides. -/
theorem LCover : Sound errors ModelRule.LCover fun m =>
    (∀ o ∈ Library.libraryOps m,
      Bridges.OptAll (fun c => c.condition = none ∧ c.kind = none) o.cases.toList.getLast?)
    ∧ ∀ o ∈ Library.libraryOps m, ∀ c ∈ o.cases.toList.dropLast, c.condition.isSome ∨ c.kind.isSome :=
  fun _ h => ⟨(gate_accepted h).2.2.2.2.2.2.2.1.2.2.2.2.1, (gate_accepted h).2.2.2.2.2.2.2.1.2.2.2.2.2.1⟩

/-- A body that decides gives a value its contract allows, or refuses where it may. -/
theorem LMeets : Sound errors ModelRule.LMeets fun m =>
    ∀ o ∈ Library.libraryOps m, ∀ ρ, Ranges.Fits (Ranges.ctxBounds (Ranges.opCtx m o)) ρ →
    ∀ r, Library.run ρ o.cases.toList = some r →
    Bridges.OptAll (Bridges.Allowed o) r ∧ (r = none → o.refuses = true) :=
  fun _ h => fun _ ho _ hB _ hr => Library.body_meets ((gate_accepted h).2.2.2.2.2.2.2.1) ho hB hr

/-- What a query selects exists. -/
theorem QSource : Sound errors ModelRule.QSource fun m =>
    ∀ q ∈ m.queries.toList, ∃ Γ, Queries.ctx m q = some Γ :=
  fun _ h => fun q hq => let ⟨Γ, hΓ, _⟩ := (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.1 q hq; ⟨Γ, hΓ⟩

/-- The condition of a query is a well-typed one. -/
theorem QType : Sound errors ModelRule.QType fun m =>
    ∀ q ∈ m.queries.toList, ∃ Γ, Queries.ctx m q = some Γ
    ∧ ∀ g, q.condition = some g → Expressions.HasType Γ g Expressions.boolT :=
  fun _ h => fun q hq => let ⟨Γ, hΓ, h, _⟩ := (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.1 q hq; ⟨Γ, hΓ, h⟩

/-- What the check `Queries.projectionOk` asks. -/
theorem QProjection : Sound errors ModelRule.QProjection fun m =>
    ∀ q ∈ m.queries.toList, ∃ Γ, Queries.ctx m q = some Γ ∧ Queries.projectionOk Γ q = true :=
  fun _ h => fun q hq => let ⟨Γ, hΓ, h⟩ := (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.1 q hq; ⟨Γ, hΓ, h.2.1⟩

/-- What the check `Queries.orderingOk` asks. -/
theorem QOrder : Sound errors ModelRule.QOrder fun m =>
    ∀ q ∈ m.queries.toList, ∃ Γ, Queries.ctx m q = some Γ ∧ Queries.orderingOk Γ q = true :=
  fun _ h => fun q hq => let ⟨Γ, hΓ, h⟩ := (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.1 q hq; ⟨Γ, hΓ, h.2.2.2⟩

/-- What the check `Queries.followsOk` asks. -/
theorem QThrough : Sound errors ModelRule.QThrough fun m =>
    ∀ q ∈ m.queries.toList, Queries.followsOk m q = true :=
  fun _ h => fun q hq => let ⟨_, _, h⟩ := (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.1 q hq; h.2.2.1

/-- What the check `Queries.pageOk` asks. -/
theorem QPage : Sound errors ModelRule.QPage fun m =>
    ∀ q ∈ m.queries.toList, Queries.pageOk q = true :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.2.2.1

/-- What the check `Queries.withOk` asks. -/
theorem QWith : Sound errors ModelRule.QWith fun m =>
    ∀ q ∈ m.queries.toList, Queries.withOk m q = true :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.1.2.2.2

/-- A requirement's name is words. -/
theorem RQName : Exact errors ModelRule.RQName fun m =>
    ∀ r ∈ m.requirements.toList, Requirements.ValidName r.name :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.1.1,
    exact_RQName⟩

/-- No requirement has the id of an earlier one. -/
theorem RQUnique : Exact errors ModelRule.RQUnique fun m =>
    ∀ p ∈ Requirements.earlier m, p.2.id ∉ p.1.map (·.id) :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.1.2.1,
    exact_RQUnique⟩

/-- Every element a requirement names exists. -/
theorem RQElement : Exact errors ModelRule.RQElement fun m =>
    ∀ x ∈ Requirements.named m, x.2 ∈ Requirements.elementIds m :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.1.2.2.1,
    exact_RQElement⟩

/-- A requirement refines earlier ones only. -/
theorem RQOrder : Exact errors ModelRule.RQOrder fun m =>
    ∀ x ∈ Requirements.refinements m, x.2.2 ∈ x.1.map (·.id) :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.1.2.2.2,
    exact_RQOrder⟩

/-- Whenever the first or last element of a list is read, the list is not empty. -/
theorem RListEnd : Sound errors ModelRule.RListEnd fun m =>
    Ends.Spec m :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.1

/-- What the check of the instances asks. -/
theorem IName : Sound errors ModelRule.IName fun m =>
    ∀ i, InstanceGate.Task.name i ∈ InstanceGate.tasks m → InstanceGate.nameOk m i = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem IClass : Sound errors ModelRule.IClass fun m =>
    ∀ i, InstanceGate.Task.cls i ∈ InstanceGate.tasks m → InstanceGate.classOk m i = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem ISlot : Sound errors ModelRule.ISlot fun m =>
    ∀ i, InstanceGate.Task.slots i ∈ InstanceGate.tasks m → InstanceGate.slotsOk m i = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem IType : Sound errors ModelRule.IType fun m =>
    ∀ i s, InstanceGate.Task.slot i s ∈ InstanceGate.tasks m → InstanceGate.slotProblem m i s = none :=
  fun _ h => fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem IRange : Sound errors ModelRule.IRange fun m =>
    ∀ i s, InstanceGate.Task.slot i s ∈ InstanceGate.tasks m → InstanceGate.slotProblem m i s = none :=
  fun _ h => fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem IObject : Sound errors ModelRule.IObject fun m =>
    ∀ i s, InstanceGate.Task.slot i s ∈ InstanceGate.tasks m → InstanceGate.slotProblem m i s = none :=
  fun _ h => fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem IRequired : Sound errors ModelRule.IRequired fun m =>
    ∀ i a, InstanceGate.Task.required i a ∈ InstanceGate.tasks m → InstanceGate.requiredOk i a = true :=
  fun _ h => fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the instances asks. -/
theorem IMultiplicity : Sound errors ModelRule.IMultiplicity fun m =>
    ∀ i far near, InstanceGate.Task.ends i far near ∈ InstanceGate.tasks m → InstanceGate.endsOk m i far = true :=
  fun _ h => fun _ _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- No rule of an instance's class is false for it (`Agreement.instance_eval`: its value
is the one the rule has in the state of the instance). -/
theorem IRule : Sound errors ModelRule.IRule fun m =>
    ∀ i r, InstanceGate.Task.rule i r ∈ InstanceGate.tasks m → InstanceGate.eval m i.name [] r.expr ≠ some (.bool false) :=
  fun _ h => fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- The units of every value agree, as `UnitGate.unitOf` computes them. -/
theorem UMismatch : Sound errors ModelRule.UMismatch fun m =>
    UnitGate.Spec m :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.1

/-- The units of every value agree, as `UnitGate.unitOf` computes them. -/
theorem USet : Sound errors ModelRule.USet fun m =>
    UnitGate.Spec m :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.1

/-- The units of every value agree, as `UnitGate.unitOf` computes them. -/
theorem UConvert : Sound errors ModelRule.UConvert fun m =>
    UnitGate.Spec m :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.1

/-- What the check `PreferenceGate.nameOk` asks. -/
theorem PName : Sound errors ModelRule.PName fun m =>
    ∀ p, PreferenceGate.Task.name p ∈ PreferenceGate.tasks m → PreferenceGate.nameOk m p = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check `PreferenceGate.conditionOk` asks. -/
theorem PCondition : Sound errors ModelRule.PCondition fun m =>
    ∀ p, PreferenceGate.Task.condition p ∈ PreferenceGate.tasks m → PreferenceGate.conditionOk m p = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check `PreferenceGate.weightOk` asks. -/
theorem PWeight : Sound errors ModelRule.PWeight fun m =>
    ∀ p, PreferenceGate.Task.weight p ∈ PreferenceGate.tasks m → PreferenceGate.weightOk p = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check `PreferenceGate.sourceOk` asks. -/
theorem PSource : Sound errors ModelRule.PSource fun m =>
    ∀ p, PreferenceGate.Task.source p ∈ PreferenceGate.tasks m → PreferenceGate.sourceOk p = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check `PreferenceGate.conflictsOk` asks. -/
theorem PConflict : Sound errors ModelRule.PConflict fun m =>
    ∀ p, PreferenceGate.Task.conflicts p ∈ PreferenceGate.tasks m → PreferenceGate.conflictsOk m p = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check `PreferenceGate.fixOk` asks. -/
theorem PFix : Sound errors ModelRule.PFix fun m =>
    ∀ p, PreferenceGate.Task.fix p ∈ PreferenceGate.tasks m → PreferenceGate.fixOk m p = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- Every pattern is well formed, and its name the format's own. -/
theorem SFormat : Sound errors ModelRule.SFormat fun m =>
    ∀ f ∈ m.formats.toList, FormatGate.FormatOk m f :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.1

/-- The rule refuses only a text that none of its format can be. -/
theorem RFormat : Complete errors ModelRule.RFormat fun m =>
    ∀ s ∈ FormatGate.textSites m, FormatGate.Writable m s :=
  complete_RFormat

/-- A value of a kind of text has what the kind says. -/
theorem RKind : Exact errors ModelRule.RKind fun m =>
    ∀ s ∈ FormatGate.textSites m, FormatGate.KindOk m s ∧ FormatGate.DefaultOk m s :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.2.2.1,
    exact_RKind⟩

/-- A minimum length is on a text, at least 1, and not above the maximum. -/
theorem RTextBounds : Exact errors ModelRule.RTextBounds fun m =>
    ∀ s ∈ FormatGate.textSites m, FormatGate.BoundsOk s :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.1,
    exact_RTextBounds⟩

/-- A list parameter holds at least one value and at most its maximum. -/
theorem RListMinimum : Exact errors ModelRule.RListMinimum fun m =>
    ∀ q ∈ FormatGate.listParams m, FormatGate.ListMinimumOk q.2 :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.2.2.2,
    exact_RListMinimum⟩

/-- An object of every class contained exactly once can be made. -/
theorem SContainment : Sound errors ModelRule.SContainment fun m =>
    Containment.Spec m :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1

/-- What the check of the owners asks. -/
theorem SOwners : Sound errors ModelRule.SOwners fun m =>
    ∀ c, Owners.Task.shape c ∈ Owners.tasks m → Owners.shapeOk m c = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- An owned instance is linked to exactly one owner. -/
theorem IOwner : Sound errors ModelRule.IOwner fun m =>
    ∀ i c, Owners.Task.linked i c ∈ Owners.tasks m → (Owners.ownersOf m c i.name).length = 1 :=
  fun _ h => fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the actors asks. -/
theorem SActor : Sound errors ModelRule.SActor fun m =>
    ∀ a, Actors.Task.actor a ∈ Actors.tasks m → Actors.actorOk m a = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the actors asks. -/
theorem SHolder : Sound errors ModelRule.SHolder fun m =>
    ∀ a, Actors.Task.holders a ∈ Actors.tasks m → (a.holders.toList.all (Actors.holderOk m) && Actors.onceOk a) = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the actors asks. -/
theorem SRight : Sound errors ModelRule.SRight fun m =>
    ∀ a, Actors.Task.right a ∈ Actors.tasks m → Actors.rightOk m a = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the check of the actors asks. -/
theorem SCreator : Sound errors ModelRule.SCreator fun m =>
    ∀ a, Actors.Task.creator a ∈ Actors.tasks m → Actors.creatorOk a = true :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- What the checks `Sensitive.markOk` and `Sensitive.paramOk` ask. -/
theorem SSensitive : Sound errors ModelRule.SSensitive fun m =>
    (∀ a, Sensitive.Task.mark a ∈ Sensitive.tasks m → Sensitive.markOk a = true)
    ∧ ∀ e p, Sensitive.Task.param e p ∈ Sensitive.tasks m → Sensitive.paramOk p = true :=
  fun _ h => ⟨fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht, fun _ _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht⟩

/-- The model names a secret nowhere but where it is declared. -/
theorem RSecret : Sound errors ModelRule.RSecret fun m =>
    ∀ a, Sensitive.Task.secret a ∈ Sensitive.tasks m →
    ¬ QedJson.Json.Says Sensitive.declares a.id (QedJson.toJson m) :=
  fun _ h => fun _ ht => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 _ ht

/-- A scenario has a name of its own, an identifier. -/
theorem SCName : Exact errors ModelRule.SCName fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.NameOk m s :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.1, exact_SCName⟩

/-- What `Scenarios.classFault` asks of the class a scenario runs. -/
theorem SCClass : Sound errors ModelRule.SCClass fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.classFault m s = none :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.1

/-- Every requirement a scenario checks is one of the model. -/
theorem SCChecking : Exact errors ModelRule.SCChecking fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.CheckingOk m s :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.1, exact_SCChecking⟩

/-- What `Scenarios.givenFault` asks of the object a scenario starts with. -/
theorem SCGiven : Sound errors ModelRule.SCGiven fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.givenFault m s = none :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.2.1

/-- What `Scenarios.stepFault` asks of each event and its values. -/
theorem SCStep : Sound errors ModelRule.SCStep fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.stepsFault m s = none :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.2.2.1

/-- What `Scenarios.expectFault` asks of what a step expects. -/
theorem SCExpect : Sound errors ModelRule.SCExpect fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.expectsFault m s = none :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.2.2.2.1

/-- Every scenario comes true: run by the semantics of the model, each step does
what the scenario says. -/
theorem SCHolds : Sound errors ModelRule.SCHolds fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.ComesTrue m s :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1.2.2.2.2.2.2

/-- Examples are of one operation that reads no object or of one kind of text,
and are all of them. -/
theorem EXOf : Exact errors ModelRule.EXOf fun m =>
    ∀ x ∈ m.examples.toList, Examples.OfOk m x :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1, exact_EXOf⟩

/-- Every requirement the examples check is one of the model. -/
theorem EXChecking : Exact errors ModelRule.EXChecking fun m =>
    ∀ x ∈ m.examples.toList, Examples.CheckingOk m x :=
  ⟨fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1, exact_EXChecking⟩

/-- What `Examples.valueFault` asks of the values of each example. -/
theorem EXValue : Sound errors ModelRule.EXValue fun m =>
    ∀ x ∈ m.examples.toList, Examples.valueFault m x = none :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1

/-- Every example the gate can run comes true: the cases of the operation give
what it says, or the text is, or is not, of the kind by the meaning of its
pattern. -/
theorem EXHolds : Sound errors ModelRule.EXHolds fun m =>
    ∀ x ∈ m.examples.toList, Examples.Runs m x → Examples.ComesTrue m x :=
  fun _ h => (gate_accepted h).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2

/-- A derived value uses only those written before it. -/
theorem EDerivedOrder : Sound Derived.order ModelRule.EDerivedOrder fun m =>
    ∀ p ∈ Derived.withEarlier [] (Derived.all m), ∀ r ∈ Derived.refs p.2.value, r ∈ p.1 :=
  fun _ h => Derived.order_sound h

/-- No timed transition is left. -/
theorem SMTimed : Sound Derived.untimed ModelRule.SMTimed fun m =>
    ∀ c ∈ m.classes.toList, ∀ sm, c.statemachine = some sm → ∀ t ∈ sm.transitions.toList,
    t.after = none :=
  fun _ h => Derived.untimed_sound h

/-- Inner states are inside a state that starts in one of them, going outwards
and inwards ends, and a final state holds no other. -/
theorem SMNested : Sound Nested.check ModelRule.SMNested fun m =>
    ∀ p ∈ Nested.ownMachines m, ∀ s ∈ p.2.states.toList, Nested.NestedOk p.2 s :=
  fun _ h _ hp => Nested.nested_sound h hp

/-- A transition that stays in its source moves to a state inside it. -/
theorem SMInside : Sound Nested.check ModelRule.SMInside fun m =>
    ∀ p ∈ Nested.ownMachines m, ∀ t ∈ p.2.transitions.toList, Nested.InsideOk p.2 t :=
  fun _ h _ hp => Nested.inside_sound h hp

/-- What follows `when finished` ends, and a new object rests where it starts. -/
theorem SMFinished : Sound Nested.check ModelRule.SMFinished fun m =>
    ∀ p ∈ Nested.ownMachines m,
      (∀ s ∈ p.2.states.toList, Nested.FinishedOk p.2 s) ∧ Nested.StartOk p.2 :=
  fun _ h _ hp => Nested.finished_sound h hp

/-- Each action of an event reads only what is known when it runs. What this
gives is `Qed.Nested.flat_fires`: the flat machine does what the nested one
means. -/
theorem SMSequence : Sound Nested.check ModelRule.SMSequence fun m =>
    ∀ p ∈ Nested.ownMachines m, ∀ q ∈ Nested.leaves p.2, Nested.SequenceOk q.1 q.2.1 q.2.2 :=
  fun _ h _ hp => Nested.sequence_sound h hp

/-- A new object is made with the values its first states set. -/
theorem SMEntered : Sound Nested.check ModelRule.SMEntered fun m =>
    ∀ p ∈ Nested.ownMachines m, Nested.EnteredOk p.1 p.2 :=
  fun _ h _ hp => Nested.entered_sound h hp

/-- Every derived value is well typed. -/
theorem EDerivedType : Sound Derived.types ModelRule.EDerivedType fun m =>
    ∀ p ∈ Derived.all m, ∃ τ, Expressions.HasType (Expressions.classCtx m p.1 []) p.2.value τ :=
  fun _ h => Derived.types_sound h

/-- Every call of a class or a query is of an operation with a body that never
refuses, with one value per parameter. -/
theorem LCall : Sound Calls.shape ModelRule.LCall fun m =>
    (∀ c ∈ m.classes.toList, ∀ k ∈ Calls.found (QedJson.toJson c),
      Calls.CallOk (some c.id) m.operations.toList k)
    ∧ ∀ q ∈ m.queries.toList, ∀ k ∈ Calls.found (QedJson.toJson q),
      Calls.CallOk q.context m.operations.toList k :=
  fun _ h => Calls.shape_sound h

/-- Every call that is evaluated passes values within the parameters. -/
theorem LCallPre : Sound Calls.pre ModelRule.LCallPre fun m =>
    Calls.Spec m :=
  fun m h => Calls.pre_sound m h

/-- Every value passed has the type of its parameter. -/
theorem LCallType : Sound Calls.types ModelRule.LCallType fun m =>
    ∀ s ∈ Calls.typedSites m, ∀ o, m.operations.toList.find? (·.id == s.2.2.1) = some o →
    ∀ x ∈ o.params.toList.zip s.2.2.2,
    ∃ σ, Expressions.HasType s.2.1 x.2 σ ∧ Expressions.Assignable x.1.type σ :=
  fun _ h => Calls.types_sound h

/-- A call an operation makes of itself passes a smaller number, or a part of the
object. -/
theorem LMeasure : Sound Calls.measures ModelRule.LMeasure fun m =>
    (∀ a ∈ Calls.selfCalls m, Calls.isObject a.2.1.type = false → ∀ ρ, Ranges.Fits a.1.bounds ρ →
      ∀ x y, Ranges.eval ρ a.2.2 = some (.int x) →
      Ranges.eval ρ (.ParamRef a.2.1.name) = some (.int y) → x < y)
    ∧ ∀ a ∈ Calls.selfCalls m, Calls.isObject a.2.1.type = true →
      Calls.isPart a.2.1.name (Calls.opParts m a.1.op a.2.1.name) a.2.2 = true :=
  fun m h => ⟨Calls.measure_sound m (append_eq_nil_right h), Calls.part_sound m (append_eq_nil_right h)⟩

/-- Rival transitions are never both possible, when nothing is reported of them. -/
theorem SMExclusive : Sound Exclusive.advice ModelRule.SMExclusive fun m =>
    ∀ p ∈ Exclusive.pairs m, Exclusive.Rivals p.2.1 p.2.2 →
    (p.2.1.guard.isSome ∨ p.2.2.guard.isSome) →
    Exclusive.Exclusive (Expressions.transitionCtx m (p.1, p.2.1)) p.2.1 p.2.2 :=
  fun m h => Exclusive.advice_sound m h

/-- Every requirement is met or refined, when nothing is reported of it. -/
theorem RQUnmet : Sound Requirements.advice ModelRule.RQUnmet fun m =>
    ∀ r ∈ m.requirements.toList, Requirements.Met m r :=
  fun m h => Requirements.advice_sound m h

/-- The gate can run every set of examples, when nothing is reported of it. -/
theorem EXRun : Sound Examples.advice ModelRule.EXRun fun m =>
    ∀ x ∈ m.examples.toList, Examples.Runs m x :=
  fun m h => Examples.advice_sound m h

/-- The transition makes none of the flat machine, which does what the nested
one means: it is never taken. -/
theorem SMPassed : Finding Nested.advice ModelRule.SMPassed fun m d =>
    ∃ p ∈ Nested.ownMachines m, ∃ t ∈ p.2.transitions.toList, d.element = t.id
      ∧ Nested.flatOf p.2 t = [] :=
  fun _ _ h _ => Nested.advice_true h

/-- The state is reached, not final, and nothing leaves it. -/
theorem SMStuck : Finding Coherence.advice ModelRule.SMStuck fun m d =>
    ∃ p ∈ smStates m, d.element = p.2.id ∧ StateMachines.Reachable p.1 p.2.id
    ∧ p.2.final = false ∧ ∀ t ∈ p.1.transitions.toList, t.source ≠ p.2.id :=
  finding_SMStuck

/-- The state is reached, and no final state is reached from it. -/
theorem SMProgress : Finding Coherence.advice ModelRule.SMProgress fun m d =>
    ∃ p ∈ smStates m, d.element = p.2.id ∧ StateMachines.Reachable p.1 p.2.id
    ∧ ¬ Coherence.CanFinish p.1 p.2.id :=
  finding_SMProgress

/-- The condition holds in no state of the class. -/
theorem SMNever : Finding Coherence.advice ModelRule.SMNever fun m d =>
    ∃ p ∈ Expressions.classTransitions m, d.element = p.2.id ∧ ∀ isA ρ,
    Ranges.Fits (Ranges.ctxBounds (Expressions.transitionCtx m p)) ρ →
    Ranges.Typed isA (Expressions.transitionCtx m p) ρ → ¬ Ranges.GuardHolds ρ p.2.guard :=
  finding_SMNever

/-- The rule holds in no state of the class. -/
theorem RNever : Finding Coherence.advice ModelRule.RNever fun m d =>
    ∃ p ∈ Expressions.classInvariants m, d.element = p.2.id ∧ ∀ isA ρ,
    Ranges.Fits (Ranges.ctxBounds (Coherence.ruleCtx m p.1)) ρ →
    Ranges.Typed isA (Coherence.ruleCtx m p.1) ρ → Ranges.eval ρ p.2.expr ≠ some (.bool true) :=
  finding_RNever

/-- The rule holds on no object without the value. -/
theorem RRequired : Finding Optional.advice ModelRule.RRequired fun m d =>
    ∃ s ∈ Optional.sites m, d.element = s.1.2.id ∧ ∀ n env,
    InstanceGate.attrValue m n s.2.id = some .absent →
    InstanceGate.eval m n env s.1.2.expr ≠ some (.bool true) :=
  finding_RRequired

/-- The rule has no truth value on the instance yet. -/
theorem IUnevaluated : Finding gate ModelRule.IUnevaluated fun m d =>
    ∃ i r, InstanceGate.Task.rule i r ∈ InstanceGate.tasks m ∧ d.element = i.name
    ∧ InstanceGate.asBool (InstanceGate.eval m i.name [] r.expr) = none :=
  found_IUnevaluated

end Qed.Proofs.Model
