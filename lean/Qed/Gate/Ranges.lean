/-
Range rules: integer ranges (`from 0 to 1200`) are well formed, initial values
fit their attributes, every `set ... to ...` keeps a ranged attribute within
its range, and no intermediate result leaves 32-bit integers.

The meaning of expressions is the evaluator `eval`. The checker computes an
interval for each integer expression (`bound`) from the declared ranges of
attributes and event parameters, narrowed by the facts that the transition's
`if` condition establishes (`refine`). `bound_sound` proves that every value
the expression can take in a state that respects the ranges lies in the
interval, and `refine_sound` that a true condition makes its facts hold. So
the range of a ranged attribute is a proved invariant of every transition:
values that start in range (initial values, checked) stay in range
(`Qed.Safety`). The same holds of decimals, exactly (`decBound`).
-/
import Qed.Report
import Qed.Gate.Ranges.Sites

namespace Qed.Ranges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-! ## The bounds of a model -/

/-- The whole numbers a range bounds: none for a decimal, whose values are
not whole (`decOf`). -/
def rangeOf (t : TypeRef) (r : Option Range) : Option Iv :=
  if t = decT then none else r.bind fun r => if r.unbounded.isSome then none else some (ofRange r)

/-- The values a decimal's range holds; none for another type. -/
def decOf (t : TypeRef) (r : Option Range) : Option DIv :=
  if t = decT then r.map .ofRange else none

def attrBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x => rangeOf x.type x.range

def paramBounds (params : List Parameter) (p : String) : Option Iv :=
  (params.find? (·.name == p)).bind fun x => rangeOf x.type x.range

/-- The number of elements of a list with a stated maximum (`list of at most N`). -/
def countBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x =>
    match x.multiplicity.upper with
    | some n => if n ≠ 1 then some ⟨x.multiplicity.lower, n⟩ else none
    | none => none

/-- The elements of a list of integers with a range. -/
def elemBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x =>
    if x.multiplicity.upper ≠ some 1 then rangeOf x.type x.range else none

/-- The length of a text with a stated maximum (`text of at most N characters`). -/
def lenBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x => x.length.map (⟨0, ·⟩)

def plenBounds (params : List Parameter) (p : String) : Option Iv :=
  (params.find? (·.name == p)).bind fun x => x.length.map (⟨0, ·⟩)

/-- The range of each operation's result: what a call gives. -/
def resultBounds (ops : List Operation) (o : Id) : Option Iv :=
  (ops.find? (·.id == o)).bind fun x => rangeOf x.result.type x.result.range

/-- The range of an attribute of another object (step 28d), from the
attributes of every class. Every object of a population keeps its values
within their ranges: what the gate proves of each class's own effects and
initial values, so assuming it of the other objects is the induction step
of the population's soundness. -/
def memberBounds (members : List (Id × List Attribute)) (a : Id) : Option Iv :=
  (members.findSome? fun p => p.2.find? (·.id == a)).bind fun x => rangeOf x.type x.range

/-- The lengths of the texts of other objects, by the same induction. -/
def memberLenBounds (members : List (Id × List Attribute)) (a : Id) : Option Iv :=
  (members.findSome? fun p => p.2.find? (·.id == a)).bind fun x => x.length.map (⟨0, ·⟩)

def attrDecs (attrs : List Attribute) (a : Id) : Option DIv :=
  (attrs.find? (·.id == a)).bind fun x => decOf x.type x.range

def paramDecs (params : List Parameter) (p : String) : Option DIv :=
  (params.find? (·.name == p)).bind fun x => decOf x.type x.range

def elemDecs (attrs : List Attribute) (a : Id) : Option DIv :=
  (attrs.find? (·.id == a)).bind fun x =>
    if x.multiplicity.upper ≠ some 1 then decOf x.type x.range else none

def resultDecs (ops : List Operation) (o : Id) : Option DIv :=
  (ops.find? (·.id == o)).bind fun x => decOf x.result.type x.result.range

def ctxBounds (Γ : Ctx) : Bounds :=
  { attr := attrBounds Γ.attrs, param := paramBounds Γ.params, count := countBounds Γ.attrs,
    elem := elemBounds Γ.attrs, len := lenBounds Γ.attrs, plen := plenBounds Γ.params, exprs := [],
    result := resultBounds Γ.ops, member := memberBounds Γ.members,
    memberLen := memberLenBounds Γ.members, dattr := attrDecs Γ.attrs, dparam := paramDecs Γ.params,
    delem := elemDecs Γ.attrs, dresult := resultDecs Γ.ops }

