/-
Coherence: what a model says that cannot be meant.

- `R.InitialRule` (error, in `Qed.Spec`): a new object, with its initial
  values and empty lists, breaks a rule of its class. A list of at least one
  element (`one or more`) is not empty in any object: it is unknown here.
  So are the objects at the ends of its associations, which are linked
  after the object is made (`there is a space that the house contains …`):
  a rule that reads them is not decided for a new object, and instances
  are checked against it instead (`I.Rule`).
- `R.Never` (warning): a rule cannot hold for any values within their
  ranges: no object can be valid.
- `SM.Never` (warning): a transition's condition cannot hold in any state
  within the ranges: the transition never happens.
- `SM.Stuck` (warning): a reachable state that is not final has no
  transition out: an object that reaches it stays there.
- `SM.Progress` (warning): in a machine with final states, a reachable state
  from which no final state can be reached.

Each warning is a finding, not a doubt: its theorem says that what it
reports is true (`never_sound`, `stuck_sound`, `progress_sound`). What these
checks cannot show is not reported. The states are those of the class: values
within their ranges, and of their types.
-/
import Qed.Gate.Exclusive
import Qed.Gate.StateMachine

namespace Qed.Coherence
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Ranges Qed.Exclusive Qed.Expressions Qed.StateMachines

/-! ## Conditions that cannot hold -/

/-- No integer of `i` satisfies `x op k`. -/
def never (op : BinaryOp) (k : Int) (i : Iv) : Bool :=
  (match lower op k with
    | some l => decide (i.hi < l)
    | none => false)
  || (match upper op k with
    | some u => decide (u < i.lo)
    | none => false)
  || decide (op = .Ne ∧ i.lo = k ∧ i.hi = k)

theorem never_sound {op : BinaryOp} {k x : Int} {i : Iv} (h : never op k i = true)
    (hx : i.has x) (ht : intOp op x k = some (.bool true)) : False := by
  unfold never at h
  unfold Iv.has at hx
  simp only [Bool.or_eq_true] at h
  rcases h with (h | h) | h
  · split at h
    next l hl =>
      have := lower_sound ht hl
      simp only [decide_eq_true_eq] at h; omega
    next => cases h
  · split at h
    next u hu =>
      have := upper_sound ht hu
      simp only [decide_eq_true_eq] at h; omega
    next => cases h
  · simp only [decide_eq_true_eq] at h
    obtain ⟨rfl, h1, h2⟩ := h
    simp [intOp] at ht
    omega

/-- No decimal of `i` satisfies `x op k`. -/
def neverDec (op : BinaryOp) (k : Int) (i : DIv) : Bool :=
  let above (strict : Bool) := match i.lo.val with
    | some l => (Dec.ofInt k).lt l || (strict && (Dec.ofInt k).le l)
    | none => false
  let below (strict : Bool) := match i.hi.val with
    | some h => h.lt (.ofInt k) || (strict && h.le (.ofInt k))
    | none => false
  match op with
  | .Lt => above true
  | .Le => above false
  | .Gt => below true
  | .Ge => below false
  | .Eq => above false || below false
  | _ => false

theorem neverDec_sound {op : BinaryOp} {k : Int} {q : Rat} {i : DIv} (h : neverDec op k i = true)
    (hq : i.has q) (ht : decOp op q k = some (.bool true)) : False := by
  obtain ⟨⟨lo, lout⟩, ⟨hi, hout⟩⟩ := i
  obtain ⟨h1, h2⟩ := hq
  have hk := val_ofInt k
  have low : ∀ l, lo = some l → l.val ≤ q := fun l hl => by subst hl; exact h1.1
  have high : ∀ u, hi = some u → q ≤ u.val := fun u hu => by subst hu; exact h2.1
  unfold neverDec at h
  cases op <;>
    simp only [decOp, Option.some.injEq, Val.bool.injEq, decide_eq_true_eq,
      Bool.false_eq_true, Bool.true_and, Bool.false_and, Bool.or_false, Bool.or_eq_true] at h ht
  case Lt =>
    split at h
    next l => have := low l rfl; rw [Bool.or_eq_true, lt_iff, le_iff, hk] at h; grind
    next => cases h
  case Le =>
    split at h
    next l => have := low l rfl; rw [lt_iff, hk] at h; grind
    next => cases h
  case Gt =>
    split at h
    next u => have := high u rfl; rw [Bool.or_eq_true, lt_iff, le_iff, hk] at h; grind
    next => cases h
  case Ge =>
    split at h
    next u => have := high u rfl; rw [lt_iff, hk] at h; grind
    next => cases h
  case Eq =>
    rcases h with h | h
    · split at h
      next l => have := low l rfl; rw [lt_iff, hk] at h; grind
      next => cases h
    · split at h
      next u => have := high u rfl; rw [lt_iff, hk] at h; grind
      next => cases h

