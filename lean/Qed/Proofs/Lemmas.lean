/-
Lemmas of `Qed.Proofs.Model`: a diagnostic names its rule (`code_inj`), and
comes from the part of the gate that reports the rule (`part_of`). So for an
exact rule, what the part found at fault is a counterexample of the rule's
property, and for a finding it is what the warning says.
-/
import Qed.Proofs.Basic
import Qed.Gate.Formats.Lengths

namespace Qed.Proofs.Model
open Qed Qed.IR
open Qed.Diagnostics (ModelRule)
open Qed.Diagnostics.ModelRule

/-! ## Rules and their names -/

-- Rules are compared by their decidable equality, not the derived `BEq`.
attribute [-instance] Qed.Diagnostics.instBEqModelRule

def ofCode (s : String) : Option ModelRule := ModelRule.all.find? fun r => Rule.code r == s

theorem ofCode_code : ∀ r : ModelRule, ofCode (Rule.code r) = some r := by
  have h : ∀ r ∈ ModelRule.all, ofCode (Rule.code r) = some r := by decide +kernel
  intro r
  exact h r (by cases r <;> decide)

/-- Two rules with one name are one rule. -/
theorem code_inj {a b : ModelRule} (h : Rule.code a = Rule.code b) : a = b := by
  have := ofCode_code a
  rw [h, ofCode_code b] at this
  exact (Option.some.inj this).symm

theorem bounded_numeric {t : TypeRef} {r : Range} (h : Ranges.Bounded t r) :
    Qed.Types.numeric t = true := by
  unfold Ranges.Bounded Qed.Types.bounds at h
  cases t with
  | PrimTypeRef p => cases p <;> first | rfl | (simp at h)
  | _ => simp at h

/-! ## Where a diagnostic comes from -/

theorem slot_rule {m : Model} {i : Qed.Instances.Instance} {s : Qed.Instances.Slot} {r : ModelRule}
    {msg : String} (h : InstanceGate.slotProblem m i s = some (r, msg)) :
    r ∈ [IType, IRange, IObject] := by
  unfold InstanceGate.slotProblem at h
  simp only at h
  repeat' split at h
  all_goals first
    | (cases h; done)
    | (simp only [Option.some.injEq, Prod.mk.injEq] at h; obtain ⟨rfl, _⟩ := h; decide)

/-- The rules of a part of the gate, whatever their severity. -/
def Rules (rs : List ModelRule) (ds : List Diagnostic) : Prop :=
  ∀ d ∈ ds, ∃ r ∈ rs, d.rule = Rule.code r

theorem told_rules {rs : List ModelRule} {ds : List Diagnostic} (h : Tells rs ds) : Rules rs ds :=
  fun d hd => (h d hd).2

theorem instances_rules (m : Model) : Rules [IName, IClass, ISlot, IType, IRange, IObject, IRequired,
    IMultiplicity, IRule, IUnevaluated] (InstanceGate.check m) := by
  intro d hd
  obtain ⟨t, _, h⟩ := List.mem_filterMap.mp hd
  cases t with
  | name _ | cls _ | slots _ | required _ _ | ends _ _ _ =>
    simp only [InstanceGate.taskCheck] at h
    rw [← require_some h]
    exact ⟨_, by first | exact List.mem_cons_self .. | decide, rfl⟩
  | slot i s =>
    simp only [InstanceGate.taskCheck] at h
    split at h
    next => cases h
    next r msg hs =>
      simp only [Option.some.injEq] at h
      subst h
      have := slot_rule hs
      refine ⟨r, ?_, rfl⟩
      simp only [List.mem_cons, List.not_mem_nil, or_false] at this ⊢
      rcases this with rfl | rfl | rfl <;> simp
  | rule i r =>
    simp only [InstanceGate.taskCheck] at h
    split at h
    next => cases h
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨IRule, by decide, rfl⟩
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨IUnevaluated, by decide, rfl⟩

/-- The parts of the gate, each with its rules. -/
def parts (m : Model) : List (List ModelRule × List Diagnostic) :=
  [([SIdentifier, SSynonym], Names.check m),
   ([SUniqueId, SSuperclass, STypeResolves, SMultiplicity, SAssociationEnds, SAssociationEnd,
     SInheritance], Structure.check m),
   ([SMInitial, SMEndpoints, SMReachable, SMFinalNoExit, SMDeterministic], StateMachines.check m),
   ([ERuleType, EGuardType, EAssignTarget, EAssignType, EKindRead, EKindTest], Expressions.check m),
   ([RRangeType, RRangeBound, RRangeEmpty, RInitialType, RInitialRange, REffectRange, RAggregate,
     ROverflow], Ranges.check m),
   ([RLength, EUpdateTarget, EUpdateType, RListFull, RListEmptied, REffectRange, RTextLength],
     Lists.check m),
   ([BContract, BCall, BRefusal, BPost, BPre], Bridges.check m),
   ([LBody, LCover, LMeets], Library.check m),
   ([RInitialRule], Coherence.check m),
   ([PType, PUnsupported, PUnproved], Post.check m),
   ([QThrough, QSource, QOrder, QType, QProjection, RRangeType, RRangeBound, RRangeEmpty, QPage,
     QWith], Queries.check m),
   ([RQName, RQUnique, RQElement, RQOrder], Requirements.check m),
   ([RListEnd], Ends.check m),
   ([IName, IClass, ISlot, IType, IRange, IObject, IRequired, IMultiplicity, IRule, IUnevaluated],
     InstanceGate.check m),
   ([UConvert, USet, UMismatch], UnitGate.check m),
   ([PName, PCondition, PWeight, PSource, PConflict, PFix], PreferenceGate.check m),
   ([SFormat, SIdentifier, RTextBounds, RFormat, RKind, RListMinimum], FormatGate.check m),
   ([SContainment], Containment.check m), ([SOwners, IOwner], Owners.check m),
   ([SCreator, SActor, SHolder, SRight], Actors.check m), ([SSensitive, RSecret], Sensitive.check m),
   ([SCName, SCClass, SCChecking, SCGiven, SCStep, SCExpect, SCHolds], Scenarios.check m),
   ([EXOf, EXChecking, EXValue, EXHolds], Examples.check m)]

