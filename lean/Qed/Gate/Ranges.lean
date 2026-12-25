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
values that start in range (initial values, checked) stay in range.
-/
import Qed.Report
import Qed.Gate.Ranges.Bounds

namespace Qed.Ranges
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-! ## The bounds of a model -/

/-- The whole numbers a range bounds, for intervals of integers: none for a
decimal's range with one bound (`at least 0`), which bounds no calculation,
as a decimal without a range. -/
def rangeOf (r : Option Range) : Option Iv :=
  r.bind fun r => if r.unbounded.isSome then none else some (ofRange r)

def attrBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind (rangeOf ·.range)

def paramBounds (params : List Parameter) (p : String) : Option Iv :=
  (params.find? (·.name == p)).bind (rangeOf ·.range)

/-- The number of elements of a list with a stated maximum (`list of at most N`). -/
def countBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x =>
    match x.multiplicity.upper with
    | some n => if n ≠ 1 then some ⟨x.multiplicity.lower, n⟩ else none
    | none => none

/-- The elements of a list of integers with a range. -/
def elemBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x =>
    if x.multiplicity.upper ≠ some 1 then rangeOf x.range else none

/-- The length of a text with a stated maximum (`text of at most N characters`). -/
def lenBounds (attrs : List Attribute) (a : Id) : Option Iv :=
  (attrs.find? (·.id == a)).bind fun x => x.length.map (⟨0, ·⟩)

def plenBounds (params : List Parameter) (p : String) : Option Iv :=
  (params.find? (·.name == p)).bind fun x => x.length.map (⟨0, ·⟩)

/-- The range of each operation's result: what a call gives. -/
def resultBounds (ops : List Operation) (o : Id) : Option Iv :=
  (ops.find? (·.id == o)).bind (rangeOf ·.result.range)

/-- The range of an attribute of another object (step 28d), from the
attributes of every class. Every object of a population keeps its values
within their ranges: what the gate proves of each class's own effects and
initial values, so assuming it of the other objects is the induction step
of the population's soundness. -/
def memberBounds (members : List (Id × List Attribute)) (a : Id) : Option Iv :=
  (members.findSome? fun p => p.2.find? (·.id == a)).bind (rangeOf ·.range)

/-- The lengths of the texts of other objects, by the same induction. -/
def memberLenBounds (members : List (Id × List Attribute)) (a : Id) : Option Iv :=
  (members.findSome? fun p => p.2.find? (·.id == a)).bind fun x => x.length.map (⟨0, ·⟩)

def ctxBounds (Γ : Ctx) : Bounds :=
  ⟨attrBounds Γ.attrs, paramBounds Γ.params, countBounds Γ.attrs, elemBounds Γ.attrs,
    lenBounds Γ.attrs, plenBounds Γ.params, [], resultBounds Γ.ops, memberBounds Γ.members,
    memberLenBounds Γ.members⟩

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

/-- The intermediate results of an expression: its arithmetic nodes and its
aggregates (`the number of`, `the sum of`, `the length of`). The conditions of
quantifiers are sites of their own (`bodies`). -/
def arithTerms : Expr → List Expr
  | .Unary op e => (if op = .Neg then [.Unary op e] else []) ++ arithTerms e
  | .Binary op l r =>
    (if op = .Add ∨ op = .Sub ∨ op = .Mul then [.Binary op l r] else [])
      ++ arithTerms l ++ arithTerms r
  | .Count a => [.Count a]
  | .Sum a => [.Sum a]
  | .Length e => [.Length e]
  | .Convert e u f => [.Convert e u f] ++ arithTerms e
  | .Choice c a b => arithTerms c ++ arithTerms a ++ arithTerms b
  -- The step and the stop condition are sites of their own (`bodies`).
  | .Repeat _ s _ _ _ => arithTerms s
  -- The sum itself; the value of each element is a site of its own.
  | .Accumulate v a b => [.Accumulate v a b]
  -- The positions of texts made from texts (step 35e); the value made for
  -- each character is a site of its own.
  | .Concat a b => arithTerms a ++ arithTerms b
  | .Slice t s e => arithTerms t ++ arithTerms s ++ arithTerms e
  | .Lowercase t => arithTerms t
  | .Spell _ _ t _ => arithTerms t
  | _ => []

