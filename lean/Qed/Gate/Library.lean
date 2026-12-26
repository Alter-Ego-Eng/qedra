/-
Library operations: an operation with a body, written as cases in the action
language, the first whose condition holds deciding:

    Operation clamp with value (integer from negative 100 to 5000) gives integer from 0 to 4095:
      - 0 if the value is less than 0
      - 4095 if the value is greater than 4095
      - the value otherwise

It is called like a bridge, and the bridge rules (B.*) apply to its calls;
these rules prove that the body meets the contract, so calls need no check
at run time.

- L.Body: a body sees the operation's parameters, each a single value, and
  the attributes of its class for an operation of a class (step 35d);
  every condition is a boolean; every result has the result's type; a case
  refuses only if the operation may refuse.
- L.Cover: the last case is `otherwise`, and only the last: some case
  always decides.
- L.Meets: every value a case gives is allowed by the contract, in every
  state where its own condition holds and the conditions before it do not,
  for all parameters within their ranges and lengths.

Semantics: `run` evaluates a body. `body_meets` proves that whenever it
decides, it gives an allowed value, or refuses only if the operation may
(partial correctness: evaluation of a well-typed body never getting stuck is
not proved here).
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions
import Qed.Gate.Ranges
import Qed.Gate.Lists
import Qed.Gate.Bridges

namespace Qed.Library
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions Qed.Ranges Qed.Lists Qed.Bridges

/-! ## Semantics -/

/-- What a case gives: a value, or a refusal (`some none`). -/
def outcome (ρ : Env) (c : Case) : Option (Option Val) :=
  match c.result with
  | none => some none
  | some e => (eval ρ e).map some

/-- A body: the first case whose condition holds decides. -/
def run (ρ : Env) : List Case → Option (Option Val)
  | [] => none
  | c :: cs =>
    -- The environment holds values, not objects: a case that tests the kind
    -- of an object is not decided here; its results are checked on their own.
    if c.kind.isSome then run ρ cs else
    match c.condition with
    | none => outcome ρ c
    | some g =>
      match eval ρ g with
      | some (.bool true) => outcome ρ c
      | some (.bool false) => run ρ cs
      | _ => none

/-- When a body decides, some case decided, in a state that fits the bounds
of that case, its own condition included. -/
theorem run_case {ρ : Env} : ∀ (cs : List Case) (B : Bounds) (r : Option Val), Fits B ρ →
    run ρ cs = some r →
    ∃ p ∈ caseBounds B cs, Fits (refineOpt p.1 p.2.condition) ρ ∧ outcome ρ p.2 = some r := by
  intro cs
  induction cs with
  | nil => intro B r _ h; simp [run] at h
  | cons c cs ih =>
    intro B r hB h
    unfold run at h
    cases hk : c.kind with
    | some k =>
      rw [hk] at h
      simp only [Option.isSome_some, ↓reduceIte] at h
      obtain ⟨p, hp, hf, ho⟩ := ih B r hB h
      refine ⟨p, ?_, hf, ho⟩
      simp only [caseBounds, hk, List.mem_cons]
      exact Or.inr hp
    | none =>
    rw [hk] at h
    simp only [Option.isSome_none, Bool.false_eq_true, ↓reduceIte] at h
    cases hc : c.condition with
    | none =>
      rw [hc] at h
      exact ⟨(B, c), by simp [caseBounds], by simp only [hc, refineOpt]; exact hB, h⟩
    | some g =>
      rw [hc] at h
      simp only at h
      split at h
      next he =>
        exact ⟨(B, c), by simp [caseBounds],
          by simp only [hc, refineOpt]; exact refine_sound g B hB he, h⟩
      next he =>
        obtain ⟨p, hp, hf, ho⟩ := ih (refineFalse B g) r (refineFalse_sound g B hB he) h
        refine ⟨p, ?_, hf, ho⟩
        simp only [caseBounds, hk, hc, List.mem_cons]
        exact Or.inr hp
      next => cases h

/-! ## Where the rules apply -/

/-- Operations with a body. -/
def libraryOps (m : Model) : List Operation :=
  m.operations.toList.filter (!·.cases.isEmpty)

/-- A case of a body, with the context and bounds it runs in. -/
structure CaseSite where
  op : Operation
  ctx : Ctx
  bounds : Bounds
  case : Case

def caseSites (m : Model) : List CaseSite :=
  (libraryOps m).flatMap fun o =>
    (caseBounds (ctxBounds (opCtx m o)) o.cases.toList).map fun p => ⟨o, caseCtx m o p.2, p.1, p.2⟩

