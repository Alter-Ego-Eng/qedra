/-
Bridges (`Operation NAME with P (T) and … gives T [or refuses].`): operations
outside the model, known only by their contract, and bound per target to a
library. A transition calls one with `set the X to the result of NAME with
(ARG, …) [or refuse]`; like `set`, the arguments read the state from before
the event.

- B.Contract: a contract is bounded. Every integer parameter and the result
  have a non-empty range, every text a length, every list parameter a
  capacity of at least 2; ranges are on integers and lengths on texts; the
  result is one value. Events take single values (lists are for operations).
- B.Call: a call names an operation and passes one argument per parameter,
  each of the parameter's type (a list parameter takes a list attribute); it
  sets a single-valued attribute that accepts the result, and that nothing
  else in the transition sets.
- B.Pre: the arguments meet the preconditions: an integer lies in the
  parameter's range, a text fits its length, a list holds no more values than
  its capacity, each within its range.
- B.Post: the result, as the contract allows it, fits the attribute it is set
  to: within the attribute's range and length.
- B.Refusal: a call to an operation that may refuse says `or refuse` (the
  event is then refused), and only such a call does.

Semantics: `Meets o f` says that an implementation `f` meets the contract of
`o`. The gate never reads implementations: `arg_meets_pre` and `result_fits`
hold for every implementation that meets the contract, and generated code
checks the result where a target cannot trust the library.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions
import Qed.Gate.Ranges
import Qed.Gate.Lists

namespace Qed.Bridges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions Qed.Ranges Qed.Lists

/-! ## Optional values in specifications -/

/-- Holds of the value, if there is one. -/
def OptAll {α : Type} (P : α → Prop) : Option α → Prop
  | none => True
  | some a => P a

/-- There is a value, and it satisfies `P`. -/
def OptSome {α : Type} (P : α → Prop) : Option α → Prop
  | none => False
  | some a => P a

instance {α : Type} (P : α → Prop) [DecidablePred P] (o : Option α) : Decidable (OptAll P o) := by
  cases o <;> unfold OptAll <;> infer_instance

instance {α : Type} (P : α → Prop) [DecidablePred P] (o : Option α) : Decidable (OptSome P o) := by
  cases o <;> unfold OptSome <;> infer_instance

/-! ## Where the rules apply -/

def operations (m : Model) : List Operation := m.operations.toList

def opOf (m : Model) (o : Id) : Option Operation := (operations m).find? (·.id == o)

/-- What a contract states: its parameters, then its result. -/
def contractParams (o : Operation) : List Parameter := o.params.toList ++ [o.result]

def opParams (m : Model) : List (Operation × Parameter) :=
  (operations m).flatMap fun o => (contractParams o).map (o, ·)

def classCalls (m : Model) : List (Class × Transition × Call) :=
  (classTransitions m).flatMap fun p => p.2.calls.toList.map (p.1, p.2, ·)

/-- A call to a declared operation, in its transition's context. -/
structure CallSite where
  ctx : Ctx
  trans : Transition
  op : Operation
  call : Call

def callSites (m : Model) : List CallSite :=
  (classCalls m).filterMap fun q =>
    (opOf m q.2.2.operation).map fun o => ⟨transitionCtx m (q.1, q.2.1), q.2.1, o, q.2.2⟩

/-- An argument of a call, with the parameter it is passed for. -/
structure ArgSite where
  site : CallSite
  param : Parameter
  arg : Expr

def argSites (m : Model) : List ArgSite :=
  (callSites m).flatMap fun s =>
    (s.op.params.toList.zip s.call.args.toList).map fun pe => ⟨s, pe.1, pe.2⟩

/-- The attributes a transition sets, by `set` and by calls. -/
def setTargets (t : Transition) : List Id :=
  t.effect.toList.map (·.target) ++ t.calls.toList.map (·.target)

/-! ## Semantics: what a contract means -/

/-- An argument: one value, or the values of a list. -/
inductive Arg where
  | one (v : Val)
  | many (vs : List Val)

/-- An argument meets a parameter's preconditions: its range, length and capacity. -/
def ArgPre (p : Parameter) : Arg → Prop
  | .one v => (∀ r, p.range = some r → InRange p.type r v)
      ∧ (∀ n s, p.length = some n → v = .text s → (s.length : Int) ≤ n)
  | .many vs => (∀ c, p.capacity = some c → (vs.length : Int) ≤ c)
      ∧ (∀ r, p.range = some r → ∀ v ∈ vs, InRange p.type r v)