/-- A diagnostic of a rule comes from a part that reports the rule. -/
theorem part_of {m : Model} {d : Diagnostic} {r : ModelRule} (hd : d ∈ gate m)
    (hr : d.rule = Rule.code r) : ∃ p ∈ parts m, d ∈ p.2 ∧ r ∈ p.1 := by
  have rule_in : ∀ {rs : List ModelRule} {ds : List Diagnostic}, Rules rs ds → d ∈ ds → r ∈ rs := by
    intro rs ds h hd
    obtain ⟨r', hr', he⟩ := h d hd
    rw [hr] at he
    rw [code_inj he]; exact hr'
  have hd := List.mem_eraseDups.mp hd
  simp only [List.mem_append] at hd
  have put : ∀ {rs : List ModelRule} {ds : List Diagnostic}, (rs, ds) ∈ parts m → Rules rs ds →
      d ∈ ds → ∃ p ∈ parts m, d ∈ p.2 ∧ r ∈ p.1 :=
    fun hp h hd => ⟨_, hp, hd, rule_in h hd⟩
  rcases hd with (((((((((((((((((((((h | h) | h) | h) | h) | h) | h) | h) | h) | h) | h) | h) | h) | h)
    | h) | h) | h) | h) | h) | h) | h) | h) | h
  · exact put (by simp [parts]) (told_rules (names_tells m)) h
  · exact put (by simp [parts]) (told_rules (structure_tells m)) h
  · exact put (by simp [parts]) (told_rules (machines_tells m)) h
  · exact put (by simp [parts]) (told_rules (expressions_tells m)) h
  · exact put (by simp [parts]) (told_rules (ranges_tells m)) h
  · exact put (by simp [parts]) (told_rules (lists_tells m)) h
  · exact put (by simp [parts]) (told_rules (bridges_tells m)) h
  · exact put (by simp [parts]) (told_rules (library_tells m)) h
  · exact put (by simp [parts]) (told_rules (coherence_tells m)) h
  · exact put (by simp [parts]) (told_rules (post_tells m)) h
  · exact put (by simp [parts]) (told_rules (queries_tells m)) h
  · exact put (by simp [parts]) (told_rules (requirements_tells m)) h
  · exact put (by simp [parts]) (told_rules (ends_tells m)) h
  · exact put (by simp [parts]) (instances_rules m) h
  · exact put (by simp [parts]) (told_rules (units_tells m)) h
  · exact put (by simp [parts]) (told_rules (preferences_tells m)) h
  · exact put (by simp [parts]) (told_rules (formats_tells m)) h
  · exact put (by simp [parts]) (told_rules (containment_tells m)) h
  · exact put (by simp [parts]) (told_rules (owners_tells m)) h
  · exact put (by simp [parts]) (told_rules (actors_tells m)) h
  · exact put (by simp [parts]) (told_rules (sensitive_tells m)) h
  · exact put (by simp [parts]) (told_rules (scenarios_tells m)) h
  · exact put (by simp [parts]) (told_rules (examples_tells m)) h

theorem in_gate {m : Model} {d : Diagnostic} (h : d ∈ errors m) : d ∈ gate m :=
  (List.mem_filter.mp h).1

/-- An error of a rule comes from one of the parts whose lists hold it. -/
theorem in_part {m : Model} {d : Diagnostic} {r : ModelRule} (hd : d ∈ gate m)
    (hr : d.rule = Rule.code r) {P : List Diagnostic → Prop}
    (h : ∀ p ∈ parts m, r ∈ p.1 → P p.2) : ∃ ds, P ds ∧ d ∈ ds := by
  obtain ⟨p, hp, hd, hin⟩ := part_of hd hr
  exact ⟨p.2, h p hp hin, hd⟩

