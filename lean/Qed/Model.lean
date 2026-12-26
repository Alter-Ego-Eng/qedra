/-
Views over the IR used by the rules: all ids, all attributes, all state
machines. Pure functions of the model; the specifications are stated over them.
-/
import Qed.IR
import QedRules

namespace Qed
open Qed.IR

def classIds (m : Model) : List Id := m.classes.toList.map (·.id)
def enumIds (m : Model) : List Id := m.enums.toList.map (·.id)
/-- Types of other models named before they are known (step 32a). -/
def forwardIds (m : Model) : List Id :=
  (m.declared.toList.filter (·.model.isSome)).map (·.id)

def allAttrs (m : Model) : List Attribute := m.classes.toList.flatMap (·.attrs.toList)

def machines (m : Model) : List StateMachine := m.classes.toList.filterMap (·.statemachine)

def stateIds (sm : StateMachine) : List Id := sm.states.toList.map (·.id)

def smStates (m : Model) : List (StateMachine × State) :=
  (machines m).flatMap fun sm => sm.states.toList.map (sm, ·)

def smTransitions (m : Model) : List (StateMachine × Transition) :=
  (machines m).flatMap fun sm => sm.transitions.toList.map (sm, ·)

/-- Every element id in the model, in a fixed order. -/
def allIds (m : Model) : List Id :=
  enumIds m
  ++ m.enums.toList.flatMap (fun e => e.literals.toList.map (·.id))
  ++ classIds m
  ++ (allAttrs m).map (·.id)
  ++ m.classes.toList.flatMap (fun c => c.invariants.toList.map (·.id))
  ++ (machines m).map (·.id)
  ++ (smStates m).map (·.2.id)
  ++ (smTransitions m).map (·.2.id)
  ++ m.associations.toList.map (·.id)
  ++ m.associations.toList.flatMap (fun a => a.ends.toList.map (·.id))
  ++ m.operations.toList.map (·.id)
  ++ m.queries.toList.map (·.id)
  ++ m.classes.toList.flatMap (fun c => c.derived.toList.map (·.id))

/-! ## Quantifiers, as generated code runs them

Element by element, stopping at the first that decides: none where the
condition of an element has no value before one decides. The three meanings
of expressions the gate has (`Qed.Ranges.eval`, on the states of a class;
`Qed.InstanceGate.eval`, on the instances of a model; `Qed.Refinement.evalE`,
on the objects an interpreter runs) share them. -/

/-- Some element meets the condition. -/
def seqAny {α : Type} (f : α → Option Bool) : List α → Option Bool
  | [] => some false
  | x :: xs => match f x with
    | some true => some true
    | some false => seqAny f xs
    | none => none

/-- Every element meets the condition. -/
def seqAll {α : Type} (f : α → Option Bool) : List α → Option Bool
  | [] => some true
  | x :: xs => match f x with
    | some true => seqAll f xs
    | some false => some false
    | none => none

theorem seqAny_true {α : Type} {f : α → Option Bool} : ∀ {xs : List α}, seqAny f xs = some true →
    ∃ x ∈ xs, f x = some true
  | [], h => by simp [seqAny] at h
  | x :: xs, h => by
    unfold seqAny at h
    split at h
    next hx => exact ⟨x, List.mem_cons_self .., hx⟩
    next => obtain ⟨y, hy, hf⟩ := seqAny_true h; exact ⟨y, List.mem_cons_of_mem _ hy, hf⟩
    next => cases h

theorem seqAll_true {α : Type} {f : α → Option Bool} : ∀ {xs : List α}, seqAll f xs = some true →
    ∀ x ∈ xs, f x = some true
  | [], _ => by intro x hx; cases hx
  | y :: ys, h => by
    unfold seqAll at h
    split at h
    next hy =>
      intro x hx
      cases hx with
      | head => exact hy
      | tail _ hx => exact seqAll_true h x hx
    next => cases h
    next => cases h

/-- `none` when `P` holds, otherwise the diagnostic. -/
def require (P : Prop) [Decidable P] (d : Diagnostic) : Option Diagnostic :=
  if P then none else some d

theorem require_sound {P : Prop} [Decidable P] {d : Diagnostic}
    (h : require P d = none) : P := by
  unfold require at h
  by_cases hp : P
  · exact hp
  · simp [hp] at h

/-- A rule of a metamodel decides; the per-element checks only say where it
fails (step 28c). Nothing when the rule holds; otherwise what the checks
report, or `d` if they find nothing, so that an empty report always means
the rule holds. -/
def byRule (P : Prop) [Decidable P] (found : List Diagnostic) (d : Diagnostic) :
    List Diagnostic :=
  if P then [] else if found.isEmpty then [d] else found

theorem byRule_sound {P : Prop} [Decidable P] {found : List Diagnostic} {d : Diagnostic}
    (h : byRule P found d = []) : P := by
  unfold byRule at h
  by_cases hp : P
  · exact hp
  · simp only [hp, ite_false] at h
    split at h <;> simp_all

end Qed