/-- A result the contract allows: within the result's range and length. -/
def Allowed (o : Operation) (v : Val) : Prop :=
  (∀ r, o.result.range = some r → InRange o.result.type r v)
  ∧ (∀ n s, o.result.length = some n → v = .text s → (s.length : Int) ≤ n)

/-- An implementation meets the contract: for arguments that meet the
preconditions it gives an allowed result, or none only if the operation may
refuse. -/
def Meets (o : Operation) (f : List Arg → Option Val) : Prop :=
  ∀ args, args.length = o.params.size →
    (∀ p a, (p, a) ∈ o.params.toList.zip args → ArgPre p a) →
    match f args with
    | some v => Allowed o v
    | none => o.refuses = true

/-- The argument passed for a parameter, in a state. -/
def evalArg (ρ : Env) (p : Parameter) (e : Expr) : Option Arg :=
  match p.capacity, e with
  | some _, .AttrRef a => (ρ.list a).map .many
  | some _, _ => none
  | none, _ => (eval ρ e).map .one

/-! ## Specification -/

/-- A parameter or result is bounded (B.Contract). -/
def Bounded (p : Parameter) : Prop :=
  (p.type = intT → OptSome (fun r => r.min ≤ r.max ∧ r.whole = true) p.range)
  ∧ (p.type = textT → OptSome (fun n => 1 ≤ n) p.length)
  -- A decimal's range may have decimals and exclude a bound, and holds a value.
  ∧ (p.range.isSome → p.type = intT ∨ p.type = decT)
  ∧ (p.type = decT → OptAll (fun r => r.lo.lt r.hi = true
      ∨ (r.lo.le r.hi = true ∧ r.minExcluded = false ∧ r.maxExcluded = false)) p.range)
  ∧ (p.length.isSome → p.type = textT)
  ∧ OptAll (fun c => 2 ≤ c) p.capacity

instance (p : Parameter) : Decidable (Bounded p) := by unfold Bounded; infer_instance

/-- The attribute set by a call accepts the result, and nothing else in the
transition sets it. -/
def TargetOk (s : CallSite) : Prop :=
  OptSome (fun τ => Assignable τ s.op.result.type) (s.ctx.attrType s.call.target)
  ∧ (setTargets s.trans).count s.call.target = 1

instance (s : CallSite) : Decidable (TargetOk s) := by unfold TargetOk; infer_instance