/-- Which parts list the rule: decided part by part. -/
macro "homes" : tactic => `(tactic| (
  simp only [parts, List.forall_mem_cons]
  repeat' apply And.intro
  all_goals first
    | (intro h; exact absurd h (by decide))
    | (intro _; first
        | exact trivial | exact rfl | exact .inl rfl | exact .inr rfl | exact .inl trivial
        | exact .inr trivial)
    | (intro _ h; cases h)
    | exact trivial))

theorem from_part {m : Model} {d : Diagnostic} {r : ModelRule} (hd : d ∈ errors m)
    (hr : d.rule = Rule.code r) {ds : List Diagnostic}
    (h : ∀ p ∈ parts m, r ∈ p.1 → p.2 = ds) : d ∈ ds := by
  obtain ⟨ds', h, hd⟩ := in_part (in_gate hd) hr (P := (· = ds)) h
  exact h ▸ hd

/-! ## Exact rules: what is reported is a counterexample -/

theorem require_not {P : Prop} [Decidable P] {d e : Diagnostic} (h : require P e = some d) : ¬ P := by
  unfold require at h
  split at h
  · cases h
  · assumption

/-- A check of each element whose reports are of one rule, each of an element
without the property: the property does not hold of all. -/
theorem component {α : Type} {xs : List α} {check : α → Option Diagnostic} {P : α → Prop}
    {r : ModelRule} {d : Diagnostic} (hd : d ∈ report xs check)
    (h : ∀ x, check x = some d → d.rule = Rule.code r ∧ ¬ P x) :
    d.rule = Rule.code r ∧ ¬ ∀ x ∈ xs, P x := by
  obtain ⟨x, hx, hc⟩ := List.mem_filterMap.mp hd
  exact ⟨(h x hc).1, fun hP => (h x hc).2 (hP x hx)⟩

/-- Of the rules a part may report, the diagnostic's own. -/
macro "says" h:term "," hr:ident : tactic => `(tactic| (
  have hs := $h
  repeat' (rcases hs with hs | hs)
  all_goals first
    | exact absurd (code_inj (hs.1.symm.trans $hr)) (by decide)
    | exact hs.2))

theorem unique_says {m : Model} {d : Diagnostic} (hd : d ∈ Structure.uniqueIds m) :
    d.rule = Rule.code SUniqueId ∧ ¬ ∀ x ∈ allIds m, (allIds m).count x = 1 := by
  unfold Structure.uniqueIds at hd
  split at hd
  · cases hd
  · obtain ⟨x, hx, h⟩ := List.mem_filterMap.mp hd
    unfold Structure.uniqueId at h
    exact ⟨by rw [← require_some h]; rfl, fun hP => require_not h (hP x (List.mem_eraseDups.mp hx))⟩

theorem ends_says {m : Model} {d : Diagnostic} (hd : d ∈ report (Structure.assocEnds m) (Structure.endOk m)) :
    d.rule = Rule.code SAssociationEnd ∧ ¬ ∀ x ∈ m.associations.toList, ∀ e ∈ x.ends.toList,
      Model.associationEndsNameClasses m x e ∧ Structure.MultiplicityOk e.multiplicity := by
  obtain ⟨p, hp, h⟩ := List.mem_filterMap.mp hd
  unfold Structure.endOk at h
  refine ⟨by rw [← require_some h]; rfl, fun hP => require_not h ?_⟩
  obtain ⟨x, hx, hp⟩ := List.mem_flatMap.mp hp
  obtain ⟨e, he, rfl⟩ := List.mem_map.mp hp
  exact hP x hx e he

/-- What each error of the structural part says: its rule, and that the
property of the rule does not hold. -/
theorem structure_says {m : Model} {d : Diagnostic} (hd : d ∈ Structure.check m) :
    (d.rule = Rule.code SUniqueId ∧ ¬ ∀ x ∈ allIds m, (allIds m).count x = 1)
    ∨ (d.rule = Rule.code SSuperclass ∧ ¬ ∀ c ∈ m.classes.toList, Model.aSuperclassIsAClass m c)
    ∨ (d.rule = Rule.code STypeResolves ∧ ¬ ∀ a ∈ allAttrs m, Structure.TypeRefResolves m a.type)
    ∨ (d.rule = Rule.code SMultiplicity ∧ ¬ ∀ a ∈ allAttrs m, Structure.MultiplicityOk a.multiplicity)
    ∨ (d.rule = Rule.code SAssociationEnds
        ∧ ¬ ∀ x ∈ m.associations.toList, Association.anAssociationHasTwoEnds x)
    ∨ (d.rule = Rule.code SAssociationEnd ∧ ¬ ∀ x ∈ m.associations.toList, ∀ e ∈ x.ends.toList,
        Model.associationEndsNameClasses m x e ∧ Structure.MultiplicityOk e.multiplicity)
    ∨ (d.rule = Rule.code SInheritance
        ∧ ¬ ∀ c ∈ m.classes.toList, Model.inheritanceHasNoCircles m c) := by
  simp only [Structure.check, List.mem_append] at hd
  rcases hd with ((((hd | hd) | hd) | hd) | hd) | hd
  · exact .inl (unique_says hd)
  · refine .inr (.inl (component hd fun x h => ?_))
    unfold Structure.superclassResolves at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · obtain ⟨a, ha, h⟩ := List.mem_filterMap.mp hd
    unfold Structure.attributeOk at h
    split at h
    next e he =>
      cases h
      exact .inr (.inr (.inl ⟨by rw [← require_some he]; rfl, fun hP => require_not he (hP a ha)⟩))
    next =>
      exact .inr (.inr (.inr (.inl ⟨by rw [← require_some h]; rfl, fun hP => require_not h (hP a ha)⟩)))
  · refine .inr (.inr (.inr (.inr (.inl (component hd fun x h => ?_)))))
    unfold Structure.associationEnds at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · exact .inr (.inr (.inr (.inr (.inr (.inl (ends_says hd))))))
  · refine .inr (.inr (.inr (.inr (.inr (.inr (component hd fun x h => ?_))))))
    unfold Structure.inheritanceOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩

theorem exact_SUniqueId : Complete errors SUniqueId fun m =>
    ∀ x ∈ allIds m, (allIds m).count x = 1 := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

theorem exact_SSuperclass : Complete errors SSuperclass fun m =>
    ∀ c ∈ m.classes.toList, Model.aSuperclassIsAClass m c := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