/-- A part of the condition compares a calculation with a number that no
value of the calculation meets, within bounds narrowed by the whole
condition. -/
def outOfBounds (B : Bounds) (g : Expr) : Bool :=
  (conjuncts g).any fun c =>
    match cmp c with
    | some (e, op, k) =>
      match bound (refine B g) e with
      | some i => never op k i
      | none =>
        match decBound (refine B g) e with
        | some i => neverDec op k i
        | none => false
    | none => false

theorem outOfBounds_sound {B : Bounds} {ρ : Env} {g : Expr} (hB : Fits B ρ)
    (h : outOfBounds B g = true) (hg : eval ρ g = some (.bool true)) : False := by
  unfold outOfBounds at h
  simp only [List.any_eq_true] at h
  obtain ⟨c, hc, hn⟩ := h
  have hct := conjuncts_true g hg c hc
  have hB' := refine_sound g B hB hg
  split at hn
  next e op k hcmp =>
    obtain ⟨w, p, hw, hp, ht⟩ := cmp_sound hcmp hct
    split at hn
    next i hb =>
      obtain ⟨x, rfl, hi⟩ := bound_sound hB' e i w hb hw
      cases hp
      exact never_sound hn hi (decOp_int ht)
    next =>
      split at hn
      next i hb =>
        obtain ⟨q, hq, hi⟩ := decBound_sound hB' e i w hb hw
        rw [hp] at hq; cases hq
        exact neverDec_sound hn hi ht
      next => cases hn
  next => cases hn

/-- The condition cannot hold within the bounds: two of its parts exclude
each other, or one is out of bounds. -/
def impossible (Γ : Ctx) (g : Expr) : Bool :=
  exclusive (ofInt Γ) g g || outOfBounds (ctxBounds Γ) g

theorem impossible_sound {isA : Nat → Id → Prop} {Γ : Ctx} {ρ : Env} {g : Expr}
    (hB : Fits (ctxBounds Γ) ρ) (hT : Typed isA Γ ρ) (h : impossible Γ g = true) (hg : eval ρ g = some (.bool true)) : False := by
  unfold impossible at h
  simp only [Bool.or_eq_true] at h
  rcases h with h | h
  · exact exclusive_sound (ofInt_whole hT) h hg hg
  · exact outOfBounds_sound hB h hg

/-! ## New objects -/

/-- The value of a literal. -/
def literalVal : Expr → Option Val
  | .IntLit v => some (.int v)
  | .DecimalLit s => (parseDecimal s).map fun d => .dec d.val
  | .BoolLit b => some (.bool b)
  | .StringLit s => some (.text s)
  | .EnumLit l => some (.enum l)
  | _ => none

def single (x : Attribute) : Bool := x.multiplicity.upper == some 1

/-- A new object: single values are their initial values (none without one),
lists are empty unless they have at least one element (`one or more State`:
unknown, like a value without an initial value); no event parameters. -/
def newObject (attrs : List Attribute) : Env where
  attr a := (attrs.find? (·.id == a)).bind fun x =>
    if single x then x.initial.bind literalVal else none
  param _ := none
  list a := (attrs.find? (·.id == a)).bind fun x =>
    if single x || x.multiplicity.lower ≥ 1 then none else some []