/-- Every value of type `t'` within `r'` is one of type `t` within `r`. -/
def rangeWithin (t' : TypeRef) (r' : Range) (t : TypeRef) (r : Range) : Bool :=
  if t = decT then
    if t' = decT then (DIv.ofRange r').within r else (DIv.ofIv (ofRange r')).within r
  else decide (t' ≠ decT) && decide ((ofRange r').within (ofRange r))

theorem rangeWithin_sound {t' t : TypeRef} {r' r : Range} (h : rangeWithin t' r' t r = true)
    {w : Val} (hw : InRange t' r' w) : InRange t r w := by
  unfold rangeWithin at h
  unfold InRange at *
  by_cases ht : t = decT <;> by_cases ht' : t' = decT <;>
    simp only [ht, ht', ↓reduceIte, ne_eq, not_true_eq_false, decide_false, Bool.false_and,
      Bool.false_eq_true, not_false_eq_true, decide_true, Bool.true_and, decide_eq_true_eq]
      at h hw ⊢
  · obtain ⟨q, hq, hi⟩ := hw; exact ⟨q, hq, within_sound hi h⟩
  · obtain ⟨q, hq, hi⟩ := isWithin_ofIv hw; exact ⟨q, hq, within_sound hi h⟩
  · exact isIn_within hw h

/-- Every result the contract allows fits the attribute (B.Post). -/
def PostOk (s : CallSite) : Prop :=
  OptAll (fun x => OptSome (fun rr => rangeWithin s.op.result.type rr x.1 x.2 = true)
      s.op.result.range) (rangeFor s.ctx s.call.target)
  ∧ OptAll (fun n => OptSome (fun k => k ≤ n) s.op.result.length) (lengthOf s.ctx s.call.target)

instance (s : CallSite) : Decidable (PostOk s) := by
  unfold PostOk; infer_instance

/-- A list argument: a list attribute of the element type, no longer than the
parameter's capacity, its elements within the parameter's range and length. -/
def ListArgOk (Γ : Ctx) (p : Parameter) (c : Int) : Expr → Prop
  | .AttrRef a => OptSome (fun x => Assignable p.type x.type
      ∧ OptSome (fun n => n ≤ c) (maxOf x)
      ∧ OptAll (fun r => OptSome (fun rx => rangeWithin x.type rx p.type r = true) x.range) p.range
      ∧ OptAll (fun n => OptSome (fun k => k ≤ n) x.length) p.length)
      (Γ.listAttr a)
  | _ => False

instance (Γ : Ctx) (p : Parameter) (c : Int) (e : Expr) : Decidable (ListArgOk Γ p c e) := by
  cases e <;> unfold ListArgOk <;> infer_instance

def Spec (m : Model) : Prop :=
  -- Contracts are bounded; results are one value; events take single values.
  (∀ q ∈ opParams m, Bounded q.2)
  ∧ (∀ o ∈ operations m, o.result.capacity = none)
  ∧ (∀ q ∈ Ranges.eventParams m, q.2.capacity = none)
  -- Calls name an operation, set an attribute that accepts the result, and
  -- pass one argument per parameter.
  ∧ (∀ q ∈ classCalls m, (opOf m q.2.2.operation).isSome)
  ∧ (∀ s ∈ callSites m, TargetOk s)
  ∧ (∀ s ∈ callSites m, s.call.args.size = s.op.params.size)
  -- A refusal is handled exactly where it can happen.
  ∧ (∀ s ∈ callSites m, s.call.refuse = s.op.refuses)
  -- Every result the contract allows fits the attribute.
  ∧ (∀ s ∈ callSites m, PostOk s)
  -- Single-value arguments have the parameter's type and meet its range and length.
  ∧ (∀ a ∈ argSites m, a.param.capacity = none →
      ∃ σ, HasType a.site.ctx a.arg σ ∧ Assignable a.param.type σ)
  ∧ (∀ a ∈ argSites m, a.param.capacity = none → ∀ r, a.param.range = some r →
      ∀ ρ, Fits (ctxBounds a.site.ctx) ρ → GuardHolds ρ a.site.trans.guard →
      ∀ w, eval ρ a.arg = some w → InRange a.param.type r w)
  ∧ (∀ a ∈ argSites m, a.param.capacity = none → ∀ n, a.param.length = some n →
      ∀ ρ, Fits (ctxBounds a.site.ctx) ρ → GuardHolds ρ a.site.trans.guard →
      ∀ s, eval ρ a.arg = some (.text s) → (s.length : Int) ≤ n)
  -- List arguments meet the parameter's capacity and range.
  ∧ (∀ a ∈ argSites m, ∀ c, a.param.capacity = some c → ListArgOk a.site.ctx a.param c a.arg)

/-! ## Checks -/

def paramWhat (o : Operation) (p : Parameter) : String :=
  if p.name = "result" then s!"the result of {words o.name}"
  else s!"the parameter {words p.name} of {words o.name}"

def boundedOk (q : Operation × Parameter) : Option Diagnostic :=
  if Bounded q.2 then none
  else
    let what := paramWhat q.1 q.2
    let (msg, hint) :=
      if q.2.type = intT ∧ q.2.range.isNone then
        (s!"{what} is an integer without a range", "write \"integer from MIN to MAX\"")
      else if q.2.type = textT ∧ q.2.length.isNone then
        (s!"{what} is a text without a length", "write \"text of at most N characters\"")
      else if q.2.capacity.any (· < 2) then
        (s!"{what} is a list of fewer than 2 values", "write \"list of at most N\" with N at least 2")
      else
        (s!"{what} has an empty range, or a range or length on the wrong type",
          "give ranges to integers (whole, MIN at most MAX) and decimals, and lengths to texts")
    some (err q.1.id ModelRule.BContract s!"{msg}: a contract states the bounds of what it takes and gives" hint)

def resultOneOk (o : Operation) : Option Diagnostic :=
  if o.result.capacity = none then none
  else some (err o.id ModelRule.BContract s!"the result of {words o.name} is a list"
    "an operation gives one value")

def eventParamOk (q : Transition × Parameter) : Option Diagnostic :=
  if q.2.capacity = none then none
  else some (err q.1.id ModelRule.BContract s!"the parameter {words q.2.name} of an event is a list"
    "events take single values; pass lists to operations")

def opFoundOk (m : Model) (q : Class × Transition × Call) : Option Diagnostic :=
  if (opOf m q.2.2.operation).isSome then none
  else some (err q.2.1.id ModelRule.BCall s!"there is no operation {words q.2.2.operation}"
    "declare it with \"Operation NAME with ... gives ...\"")

def targetOk (s : CallSite) : Option Diagnostic :=
  if TargetOk s then none
  else
    let what := s!"the {words (lastSegment s.call.target)}"
    if (setTargets s.trans).count s.call.target = 1 then
      some (err s.trans.id ModelRule.BCall
        s!"{what} cannot hold the result of {words s.op.name} ({typeName s.op.result.type})"
        "set an attribute of the result's type")
    else
      some (err s.trans.id ModelRule.BCall s!"{what} is set more than once by this transition"
        "set each attribute once")

def values (n : Nat) : String := if n = 1 then "1 value" else s!"{n} values"

def arityOk (s : CallSite) : Option Diagnostic :=
  if s.call.args.size = s.op.params.size then none
  else some (err s.trans.id ModelRule.BCall
    s!"{words s.op.name} takes {values s.op.params.size}, but the call passes {s.call.args.size}"
    "pass one value per parameter, in order: \"with (A, B)\"")

def refusalOk (s : CallSite) : Option Diagnostic :=
  if s.call.refuse = s.op.refuses then none
  else if s.op.refuses then
    some (err s.trans.id ModelRule.BRefusal s!"{words s.op.name} may refuse, and the call does not say what then"
      "end the call with \"or refuse\": the event is then refused")
  else
    some (err s.trans.id ModelRule.BRefusal s!"{words s.op.name} never refuses"
      "remove \"or refuse\"")

def postOk (s : CallSite) : Option Diagnostic :=
  if PostOk s then none
  else
    let what := s!"the {words (lastSegment s.call.target)}"
    let gives := match s.op.result.range, s.op.result.length with
      | some r, _ => s!"anything {rangeText r}"
      | none, some n => s!"a text of up to {num n} characters"
      | none, none => "a value without bounds"
    let holds := match rangeFor s.ctx s.call.target, lengthOf s.ctx s.call.target with
      | some (_, r), _ => s!"holds values {rangeText r}"
      | none, some n => s!"holds at most {num n} characters"
      | none, none => "has no bounds"
    some (err s.trans.id ModelRule.BPost
      s!"{words s.op.name} may give {gives}, but {what} {holds}"
      s!"widen the range or length of {what}, or narrow the result of {words s.op.name}")

def argWhat (a : ArgSite) : String :=
  s!"the value passed to {words a.site.op.name} for {words a.param.name}"

def argTypeOk (a : ArgSite) : Option Diagnostic :=
  match a.param.capacity with
  | some _ => none
  | none =>
    match infer a.site.ctx a.arg with
    | none => some (err a.site.trans.id ModelRule.BCall s!"{argWhat a} is ill-typed: {why a.site.ctx a.arg}"
        "fix the value expression")
    | some σ =>
      if Assignable a.param.type σ then none
      else some (err a.site.trans.id ModelRule.BCall
        s!"{argWhat a} is a {typeName σ}, but {words a.param.name} is a {typeName a.param.type}"
        s!"pass a value of type {typeName a.param.type}")

def argRangeCheck (a : ArgSite) (r : Range) : Option Diagnostic :=
  match fit (refineOpt (ctxBounds a.site.ctx) a.site.trans.guard) a.param.type r a.arg with
  | .within => none
  | .unbounded => some (err a.site.trans.id ModelRule.BPre
      s!"cannot show that {argWhat a} is within the parameter's range ({rangeText r}): the value uses a number without a range"
      "give a range to every integer attribute and parameter the value uses")
  | .outside values => some (err a.site.trans.id ModelRule.BPre
      s!"{argWhat a} may be {values}, outside the parameter's range ({rangeText r})"
      "add a condition such as \"if the ... is less than ...\", or narrow a range")

def argRangeOk (a : ArgSite) : Option Diagnostic :=
  match a.param.capacity, a.param.range with
  | none, some r => argRangeCheck a r
  | _, _ => none

def argLengthCheck (a : ArgSite) (n : Int) : Option Diagnostic :=
  match lengthBound (refineOpt (ctxBounds a.site.ctx) a.site.trans.guard) a.arg with
  | some i =>
    if i.hi ≤ n then none
    else some (err a.site.trans.id ModelRule.BPre
      s!"{argWhat a} may have {num i.hi} characters, more than its {num n}"
      "pass a text with a stated length no longer than the parameter's")
  | none => some (err a.site.trans.id ModelRule.BPre
      s!"cannot show that {argWhat a} fits its {num n} characters"
      "pass a text attribute or parameter with a stated length (\"text of at most N characters\")")

def argLengthOk (a : ArgSite) : Option Diagnostic :=
  match a.param.capacity, a.param.length with
  | none, some n => argLengthCheck a n
  | _, _ => none

/-- The length of each value of a list, in a message. -/
def characters : Option Int → String
  | some n => s!" of at most {num n} characters"
  | none => ""

def argListOk (a : ArgSite) : Option Diagnostic :=
  match a.param.capacity with
  | none => none
  | some c =>
    if ListArgOk a.site.ctx a.param c a.arg then none
    else
      let want := s!"the parameter {words a.param.name} of {words a.site.op.name} takes at most {num c} values{match a.param.range with
        | some r => s!" {rangeText r}" | none => ""}{characters a.param.length}"
      let msg := match a.arg with
        | .AttrRef x =>
          match a.site.ctx.listAttr x with
          | some l => s!"the {words (lastSegment x)} (at most {match maxOf l with
              | some n => num n | none => "any number of"} values{match l.range with
              | some r => s!" {rangeText r}" | none => ""}{characters l.length}) does not fit: {want}"
          | none => s!"the {words (lastSegment x)} is not a list attribute: {want}"
        | _ => s!"{argWhat a} is not a list attribute: {want}"
      some (err a.site.trans.id ModelRule.BPre msg
        s!"pass \"the L\" for a list attribute declared as \"list of at most N {typeName a.param.type}\" that fits")