theorem exact_SInheritance : Complete errors SInheritance fun m =>
    ∀ c ∈ m.classes.toList, Model.inheritanceHasNoCircles m c := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

theorem exact_STypeResolves : Complete errors STypeResolves fun m =>
    ∀ a ∈ allAttrs m, Structure.TypeRefResolves m a.type := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

theorem exact_SMultiplicity : Complete errors SMultiplicity fun m =>
    ∀ a ∈ allAttrs m, Structure.MultiplicityOk a.multiplicity := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

theorem exact_SAssociationEnds : Complete errors SAssociationEnds fun m =>
    ∀ x ∈ m.associations.toList, Association.anAssociationHasTwoEnds x := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

theorem exact_SAssociationEnd : Complete errors SAssociationEnd fun m =>
    ∀ x ∈ m.associations.toList, ∀ e ∈ x.ends.toList,
      Model.associationEndsNameClasses m x e ∧ Structure.MultiplicityOk e.multiplicity := by
  intro m d hd hr
  says structure_says (from_part hd hr (by homes) : d ∈ Structure.check m), hr

/-- Reaching a state is reaching it through the transitions' edges. -/
theorem reachable_reaches {sm : StateMachine} {b : Id} (h : StateMachines.Reachable sm b) :
    QedRules.Reaches (sm.transitions.toList.map fun t => (t.source, t.target)) sm.initial b := by
  induction h with
  | initial => exact .refl
  | step t ht _ ih => exact .step (e := (t.source, t.target)) (List.mem_map.mpr ⟨t, ht, rfl⟩) ih

theorem machines_says {m : Model} {d : Diagnostic} (hd : d ∈ StateMachines.check m) :
    (d.rule = Rule.code SMInitial ∧ ¬ ∀ sm ∈ machines m, StateMachines.InitialOk sm)
    ∨ (d.rule = Rule.code SMEndpoints ∧ ¬ ∀ p ∈ smTransitions m, StateMachines.EndpointsOk p.1 p.2)
    ∨ (d.rule = Rule.code SMReachable ∧ ¬ ∀ p ∈ smStates m, StateMachines.Reachable p.1 p.2.id)
    ∨ (d.rule = Rule.code SMFinalNoExit
        ∧ ¬ ∀ p ∈ smTransitions m, StateMachines.NoExitFromFinal p.1 p.2)
    ∨ (d.rule = Rule.code SMDeterministic ∧ ¬ ∀ sm ∈ machines m, StateMachines.Deterministic sm) := by
  simp only [StateMachines.check, List.mem_append] at hd
  rcases hd with (((hd | hd) | hd) | hd) | hd
  · refine .inl (component hd fun x h => ?_)
    unfold StateMachines.initialExists at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inl (component hd fun x h => ?_))
    unfold StateMachines.endpoints at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inr (.inl (component hd fun x h => ?_)))
    unfold StateMachines.reachable at h
    split at h
    · cases h
    · exact ⟨by rw [← require_some h]; rfl, fun hr => require_not h (reachable_reaches hr)⟩
  · refine .inr (.inr (.inr (.inl (component hd fun x h => ?_))))
    unfold StateMachines.noExitFromFinal at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · obtain ⟨sm, hsm, h⟩ := List.mem_flatMap.mp hd
    unfold StateMachines.deterministic at h
    split at h
    next => cases h
    next hn =>
      refine .inr (.inr (.inr (.inr ⟨?_, fun hP => hn (hP sm hsm)⟩)))
      simp only at h
      split at h
      · rw [List.mem_singleton] at h; subst h; rfl
      · obtain ⟨u, _, rfl⟩ := List.mem_map.mp h; rfl

theorem exact_SMInitial : Complete errors SMInitial fun m =>
    ∀ sm ∈ machines m, StateMachines.InitialOk sm := by
  intro m d hd hr
  says machines_says (from_part hd hr (by homes) : d ∈ StateMachines.check m), hr

theorem exact_SMEndpoints : Complete errors SMEndpoints fun m =>
    ∀ p ∈ smTransitions m, StateMachines.EndpointsOk p.1 p.2 := by
  intro m d hd hr
  says machines_says (from_part hd hr (by homes) : d ∈ StateMachines.check m), hr

theorem exact_SMReachable : Complete errors SMReachable fun m =>
    ∀ p ∈ smStates m, StateMachines.Reachable p.1 p.2.id := by
  intro m d hd hr
  says machines_says (from_part hd hr (by homes) : d ∈ StateMachines.check m), hr

theorem exact_SMFinalNoExit : Complete errors SMFinalNoExit fun m =>
    ∀ p ∈ smTransitions m, StateMachines.NoExitFromFinal p.1 p.2 := by
  intro m d hd hr
  says machines_says (from_part hd hr (by homes) : d ∈ StateMachines.check m), hr

theorem exact_SMDeterministic : Complete errors SMDeterministic fun m =>
    ∀ sm ∈ machines m, StateMachines.Deterministic sm := by
  intro m d hd hr
  says machines_says (from_part hd hr (by homes) : d ∈ StateMachines.check m), hr

theorem exact_RInitialRule : Complete errors RInitialRule fun m => Coherence.Spec m := by
  intro m d hd hr
  have hd : d ∈ Coherence.check m := from_part hd hr (by homes)
  refine (component (r := RInitialRule) hd fun x h => ?_).2
  unfold Coherence.initialRule at h
  exact ⟨by rw [← require_some h]; rfl, require_not h⟩