/-- Whether `k` is a kind of the class of the parameter the operation
decreases (`if the e is a Binary`, step 35e). -/
def kindFits (m : Model) (o : Operation) (k : Id) : Bool :=
  match o.measure.bind fun n => o.params.toList.find? (·.name == n) with
  | some p =>
    match p.type with
    | .ClassTypeRef t => k == t || (supers m).contains (k, t)
    | _ => false
  | none => false

def libraryParams (m : Model) : List (Operation × Parameter) :=
  (libraryOps m).flatMap fun o => o.params.toList.map (o, ·)

/-! ## Specification -/

/-- The numbers a case gives lie in the result's range, whole or decimal. -/
def RangeMeets (s : CaseSite) : Prop :=
  ∀ r, s.op.result.range = some r → ∀ e, s.case.result = some e →
    ∀ ρ, Fits (refineOpt s.bounds s.case.condition) ρ →
      ∀ w, eval ρ e = some w → InRange s.op.result.type r w

/-- The text results of a case fit the result's length. -/
def TextMeets (s : CaseSite) : Prop :=
  ∀ n, s.op.result.length = some n → ∀ e, s.case.result = some e →
    ∀ ρ, Fits (refineOpt s.bounds s.case.condition) ρ →
      ∀ t, eval ρ e = some (.text t) → (t.length : Int) ≤ n

def Spec (m : Model) : Prop :=
  -- L.Body: single-value parameters, typed cases, refusals only where allowed.
  (∀ q ∈ libraryParams m, q.2.capacity = none)
  ∧ (∀ s ∈ caseSites m, OptAll (fun g => HasType s.ctx g boolT) s.case.condition)
  ∧ (∀ s ∈ caseSites m, OptAll (fun e => ∃ σ, HasType s.ctx e σ ∧ Assignable s.op.result.type σ)
      s.case.result)
  ∧ (∀ s ∈ caseSites m, s.case.result = none → s.op.refuses = true)
  -- L.Cover: the last case is `otherwise`, and only the last.
  ∧ (∀ o ∈ libraryOps m, OptAll (fun c => c.condition = none ∧ c.kind = none)
      o.cases.toList.getLast?)
  ∧ (∀ o ∈ libraryOps m, ∀ c ∈ o.cases.toList.dropLast, c.condition.isSome ∨ c.kind.isSome)
  -- L.Meets: every value given is allowed by the contract.
  ∧ (∀ s ∈ caseSites m, RangeMeets s)
  ∧ (∀ s ∈ caseSites m, TextMeets s)
  -- L.Body: a case tests the kind of the object the operation decreases.
  ∧ (∀ s ∈ caseSites m, ∀ k, s.case.kind = some k → kindFits m s.op k = true)

/-! ## Checks -/

def opWhat (o : Operation) : String := words o.name

def paramOk (q : Operation × Parameter) : Option Diagnostic :=
  if q.2.capacity = none then none
  else some (err q.1.id ModelRule.LBody
    s!"the parameter {words q.2.name} of {opWhat q.1} is a list: a body works on single values"
    "make it a bridge (a contract without a body), bound to a library")

def conditionOk (s : CaseSite) : Option Diagnostic :=
  match s.case.condition with
  | none => none
  | some g =>
    match infer s.ctx g with
    | some t =>
      if t = boolT then none
      else some (err s.op.id ModelRule.LBody
        s!"a condition of {opWhat s.op} is not a condition: {describe s.ctx g boolT}"
        "write a condition, such as \"the value is less than 0\"")
    | none => some (err s.op.id ModelRule.LBody
        s!"a condition of {opWhat s.op} is ill-typed: {why s.ctx g}"
        "a body sees the operation's parameters, and the attributes of its class if it has one")

def resultTypeOk (s : CaseSite) : Option Diagnostic :=
  match s.case.result with
  | none => none
  | some e =>
    match infer s.ctx e with
    | some σ =>
      if Assignable s.op.result.type σ then none
      else some (err s.op.id ModelRule.LBody
        s!"a case of {opWhat s.op} gives a value of the wrong type: {describe s.ctx e s.op.result.type}"
        s!"give a value of type {typeName s.op.result.type}")
    | none => some (err s.op.id ModelRule.LBody
        s!"a case of {opWhat s.op} is ill-typed: {why s.ctx e}"
        "a body sees the operation's parameters, and the attributes of its class if it has one")