mutual
/-- Whether a value reads the objects at the ends of associations
(`Linked`, `LinkedFrom`, `LinkedCount`, `LinkedEach`, `LinkedSum`). -/
def readsLinks : Expr → Bool
  | .Linked _ | .LinkedFrom _ _ | .LinkedCount _ | .LinkedEach _ _ _ _ | .LinkedSum _ _ _ => true
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .DerivedRef _ | .Extreme _ _ _ | .EndOf _ _ | .AllDistinct _
  | .Count _ | .Sum _ => false
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .Lowercase e | .Formula e | .Exists _ _ e | .ForAll _ _ e
  | .Accumulate _ _ e | .Consecutive _ _ _ e => readsLinks e
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .OneOf l r _
  | .ElementsOf _ _ l _ r | .Parts _ _ l r | .EachWord _ _ l r | .Spell _ _ l r
  | .Distinct _ _ _ l r => readsLinks l || readsLinks r
  | .Choice c a b | .Slice c a b | .Repeat _ c a b _ => readsLinks c || readsLinks a || readsLinks b
  | .Invoke _ args => argsReadLinks args
  | .Apply _ x others => readsLinks x || argsReadLinks others
def argsReadLinks : ExprList → Bool
  | .nil => false
  | .cons h t => readsLinks h || argsReadLinks t
end

/-- A new object of a class does not break the rule: it holds, or cannot be
decided without values or links the object only gets later. -/
def InitialOk (m : Model) (p : Class × Invariant) : Prop :=
  readsLinks p.2.expr = false →
    eval (newObject (classCtx m p.1 []).attrs) p.2.expr ≠ some (.bool false)

instance (m : Model) (p : Class × Invariant) : Decidable (InitialOk m p) := by
  unfold InitialOk; infer_instance

def Spec (m : Model) : Prop := ∀ p ∈ classInvariants m, InitialOk m p

def initialRule (m : Model) (p : Class × Invariant) : Option Diagnostic :=
  require (InitialOk m p)
    (err p.2.id ModelRule.RInitialRule
      s!"a new {p.1.name} breaks the rule \"{words p.2.name}\": its initial values do not meet it"
      "change an initial value so that the rule holds, or change the rule")

def check (m : Model) : List Diagnostic := report (classInvariants m) (initialRule m)

theorem sound (m : Model) (h : check m = []) : Spec m :=
  fun p hp => require_sound (report_sound h p hp)

/-! ## Warnings -/

def ruleCtx (m : Model) (c : Class) : Ctx := classCtx m c []

def ruleNever (m : Model) (p : Class × Invariant) : Option Diagnostic :=
  if impossible (ruleCtx m p.1) p.2.expr then
    some (warn p.2.id ModelRule.RNever
      s!"the rule \"{words p.2.name}\" cannot hold for values within their ranges: no {p.1.name} can meet it"
      "compare with numbers inside the ranges, or widen a range")
  else none

theorem ruleNever_sound {m : Model} {p : Class × Invariant} {d : Diagnostic}
    (h : ruleNever m p = some d) :
    ∀ isA ρ, Fits (ctxBounds (ruleCtx m p.1)) ρ → Typed isA (ruleCtx m p.1) ρ →
      eval ρ p.2.expr ≠ some (.bool true) := by
  intro isA ρ hB hT hg
  unfold ruleNever at h
  split at h
  next hi => exact impossible_sound hB hT hi hg
  next => cases h

def transitionNever (m : Model) (p : Class × Transition) : Option Diagnostic :=
  match p.2.guard with
  | some g =>
    if impossible (transitionCtx m p) g then
      some (warn p.2.id ModelRule.SMNever
        s!"{sentence p.2} never happens: its condition cannot hold for values within their ranges"
        "compare with numbers inside the ranges, or remove the transition")
    else none
  | none => none

theorem transitionNever_sound {m : Model} {p : Class × Transition} {d : Diagnostic}
    (h : transitionNever m p = some d) :
    ∀ isA ρ, Fits (ctxBounds (transitionCtx m p)) ρ → Typed isA (transitionCtx m p) ρ →
      ¬ GuardHolds ρ p.2.guard := by
  intro isA ρ hB hT hg
  unfold transitionNever at h
  split at h
  next g hgd =>
    split at h
    next hi =>
      rw [hgd] at hg
      exact impossible_sound hB hT hi hg
    next => cases h
  next => cases h

