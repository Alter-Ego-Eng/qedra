/-
Rules that make an optional value required (catalogue entry R.Required, a
warning): `level: optional integer`, and a rule `the level is at least 3`.

A comparison that reads a value not given does not hold, in generated code as
in `InstanceGate.eval`: an object without a level breaks the rule whatever
else it holds, and a service refuses to create it. So the type says that the
value may be left out, and the rule that it may not. `R.InitialRule` cannot
say it: for it, such a comparison is not decided.

What is reported is true (`required_sound`): on no object without the value
does the rule hold. A rule of a class about a value that a class above leaves
optional is not reported: that is how a kind asks for more than what it is a
kind of. A rule that reads the value in a quantifier or a call is not looked
into.
-/
import Qed.Gate.Coherence
import Qed.Gate.Instances

namespace Qed.Optional
open Qed Qed.IR Qed.InstanceGate
open Qed.Diagnostics (ModelRule)
open Qed.Expressions (classInvariants)

/-- Whether an expression has no value but `absent` when `a` is not given. -/
def gone (a : Id) : Expr → Bool
  | .AttrRef b => b == a
  | .Member o _ | .LinkedFrom o _ => gone a o
  | .Unary .Neg x | .Convert x _ _ | .Length x | .Lowercase x => gone a x
  | .Binary op l r => match op with
    | .Add | .Sub | .Mul | .Div | .Pow => gone a l || gone a r
    | _ => false
  | _ => false
termination_by structural e => e

/-- The truth of a condition when `a` is not given, if that settles it
whatever the other values are. -/
def settled (a : Id) : Expr → Option Bool
  | .BoolLit b => some b
  | .Unary .Not x => (settled a x).map (!·)
  | .Presence x p => if gone a x then some (!p) else none
  | .KindTest x _ => if gone a x then some false else none
  | .Binary op l r => match op with
    | .And => if settled a l = some false ∨ settled a r = some false then some false
      else if settled a l = some true ∧ settled a r = some true then some true else none
    | .Or => if settled a l = some true ∨ settled a r = some true then some true
      else if settled a l = some false ∧ settled a r = some false then some false else none
    | .Eq | .Ne | .Lt | .Le | .Gt | .Ge | .Earlier | .Later =>
      if gone a l || gone a r then some false else none
    | _ => none
  | _ => none
termination_by structural e => e

/-- `x` has no value but `v`. -/
def Only (x : Option Val) (v : Val) : Prop := ∀ w, x = some w → w = v

/-- An operator that does not join two conditions, on a value not given. -/
theorem bin_absent {op : BinaryOp} {x y : Option Val} (hop : op ≠ .And ∧ op ≠ .Or)
    (h : Only x .absent ∨ Only y .absent) {w : Val} (hw : bin op x y = some w) :
    compares op = true ∧ w = .bool false := by
  obtain ⟨h1, h2⟩ := hop
  unfold bin at hw
  split at hw
  next => exact absurd rfl h1
  next => exact absurd rfl h2
  next =>
    split at hw
    next u v _ _ =>
      have : u = .absent ∨ v = .absent := h.imp (fun h => h u rfl) (fun h => h v rfl)
      by_cases hc : compares op = true
      · refine ⟨hc, ?_⟩
        rcases this with rfl | rfl
        · rw [(op2_absent hc v).1] at hw; simpa using hw.symm
        · rw [(op2_absent hc u).2] at hw; simpa using hw.symm
      · rcases this with rfl | rfl
        · cases v <;> simp [op2, hc] at hw
        · cases u <;> simp [op2, hc] at hw
    next => cases hw

theorem bin_and {x y : Option Val} {w : Val} (hw : bin .And x y = some w) :
    ∃ a b, w = .bool (a && b) ∧ x = some (.bool a)
      ∧ (a = true → y = some (.bool b)) := by
  cases x with
  | none => simp [bin] at hw
  | some u =>
    cases u with
    | bool a =>
      cases a with
      | false =>
        simp only [bin, Option.some.injEq] at hw
        subst hw; exact ⟨false, false, rfl, rfl, by simp⟩
      | true =>
        cases y with
        | none => simp [bin] at hw
        | some v =>
          cases v <;> simp [bin, op2, compares, present2, number] at hw
          next b => subst hw; exact ⟨true, b, by simp, rfl, fun _ => rfl⟩
    | _ =>
      cases y with
      | none => simp [bin] at hw
      | some v => cases v <;> simp [bin, op2, compares, present2, number] at hw