/-- The bounds a quantifier's condition sees: its element is named like a
parameter, within the range of the list's elements. -/
def bindVar (B : Bounds) (v : String) (a : Id) : Bounds :=
  { B with param := fun p => if p = v then B.elem a else B.param p,
           plen := fun p => if p = v then none else B.plen p,
           -- The facts may name the element's name for something else.
           exprs := [] }

/-- The intervals of a value computed in rounds, round by round: the
variable's on entering the round, and where the step runs (the stop
condition false), as `roundsBound` follows them. -/
def roundIvs (B : Bounds) (v : String) (step : Bounds → Option Iv) (stop : Expr) :
    Nat → Iv → List (Iv × Iv)
  | 0, _ => []
  | k + 1, S =>
    let F := varIv (assumeNot (B.enter v S) stop) v S
    if F.hi < F.lo then [(S, F)]
    else (S, F) :: match step (assumeNot (B.enter v S) stop) with
      | some S' => roundIvs B v step stop k S'
      | none => []

/-- The smallest interval holding all, ignoring empty ones. -/
def hullAll : List Iv → Option Iv
  | [] => none
  | i :: is =>
    match hullAll is with
    | none => if i.hi < i.lo then none else some i
    | some j => if i.hi < i.lo then some j else some (hullIv i j)