theorem requirements_says {m : Model} {d : Diagnostic} (hd : d ∈ Requirements.check m) :
    (d.rule = Rule.code RQName ∧ ¬ ∀ r ∈ m.requirements.toList, Requirements.ValidName r.name)
    ∨ (d.rule = Rule.code RQUnique ∧ ¬ ∀ p ∈ Requirements.earlier m, p.2.id ∉ p.1.map (·.id))
    ∨ (d.rule = Rule.code RQElement
        ∧ ¬ ∀ x ∈ Requirements.named m, x.2 ∈ Requirements.elementIds m)
    ∨ (d.rule = Rule.code RQOrder
        ∧ ¬ ∀ x ∈ Requirements.refinements m, x.2.2 ∈ x.1.map (·.id)) := by
  simp only [Requirements.check, List.mem_append] at hd
  rcases hd with ((hd | hd) | hd) | hd
  · refine .inl (component hd fun x h => ?_)
    unfold Requirements.nameOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inl (component hd fun x h => ?_))
    unfold Requirements.uniqueOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inr (.inl (component hd fun x h => ?_)))
    unfold Requirements.elementOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inr (.inr (component hd fun x h => ?_)))
    unfold Requirements.orderOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩

theorem exact_RQName : Complete errors RQName fun m =>
    ∀ r ∈ m.requirements.toList, Requirements.ValidName r.name := by
  intro m d hd hr
  says requirements_says (from_part hd hr (by homes) : d ∈ Requirements.check m), hr

theorem exact_RQUnique : Complete errors RQUnique fun m =>
    ∀ p ∈ Requirements.earlier m, p.2.id ∉ p.1.map (·.id) := by
  intro m d hd hr
  says requirements_says (from_part hd hr (by homes) : d ∈ Requirements.check m), hr

theorem exact_RQElement : Complete errors RQElement fun m =>
    ∀ x ∈ Requirements.named m, x.2 ∈ Requirements.elementIds m := by
  intro m d hd hr
  says requirements_says (from_part hd hr (by homes) : d ∈ Requirements.check m), hr

theorem exact_RQOrder : Complete errors RQOrder fun m =>
    ∀ x ∈ Requirements.refinements m, x.2.2 ∈ x.1.map (·.id) := by
  intro m d hd hr
  says requirements_says (from_part hd hr (by homes) : d ∈ Requirements.check m), hr

/-- What a report of one of the examples' exact rules says. -/
theorem examples_say {m : Model} {d : Diagnostic} (hd : d ∈ Examples.check m) :
    (d.rule = Rule.code EXOf → ¬ ∀ x ∈ m.examples.toList, Examples.OfOk m x)
    ∧ (d.rule = Rule.code EXChecking → ¬ ∀ x ∈ m.examples.toList, Examples.CheckingOk m x) := by
  obtain ⟨x, hx, h⟩ : ∃ x ∈ m.examples.toList, Examples.ofCheck m x = some d
      ∨ Examples.checkingCheck m x = some d
      ∨ ∃ r ∈ [EXValue, EXHolds], d.rule = Rule.code r := by
    simp only [Examples.check, List.mem_append, or_assoc] at hd
    rcases hd with hd | hd | hd | hd <;> obtain ⟨x, hx, h⟩ := List.mem_filterMap.mp hd
    · exact ⟨x, hx, .inl h⟩
    · exact ⟨x, hx, .inr (.inl h)⟩
    · unfold Examples.valueCheck at h
      split at h
      · cases h
      · simp only [Option.some.injEq] at h; subst h; exact ⟨x, hx, .inr (.inr ⟨_, by simp, rfl⟩)⟩
    · unfold Examples.holdsCheck at h
      rw [← require_some h]; exact ⟨x, hx, .inr (.inr ⟨_, by simp, rfl⟩)⟩
  rcases h with h | h | ⟨r, hr, h⟩
  · unfold Examples.ofCheck at h
    have he : d.rule = Rule.code EXOf := by rw [← require_some h]; rfl
    exact ⟨fun _ hp => require_not h (hp x hx),
      fun hc => absurd (code_inj (he.symm.trans hc)) (by decide)⟩
  · unfold Examples.checkingCheck at h
    have he : d.rule = Rule.code EXChecking := by rw [← require_some h]; rfl
    exact ⟨fun hc => absurd (code_inj (he.symm.trans hc)) (by decide),
      fun _ hp => require_not h (hp x hx)⟩
  · refine ⟨fun hc => ?_, fun hc => ?_⟩ <;>
      (have he := code_inj (h.symm.trans hc); subst he; exact absurd hr (by decide))

theorem exact_EXOf : Complete errors EXOf fun m =>
    ∀ x ∈ m.examples.toList, Examples.OfOk m x := by
  intro m d hd hr
  exact (examples_say (from_part hd hr (by homes) : d ∈ Examples.check m)).1 hr

theorem exact_EXChecking : Complete errors EXChecking fun m =>
    ∀ x ∈ m.examples.toList, Examples.CheckingOk m x := by
  intro m d hd hr
  exact (examples_say (from_part hd hr (by homes) : d ∈ Examples.check m)).2 hr