theorem bin_or {x y : Option Val} {w : Val} (hw : bin .Or x y = some w) :
    ∃ a b, w = .bool (a || b) ∧ x = some (.bool a)
      ∧ (a = false → y = some (.bool b)) := by
  cases x with
  | none => simp [bin] at hw
  | some u =>
    cases u with
    | bool a =>
      cases a with
      | true =>
        simp only [bin, Option.some.injEq] at hw
        subst hw; exact ⟨true, true, rfl, rfl, by simp⟩
      | false =>
        cases y with
        | none => simp [bin] at hw
        | some v =>
          cases v <;> simp [bin, op2, compares, present2, number] at hw
          next b => subst hw; exact ⟨false, b, by simp, rfl, fun _ => rfl⟩
    | _ =>
      cases y with
      | none => simp [bin] at hw
      | some v => cases v <;> simp [bin, op2, compares, present2, number] at hw

/-- `gone` says so of the evaluation of rules on an object without `a`. -/
theorem gone_sound {m : Model} {n : String} {a : Id} (ha : attrValue m n a = some .absent) :
    ∀ (e : Expr) (env : Env), gone a e = true → Only (eval m n env e) .absent
  | .AttrRef b, env, h => by
    simp only [gone, beq_iff_eq] at h
    subst h; intro w hw; simp only [eval, ha, Option.some.injEq] at hw; exact hw.symm
  | .Member o _, env, h => by
    have ih := gone_sound ha o env (by simpa [gone] using h)
    intro w hw; simp only [eval] at hw
    split at hw
    next ho => cases ih _ ho
    next => simpa using hw.symm
    next => cases hw
  | .LinkedFrom o _, env, h => by
    have ih := gone_sound ha o env (by simpa [gone] using h)
    intro w hw; simp only [eval] at hw
    split at hw
    next ho => cases ih _ ho
    next => simpa using hw.symm
    next => cases hw
  | .Unary .Neg x, env, h => by
    have ih := gone_sound ha x env (by simpa [gone] using h)
    intro w hw; simp only [eval] at hw
    split at hw
    next hx => cases ih _ hx
    next hx => cases ih _ hx
    next => cases hw
  | .Convert x _ _, env, h => by
    have ih := gone_sound ha x env (by simpa [gone] using h)
    intro w hw; simp only [eval] at hw
    split at hw
    next hx => cases ih _ hx
    next => cases hw
  | .Length x, env, h => by
    have ih := gone_sound ha x env (by simpa [gone] using h)
    intro w hw; simp only [eval] at hw
    split at hw
    next hx => cases ih _ hx
    next => cases hw
  | .Lowercase x, env, h => by
    have ih := gone_sound ha x env (by simpa [gone] using h)
    intro w hw; simp only [eval] at hw
    split at hw
    next hx => cases ih _ hx
    next => cases hw
  | .Binary op l r, env, h => by
    have ihl := gone_sound ha l env
    have ihr := gone_sound ha r env
    intro w hw; simp only [eval] at hw
    have side : (gone a l = true ∨ gone a r = true) →
        Only (eval m n env l) .absent ∨ Only (eval m n env r) .absent := Or.imp ihl ihr
    cases op <;> simp only [gone, Bool.or_eq_true, Bool.false_eq_true] at h
    all_goals exact absurd (bin_absent (by decide) (side h) hw).1 (by decide)
  | .BoolLit _, _, h | .IntLit _, _, h | .DecimalLit _, _, h | .StringLit _, _, h
  | .EnumLit _, _, h | .ParamRef _, _, h | .Unary .Not _, _, h | .Count _, _, h | .Sum _, _, h
  | .Contains _ _, _, h | .Exists _ _ _, _, h | .ForAll _ _ _, _, h | .Before _, _, h
  | .Choice _ _ _, _, h | .DerivedRef _, _, h | .Extreme _ _ _, _, h | .Presence _ _, _, h
  | .ElementsOf _ _ _ _ _, _, h | .Reachable _ _ _ _ _, _, h | .TextTest _ _, _, h
  | .Distinct _ _ _ _ _, _, h | .Invoke _ _, _, h | .Repeat _ _ _ _ _, _, h
  | .Accumulate _ _ _, _, h | .Parts _ _ _ _, _, h | .Concat _ _, _, h | .Slice _ _ _, _, h
  | .Spell _ _ _ _, _, h | .EndOf _ _, _, h | .AllDistinct _, _, h | .PowerOfTwo _, _, h
  | .Linked _, _, h | .LinkedCount _, _, h | .LinkedEach _ _ _ _, _, h | .LinkedSum _ _ _, _, h
  | .Consecutive _ _ _ _, _, h | .EachWord _ _ _ _, _, h | .OneOf _ _ _, _, h | .Formula _, _, h
  | .Apply _ _ _, _, h | .KindTest _ _, _, h => by simp [gone] at h