/-! ## States without a way out or without an end -/

def finalIds (sm : StateMachine) : List Id :=
  (sm.states.toList.filter (·.final)).map (·.id)

def exits (sm : StateMachine) (s : Id) : Bool :=
  sm.transitions.toList.any (·.source == s)

def stuck (p : StateMachine × State) : Option Diagnostic :=
  if p.2.id ∈ reachableIds p.1 ∧ p.2.final = false ∧ exits p.1 p.2.id = false then
    some (warn p.2.id ModelRule.SMStuck
      s!"state {p.2.name} has no transition out and is not final: an object that reaches it stays there"
      s!"mark {p.2.name} (final), or add a transition from it")
  else none

theorem stuck_sound {p : StateMachine × State} {d : Diagnostic} (h : stuck p = some d) :
    Reachable p.1 p.2.id ∧ p.2.final = false ∧ ∀ t ∈ p.1.transitions.toList, t.source ≠ p.2.id := by
  unfold stuck at h
  split at h
  next hc =>
    obtain ⟨hr, hf, he⟩ := hc
    refine ⟨reachableIds_sound hr, hf, ?_⟩
    intro t ht hs
    unfold exits at he
    simp only [List.any_eq_false, beq_iff_eq] at he
    exact he t ht hs
  next => cases h

/-- States from which some sequence of transitions leads to a final state. -/
inductive CanFinish (sm : StateMachine) : Id → Prop
  | final (s : State) : s ∈ sm.states.toList → s.final = true → CanFinish sm s.id
  | step (t : Transition) : t ∈ sm.transitions.toList →
      CanFinish sm t.target → CanFinish sm t.source

def backStep (sm : StateMachine) (S : List Id) : List Id :=
  S ++ (sm.transitions.toList.filter (fun t => S.contains t.target)).map (·.source)

def backClosure (sm : StateMachine) : Nat → List Id
  | 0 => finalIds sm
  | n + 1 => backStep sm (backClosure sm n)

def finishing (sm : StateMachine) : List Id := backClosure sm sm.states.size

/-- `S` holds every final state and every source of a transition into `S`. -/
def Closed (sm : StateMachine) (S : List Id) : Prop :=
  (∀ s ∈ sm.states.toList, s.final = true → s.id ∈ S)
  ∧ ∀ t ∈ sm.transitions.toList, t.target ∈ S → t.source ∈ S

instance (sm : StateMachine) (S : List Id) : Decidable (Closed sm S) := by
  unfold Closed; infer_instance

theorem closed_complete {sm : StateMachine} {S : List Id} (hc : Closed sm S) :
    ∀ x, CanFinish sm x → x ∈ S := by
  intro x hx
  induction hx with
  | final s hs hf => exact hc.1 s hs hf
  | step t ht _ ih => exact hc.2 t ht ih

def progress (p : StateMachine × State) : Option Diagnostic :=
  if finalIds p.1 ≠ [] ∧ Closed p.1 (finishing p.1) ∧ p.2.id ∈ reachableIds p.1
      ∧ p.2.id ∉ finishing p.1
      ∧ exits p.1 p.2.id = true then
    some (warn p.2.id ModelRule.SMProgress
      s!"no final state can be reached from state {p.2.name}: an object that reaches it never ends"
      s!"add a transition from {p.2.name}, or from a state it leads to, toward a final state")
  else none

theorem progress_sound {p : StateMachine × State} {d : Diagnostic} (h : progress p = some d) :
    Reachable p.1 p.2.id ∧ ¬ CanFinish p.1 p.2.id := by
  unfold progress at h
  split at h
  next hc =>
    obtain ⟨_, hcl, hr, hn, _⟩ := hc
    exact ⟨reachableIds_sound hr, fun hf => hn (closed_complete hcl _ hf)⟩
  next => cases h

/-- Coherence warnings, each a true finding. -/
def advice (m : Model) : List Diagnostic :=
  report (classInvariants m) (ruleNever m)
  ++ report (classTransitions m) (transitionNever m)
  ++ report (smStates m) stuck
  ++ report (smStates m) progress

end Qed.Coherence