/-- What holds when a transition's effects run: its condition was true. -/
def GuardHolds (ρ : Env) : Option Expr → Prop
  | none => True
  | some g => eval ρ g = some (.bool true)

def refineOpt (B : Bounds) : Option Expr → Bounds
  | none => B
  | some g => refine B g

theorem refineOpt_sound {B : Bounds} {ρ : Env} {g : Option Expr} (hB : Fits B ρ)
    (hg : GuardHolds ρ g) : Fits (refineOpt B g) ρ := by
  cases g with
  | none => exact hB
  | some g => exact refine_sound g B hB hg

/-- What the body of an operation sees: its parameters, and no attributes. -/
def opCtx (m : Model) (o : Operation) : Ctx :=
  -- An operation of a class (step 35d) reads the attributes of its objects.
  match o.context.bind fun c => m.classes.toList.find? (·.id == c) with
  | some k => classCtx m k o.params.toList
  | none => { attrs := [], params := o.params.toList, literals := literals m, ops := m.operations.toList,
              members := m.classes.toList.map fun k => (k.id, inheritedAttrs m m.classes.size k),
              supers := supers m, links := links m, lists := lists m }

/-- What a case sees: the operation's context, with the decreasing parameter
read as the kind the case tests (`if the e is a Binary`, step 35e). -/
def caseCtx (m : Model) (o : Operation) (c : Case) : Ctx :=
  let Γ := opCtx m o
  match c.kind, o.measure with
  | some k, some n =>
    { Γ with params := Γ.params.map fun p =>
        if p.name == n then { p with type := .ClassTypeRef k } else p }
  | _, _ => Γ

/-- Each case of a body, with the bounds before its own condition: the
conditions of the cases before it were false. A case that tests a kind may
fail by its kind alone: the cases after it learn nothing. -/
def caseBounds (B : Bounds) : List Case → List (Bounds × Case)
  | [] => []
  | c :: cs =>
    (B, c) :: caseBounds (match c.kind, c.condition with
      | none, some g => refineFalse B g
      | _, _ => B) cs

/-- The cases of the bodies of the model's operations, with their bounds. -/
def opCases (m : Model) : List (Operation × Bounds × Case) :=
  m.operations.toList.flatMap fun o =>
    (caseBounds (ctxBounds (opCtx m o)) o.cases.toList).map fun p => (o, p.1, p.2)

/-- An expression that runs: a rule, a condition or a value set by an effect,
with the bounds of its context and the condition that holds when it runs. -/
structure Site where
  element : Id
  bounds : Bounds
  guard : Option Expr
  expr : Expr

def baseSites (m : Model) : List Site :=
  (classInvariants m).map (fun p => ⟨p.2.id, ctxBounds (classCtx m p.1 []), none, p.2.expr⟩)
  ++ (classTransitions m).filterMap (fun p =>
      p.2.guard.map fun g => ⟨p.2.id, ctxBounds (transitionCtx m p), none, g⟩)
  ++ (classAssignments m).map (fun q =>
      ⟨q.2.1.id, ctxBounds (transitionCtx m (q.1, q.2.1)), q.2.1.guard, q.2.2.value⟩)
  ++ (classTransitions m).flatMap (fun p =>
      p.2.updates.toList.filterMap fun u =>
        u.value.map fun e => ⟨p.2.id, ctxBounds (transitionCtx m p), p.2.guard, e⟩)
  ++ (classTransitions m).flatMap (fun p =>
      p.2.calls.toList.flatMap fun c =>
        c.args.toList.map fun e => ⟨p.2.id, ctxBounds (transitionCtx m p), p.2.guard, e⟩)
  ++ (opCases m).flatMap (fun q =>
      q.2.2.condition.toList.map (fun g => ⟨q.1.id, q.2.1, none, g⟩)
      ++ q.2.2.result.toList.map (fun e => ⟨q.1.id, q.2.1, q.2.2.condition, e⟩))

/-- A site, and the conditions of its quantifiers as sites of their own. -/
def withBodies (s : Site) : List Site :=
  s :: (bodies s.bounds s.expr).map fun p => ⟨s.element, p.1, none, p.2⟩

def sites (m : Model) : List Site := (baseSites m).flatMap withBodies