/-- The conditions of the quantifiers in an expression, with their bounds;
the step and the stop condition of a value computed in rounds, with the
variable in every interval it takes. -/
def bodies (B : Bounds) : Expr → List (Bounds × Expr)
  | .Exists v a b => (bindVar B v a, b) :: bodies (bindVar B v a) b
  | .ForAll v a b => (bindVar B v a, b) :: bodies (bindVar B v a) b
  | .Accumulate v a b => (bindVar B v a, b) :: bodies (bindVar B v a) b
  | .Consecutive v n a b =>
    let B' := bindVar (bindVar B v a) n a
    (B', b) :: bodies B' b
  -- A word is a text: it has no interval and no known length.
  | .EachWord _ v t b =>
    let B' := { B with param := fun p => if p = v then none else B.param p,
                       plen := fun p => if p = v then none else B.plen p,
                       exprs := [] }
    bodies B t ++ (B', b) :: bodies B' b
  | .OneOf v o _ => bodies B v ++ bodies B o
  -- A part is an object: it has no interval.
  | .Parts _ _ _ b => (B, b) :: bodies B b
  -- The objects of a far end (step 28d): the object is named, like a part.
  | .LinkedEach _ _ _ b => (B, b) :: bodies B b
  | .LinkedSum _ _ b => (B, b) :: bodies B b
  | .Unary _ e => bodies B e
  | .Length e => bodies B e
  | .Convert e _ _ => bodies B e
  | .Binary _ l r => bodies B l ++ bodies B r
  | .Contains l r => bodies B l ++ bodies B r
  | .Choice c a b => bodies B c ++ bodies B a ++ bodies B b
  | .Concat a b => bodies B a ++ bodies B b
  | .Slice t s e => bodies B t ++ bodies B s ++ bodies B e
  | .Lowercase t => bodies B t
  -- The value made for each character: its position has no interval, so
  -- the arithmetic on it is bounded by the gate only where it can be.
  | .Spell v i t b =>
    let B' := { B with param := fun p => if p = i ∨ p = v then none else B.param p,
                       plen := fun p => if p = v then some ⟨1, 1⟩
                                        else if p = i then none else B.plen p,
                       exprs := [] }
    bodies B t ++ (B', b) :: bodies B' b
  | .Repeat v s st u n =>
    bodies B s ++
      match bound B s with
      | none => []
      | some S =>
        let ivs := roundIvs B v (fun B' => bound B' st) u n.toNat S
        let atStop := (hullAll (ivs.map (·.1))).map fun H => B.enter v H
        let atStep := (hullAll (ivs.map (·.2))).map fun H => B.enter v H
        (atStop.toList.flatMap fun B' => (B', u) :: bodies B' u)
          ++ (atStep.toList.flatMap fun B' => (B', st) :: bodies B' st)
  | _ => []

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

def targetRange (Γ : Ctx) (a : Id) : Option Range :=
  (Γ.attrs.find? (·.id == a)).bind fun x => if x.type = decT then none else x.range

/-- The range of a decimal attribute set by an effect. -/
def decimalRange (Γ : Ctx) (a : Id) : Option Range :=
  (Γ.attrs.find? (·.id == a)).bind fun x => if x.type = decT then x.range else none

/-- The values a decimal expression may take, from the numbers written,
the ranges of the attributes and parameters it reads, sums, differences,
products and choices (step 49b), written as a formula or not. Its ends are exact; a product keeps its
ends in, so the interval is never narrower than the values. Conditions do
not narrow it (an integer's interval is narrowed by `refine`). Decimals
have no meaning in `eval`, so this interval is checked, not proved. -/
def decBound (Γ : Ctx) : Expr → Option DIv
  | .IntLit v => some (.point (.ofInt v))
  | .DecimalLit s => (parseDecimal s).map .point
  | .AttrRef a => ((Γ.attrs.find? (·.id == a)).bind (·.range)).map .ofRange
  | .ParamRef p => ((Γ.params.find? (·.name == p)).bind (·.range)).map .ofRange
  | .Unary .Neg e => (decBound Γ e).map DIv.neg
  | .Binary .Add l r => do let i ← decBound Γ l; let j ← decBound Γ r; pure (i.add j)
  | .Binary .Sub l r => do let i ← decBound Γ l; let j ← decBound Γ r; pure (i.add j.neg)
  | .Binary .Mul l r => do let i ← decBound Γ l; let j ← decBound Γ r; pure (i.mul j)
  | .Choice _ a b => do let i ← decBound Γ a; let j ← decBound Γ b; pure (i.hull j)
  | .Formula e => decBound Γ e
  | _ => none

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
  -- Effects keep ranged attributes within their ranges: integers, proved;
  -- decimals, by the interval of the value.
  ∧ (∀ q ∈ classAssignments m, ∀ r,
      decimalRange (transitionCtx m (q.1, q.2.1)) q.2.2.target = some r →
      ∃ i, decBound (transitionCtx m (q.1, q.2.1)) q.2.2.value = some i ∧ i.within r = true)
  ∧ (∀ q ∈ classAssignments m, ∀ r,
      targetRange (transitionCtx m (q.1, q.2.1)) q.2.2.target = some r →
      ∀ ρ, Fits (ctxBounds (transitionCtx m (q.1, q.2.1))) ρ → GuardHolds ρ q.2.1.guard →
      ∀ v, eval ρ q.2.2.value = some (.int v) → (ofRange r).has v)
  -- Intermediate results of bounded calculations fit 32-bit integers.
  ∧ (∀ s ∈ sites m, ∀ n ∈ arithTerms s.expr, ∀ i, bound (refineOpt s.bounds s.guard) n = some i →
      ∀ ρ, Fits s.bounds ρ → GuardHolds ρ s.guard →
      ∀ v, eval ρ n = some (.int v) → int32.has v)

/-! ## Checks -/

/-- A number as the model writes it: `negative 40`. -/
def num (v : Int) : String := if v < 0 then s!"negative {-v}" else toString v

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
def effectCheck (what : String) (Γ : Ctx) (t : Transition) (a : Assignment) (r : Range) :
    Option Diagnostic :=
  match bound (refineOpt (ctxBounds Γ) t.guard) a.value with
  | none => some (err t.id ModelRule.REffectRange
      s!"cannot show that {what} stays within its range ({rangeText r}): the value uses a number without a range"
      "give a range to every integer attribute and parameter the value uses")
  | some i =>
    if i.within (ofRange r) then none
    else some (err t.id ModelRule.REffectRange
      s!"{what} may become anything from {num i.lo} to {num i.hi}, outside its range ({rangeText r})"
      "add a condition such as \"if the ... is less than ...\", or narrow the range of a parameter")

def effectOk (m : Model) (q : Class × Transition × Assignment) : Option Diagnostic :=
  let Γ := transitionCtx m (q.1, q.2.1)
  match targetRange Γ q.2.2.target with
  | none => none
  | some r => effectCheck s!"the {words (lastSegment q.2.2.target)}" Γ q.2.1 q.2.2 r

/-- A value set to a ranged decimal lies within its range: its interval
(`decBound`) does. -/
def decimalCheck (what : String) (Γ : Ctx) (t : Transition) (a : Assignment) (r : Range) :
    Option Diagnostic :=
  match decBound Γ a.value with
  | none => some (err t.id ModelRule.REffectRange
      s!"cannot show that {what} stays within its range ({rangeText r}): the gate bounds a decimal from numbers, values with a range, sums, differences, products and choices of them"
      "give a range to every value it uses, or set it from a value with a range within this one")
  | some i =>
    if i.within r then none
    else some (err t.id ModelRule.REffectRange
      s!"{what} may become {i.text}, outside its range ({rangeText r})"
      "narrow the range of a value it uses, or choose another value when it would leave the range")

def decimalOk (m : Model) (q : Class × Transition × Assignment) : Option Diagnostic :=
  let Γ := transitionCtx m (q.1, q.2.1)
  match decimalRange Γ q.2.2.target with
  | none => none
  | some r => decimalCheck s!"the {words (lastSegment q.2.2.target)}" Γ q.2.1 q.2.2 r

def fitsInt32 (B : Bounds) (n : Expr) : Bool :=
  match bound B n with
  | some i => decide (i.within int32)
  | none => true

/-- The diagnostic for a term that may leave 32-bit integers. -/
def overflowDiag (element : Id) (n : Expr) (i : Iv) : Diagnostic :=
  match n with
  | .Count _ | .Sum _ | .Length _ =>
    err element ModelRule.RAggregate
      s!"a count, sum or length may reach {num i.lo} to {num i.hi}, beyond 32-bit integers (from negative 2147483648 to 2147483647)"
      "lower the list's maximum (\"list of at most N\"), the range of its elements, or the text's length"
  | _ =>
    err element ModelRule.ROverflow
      s!"a calculation may reach {num i.lo} to {num i.hi}, beyond 32-bit integers (from negative 2147483648 to 2147483647)"
      "narrow the ranges of the values it uses, or split the calculation"

def overflowOk (s : Site) : Option Diagnostic :=
  let B := refineOpt s.bounds s.guard
  match (arithTerms s.expr).find? (fun n => !fitsInt32 B n) with
  | none => none
  | some n => some (overflowDiag s.element n ((bound B n).getD ⟨0, 0⟩))

def check (m : Model) : List Diagnostic :=
  report (allAttrs m) rangeOk
  ++ report (eventParams m) paramRangeOk
  ++ report (allAttrs m) (initialOk m)
  ++ report (classAssignments m) (decimalOk m)
  ++ report (classAssignments m) (effectOk m)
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

theorem effectCheck_sound {w : String} {Γ : Ctx} {t : Transition} {a : Assignment} {r : Range}
    (h : effectCheck w Γ t a r = none) :
    ∀ ρ, Fits (ctxBounds Γ) ρ → GuardHolds ρ t.guard →
      ∀ v, eval ρ a.value = some (.int v) → (ofRange r).has v := by
  intro ρ hB hg v hv
  unfold effectCheck at h
  split at h
  · cases h
  next i hi =>
    split at h
    next hw =>
      have := bound_sound (refineOpt_sound hB hg) a.value i v hi hv
      unfold Iv.within at hw; unfold Iv.has at *
      omega
    · cases h

theorem decimalCheck_sound {w : String} {Γ : Ctx} {t : Transition} {a : Assignment} {r : Range}
    (h : decimalCheck w Γ t a r = none) : ∃ i, decBound Γ a.value = some i ∧ i.within r = true := by
  unfold decimalCheck at h
  split at h
  · cases h
  next i hi =>
    split at h
    next hw => exact ⟨i, hi, hw⟩
    · cases h

theorem overflowOk_sound {s : Site} (h : overflowOk s = none) :
    ∀ n ∈ arithTerms s.expr, ∀ i, bound (refineOpt s.bounds s.guard) n = some i →
      ∀ ρ, Fits s.bounds ρ → GuardHolds ρ s.guard →
      ∀ v, eval ρ n = some (.int v) → int32.has v := by
  intro n hn i hi ρ hB hg v hv
  unfold overflowOk at h
  simp only at h
  split at h
  next hf =>
    have hn' := List.find?_eq_none.mp hf n hn
    simp only [fitsInt32, hi, Bool.not_eq_eq_eq_not, Bool.not_true, decide_eq_false_iff_not,
      Decidable.not_not] at hn'
    have := bound_sound (refineOpt_sound hB hg) n i v hi hv
    unfold Iv.within at hn'; unfold Iv.has at *
    omega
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
  refine ⟨?_, ?_, ?_, ?_, ?_, fun s hs => overflowOk_sound (report_sound h5 s hs)⟩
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
  · intro q hq r hr
    have := report_sound hd q hq
    unfold decimalOk at this; simp only at this; rw [hr] at this
    exact decimalCheck_sound this
  · intro q hq r hr
    have := report_sound h4 q hq
    unfold effectOk at this; simp only at this; rw [hr] at this
    exact effectCheck_sound this

end Qed.Ranges