def check (m : Model) : List Diagnostic :=
  report (opParams m) boundedOk
  ++ report (operations m) resultOneOk
  ++ report (Ranges.eventParams m) eventParamOk
  ++ report (classCalls m) (opFoundOk m)
  ++ report (callSites m) targetOk
  ++ report (callSites m) arityOk
  ++ report (callSites m) refusalOk
  ++ report (callSites m) postOk
  ++ report (argSites m) argTypeOk
  ++ report (argSites m) argRangeOk
  ++ report (argSites m) argLengthOk
  ++ report (argSites m) argListOk

/-! ## Soundness -/

theorem ite_none {P : Prop} [Decidable P] {d : Diagnostic} (h : (if P then none else some d) = none) :
    P := by
  by_cases hp : P
  · exact hp
  · simp only [hp, ↓reduceIte] at h; cases h

theorem boundedOk_sound {q : Operation × Parameter} (h : boundedOk q = none) : Bounded q.2 := by
  unfold boundedOk at h
  by_cases hb : Bounded q.2
  · exact hb
  · simp only [hb, ↓reduceIte] at h; cases h

theorem targetOk_sound {s : CallSite} (h : targetOk s = none) : TargetOk s := by
  unfold targetOk at h
  by_cases hb : TargetOk s
  · exact hb
  · simp only [hb, ↓reduceIte] at h; split at h <;> cases h