def refusalOk (s : CaseSite) : Option Diagnostic :=
  if s.case.result = none → s.op.refuses = true then none
  else some (err s.op.id ModelRule.LBody
    s!"{opWhat s.op} refuses in a case, but its contract never refuses"
    "add \"or refuses\" to the contract, or give a value")

def lastOk (o : Operation) : Option Diagnostic :=
  if OptAll (fun c => c.condition = none ∧ c.kind = none) o.cases.toList.getLast? then none
  else some (err o.id ModelRule.LCover
    s!"the last case of {opWhat o} has a condition: when no condition holds, the operation gives nothing"
    "end with a case \"otherwise\"")

def earlyOk (o : Operation) : Option Diagnostic :=
  if ∀ c ∈ o.cases.toList.dropLast, c.condition.isSome ∨ c.kind.isSome then none
  else some (err o.id ModelRule.LCover
    s!"a case of {opWhat o} before the last says \"otherwise\": the cases after it are never reached"
    "move the \"otherwise\" case to the end")

def caseWhat (s : CaseSite) : String :=
  match s.case.condition with
  | some _ => s!"a case of {opWhat s.op}"
  | none => s!"the \"otherwise\" case of {opWhat s.op}"

/-- A case whose type is wrong is reported by L.Body only. -/
def rangeMeetsOk (s : CaseSite) : Option Diagnostic :=
  if (resultTypeOk s).isSome then none else
  match s.op.result.range, s.case.result with
  | some r, some e =>
    match fit (refineOpt s.bounds s.case.condition) s.op.result.type r e with
    | .within => none
    | .unbounded => some (err s.op.id ModelRule.LMeets
        s!"cannot show that {caseWhat s} gives a value {rangeText r}: it uses a number without a range"
        "give a range to every parameter the value uses")
    | .outside values => some (err s.op.id ModelRule.LMeets
        s!"{caseWhat s} may give {values}, but the contract promises {rangeText r}"
        "add a case for the values outside, before it, or widen the contract's range")
  | _, _ => none

def textMeetsOk (s : CaseSite) : Option Diagnostic :=
  match s.op.result.length, s.case.result with
  | some n, some e =>
    match lengthBound (refineOpt s.bounds s.case.condition) e with
    | some i =>
      if i.hi ≤ n then none
      else some (err s.op.id ModelRule.LMeets
        s!"{caseWhat s} may give {num i.hi} characters, but the contract promises at most {num n}"
        "give a shorter text, or widen the contract's length")
    | none => some (err s.op.id ModelRule.LMeets
        s!"cannot show that {caseWhat s} gives at most {num n} characters"
        "give a text literal, or a text parameter with a stated length")
  | _, _ => none

def kindOk (m : Model) (s : CaseSite) : Option Diagnostic :=
  match s.case.kind with
  | none => none
  | some k =>
    if kindFits m s.op k then none
    else some (err s.op.id ModelRule.LBody
      s!"a case of {opWhat s.op} tests whether an object is {if "AEIOU".toList.contains (k.toList.headD ' ') then "an" else "a"} {k}, which is not a kind of the object it decreases"
      "test the kind of the parameter named after \"decreasing the\", with one of the kinds of its class")

def check (m : Model) : List Diagnostic :=
  report (libraryParams m) paramOk
  ++ report (caseSites m) conditionOk
  ++ report (caseSites m) resultTypeOk
  ++ report (caseSites m) refusalOk
  ++ report (libraryOps m) lastOk
  ++ report (libraryOps m) earlyOk
  ++ report (caseSites m) rangeMeetsOk
  ++ report (caseSites m) textMeetsOk
  ++ report (caseSites m) (kindOk m)

/-! ## Soundness -/

theorem conditionOk_sound {s : CaseSite} (h : conditionOk s = none) :
    OptAll (fun g => HasType s.ctx g boolT) s.case.condition := by
  unfold conditionOk at h
  unfold OptAll
  split
  · trivial
  next g hg =>
    rw [hg] at h
    simp only at h
    split at h
    next t ht =>
      split at h
      next hb => subst hb; exact infer_sound _ _ _ ht
      · cases h
    · cases h

theorem resultTypeOk_sound {s : CaseSite} (h : resultTypeOk s = none) :
    OptAll (fun e => ∃ σ, HasType s.ctx e σ ∧ Assignable s.op.result.type σ) s.case.result := by
  unfold resultTypeOk at h
  unfold OptAll
  split
  · trivial
  next e he =>
    rw [he] at h
    simp only at h
    split at h
    next σ hσ =>
      split at h
      next hA => exact ⟨σ, infer_sound _ _ _ hσ, hA⟩
      · cases h
    · cases h