termination_by structural e => e

/-- What `settled` says is what the condition gives on an object without `a`,
when it gives anything. -/
theorem settled_sound {m : Model} {n : String} {a : Id} (ha : attrValue m n a = some .absent) :
    ∀ (e : Expr) (env : Env) (b : Bool), settled a e = some b → Only (eval m n env e) (.bool b)
  | .BoolLit _, env, b, h => by
    simp only [settled, Option.some.injEq] at h
    subst h; intro w hw; simpa [eval] using hw.symm
  | .Unary .Not x, env, b, h => by
    simp only [settled, Option.map_eq_some_iff] at h
    obtain ⟨c, hc, rfl⟩ := h
    have ih := settled_sound ha x env c hc
    intro w hw; simp only [eval] at hw
    split at hw
    next d hd => cases ih _ hd; simpa using hw.symm
    next => cases hw
  | .Presence x p, env, b, h => by
    simp only [settled] at h
    split at h
    next hg =>
      have ih := gone_sound ha x env hg
      simp only [Option.some.injEq] at h; subst h
      intro w hw; simp only [eval] at hw
      split at hw
      next => simpa using hw.symm
      next => cases hw
      next hx _ hv => exact absurd (ih _ hv) hx
      next => cases hw
    next => cases h
  | .KindTest x _, env, b, h => by
    simp only [settled] at h
    split at h
    next hg =>
      have ih := gone_sound ha x env hg
      simp only [Option.some.injEq] at h; subst h
      intro w hw; simp only [eval] at hw
      split at hw
      next hx => cases ih _ hx
      next => simpa using hw.symm
      next => cases hw
    next => cases h
  | .Binary op l r, env, b, h => by
    have ihl := settled_sound ha l env
    have ihr := settled_sound ha r env
    have gl := gone_sound ha l env
    have gr := gone_sound ha r env
    intro w hw; simp only [eval] at hw
    cases op <;> simp only [settled] at h
    case And =>
      obtain ⟨x, y, rfl, hx, hy⟩ := bin_and hw
      split at h
      next hc =>
        simp only [Option.some.injEq] at h; subst h
        cases x with
        | false => rfl
        | true =>
          rcases hc with hc | hc
          · have := ihl _ hc _ hx; simp at this
          · have := ihr _ hc _ (hy rfl); simp_all
      next =>
        split at h
        next hc =>
          simp only [Option.some.injEq] at h; subst h
          have h1 := ihl _ hc.1 _ hx
          simp only [Val.bool.injEq] at h1; subst h1
          have h2 := ihr _ hc.2 _ (hy rfl)
          simp only [Val.bool.injEq] at h2; subst h2; rfl
        next => cases h
    case Or =>
      obtain ⟨x, y, rfl, hx, hy⟩ := bin_or hw
      split at h
      next hc =>
        simp only [Option.some.injEq] at h; subst h
        cases x with
        | true => rfl
        | false =>
          rcases hc with hc | hc
          · have := ihl _ hc _ hx; simp at this
          · have := ihr _ hc _ (hy rfl); simp_all
      next =>
        split at h
        next hc =>
          simp only [Option.some.injEq] at h; subst h
          have h1 := ihl _ hc.1 _ hx
          simp only [Val.bool.injEq] at h1; subst h1
          have h2 := ihr _ hc.2 _ (hy rfl)
          simp only [Val.bool.injEq] at h2; subst h2; rfl
        next => cases h
    all_goals first
      | (cases h; done)
      | (split at h
         next hg =>
           simp only [Option.some.injEq] at h; subst h
           simp only [Bool.or_eq_true] at hg
           exact (bin_absent (by decide) (hg.imp gl gr) hw).2
         next => cases h)
  | .Unary .Neg _, _, _, h | .IntLit _, _, _, h | .DecimalLit _, _, _, h | .StringLit _, _, _, h
  | .EnumLit _, _, _, h | .AttrRef _, _, _, h | .ParamRef _, _, _, h | .Member _ _, _, _, h
  | .Count _, _, _, h | .Sum _, _, _, h | .Length _, _, _, h | .Convert _ _ _, _, _, h
  | .Contains _ _, _, _, h | .Exists _ _ _, _, _, h | .ForAll _ _ _, _, _, h | .Before _, _, _, h
  | .Choice _ _ _, _, _, h | .DerivedRef _, _, _, h | .Extreme _ _ _, _, _, h
  | .ElementsOf _ _ _ _ _, _, _, h | .Reachable _ _ _ _ _, _, _, h | .TextTest _ _, _, _, h
  | .Distinct _ _ _ _ _, _, _, h | .Invoke _ _, _, _, h | .Repeat _ _ _ _ _, _, _, h
  | .Accumulate _ _ _, _, _, h | .Parts _ _ _ _, _, _, h | .Concat _ _, _, _, h
  | .Slice _ _ _, _, _, h | .Lowercase _, _, _, h | .Spell _ _ _ _, _, _, h | .EndOf _ _, _, _, h
  | .AllDistinct _, _, _, h | .PowerOfTwo _, _, _, h | .Linked _, _, _, h | .LinkedFrom _ _, _, _, h
  | .LinkedCount _, _, _, h | .LinkedEach _ _ _ _, _, _, h | .LinkedSum _ _ _, _, _, h
  | .Consecutive _ _ _ _, _, _, h | .EachWord _ _ _ _, _, _, h | .OneOf _ _ _, _, _, h
  | .Formula _, _, _, h | .Apply _ _ _, _, _, h => by simp [settled] at h