/-- What runs at a base site runs at one of the sites, in the state of the
site or of one of its bodies, and the site's bounds hold there. -/
theorem site_of_run {m : Model} {s : Site} (hs : s ∈ baseSites m) {ρ : Env} (hB : Fits s.bounds ρ)
    (hg : GuardHolds ρ s.guard) {ρ' : Env} {n : Expr} (hr : Runs ρ s.expr ρ' n) :
    ∃ s' ∈ sites m, Fits (refineOpt s'.bounds s'.guard) ρ' ∧ Here ρ' s'.expr n := by
  rcases runs_covered hr s.bounds hB with ⟨rfl, hm⟩ | ⟨p, hp, hf, hm⟩
  · exact ⟨s, List.mem_flatMap.mpr ⟨s, hs, List.mem_cons_self ..⟩, refineOpt_sound hB hg, hm⟩
  · exact ⟨⟨s.element, p.1, none, p.2⟩,
      List.mem_flatMap.mpr ⟨s, hs, List.mem_cons_of_mem _ (List.mem_map.mpr ⟨p, hp, rfl⟩)⟩, hf, hm⟩

def eventParams (m : Model) : List (Transition × Parameter) :=
  (classTransitions m).flatMap fun p => p.2.event.params.toList.map (p.2, ·)

/-- The context of an initial value: no attributes or parameters. -/
def literalCtx (m : Model) : Ctx :=
  { attrs := [], params := [], literals := literals m, ops := m.operations.toList }

def IsLiteral : Expr → Prop
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ => True
  | _ => False

instance (e : Expr) : Decidable (IsLiteral e) := by
  cases e <;> unfold IsLiteral <;> infer_instance

/-- A number lies in the range: an integer among the whole numbers it
holds, a decimal between its bounds (compared exactly); other literals have
no range. -/
def literalIn (r : Range) : Expr → Bool
  | .IntLit v => decide ((ofRange r).lo ≤ v ∧ v ≤ (ofRange r).hi)
  | .DecimalLit s => (parseDecimal s).any r.holds
  | _ => true

abbrev LiteralIn (r : Range) (e : Expr) : Prop := literalIn r e = true

/-- The type and the range of an attribute, or of the elements of a list. -/
def rangeFor (Γ : Ctx) (a : Id) : Option (TypeRef × Range) :=
  (Γ.attrs.find? (·.id == a)).bind fun x => x.range.map (x.type, ·)

/-! ## Specification -/

/-- A range bounds a number: an integer (or a measure), whose bounds are
whole and both included, or a decimal, whose bounds may have decimals and
be excluded. Generated from the operation "bounds" of
`model/self/types.tuml` (step 56f). -/
abbrev Bounded (t : TypeRef) (r : Range) : Prop := Qed.Types.bounds t r = true

/-- A range holds some value: an excluded bound needs a larger maximum.
Generated from the rule "a range holds a value" of `model/self/types.tuml`
(step 56f). -/
abbrev NotEmpty := Qed.Types.Range.aRangeHoldsAValue

def WellFormed (t : TypeRef) (r : Range) : Prop := Bounded t r ∧ NotEmpty r

instance (t : TypeRef) (r : Range) : Decidable (WellFormed t r) := by
  unfold WellFormed Bounded NotEmpty; infer_instance

