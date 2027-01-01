/-
The verification gate: every rule family, run in one pass. Structural problems
come first because they often cause the others (root causes first). The gate
theorem: if the gate reports nothing, the model meets the full specification.
-/
import Qed.Gate.Names
import Qed.Gate.Structure
import Qed.Gate.StateMachine
import Qed.Gate.Expressions
import Qed.Gate.Ranges
import Qed.Gate.Lists
import Qed.Gate.Bridges
import Qed.Gate.Library
import Qed.Gate.Exclusive
import Qed.Gate.Coherence
import Qed.Gate.Post
import Qed.Gate.Queries
import Qed.Gate.Requirements
import Qed.Gate.Ends
import Qed.Gate.Instances
import Qed.Gate.Units
import Qed.Gate.Preferences
import Qed.Gate.Formats
import Qed.Gate.Containment
import Qed.Gate.Owners
import Qed.Gate.Actors
import Qed.Gate.Sensitive
import Qed.Gate.Scenarios
import Qed.Gate.Examples

namespace Qed
open Qed.IR

def Spec (m : Model) : Prop :=
  Names.Spec m ∧ Structure.Spec m ∧ StateMachines.Spec m ∧ Expressions.Spec m ∧ Ranges.Spec m
  ∧ Lists.Spec m ∧ Bridges.Spec m ∧ Library.Spec m ∧ Coherence.Spec m ∧ Post.Spec m
  ∧ Queries.Spec m ∧ Requirements.Spec m ∧ Ends.Spec m ∧ InstanceGate.Spec m
  ∧ UnitGate.Spec m ∧ PreferenceGate.Spec m ∧ FormatGate.Spec m ∧ Containment.Spec m
  ∧ Owners.Spec m ∧ Actors.Spec m ∧ Sensitive.Spec m ∧ Scenarios.Spec m
  ∧ Examples.Spec m

/-- All diagnostics, root causes first, without duplicates. -/
def gate (m : Model) : List Diagnostic :=
  (Names.check m ++ Structure.check m ++ StateMachines.check m ++ Expressions.check m
    ++ Ranges.check m ++ Lists.check m ++ Bridges.check m ++ Library.check m
    ++ Coherence.check m ++ Post.check m ++ Queries.check m ++ Requirements.check m
    ++ Ends.check m ++ InstanceGate.check m ++ UnitGate.check m
    ++ PreferenceGate.check m ++ FormatGate.check m ++ Containment.check m
    ++ Owners.check m ++ Actors.check m ++ Sensitive.check m ++ Scenarios.check m
    ++ Examples.check m).eraseDups

theorem gate_sound (m : Model) (h : gate m = []) : Spec m := by
  unfold gate at h
  have h20 : Names.check m ++ Structure.check m ++ StateMachines.check m
      ++ Expressions.check m ++ Ranges.check m ++ Lists.check m ++ Bridges.check m
      ++ Library.check m ++ Coherence.check m ++ Post.check m ++ Queries.check m
      ++ Requirements.check m ++ Ends.check m ++ InstanceGate.check m
      ++ UnitGate.check m ++ PreferenceGate.check m ++ FormatGate.check m
      ++ Containment.check m ++ Owners.check m ++ Actors.check m
      ++ Sensitive.check m ++ Scenarios.check m ++ Examples.check m = [] := by
    cases hc : Names.check m ++ Structure.check m ++ StateMachines.check m
      ++ Expressions.check m ++ Ranges.check m ++ Lists.check m ++ Bridges.check m
      ++ Library.check m ++ Coherence.check m ++ Post.check m ++ Queries.check m
      ++ Requirements.check m ++ Ends.check m ++ InstanceGate.check m
      ++ UnitGate.check m ++ PreferenceGate.check m ++ FormatGate.check m
      ++ Containment.check m ++ Owners.check m ++ Actors.check m
      ++ Sensitive.check m ++ Scenarios.check m ++ Examples.check m with
    | nil => rfl
    | cons d ds =>
      rw [hc, List.eraseDups_cons] at h
      cases h
  have h19 := append_eq_nil_left h20
  have h18 := append_eq_nil_left h19
  have h17 := append_eq_nil_left h18
  have h16 := append_eq_nil_left h17
  have h15 := append_eq_nil_left h16
  have h14 := append_eq_nil_left h15
  have h13 := append_eq_nil_left h14
  have h12 := append_eq_nil_left h13
  have h11 := append_eq_nil_left h12
  have h10 := append_eq_nil_left h11
  have h9 := append_eq_nil_left h10
  have h8 := append_eq_nil_left h9
  have h7 := append_eq_nil_left h8
  have h6 := append_eq_nil_left h7
  have h5 := append_eq_nil_left h6
  have h4 := append_eq_nil_left h5
  have h3 := append_eq_nil_left h4
  have h2 := append_eq_nil_left h3
  have h1 := append_eq_nil_left h2
  exact ⟨Names.sound m (append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h1))),
    Structure.sound m (append_eq_nil_right (append_eq_nil_left (append_eq_nil_left h1))),
    StateMachines.sound m (append_eq_nil_right (append_eq_nil_left h1)),
    Expressions.sound m (append_eq_nil_right h1),
    Ranges.sound m (append_eq_nil_right h2), Lists.sound m (append_eq_nil_right h3),
    Bridges.sound m (append_eq_nil_right h4), Library.sound m (append_eq_nil_right h5),
    Coherence.sound m (append_eq_nil_right h6), Post.sound m (append_eq_nil_right h7),
    Queries.sound m (append_eq_nil_right h8), Requirements.sound m (append_eq_nil_right h9),
    Ends.sound m (append_eq_nil_right h10), InstanceGate.sound m (append_eq_nil_right h11),
    UnitGate.sound m (append_eq_nil_right h12),
    PreferenceGate.sound m (append_eq_nil_right h13),
    FormatGate.sound m (append_eq_nil_right h14),
    Containment.sound m (append_eq_nil_right h15),
    Owners.sound m (append_eq_nil_right h16),
    Actors.sound m (append_eq_nil_right h17),
    Sensitive.sound m (append_eq_nil_right h18),
    Scenarios.sound m (append_eq_nil_right h19),
    Examples.sound m (append_eq_nil_right h20)⟩

end Qed
