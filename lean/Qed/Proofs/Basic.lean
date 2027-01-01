/-
What each rule guarantees: the proof the catalogue states for it.

`model/self/diagnostics.tuml` says of each rule how far it is proved
(`Proof: …`), and names the theorem here. `scripts/gate-proofs.lean`, run by
CI, checks that every rule says so, and that each theorem named exists, is
about that rule, has the form its word promises, and rests on Lean's three
standard axioms alone. So the documentation cannot claim a proof that is not
there, and no rule loses its proof unnoticed.

- `Sound check r P`: an input that passes the check has the property `P`.
- `Exact check r P`: and an input about which the rule is reported does not
  have it, so the rule gives no false alarm.
- `Complete check r P`: no false alarm, without the promise that what passes
  has the property.
- `Finding check r P`: `P` holds of each report of the rule: a warning is a
  true finding.

What ties a rule to its property is read by people: the property is the
rule's text as a proposition. For an exact rule the two halves tie them.
-/
import Qed.Proofs.Reports

namespace Qed.Proofs
open Qed Qed.IR
open Qed.Diagnostics (ModelRule)
open Qed.Diagnostics.ModelRule

/-- An input that passes the check has the property. -/
def Sound {α ρ : Type} (check : α → List Diagnostic) (_ : ρ) (P : α → Prop) : Prop :=
  ∀ a, check a = [] → P a

/-- The property holds exactly when the rule is not reported. -/
def Exact {α ρ : Type} [Rule ρ] (check : α → List Diagnostic) (r : ρ) (P : α → Prop) : Prop :=
  Sound check r P ∧ ∀ a, ∀ d ∈ check a, d.rule = Rule.code r → ¬ P a

/-- What the rule refuses does not have the property: no false alarm. It may
accept an input that does not have it. -/
def Complete {α ρ : Type} [Rule ρ] (check : α → List Diagnostic) (r : ρ) (P : α → Prop) : Prop :=
  ∀ a, ∀ d ∈ check a, d.rule = Rule.code r → ¬ P a

/-- What is said holds of every report of the rule. -/
def Finding {α ρ : Type} [Rule ρ] (check : α → List Diagnostic) (r : ρ)
    (P : α → Diagnostic → Prop) : Prop :=
  ∀ a, ∀ d ∈ check a, d.rule = Rule.code r → P a d

/-- The errors of the model gate: a model without any is accepted, with or
without warnings. -/
def errors (m : Model) : List Diagnostic := (gate m).filter (·.severity = .Error)

deriving instance ReflBEq, LawfulBEq for Severity
deriving instance ReflBEq, LawfulBEq for Diagnostic

/-! ## The whole gate, for an accepted model -/

/-- The parts of the gate but the instances', which may warn. -/
theorem part_silent {m : Model} {rs : List ModelRule} {ds : List Diagnostic} (h : errors m = [])
    (ht : Tells rs ds) (hin : ∀ d ∈ ds, d ∈ gate m) : ds = [] := by
  cases ds with
  | nil => rfl
  | cons d ds =>
    have hd := hin d (List.mem_cons_self ..)
    have hs := (ht d (List.mem_cons_self ..)).1
    have : d ∈ errors m := List.mem_filter.mpr ⟨hd, by simpa using hs⟩
    rw [h] at this; cases this

/-- **An accepted model has every property the rules state**: soundness of the
gate as a whole, for a model without errors. -/
theorem gate_accepted {m : Model} (h : errors m = []) : Spec m := by
  have inGate : ∀ d, (d ∈ Names.check m ++ Structure.check m ++ StateMachines.check m
      ++ Expressions.check m ++ Ranges.check m ++ Lists.check m ++ Bridges.check m
      ++ Library.check m ++ Coherence.check m ++ Post.check m ++ Queries.check m
      ++ Requirements.check m ++ Ends.check m ++ InstanceGate.check m ++ UnitGate.check m
      ++ PreferenceGate.check m ++ FormatGate.check m ++ Containment.check m ++ Owners.check m
      ++ Actors.check m ++ Sensitive.check m ++ Scenarios.check m
      ++ Examples.check m) → d ∈ gate m :=
    fun d hd => List.mem_eraseDups.mpr hd
  simp only [List.mem_append] at inGate
  refine ⟨Names.sound m (part_silent h (names_tells m) fun d hd => inGate d ?_),
    Structure.sound m (part_silent h (structure_tells m) fun d hd => inGate d ?_),
    StateMachines.sound m (part_silent h (machines_tells m) fun d hd => inGate d ?_),
    Expressions.sound m (part_silent h (expressions_tells m) fun d hd => inGate d ?_),
    Ranges.sound m (part_silent h (ranges_tells m) fun d hd => inGate d ?_),
    Lists.sound m (part_silent h (lists_tells m) fun d hd => inGate d ?_),
    Bridges.sound m (part_silent h (bridges_tells m) fun d hd => inGate d ?_),
    Library.sound m (part_silent h (library_tells m) fun d hd => inGate d ?_),
    Coherence.sound m (part_silent h (coherence_tells m) fun d hd => inGate d ?_),
    Post.sound m (part_silent h (post_tells m) fun d hd => inGate d ?_),
    Queries.sound m (part_silent h (queries_tells m) fun d hd => inGate d ?_),
    Requirements.sound m (part_silent h (requirements_tells m) fun d hd => inGate d ?_),
    Ends.sound m (part_silent h (ends_tells m) fun d hd => inGate d ?_), ?_,
    UnitGate.sound m (part_silent h (units_tells m) fun d hd => inGate d ?_),
    PreferenceGate.sound m (part_silent h (preferences_tells m) fun d hd => inGate d ?_),
    FormatGate.sound m (part_silent h (formats_tells m) fun d hd => inGate d ?_),
    Containment.sound m (part_silent h (containment_tells m) fun d hd => inGate d ?_),
    Owners.sound m (part_silent h (owners_tells m) fun d hd => inGate d ?_),
    Actors.sound m (part_silent h (actors_tells m) fun d hd => inGate d ?_),
    Sensitive.sound m (part_silent h (sensitive_tells m) fun d hd => inGate d ?_),
    Scenarios.sound m (part_silent h (scenarios_tells m) fun d hd => inGate d ?_),
    Examples.sound m (part_silent h (examples_tells m) fun d hd => inGate d ?_)⟩
  case refine_14 =>
    intro t ht
    cases hc : InstanceGate.taskCheck m t with
    | none => exact InstanceGate.taskCheck_sound m t hc
    | some d =>
      refine InstanceGate.taskCheck_warns m t hc fun hs => ?_
      have hd : d ∈ InstanceGate.check m := List.mem_filterMap.mpr ⟨t, ht, hc⟩
      have : d ∈ errors m := List.mem_filter.mpr ⟨inGate d (by simp only [hd, or_true, true_or]), by simpa using hs⟩
      rw [h] at this; cases this
  all_goals
    have hd := ‹d ∈ _›
    simp only [hd, or_true, true_or]

end Qed.Proofs
