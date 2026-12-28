/-
The whole run of the gate (`Qed.Run.run`), when it reports no error: every
property of every rule, those checked before the expansion included.
-/
import Qed.Proofs.Basic
import Qed.Gate.Exclusive

namespace Qed.Proofs
open Qed Qed.IR
open Qed.Diagnostics (ModelRule)
open Qed.Diagnostics.ModelRule

/-- Diagnostics that are all errors, and none is reported: there are none. -/
theorem silent {rs : List ModelRule} {ds : List Diagnostic} (ht : Tells rs ds)
    (h : ∀ d ∈ ds, d.severity ≠ .Error) : ds = [] := by
  cases ds with
  | nil => rfl
  | cons d ds => exact absurd (ht d (List.mem_cons_self ..)).1 (h d (List.mem_cons_self ..))

theorem tells_filterMap {α : Type} {rs : List ModelRule} {xs : List α} {f : α → Option Diagnostic}
    (h : ∀ x d, f x = some d → Told rs d) : Tells rs (xs.filterMap f) := by
  intro d hd
  obtain ⟨x, _, hx⟩ := List.mem_filterMap.mp hd
  exact h x d hx

theorem order_tells (m : Model) : Tells [EDerivedOrder] (Derived.order m) :=
  tells_flatMap fun p => tells_report fun r d h => by
    rw [← require_some h]; exact ⟨rfl, _, by simp, rfl⟩

theorem untimed_tells (m : Model) : Tells [SMTimed] (Derived.untimed m) :=
  tells_flatMap fun c => by
    split
    · exact tells_nil _
    · refine tells_filterMap fun t d h => ?_
      obtain ⟨_, _, rfl⟩ := Option.map_eq_some_iff.mp h
      exact ⟨rfl, _, by simp, rfl⟩

theorem tells_toList {rs : List ModelRule} {o : Option Diagnostic}
    (h : ∀ d, o = some d → Told rs d) : Tells rs o.toList := by
  intro d hd
  exact h d (Option.mem_toList.mp hd)