theorem refusalOk_sound {s : CallSite} (h : refusalOk s = none) : s.call.refuse = s.op.refuses := by
  unfold refusalOk at h
  by_cases hb : s.call.refuse = s.op.refuses
  · exact hb
  · simp only [hb, ↓reduceIte] at h; split at h <;> cases h

theorem argTypeOk_sound {a : ArgSite} (h : argTypeOk a = none) (hc : a.param.capacity = none) :
    ∃ σ, HasType a.site.ctx a.arg σ ∧ Assignable a.param.type σ := by
  unfold argTypeOk at h
  rw [hc] at h
  simp only at h
  split at h
  · cases h
  next σ hσ =>
    split at h
    next hA => exact ⟨σ, infer_sound _ _ _ hσ, hA⟩
    · cases h

theorem argRangeCheck_sound {a : ArgSite} {r : Range} (h : argRangeCheck a r = none) :
    ∀ ρ, Fits (ctxBounds a.site.ctx) ρ → GuardHolds ρ a.site.trans.guard →
      ∀ w, eval ρ a.arg = some w → InRange a.param.type r w := by
  intro ρ hB hg w hw
  unfold argRangeCheck at h
  split at h
  next hf => exact fit_sound (refineOpt_sound hB hg) hf hw
  · cases h
  · cases h

