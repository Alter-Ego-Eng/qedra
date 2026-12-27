/-
The change loop of `model/self/process.tuml` (step 27), generated in Lean as
`Qed.Process`: what its events do, proved from the generated functions. The
gate checks the model like any other (every state reachable, the round in
its range); these theorems say what `qed change` relies on: a proposal counts
one round and never goes past the limit, so a run asks for at most `limit`
patches, and accepted, refused and abandoned runs do not move again.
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
theorem limit_kept {x y : Change} {e : Int}
    (h : x.propose = some y ∨ x.check e = some y ∨ x.exhaust = some y
      ∨ x.runOut = some y ∨ x.refuse = some y) : y.limit = x.limit := by
  rcases h with h | h | h | h | h <;>
    simp only [Change.propose, Change.check, Change.exhaust, Change.runOut,
      Change.refuse] at h <;>
    repeat (first | (split at h) | (cases h; rfl) | cases h)

/-- A checked patch is accepted exactly when the grammar and the gates
report no error; otherwise the source proposes again (QED-SRS-2 written
only when accepted). -/
theorem check_decides {x y : Change} {e : Int} (hx : x.progress = .Checking)
    (h : x.check e = some y) : (y.progress = .Accepted ↔ e = 0) := by
  unfold Change.check at h
  repeat (first | (split at h) | (cases h; simp_all) | cases h)
  all_goals (simp_all; omega)

/-- An answer that says no ends the run, in the round it was given in, and
the run is not accepted: the model is not written (QED-SRS-6 a refusal is
an answer). -/
theorem refuse_ends {x y : Change} (h : x.refuse = some y) :
    x.progress = .Checking ∧ y.progress = .Refused ∧ y.round = x.round := by
  unfold Change.refuse at h
  repeat (first | (split at h) | (cases h; simp_all) | cases h)

/-- An accepted, refused or abandoned run takes no event (QED-SRS-2 written only
when accepted). -/
theorem final_stays {x : Change} {e : Int}
    (hf : x.progress = .Accepted ∨ x.progress = .Refused ∨ x.progress = .Abandoned) :
    x.propose = none ∧ x.check e = none ∧ x.exhaust = none ∧ x.runOut = none
      ∧ x.refuse = none := by
  rcases hf with hf | hf | hf <;>
    simp [Change.propose, Change.check, Change.exhaust, Change.runOut, Change.refuse, hf]

/-- A run starts with no round proposed, waiting for a patch. -/
example : Change.initial.round = 0 ∧ Change.initial.progress = .Proposing := by decide

end Qed.ProcessFacts
