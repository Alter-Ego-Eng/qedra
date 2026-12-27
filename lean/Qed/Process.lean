/-
The change loop of `model/self/process.tuml` (step 27), generated in Lean as
`Qed.Process`: what its events do, proved from the generated functions. The
gate checks the model like any other (every state reachable, the round in
its range); these theorems say what `qed change` relies on: a proposal counts
one round and never goes past the limit, so a run asks for at most `limit`
patches, and accepted, waiting, refused and abandoned runs do not move again.
-/
import QedSelf.Process

namespace Qed.ProcessFacts
open Qed.Process

/-- A proposal counts one round and stays within the limit
(QED-SRS-1 rounds within the limit). -/
theorem propose_counts {x y : Change} (h : x.propose = some y) :
    y.round = x.round + 1 ∧ y.round ≤ y.limit ∧ y.limit = x.limit := by
  unfold Change.propose at h
  split at h
  next hc =>
    cases h
    exact ⟨rfl, by simp only; omega, rfl⟩
  next => cases h

/-- No event changes the limit. -/
theorem limit_kept {x y : Change} {e l : Int}
    (h : x.propose = some y ∨ x.check e l = some y ∨ x.exhaust = some y
      ∨ x.runOut = some y ∨ x.refuse = some y) : y.limit = x.limit := by
  rcases h with h | h | h | h | h <;>
    simp only [Change.propose, Change.check, Change.exhaust, Change.runOut,
      Change.refuse] at h <;>
    repeat (first | (split at h) | (cases h; rfl) | cases h)

/-- A checked patch is accepted exactly when the grammar and the gates
report no error and the policy of the project lacks no approval (QED-SRS-2
written only when accepted). -/
theorem check_decides {x y : Change} {e l : Int} (hx : x.progress = .Checking)
    (h : x.check e l = some y) : (y.progress = .Accepted ↔ e = 0 ∧ l = 0) := by
  unfold Change.check at h
  repeat (first | (split at h) | (cases h; simp_all) | cases h)
  all_goals (simp_all; omega)

/-- A checked patch waits exactly when it passes and lacks an approval
(QED-SRS-7 a grammar is not a permission); one with an error goes back to
the source, whatever the policy asks. -/
theorem check_awaits {x y : Change} {e l : Int} (hx : x.progress = .Checking)
    (h : x.check e l = some y) :
    (y.progress = .Awaiting ↔ e = 0 ∧ 0 < l) ∧ (y.progress = .Proposing ↔ 0 < e) := by
  unfold Change.check at h
  repeat (first | (split at h) | (cases h; simp_all) | cases h)
  all_goals (simp_all; try omega)

/-- An answer that says no ends the run, in the round it was given in, and
the run is not accepted: the model is not written (QED-SRS-6 a refusal is
an answer). -/
theorem refuse_ends {x y : Change} (h : x.refuse = some y) :
    x.progress = .Checking ∧ y.progress = .Refused ∧ y.round = x.round := by
  unfold Change.refuse at h
  repeat (first | (split at h) | (cases h; simp_all) | cases h)

/-- An accepted, refused, abandoned or waiting run takes no event (QED-SRS-2
written only when accepted). -/
theorem final_stays {x : Change} {e l : Int}
    (hf : x.progress = .Accepted ∨ x.progress = .Refused ∨ x.progress = .Abandoned
      ∨ x.progress = .Awaiting) :
    x.propose = none ∧ x.check e l = none ∧ x.exhaust = none ∧ x.runOut = none
      ∧ x.refuse = none := by
  rcases hf with hf | hf | hf | hf <;>
    simp [Change.propose, Change.check, Change.exhaust, Change.runOut, Change.refuse, hf]

/-- A run starts with no round proposed, waiting for a patch. -/
example : Change.initial.round = 0 ∧ Change.initial.progress = .Proposing := by decide

end Qed.ProcessFacts