/-- What a report of one of the scenarios' exact rules says. -/
theorem scenarios_say {m : Model} {d : Diagnostic} (hd : d ∈ Scenarios.check m) :
    (d.rule = Rule.code SCName → ¬ ∀ s ∈ m.scenarios.toList, Scenarios.NameOk m s)
    ∧ (d.rule = Rule.code SCChecking → ¬ ∀ s ∈ m.scenarios.toList, Scenarios.CheckingOk m s) := by
  obtain ⟨s, hs, h⟩ : ∃ s ∈ m.scenarios.toList, Scenarios.nameCheck m s = some d
      ∨ Scenarios.checkingCheck m s = some d
      ∨ ∃ r ∈ [SCClass, SCGiven, SCStep, SCExpect, SCHolds], d.rule = Rule.code r := by
    simp only [Scenarios.check, List.mem_append, or_assoc] at hd
    rcases hd with hd | hd | hd | hd | hd | hd | hd <;>
      obtain ⟨s, hs, h⟩ := List.mem_filterMap.mp hd
    · exact ⟨s, hs, .inl h⟩
    · unfold Scenarios.classCheck at h
      split at h
      · cases h
      · simp only [Option.some.injEq] at h; subst h; exact ⟨s, hs, .inr (.inr ⟨_, by simp, rfl⟩)⟩
    · exact ⟨s, hs, .inr (.inl h)⟩
    · unfold Scenarios.givenCheck at h
      split at h
      · cases h
      · simp only [Option.some.injEq] at h; subst h; exact ⟨s, hs, .inr (.inr ⟨_, by simp, rfl⟩)⟩
    · unfold Scenarios.stepCheck at h
      split at h
      · cases h
      · simp only [Option.some.injEq] at h; subst h; exact ⟨s, hs, .inr (.inr ⟨_, by simp, rfl⟩)⟩
    · unfold Scenarios.expectCheck at h
      split at h
      · cases h
      · simp only [Option.some.injEq] at h; subst h; exact ⟨s, hs, .inr (.inr ⟨_, by simp, rfl⟩)⟩
    · unfold Scenarios.holdsCheck at h
      rw [← require_some h]; exact ⟨s, hs, .inr (.inr ⟨_, by simp, rfl⟩)⟩
  rcases h with h | h | ⟨r, hr, h⟩
  · unfold Scenarios.nameCheck at h
    have he : d.rule = Rule.code SCName := by rw [← require_some h]; rfl
    exact ⟨fun _ hp => require_not h (hp s hs),
      fun hc => absurd (code_inj (he.symm.trans hc)) (by decide)⟩
  · unfold Scenarios.checkingCheck at h
    have he : d.rule = Rule.code SCChecking := by rw [← require_some h]; rfl
    exact ⟨fun hc => absurd (code_inj (he.symm.trans hc)) (by decide),
      fun _ hp => require_not h (hp s hs)⟩
  · refine ⟨fun hc => ?_, fun hc => ?_⟩ <;>
      (have he := code_inj (h.symm.trans hc); subst he; exact absurd hr (by decide))

theorem exact_SCName : Complete errors SCName fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.NameOk m s := by
  intro m d hd hr
  exact (scenarios_say (from_part hd hr (by homes) : d ∈ Scenarios.check m)).1 hr

theorem exact_SCChecking : Complete errors SCChecking fun m =>
    ∀ s ∈ m.scenarios.toList, Scenarios.CheckingOk m s := by
  intro m d hd hr
  exact (scenarios_say (from_part hd hr (by homes) : d ∈ Scenarios.check m)).2 hr

theorem names_says {m : Model} {d : Diagnostic} (hd : d ∈ Names.check m) :
    (d.rule = Rule.code SIdentifier ∧ ¬ ∀ n ∈ Names.named m, Names.ValidName n)
    ∨ (d.rule = Rule.code SSynonym ∧ ¬ Names.SynonymSpec m) := by
  simp only [Names.check, List.mem_append] at hd
  rcases hd with hd | hd
  · refine .inl (component hd fun x h => ?_)
    unfold Names.nameOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (component hd fun x h => ?_)
    unfold Names.synonymOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩

theorem formats_says {m : Model} {d : Diagnostic} (hd : d ∈ FormatGate.check m) :
    (d.rule = Rule.code SFormat ∧ ¬ ∀ f ∈ m.formats.toList, FormatGate.FormatOk m f)
    ∨ (d.rule = Rule.code SIdentifier
        ∧ ¬ ∀ f ∈ m.formats.toList, f.theNameOfATextFormatIsAnIdentifier)
    ∨ (d.rule = Rule.code RTextBounds ∧ ¬ ∀ s ∈ FormatGate.textSites m, FormatGate.BoundsOk s)
    ∨ (d.rule = Rule.code RFormat ∧ ¬ ∀ s ∈ FormatGate.textSites m, FormatGate.Writable m s)
    ∨ (d.rule = Rule.code RKind
        ∧ ¬ ∀ s ∈ FormatGate.textSites m, FormatGate.KindOk m s ∧ FormatGate.DefaultOk m s)
    ∨ (d.rule = Rule.code RListMinimum
        ∧ ¬ ∀ q ∈ FormatGate.listParams m, FormatGate.ListMinimumOk q.2) := by
  simp only [FormatGate.check, List.mem_append] at hd
  rcases hd with ((((hd | hd) | hd) | hd) | hd) | hd
  · refine .inl (component hd fun x h => ?_)
    unfold FormatGate.formatOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inl (component hd fun x h => ?_))
    unfold FormatGate.nameOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inr (.inl (component hd fun x h => ?_)))
    unfold FormatGate.boundsOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · have ht : Tells [RFormat] (report (FormatGate.textSites m) (FormatGate.writtenCheck m)) :=
      tells_report (by tells [FormatGate.writtenCheck])
    refine .inr (.inr (.inr (.inl (component hd fun x h => ⟨?_, FormatGate.writtenCheck_true h⟩))))
    obtain ⟨_, r, hr, he⟩ := ht d hd
    rw [List.mem_singleton.mp hr] at he; exact he
  · refine .inr (.inr (.inr (.inr (.inl (component hd fun x h => ?_)))))
    unfold FormatGate.kindOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩
  · refine .inr (.inr (.inr (.inr (.inr (component hd fun x h => ?_)))))
    unfold FormatGate.listMinimumOk at h
    exact ⟨by rw [← require_some h]; rfl, require_not h⟩