theorem Told.weaken {rs rs' : List ModelRule} {d : Diagnostic} (h : Told rs d)
    (hs : ∀ r ∈ rs, r ∈ rs') : Told rs' d := by
  obtain ⟨h1, r, hr, h2⟩ := h
  exact ⟨h1, r, hs r hr, h2⟩

/-- What the checks of nested machines report: errors, of these rules. -/
theorem nested_tells (m : Model) : Tells [SMInitial, SMEndpoints, SMFinalNoExit, SMNested, SMInside,
    SMFinished, SMSequence, SMEntered] (Nested.check m) := by
  have of : ∀ {P : Prop} [Decidable P] {el msg hint : String} {r : ModelRule} {d : Diagnostic}
      {rs : List ModelRule}, r ∈ rs → require P (err el r msg hint) = some d → Told rs d := by
    intro P _ el msg hint r d rs hr h
    rw [← require_some h]; exact ⟨rfl, r, hr, rfl⟩
  unfold Nested.check
  simp only
  split
  · refine tells_flatMap fun p => ?_
    unfold Nested.order
    refine tells_append (tells_append (tells_append (tells_append (tells_report ?_) (tells_report ?_))
      (tells_toList ?_)) (tells_report ?_)) (tells_toList ?_)
    · intro x d h; exact of (by simp) h
    · intro x d h; exact of (by simp) h
    · intro d h; exact of (by simp) h
    · intro x d h; exact of (by simp) h
    · intro d h; exact of (by simp) h
  · refine tells_flatMap fun p => ?_
    unfold Nested.shape
    refine tells_append (tells_append (tells_append (tells_toList ?_) (tells_report ?_))
      (tells_report ?_)) (tells_report ?_)
    · intro d h; exact of (by simp) h
    · intro x d h; exact of (by simp) h
    · intro x d h; exact of (by simp) h
    · intro x d h; exact of (by simp) h

theorem derived_tells (m : Model) : Tells [EDerivedType] (Derived.types m) := by
  refine tells_filterMap fun p d h => ?_
  obtain ⟨c, e⟩ := p
  simp only at h
  split at h
  · cases h
  · simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, _, by simp, rfl⟩

theorem callOk_told {el : Id} {cls : Option Id} {before : List Operation} :
    ∀ c d, Calls.callOk el cls before c = some d → Told [LCall] d := by
  tells [Calls.callOk]

theorem bodies_tells : ∀ (os seen : List Operation), Tells [LCall] (Calls.shape.bodies seen os)
  | [], _ => tells_nil _
  | _ :: os, seen => by
    unfold Calls.shape.bodies
    exact tells_append (tells_filterMap callOk_told) (bodies_tells os _)

theorem shape_tells (m : Model) : Tells [LCall] (Calls.shape m) := by
  unfold Calls.shape
  exact tells_append (tells_append (bodies_tells _ _)
    (tells_flatMap fun _ => tells_filterMap callOk_told))
    (tells_flatMap fun _ => tells_filterMap callOk_told)

theorem followed_tells (m : Model) : Tells [LCall] (Calls.followed m) := by
  unfold Calls.followed
  simp only
  split
  · exact tells_nil _
  · intro d h; rw [List.mem_singleton] at h; subst h; exact ⟨rfl, _, by simp, rfl⟩

theorem types_tells (m : Model) : Tells [LCallType] (Calls.types m) :=
  tells_flatMap fun s => by
    unfold Calls.typeOk
    split
    · exact tells_nil _
    · refine tells_filterMap fun x d h => ?_
      obtain ⟨p, a⟩ := x
      simp only at h
      repeat' split at h
      all_goals first
        | (cases h; done)
        | (simp only [Option.some.injEq] at h; subst h; exact ⟨rfl, _, by simp, rfl⟩)

theorem measures_tells (m : Model) : Tells [LMeasure] (Calls.measures m) :=
  tells_append (tells_report (by tells [Calls.measureOk])) (tells_report (by tells [Calls.decreaseOk]))

theorem pre_tells (m : Model) : Tells [LCallPre] (Calls.pre m) :=
  tells_append (tells_report (by tells [Calls.rangeOk])) (tells_report (by tells [Calls.lengthOk]))

/-- What a run without errors says of the model as written (`raw`), with its
derived values expanded (`c`), and with its calls expanded too (`e`), which is
what the generators read. -/
structure Passed (raw c e : Model) : Prop where
  /-- Derived values use only earlier ones, and no timed transition is left. -/
  order : Derived.order raw = [] ∧ Derived.untimed raw = []
  /-- Nested machines have one meaning, which their flat machines share
  (`Qed.NestedMeaning.flat_fires`). -/
  nested : Nested.check raw = []
  /-- Every call is of an operation with a body, and is followed. -/
  calls : Calls.shape c = [] ∧ Calls.followed c = []
  /-- Every value a call passes has the type and the bounds of its parameter,
  and calls end. -/
  types : Calls.types c = []
  measures : Calls.measures c = []
  passes : Calls.Spec c
  /-- Every property of `Qed.gate`. -/
  spec : Spec e
  derived : ∀ p ∈ Derived.all e, ∃ τ,
    Expressions.HasType (Expressions.classCtx e p.1 []) p.2.value τ

/-- **What `qed-check` accepts**: when the run reports no error, with or
without warnings, the model passed every check, and has every property the
rules state. -/
theorem run_sound {raw : Model} {json : QedJson.Json} {ds : List Diagnostic}
    (h : Run.run raw json = .reported ds) (ha : Run.Accepted ds) :
    ∃ c e, Run.called (Run.unnested raw json).1 (Run.unnested raw json).2 = .ok c ∧ Run.expanded c = .ok e ∧ Passed raw c e := by
  unfold Run.run at h
  simp only at h
  split at h
  next hne =>
    simp only [Run.Outcome.reported.injEq] at h
    subst h
    have h1 := silent (order_tells raw) fun d hd =>
      ha d (List.mem_append_left _ (List.mem_append_left _ hd))
    have h2 := silent (untimed_tells raw) fun d hd =>
      ha d (List.mem_append_left _ (List.mem_append_right _ hd))
    have h3 := silent (nested_tells raw) fun d hd => ha d (List.mem_append_right _ hd)
    rw [h1, h2, h3] at hne
    simp at hne
  next ho =>
    have ho : Derived.order raw ++ Derived.untimed raw ++ Nested.check raw = [] := by simpa using ho
    have ho' := List.append_eq_nil_iff.mp ho
    split at h
    next => cases h
    next c hc =>
      split at h
      next hne =>
        simp only [Run.Outcome.reported.injEq] at h
        subst h
        have h1 := silent (shape_tells c) fun d hd => ha d (List.mem_append_left _ hd)
        have h2 := silent (followed_tells c) fun d hd => ha d (List.mem_append_right _ hd)
        rw [h1, h2] at hne
        simp at hne
      next hs =>
        have hs : Calls.shape c ++ Calls.followed c = [] := by simpa using hs
        split at h
        next => cases h
        next e he =>
          simp only [Run.Outcome.reported.injEq] at h
          subst h
          have part : ∀ {d : Diagnostic}, (d ∈ Calls.types c ∨ d ∈ Calls.measures c ∨ d ∈ Calls.pre c
              ∨ d ∈ gate e ∨ d ∈ Derived.types e) → d.severity ≠ .Error := by
            intro d hd
            apply ha
            simp only [List.mem_append]
            rcases hd with hd | hd | hd | hd | hd <;> simp only [hd, true_or, or_true]
          have h1 := silent (types_tells c) fun d hd => part (.inl hd)
          have h2 := silent (measures_tells c) fun d hd => part (.inr (.inl hd))
          have h3 := silent (pre_tells c) fun d hd => part (.inr (.inr (.inl hd)))
          have h4 : errors e = [] := by
            refine List.filter_eq_nil_iff.mpr fun d hd => ?_
            simpa using part (.inr (.inr (.inr (.inl hd))))
          have h5 := silent (derived_tells e) fun d hd => part (.inr (.inr (.inr (.inr hd))))
          exact ⟨c, e, hc, he, {
            order := List.append_eq_nil_iff.mp ho'.1
            nested := ho'.2
            calls := List.append_eq_nil_iff.mp hs
            types := h1
            measures := h2
            passes := Calls.pre_sound c h3
            spec := gate_accepted h4
            derived := Derived.types_sound h5 }⟩

end Qed.Proofs