theorem argLengthCheck_sound {a : ArgSite} {n : Int} (h : argLengthCheck a n = none) :
    ∀ ρ, Fits (ctxBounds a.site.ctx) ρ → GuardHolds ρ a.site.trans.guard →
      ∀ s, eval ρ a.arg = some (.text s) → (s.length : Int) ≤ n := by
  intro ρ hB hg s hs
  unfold argLengthCheck at h
  split at h
  next i hi =>
    split at h
    next hw =>
      have := lengthBound_sound (refineOpt_sound hB hg) hi hs
      unfold Iv.has at this
      omega
    · cases h
  · cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h12 := append_eq_nil_right h
  have g11 := append_eq_nil_left h
  have h11 := append_eq_nil_right g11
  have g10 := append_eq_nil_left g11
  have h10 := append_eq_nil_right g10
  have g9 := append_eq_nil_left g10
  have h9 := append_eq_nil_right g9
  have g8 := append_eq_nil_left g9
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
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro q hq; exact boundedOk_sound (report_sound h1 q hq)
  · intro o ho
    have := report_sound h2 o ho
    unfold resultOneOk at this; exact ite_none this
  · intro q hq
    have := report_sound h3 q hq
    unfold eventParamOk at this; exact ite_none this
  · intro q hq
    have := report_sound h4 q hq
    unfold opFoundOk at this; exact ite_none this
  · intro s hs; exact targetOk_sound (report_sound h5 s hs)
  · intro s hs
    have := report_sound h6 s hs
    unfold arityOk at this; exact ite_none this
  · intro s hs; exact refusalOk_sound (report_sound h7 s hs)
  · intro s hs
    have := report_sound h8 s hs
    unfold postOk at this
    by_cases hp : PostOk s
    · exact hp
    · simp only [hp, ↓reduceIte] at this; cases this
  · intro a ha hc; exact argTypeOk_sound (report_sound h9 a ha) hc
  · intro a ha hc r hr
    have := report_sound h10 a ha
    unfold argRangeOk at this; rw [hc, hr] at this
    exact argRangeCheck_sound this
  · intro a ha hc n hn
    have := report_sound h11 a ha
    unfold argLengthOk at this; rw [hc, hn] at this
    exact argLengthCheck_sound this
  · intro a ha c hc
    have := report_sound h12 a ha
    unfold argListOk at this; rw [hc] at this; simp only at this
    exact ite_none this

/-! ## What the rules guarantee -/

/-- Every result the contract allows, from any implementation, keeps the
attribute within its range (B.Post). -/
theorem result_fits {s : CallSite} (hp : PostOk s) {v : Val} (hv : Allowed s.op v) {t : TypeRef}
    {r : Range} (hr : rangeFor s.ctx s.call.target = some (t, r)) : InRange t r v := by
  have h1 := hp.1
  rw [hr] at h1
  unfold OptAll at h1
  revert h1
  cases hrr : s.op.result.range with
  | none => intro h1; exact absurd h1 (by unfold OptSome; exact id)
  | some rr => intro h1; exact rangeWithin_sound h1 (hv.1 rr hrr)

/-- A single-value argument that passes the gate meets its parameter's
preconditions in every state the transition runs in (B.Pre). -/
theorem arg_meets_pre {a : ArgSite} (hc : a.param.capacity = none)
    (hr : ∀ r, a.param.range = some r → ∀ ρ, Fits (ctxBounds a.site.ctx) ρ →
      GuardHolds ρ a.site.trans.guard → ∀ w, eval ρ a.arg = some w → InRange a.param.type r w)
    (hl : ∀ n, a.param.length = some n → ∀ ρ, Fits (ctxBounds a.site.ctx) ρ →
      GuardHolds ρ a.site.trans.guard → ∀ s, eval ρ a.arg = some (.text s) → (s.length : Int) ≤ n)
    {ρ : Env} (hB : Fits (ctxBounds a.site.ctx) ρ) (hg : GuardHolds ρ a.site.trans.guard)
    {x : Arg} (he : evalArg ρ a.param a.arg = some x) : ArgPre a.param x := by
  unfold evalArg at he
  rw [hc] at he
  simp only at he
  cases hv : eval ρ a.arg with
  | none => rw [hv] at he; cases he
  | some v =>
    rw [hv] at he
    simp only [Option.map_some, Option.some.injEq] at he
    subst he
    exact ⟨fun r hr' => hr r hr' ρ hB hg v hv,
      fun n s hn hs => hl n hn ρ hB hg s (hs ▸ hv)⟩

end Qed.Bridges