theorem exact_SIdentifier : Complete errors SIdentifier fun m =>
    (∀ n ∈ Names.named m, Names.ValidName n)
    ∧ ∀ f ∈ m.formats.toList, f.theNameOfATextFormatIsAnIdentifier := by
  intro m d hd hr hP
  obtain ⟨ds, h, hd⟩ := in_part (in_gate hd) hr
    (P := fun ds => ds = Names.check m ∨ ds = FormatGate.check m) (by homes)
  have hn : ¬ ((∀ n ∈ Names.named m, Names.ValidName n)
      ∧ ∀ f ∈ m.formats.toList, f.theNameOfATextFormatIsAnIdentifier) := by
    rcases h with h | h <;> rw [h] at hd
    · refine fun hP => absurd hP.1 ?_
      says names_says hd, hr
    · refine fun hP => absurd hP.2 ?_
      says formats_says hd, hr
  exact hn hP

theorem exact_SSynonym : Complete errors SSynonym fun m =>
    Names.SynonymSpec m := by
  intro m d hd hr
  says names_says (from_part hd hr (by homes) : d ∈ Names.check m), hr

theorem exact_SFormat : Complete errors SFormat fun m =>
    ∀ f ∈ m.formats.toList, FormatGate.FormatOk m f := by
  intro m d hd hr
  says formats_says (from_part hd hr (by homes) : d ∈ FormatGate.check m), hr

theorem exact_RTextBounds : Complete errors RTextBounds fun m =>
    ∀ s ∈ FormatGate.textSites m, FormatGate.BoundsOk s := by
  intro m d hd hr
  says formats_says (from_part hd hr (by homes) : d ∈ FormatGate.check m), hr

theorem exact_RKind : Complete errors RKind fun m =>
    ∀ s ∈ FormatGate.textSites m, FormatGate.KindOk m s ∧ FormatGate.DefaultOk m s := by
  intro m d hd hr
  says formats_says (from_part hd hr (by homes) : d ∈ FormatGate.check m), hr

theorem exact_RListMinimum : Complete errors RListMinimum fun m =>
    ∀ q ∈ FormatGate.listParams m, FormatGate.ListMinimumOk q.2 := by
  intro m d hd hr
  says formats_says (from_part hd hr (by homes) : d ∈ FormatGate.check m), hr

theorem complete_RFormat : Complete errors RFormat fun m =>
    ∀ s ∈ FormatGate.textSites m, FormatGate.Writable m s := by
  intro m d hd hr
  says formats_says (from_part hd hr (by homes) : d ∈ FormatGate.check m), hr

/-! ## Findings: what a warning says is true -/