def Spec (m : Model) : Prop :=
  -- Ranges are on integers and not empty.
  (∀ a ∈ allAttrs m, ∀ r, a.range = some r → WellFormed a.type r)
  ∧ (∀ q ∈ eventParams m, ∀ r, q.2.range = some r → WellFormed q.2.type r)
  -- Initial values are literals of the attribute's type, within its range.
  ∧ (∀ a ∈ allAttrs m, ∀ e, a.initial = some e →
      IsLiteral e ∧ a.multiplicity.upper = some 1
      ∧ (∃ σ, HasType (literalCtx m) e σ ∧ Assignable a.type σ)
      ∧ ∀ r, a.range = some r → LiteralIn r e)
  -- Effects keep ranged attributes within their ranges, whole or decimal.
  ∧ (∀ q ∈ classAssignments m, ∀ t r,
      rangeFor (transitionCtx m (q.1, q.2.1)) q.2.2.target = some (t, r) →
      ∀ ρ, Fits (ctxBounds (transitionCtx m (q.1, q.2.1))) ρ → GuardHolds ρ q.2.1.guard →
      ∀ w, eval ρ q.2.2.value = some w → InRange t r w)
  -- Every calculation that runs in a rule, a condition, an effect, a call or
  -- a body, wherever in it, is at one of the sites, whose bounds hold there;
  -- when they bound it, its result fits 32-bit integers.
  ∧ (∀ s ∈ baseSites m, ∀ ρ, Fits s.bounds ρ → GuardHolds ρ s.guard →
      ∀ ρ' n, Runs ρ s.expr ρ' n → isArithNode n = true →
      ∃ s' ∈ sites m, Fits (refineOpt s'.bounds s'.guard) ρ' ∧ n ∈ arithTerms s'.expr
        ∧ ∀ i, bound (refineOpt s'.bounds s'.guard) n = some i →
          ∀ w, eval ρ' n = some w → w.isIn int32)

/-! ## Checks -/

def wellFormedCheck (element what : String) (t : TypeRef) (r : Range) : Option Diagnostic :=
  if WellFormed t r then none
  else if Qed.Types.numeric t = false then
    some (err element ModelRule.RRangeType s!"{what} has a range but is not a number"
      "only integers and decimals have ranges: remove it, or make the type integer or decimal")
  else if ¬ Bounded t r ∧ r.unbounded.isSome then
    let both := if r.hasMax then s!"from MIN to {r.hi.text}" else s!"from {r.lo.text} to MAX"
    some (err element ModelRule.RRangeBound s!"the range of {what} ({rangeText r}) has one bound only, but {what} is an integer: fixed-size targets keep integers and measures in a width chosen from both bounds"
      s!"write both bounds, \"{both}\", or make the type decimal")
  else if ¬ Bounded t r then
    some (err element ModelRule.RRangeBound s!"the range of {what} ({rangeText r}) has a bound that is not a whole number, or excludes one, but {what} is an integer"
      s!"write the whole numbers it holds, \"{r.wholeText}\", or make the type decimal")
  else
    some (err element ModelRule.RRangeEmpty s!"the range of {what} ({rangeText r}) is empty"
      (if r.lo.le r.hi then "a range that excludes a bound needs a larger maximum: widen it, or include both bounds (\"from MIN to MAX\")"
       else "write the smaller bound first"))

def rangeOk (a : Attribute) : Option Diagnostic :=
  match a.range with
  | none => none
  | some r => wellFormedCheck a.id s!"the {words a.name}" a.type r

def paramRangeOk (q : Transition × Parameter) : Option Diagnostic :=
  match q.2.range with
  | none => none
  | some r => wellFormedCheck q.1.id s!"the parameter {words q.2.name}" q.2.type r

def initialCheck (m : Model) (a : Attribute) (e : Expr) : Option Diagnostic :=
  let what := s!"the {words a.name}"
  if ¬ IsLiteral e then
    some (err a.id ModelRule.RInitialType s!"the initial value of {what} is not a literal"
      "write a number, text in quotes, true, false or an enumeration value")
  else if a.multiplicity.upper ≠ some 1 then
    some (err a.id ModelRule.RInitialType s!"{what} holds several values and cannot have an initial value"
      "remove \"initially ...\"")
  else
    match infer (literalCtx m) e with
    | none => some (err a.id ModelRule.RInitialType s!"the initial value of {what} is not a known value"
        "use a value of the attribute's type")
    | some σ =>
      if ¬ Assignable a.type σ then
        some (err a.id ModelRule.RInitialType s!"the initial value of {what} has type {typeName σ}, not {typeName a.type}"
          s!"use a value of type {typeName a.type}")
      else
        match a.range with
        | none => none
        | some r =>
          if LiteralIn r e then none
          else some (err a.id ModelRule.RInitialRange s!"the initial value of {what} is outside its range ({rangeText r})"
            "choose an initial value within the range")

def initialOk (m : Model) (a : Attribute) : Option Diagnostic :=
  match a.initial with
  | none => none
  | some e => initialCheck m a e

/-- `what` names the value in messages: "the total", "a value added to the readings". -/
def effectCheck (what : String) (Γ : Ctx) (t : Transition) (e : Expr) (ty : TypeRef) (r : Range) :
    Option Diagnostic :=
  match fit (refineOpt (ctxBounds Γ) t.guard) ty r e with
  | .within => none
  | .unbounded => some (err t.id ModelRule.REffectRange
      (if ty = decT then
        s!"cannot show that {what} stays within its range ({rangeText r}): the gate bounds a decimal from numbers, values with a range, sums, differences, products and choices of them"
      else s!"cannot show that {what} stays within its range ({rangeText r}): the value uses a number without a range")
      (if ty = decT then "give a range to every value it uses, or set it from a value with a range within this one"
      else "give a range to every integer attribute and parameter the value uses"))
  | .outside values => some (err t.id ModelRule.REffectRange
      s!"{what} may become {values}, outside its range ({rangeText r})"
      (if ty = decT then "narrow the range of a value it uses, or choose another value when it would leave the range"
      else "add a condition such as \"if the ... is less than ...\", or narrow the range of a parameter"))

/-- The effects on decimals, or on the others. -/
def effectOk (m : Model) (decimals : Bool) (q : Class × Transition × Assignment) : Option Diagnostic :=
  let Γ := transitionCtx m (q.1, q.2.1)
  match rangeFor Γ q.2.2.target with
  | none => none
  | some (t, r) =>
    if decide (t = decT) = decimals then
      effectCheck s!"the {words (lastSegment q.2.2.target)}" Γ q.2.1 q.2.2.value t r
    else none

/-- The calculation fits 32 bits within the bounds, or they do not bound
it. The largest power of two that fits is that of 30. -/
def fitsInt32 (B : Bounds) (n : Expr) : Bool :=
  match n with
  | .PowerOfTwo e =>
    match bound B e with
    | some i => decide (i.hi ≤ 30)
    | none => true
  | n =>
    match bound B n with
    | some i => decide (i.within int32)
    | none => true

theorem fitsInt32_sound {B : Bounds} {ρ : Env} (hB : Fits B ρ) {n : Expr} (h : fitsInt32 B n = true)
    {i : Iv} (hi : bound B n = some i) {w : Val} (hw : eval ρ n = some w) : w.isIn int32 := by
  unfold fitsInt32 at h
  split at h
  next e =>
    simp only [bound, Option.bind_eq_some_iff] at hi
    obtain ⟨j, hj, hp⟩ := hi
    simp only [hj, decide_eq_true_eq] at h
    simp only [eval] at hw
    split at hw
    next n hn =>
      split at hw
      next h0 =>
        simp only [Option.some.injEq] at hw
        subst hw
        obtain ⟨u, hu, h1⟩ := bound_sound hB e j _ hj hn
        cases hu
        have h2 : (2 : Int) ^ n.toNat ≤ 2 ^ 30 := two_pow_mono (by unfold Iv.has at h1; omega)
        have h3 : (2 : Int) ^ 0 ≤ 2 ^ n.toNat := two_pow_mono (Nat.zero_le _)
        exact ⟨_, rfl, by unfold int32 Iv.has; simp only; omega⟩
      next => cases hw
    next => cases hw
  next =>
    simp only [hi, decide_eq_true_eq] at h
    exact isIn_within (bound_sound hB _ i w hi hw) h

/-- The diagnostic for a term that may leave 32-bit integers. -/
def overflowDiag (element : Id) (B : Bounds) (n : Expr) : Diagnostic :=
  let i := (bound B n).getD ⟨0, 0⟩
  match n with
  | .Count _ | .Sum _ | .Length _ =>
    err element ModelRule.RAggregate
      s!"a count, sum or length may reach {num i.lo} to {num i.hi}, beyond 32-bit integers (from negative 2147483648 to 2147483647)"
      "lower the list's maximum (\"list of at most N\"), the range of its elements, or the text's length"
  | .PowerOfTwo e =>
    err element ModelRule.ROverflow
      s!"2 to the power of a value that may be {num ((bound B e).getD ⟨0, 0⟩).hi} is beyond 32-bit integers (at most 2147483647)"
      "keep the exponent at most 30: narrow the range of the values it uses"
  | _ =>
    err element ModelRule.ROverflow
      s!"a calculation may reach {num i.lo} to {num i.hi}, beyond 32-bit integers (from negative 2147483648 to 2147483647)"
      "narrow the ranges of the values it uses, or split the calculation"

def overflowOk (s : Site) : Option Diagnostic :=
  let B := refineOpt s.bounds s.guard
  match (arithTerms s.expr).find? (fun n => !fitsInt32 B n) with
  | none => none
  | some n => some (overflowDiag s.element B n)

def check (m : Model) : List Diagnostic :=
  report (allAttrs m) rangeOk
  ++ report (eventParams m) paramRangeOk
  ++ report (allAttrs m) (initialOk m)
  ++ report (classAssignments m) (effectOk m true)
  ++ report (classAssignments m) (effectOk m false)
  ++ report (sites m) overflowOk

/-! ## Soundness -/

theorem wellFormedCheck_sound {e w : String} {t : TypeRef} {r : Range}
    (h : wellFormedCheck e w t r = none) : WellFormed t r := by
  unfold wellFormedCheck at h
  split at h
  · assumption
  · split at h
    · cases h
    · split at h
      · cases h
      · split at h <;> cases h

theorem initialCheck_sound {m : Model} {a : Attribute} {e : Expr} (h : initialCheck m a e = none) :
    IsLiteral e ∧ a.multiplicity.upper = some 1
      ∧ (∃ σ, HasType (literalCtx m) e σ ∧ Assignable a.type σ)
      ∧ ∀ r, a.range = some r → LiteralIn r e := by
  unfold initialCheck at h
  simp only at h
  split at h
  · cases h
  next hl =>
    split at h
    · cases h
    next hm =>
      split at h
      · cases h
      next σ hσ =>
        split at h
        · cases h
        next ha =>
          refine ⟨Decidable.of_not_not hl, Decidable.of_not_not hm,
            ⟨σ, infer_sound _ _ _ hσ, Decidable.of_not_not ha⟩, ?_⟩
          intro r hr
          rw [hr] at h
          simp only at h
          split at h
          · assumption
          · cases h

theorem effectCheck_sound {what : String} {Γ : Ctx} {t : Transition} {e : Expr} {ty : TypeRef}
    {r : Range} (h : effectCheck what Γ t e ty r = none) :
    ∀ ρ, Fits (ctxBounds Γ) ρ → GuardHolds ρ t.guard →
      ∀ w, eval ρ e = some w → InRange ty r w := by
  intro ρ hB hg w hw
  unfold effectCheck at h
  split at h
  next hf => exact fit_sound (refineOpt_sound hB hg) hf hw
  · cases h
  · cases h

theorem overflowOk_sound {s : Site} (h : overflowOk s = none) :
    ∀ n ∈ arithTerms s.expr, ∀ i, bound (refineOpt s.bounds s.guard) n = some i →
      ∀ ρ, Fits (refineOpt s.bounds s.guard) ρ → ∀ w, eval ρ n = some w → w.isIn int32 := by
  intro n hn i hi ρ hB w hw
  unfold overflowOk at h
  simp only at h
  split at h
  next hf =>
    have hn' := List.find?_eq_none.mp hf n hn
    exact fitsInt32_sound hB (by simpa using hn') hi hw
  · cases h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h5 := append_eq_nil_right h
  have h4 := append_eq_nil_right (append_eq_nil_left h)
  have hd := append_eq_nil_right (append_eq_nil_left (append_eq_nil_left h))
  have h' := append_eq_nil_left (append_eq_nil_left (append_eq_nil_left h))
  have h3 := append_eq_nil_right h'
  have h2 := append_eq_nil_right (append_eq_nil_left h')
  have h1 := append_eq_nil_left (append_eq_nil_left h')
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro a ha r hr
    have := report_sound h1 a ha
    unfold rangeOk at this; rw [hr] at this
    exact wellFormedCheck_sound this
  · intro q hq r hr
    have := report_sound h2 q hq
    unfold paramRangeOk at this; rw [hr] at this
    exact wellFormedCheck_sound this
  · intro a ha e he
    have := report_sound h3 a ha
    unfold initialOk at this; rw [he] at this
    exact initialCheck_sound this
  · intro q hq t r hr
    by_cases ht : t = decT
    · have := report_sound hd q hq
      unfold effectOk at this; simp only at this; rw [hr] at this
      simp only [ht, decide_true, ↓reduceIte] at this
      exact ht ▸ effectCheck_sound this
    · have := report_sound h4 q hq
      unfold effectOk at this; simp only at this; rw [hr] at this
      simp only [ht, decide_false, ↓reduceIte] at this
      exact effectCheck_sound this
  · intro s hs ρ hB hg ρ' n hr hn
    obtain ⟨s', hs', hf, hm⟩ := site_of_run hs hB hg hr
    have hn := arith_here hm hn
    exact ⟨s', hs', hf, hn, fun i hi w hw =>
      overflowOk_sound (report_sound h5 s' hs') n hn i hi ρ' hf w hw⟩

end Qed.Ranges