theorem rangeMeetsOk_sound {s : CaseSite} (h : rangeMeetsOk s = none)
    (ht : resultTypeOk s = none) : RangeMeets s := by
  intro r hr e he ρ hB w hw
  unfold rangeMeetsOk at h
  rw [ht] at h
  simp only [Option.isSome_none, Bool.false_eq_true, ↓reduceIte] at h
  rw [hr, he] at h
  simp only at h
  split at h
  next hf => exact fit_sound hB hf hw
  · cases h
  · cases h

theorem textMeetsOk_sound {s : CaseSite} (h : textMeetsOk s = none) : TextMeets s := by
  intro n hn e he ρ hB t ht
  unfold textMeetsOk at h
  rw [hn, he] at h
  simp only at h
  split at h
  next i hi =>
    split at h
    next hw =>
      have := lengthBound_sound hB hi ht
      unfold Iv.has at this
      omega
    · cases h
  · cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h9 := append_eq_nil_right h
  have g8 := append_eq_nil_left h
  have h8 := append_eq_nil_right g8
  have g7 := append_eq_nil_left g8
  have h7 := append_eq_nil_right g7
  have g6 := append_eq_nil_left g7
  have h6 := append_eq_nil_right g6
  have g5 := append_eq_nil_left g6
  have h5 := append_eq_nil_right g5
  have g4 := append_eq_nil_left g5
  have h4 := append_eq_nil_right g4
  have g3 := append_eq_nil_left g4
  have h3 := append_eq_nil_right g3
  have g2 := append_eq_nil_left g3
  have h2 := append_eq_nil_right g2
  have h1 := append_eq_nil_left g2
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro q hq
    have := report_sound h1 q hq
    unfold paramOk at this; exact ite_none this
  · intro s hs; exact conditionOk_sound (report_sound h2 s hs)
  · intro s hs; exact resultTypeOk_sound (report_sound h3 s hs)
  · intro s hs
    have := report_sound h4 s hs
    unfold refusalOk at this; exact ite_none this
  · intro o ho
    have := report_sound h5 o ho
    unfold lastOk at this; exact ite_none this
  · intro o ho
    have := report_sound h6 o ho
    unfold earlyOk at this; exact ite_none this
  · intro s hs; exact rangeMeetsOk_sound (report_sound h7 s hs) (report_sound h3 s hs)
  · intro s hs; exact textMeetsOk_sound (report_sound h8 s hs)
  · intro s hs k hk
    have := report_sound h9 s hs
    unfold kindOk at this
    rw [hk] at this
    simp only at this
    exact ite_none this

/-! ## What the rules guarantee -/

/-- L.Meets: a body that passes the gate meets its operation's contract.
For every state whose parameters lie within their ranges and lengths,
whenever the body decides, it gives a value the contract allows, and it
refuses only if the operation may refuse. -/
theorem body_meets {m : Model} (hs : Spec m) {o : Operation} (ho : o ∈ libraryOps m)
    {ρ : Env} (hB : Fits (ctxBounds (opCtx m o)) ρ) {r : Option Val}
    (hr : run ρ o.cases.toList = some r) :
    OptAll (Allowed o) r ∧ (r = none → o.refuses = true) := by
  obtain ⟨p, hp, hf, hout⟩ := run_case o.cases.toList _ r hB hr
  have hsite : (⟨o, caseCtx m o p.2, p.1, p.2⟩ : CaseSite) ∈ caseSites m := by
    unfold caseSites
    exact List.mem_flatMap.2 ⟨o, ho, List.mem_map.2 ⟨p, hp, rfl⟩⟩
  have hint := hs.2.2.2.2.2.2.1 _ hsite
  have htext := hs.2.2.2.2.2.2.2.1 _ hsite
  have hrefuse := hs.2.2.2.1 _ hsite
  unfold outcome at hout
  cases hres : p.2.result with
  | none =>
    rw [hres] at hout
    simp only [Option.some.injEq] at hout
    subst hout
    exact ⟨trivial, fun _ => hrefuse hres⟩
  | some e =>
    rw [hres] at hout
    simp only at hout
    cases hv : eval ρ e with
    | none => rw [hv] at hout; cases hout
    | some v =>
      rw [hv] at hout
      simp only [Option.map_some, Option.some.injEq] at hout
      subst hout
      refine ⟨⟨fun rr hrr => ?_, fun n t hn ht => ?_⟩, fun h => by cases h⟩
      · exact hint rr hrr e hres ρ hf v hv
      · exact htext n hn e hres ρ hf t (ht ▸ hv)

end Qed.Library