/-- The diagnostic is of another rule than its check's. -/
theorem other {P : Prop} [Decidable P] {r r' : ModelRule} {el msg hint : String} {G : Prop}
    {d : Diagnostic} (h : require P (err el r' msg hint) = some d) (hr : d.rule = Rule.code r)
    (hne : r' ≠ r) : G := by
  rw [← require_some h] at hr
  exact absurd (code_inj hr) hne

theorem found_IUnevaluated : Finding gate IUnevaluated fun m d =>
    ∃ i r, InstanceGate.Task.rule i r ∈ InstanceGate.tasks m ∧ d.element = i.name
      ∧ InstanceGate.asBool (InstanceGate.eval m i.name [] r.expr) = none := by
  intro m d hd hr
  obtain ⟨ds, h, hd⟩ := in_part hd hr (P := (· = InstanceGate.check m)) (by homes)
  subst h
  obtain ⟨t, ht, h⟩ := List.mem_filterMap.mp hd
  cases t with
  | name _ | cls _ | slots _ | required _ _ | ends _ _ _ =>
    simp only [InstanceGate.taskCheck] at h
    exact other h hr (by decide)
  | slot i s =>
    simp only [InstanceGate.taskCheck] at h
    split at h
    next => cases h
    next r msg hs =>
      simp only [Option.some.injEq] at h
      subst h
      have h1 := slot_rule hs
      have h2 : r = IUnevaluated := code_inj hr
      subst h2
      exact absurd h1 (by decide)
  | rule i r =>
    refine ⟨i, r, ht, ?_⟩
    simp only [InstanceGate.taskCheck] at h
    split at h
    next => cases h
    next => simp only [Option.some.injEq] at h; subst h; exact absurd (code_inj hr) (by decide)
    next h1 h2 =>
      simp only [Option.some.injEq] at h
      subst h
      refine ⟨rfl, ?_⟩
      unfold InstanceGate.asBool
      split
      next b hb => cases b
                   · exact absurd hb h2
                   · exact absurd hb h1
      next => rfl

section Advice
variable {m : Model} {d : Diagnostic}

theorem in_advice (hd : d ∈ Coherence.advice m) :
    (∃ p ∈ Expressions.classInvariants m, Coherence.ruleNever m p = some d)
    ∨ (∃ p ∈ Expressions.classTransitions m, Coherence.transitionNever m p = some d)
    ∨ (∃ p ∈ smStates m, Coherence.stuck p = some d)
    ∨ ∃ p ∈ smStates m, Coherence.progress p = some d := by
  simp only [Coherence.advice, List.mem_append] at hd
  rcases hd with ((hd | hd) | hd) | hd
  · exact .inl (List.mem_filterMap.mp hd)
  · exact .inr (.inl (List.mem_filterMap.mp hd))
  · exact .inr (.inr (.inl (List.mem_filterMap.mp hd)))
  · exact .inr (.inr (.inr (List.mem_filterMap.mp hd)))

theorem ruleNever_is {p : Class × Invariant} (h : Coherence.ruleNever m p = some d) :
    d.rule = Rule.code RNever ∧ d.element = p.2.id := by
  unfold Coherence.ruleNever at h
  split at h
  · simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, rfl⟩
  · cases h

theorem transitionNever_is {p : Class × Transition} (h : Coherence.transitionNever m p = some d) :
    d.rule = Rule.code SMNever ∧ d.element = p.2.id := by
  unfold Coherence.transitionNever at h
  split at h
  · split at h
    · simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, rfl⟩
    · cases h
  · cases h

theorem stuck_is {p : StateMachine × State} (h : Coherence.stuck p = some d) :
    d.rule = Rule.code SMStuck ∧ d.element = p.2.id := by
  unfold Coherence.stuck at h
  split at h
  · simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, rfl⟩
  · cases h

theorem progress_is {p : StateMachine × State} (h : Coherence.progress p = some d) :
    d.rule = Rule.code SMProgress ∧ d.element = p.2.id := by
  unfold Coherence.progress at h
  split at h
  · simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, rfl⟩
  · cases h

/-- The advice of a rule comes from its own check. -/
macro "advised" hd:ident hr:ident : tactic => `(tactic| (
  rcases in_advice $hd with ⟨p, hp, h⟩ | ⟨p, hp, h⟩ | ⟨p, hp, h⟩ | ⟨p, hp, h⟩
  · first
      | exact absurd (code_inj ((ruleNever_is h).1.symm.trans $hr)) (by decide)
      | exact ⟨p, hp, (ruleNever_is h).2, fun _ => Coherence.ruleNever_sound h _⟩
  · first
      | exact absurd (code_inj ((transitionNever_is h).1.symm.trans $hr)) (by decide)
      | exact ⟨p, hp, (transitionNever_is h).2, fun _ => Coherence.transitionNever_sound h _⟩
  · first
      | exact absurd (code_inj ((stuck_is h).1.symm.trans $hr)) (by decide)
      | exact ⟨p, hp, (stuck_is h).2, Coherence.stuck_sound h⟩
  · first
      | exact absurd (code_inj ((progress_is h).1.symm.trans $hr)) (by decide)
      | exact ⟨p, hp, (progress_is h).2, Coherence.progress_sound h⟩))

theorem finding_SMStuck : Finding Coherence.advice SMStuck fun m d =>
    ∃ p ∈ smStates m, d.element = p.2.id ∧ StateMachines.Reachable p.1 p.2.id
      ∧ p.2.final = false ∧ ∀ t ∈ p.1.transitions.toList, t.source ≠ p.2.id := by
  intro m d hd hr; advised hd hr

theorem finding_SMProgress : Finding Coherence.advice SMProgress fun m d =>
    ∃ p ∈ smStates m, d.element = p.2.id ∧ StateMachines.Reachable p.1 p.2.id
      ∧ ¬ Coherence.CanFinish p.1 p.2.id := by
  intro m d hd hr; advised hd hr

theorem finding_SMNever : Finding Coherence.advice SMNever fun m d =>
    ∃ p ∈ Expressions.classTransitions m, d.element = p.2.id ∧ ∀ isA ρ,
      Ranges.Fits (Ranges.ctxBounds (Expressions.transitionCtx m p)) ρ →
      Ranges.Typed isA (Expressions.transitionCtx m p) ρ → ¬ Ranges.GuardHolds ρ p.2.guard := by
  intro m d hd hr; advised hd hr

theorem finding_RNever : Finding Coherence.advice RNever fun m d =>
    ∃ p ∈ Expressions.classInvariants m, d.element = p.2.id ∧ ∀ isA ρ,
      Ranges.Fits (Ranges.ctxBounds (Coherence.ruleCtx m p.1)) ρ →
      Ranges.Typed isA (Coherence.ruleCtx m p.1) ρ → Ranges.eval ρ p.2.expr ≠ some (.bool true) := by
  intro m d hd hr; advised hd hr

theorem finding_RRequired : Finding Optional.advice RRequired fun m d =>
    ∃ s ∈ Optional.sites m, d.element = s.1.2.id ∧ ∀ n env,
      InstanceGate.attrValue m n s.2.id = some .absent →
      InstanceGate.eval m n env s.1.2.expr ≠ some (.bool true) := by
  intro m d hd _
  obtain ⟨s, hs, h⟩ := List.mem_filterMap.mp hd
  refine ⟨s, hs, ?_, Optional.required_sound h⟩
  unfold Optional.required at h
  split at h
  · simp only [Option.some.injEq] at h; subst h; rfl
  · cases h

end Advice

end Qed.Proofs.Model