termination_by structural e => e

/-- An attribute that a new object may be without. -/
def optional (a : Attribute) : Bool :=
  a.multiplicity.lower == 0 && a.multiplicity.upper == some 1 && a.initial.isNone

/-- Each rule with each optional attribute of its own class. -/
def sites (m : Model) : List ((Class × Invariant) × Attribute) :=
  (classInvariants m).flatMap fun p => (p.1.attrs.toList.filter optional).map (p, ·)

def required (m : Model) (s : (Class × Invariant) × Attribute) : Option Diagnostic :=
  -- A rule no new object meets is an error already (`R.InitialRule`).
  if settled s.2.id s.1.2.expr = some false ∧ Coherence.InitialOk m s.1 then
    some (warn s.1.2.id ModelRule.RRequired
      s!"the rule \"{words s.1.2.name}\" does not hold while the {words s.2.name} is absent: the {words s.2.name} is optional, and no {s.1.1.name} can be without it"
      s!"leave out \"optional\" if every {s.1.1.name} has it, or begin the rule with \"the {words s.2.name} is absent or\"")
  else none

/-- What is reported is true: the rule holds on no object without the value. -/
theorem required_sound {m : Model} {s : (Class × Invariant) × Attribute} {d : Diagnostic}
    (h : required m s = some d) :
    ∀ n env, attrValue m n s.2.id = some .absent → eval m n env s.1.2.expr ≠ some (.bool true) := by
  intro n env ha he
  unfold required at h
  split at h
  next hc =>
    have := settled_sound ha s.1.2.expr env false hc.1 _ he
    simp at this
  next => cases h

/-- Warnings, each a true finding. -/
def advice (m : Model) : List Diagnostic := report (sites m) (required m)

end Qed.Optional
