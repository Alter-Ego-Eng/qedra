/-
The state after a transition, and `wp`: the postcondition read before the
event, with its soundness (`wp_sound`). Part of `Qed.Gate.Post`.
-/
import Qed.Gate.Exclusive

namespace Qed.Post
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions Qed.Ranges

/-! ## The state after a transition (semantics) -/

/-- The effect that sets an attribute, if any. -/
def setBy (t : Transition) (a : Id) : Option Assignment :=
  t.effect.toList.find? (·.target == a)

/-- Whether an operation's result sets the attribute. -/
def called (t : Transition) (a : Id) : Bool := t.calls.toList.any (·.target == a)

/-- Whether the transition changes the list. -/
def updated (t : Transition) (a : Id) : Bool := t.updates.toList.any (·.target == a)

/-- The change of a list, when the transition changes it exactly once. -/
def theUpdate (t : Transition) (a : Id) : Option ListUpdate :=
  match t.updates.toList.filter (·.target == a) with
  | [u] => some u
  | _ => none

/-- A list after the transition: a value added at its end, or emptied.
Unknown when the transition changes it more than once. -/
def afterList (ρ : Env) (t : Transition) (a : Id) : Option (List Val) :=
  if updated t a then
    match theUpdate t a with
    | some ⟨_, .Append, some v⟩ => (ρ.list a).bind fun xs => (eval ρ v).map fun x => xs ++ [x]
    | some ⟨_, .Clear, _⟩ => some []
    | _ => none
  else ρ.list a

/-- The state after the transition, seen from the state before it. Values
that the gate does not follow (results of operations) are unknown. -/
def after (ρ : Env) (t : Transition) : Env where
  attr a := match setBy t a with
    | some x => eval ρ x.value
    | none => if called t a then none else ρ.attr a
  param := ρ.param
  list a := afterList ρ t a
  pre := ρ.attr
  -- The event changes only its own object: the population is the same.
  link := ρ.link
  objLink := ρ.objLink
  objAttr := ρ.objAttr

/-! ## The postcondition before the event -/

/-- The number of elements of a list after the transition, read before it. -/
def wpCount (t : Transition) (a : Id) : Option Expr :=
  if updated t a then
    match theUpdate t a with
    | some ⟨_, .Append, some _⟩ => some (.Binary .Add (.Count a) (.IntLit 1))
    | some ⟨_, .Clear, _⟩ => some (.IntLit 0)
    | _ => none
  else some (.Count a)

/-- The sum of a list after the transition, read before it. -/
def wpSum (t : Transition) (a : Id) : Option Expr :=
  if updated t a then
    match theUpdate t a with
    | some ⟨_, .Append, some v⟩ => some (.Binary .Add (.Sum a) v)
    | some ⟨_, .Clear, _⟩ => some (.IntLit 0)
    | _ => none
  else some (.Sum a)

/-- An object reached through associations from the object of the event
(`the country of the customer`, step 28d). -/
def linkedChain : Expr → Bool
  | .Linked _ => true
  | .LinkedFrom o _ => linkedChain o
  | _ => false

/-- An object reached through associations is the same after the event. -/
theorem eval_linkedChain_after (ρ : Env) (t : Transition) (x : Expr) :
    linkedChain x = true → eval (after ρ t) x = eval ρ x := by
  induction x using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | Linked e => intro; simp only [eval, after]
  | LinkedFrom o e ih => intro h; simp only [eval]; rw [ih h]; rfl
  | nil | cons _ _ _ _ => trivial
  | _ => intro h; simp [linkedChain] at h

/-- The postcondition, read before the event: what it says of the state
after the transition, said of the state before it. `none` when it reads what
the gate does not follow. An event changes only its own object, so a value
of an object reached through associations reads the same before and after
it (step 28d). -/
def wp (t : Transition) : Expr → Option Expr
  | .AttrRef a =>
    match setBy t a with
    | some x => some x.value
    | none => if called t a then none else some (.AttrRef a)
  | .Before a => some (.AttrRef a)
  | .DerivedRef _ => none
  | .Invoke _ _ => none
  | .Repeat _ _ _ _ _ => none
  | .Accumulate _ _ _ => none
  | .Count a => wpCount t a
  | .Sum a => wpSum t a
  -- Followed only when the transition leaves the list alone.
  | .Extreme a w k => if updated t a then none else some (.Extreme a w k)
  -- Another object's values: unchanged by the event when it is reached
  -- through associations; an element of a list is not followed.
  | .Member x a => if linkedChain x then some (.Member x a) else none
  | .Linked _ | .LinkedFrom _ _ => none
  -- How many objects a far end holds: unchanged by the event, which
  -- changes only its own object (step 28d). A condition on each of them
  -- may read this object's values: not followed.
  | .LinkedCount e => some (.LinkedCount e)
  | .LinkedEach _ _ _ _ | .LinkedSum _ _ _ => none
  | .Presence _ _ => none
  | .ElementsOf _ _ _ _ _ => none
  | .Parts _ _ _ _ => none
  | .Reachable _ _ _ _ _ => none
  | .Distinct _ _ _ _ _ => none
  | .AllDistinct _ => none
  | .Consecutive _ _ _ _ | .EachWord _ _ _ _ | .OneOf _ _ _ => none
  | .TextTest _ _ => none
  | .KindTest _ _ => none
  -- Texts made from texts (step 35e): not followed.
  | .Concat _ _ | .Slice _ _ _ | .Lowercase _ | .Spell _ _ _ _ | .EndOf _ _ => none
  -- Formulas are expanded before the gate (step 57): what is left is not
  -- followed.
  | .Formula _ | .Apply _ _ _ => none
  | .Unary op e => (wp t e).map (.Unary op)
  | .Binary op l r =>
    match wp t l, wp t r with
    | some l', some r' => some (.Binary op l' r')
    | _, _ => none
  | .Length e => (wp t e).map .Length
  | .PowerOfTwo e => (wp t e).map .PowerOfTwo
  | .Convert e u f => (wp t e).map (.Convert · u f)
  | .Contains x y =>
    match wp t x, wp t y with
    | some x', some y' => some (.Contains x' y')
    | _, _ => none
  | .Exists _ _ _ => none
  | .ForAll _ _ _ => none
  | .Choice c a b =>
    match wp t c, wp t a, wp t b with
    | some c', some a', some b' => some (.Choice c' a' b')
    | _, _, _ => none
  | .BoolLit b => some (.BoolLit b)
  | .IntLit v => some (.IntLit v)
  | .DecimalLit d => some (.DecimalLit d)
  | .StringLit s => some (.StringLit s)
  | .EnumLit l => some (.EnumLit l)
  | .ParamRef p => some (.ParamRef p)

theorem sumVals_append (xs : List Val) (x : Val) (s : Int) (h : sumVals (xs ++ [x]) = some s) :
    ∃ s' v, sumVals xs = some s' ∧ x = .int v ∧ s = s' + v := by
  induction xs generalizing s with
  | nil =>
    cases x with
    | int v => simp [sumVals] at h; exact ⟨0, v, rfl, rfl, by omega⟩
    | _ => simp [sumVals] at h
  | cons y ys ih =>
    cases y with
    | int u =>
      simp only [List.cons_append, sumVals, Option.map_eq_some_iff] at h
      obtain ⟨r, hr, rfl⟩ := h
      obtain ⟨s', v, h1, h2, h3⟩ := ih r hr
      exact ⟨u + s', v, by simp [sumVals, h1], h2, by omega⟩
    | _ => simp [sumVals] at h

/-- An operator gives what it gave when its sides give what they gave. -/
theorem binop_mono {op : BinaryOp} {a b a' b' : Option Val} {w : Val}
    (ha : ∀ x, a = some x → a' = some x) (hb : ∀ y, b = some y → b' = some y)
    (h : binop op a b = some w) : binop op a' b' = some w := by
  rcases binop_some h with ⟨rfl, hl, rfl⟩ | ⟨rfl, hl, rfl⟩ | ⟨x, y, hx, hy, _⟩
  · rw [ha _ hl]; rfl
  · rw [ha _ hl]; rfl
  · rw [ha x hx, hb y hy, ← h, hx, hy]

/-- Whatever the postcondition gives after the event, its reading before the
event gives the same: so if the reading before is always true, so is the
postcondition after. -/
theorem wp_sound (ρ : Env) (t : Transition) :
    ∀ (p q : Expr), wp t p = some q → ∀ w, eval (after ρ t) p = some w → eval ρ q = some w := by
  intro p
  induction p using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Formula _ _ => intro q h; simp [wp] at h
  | Apply _ _ _ _ _ => intro q h; simp [wp] at h
  | AttrRef a =>
    intro q h w hw
    simp only [wp] at h
    split at h
    next x hx =>
      cases h
      simpa only [eval, after, hx] using hw
    next hx =>
      split at h
      · cases h
      next hc =>
        cases h
        simpa only [eval, after, hx, hc, Bool.false_eq_true, ↓reduceIte] using hw
  | Before a => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw
  | DerivedRef _ => intro q h; simp [wp] at h
  | Invoke _ _ _ => intro q h; simp [wp] at h
  | Repeat _ _ _ _ _ _ _ _ => intro q h; simp [wp] at h
  | Accumulate _ _ _ _ => intro q h; simp [wp] at h
  | Member x a _ =>
    intro q h w hw
    simp only [wp] at h
    split at h
    next hx =>
      cases h
      have e := eval_linkedChain_after ρ t x hx
      simp only [eval, e] at hw ⊢
      simpa only [after] using hw
    next => cases h
  | Linked _ => intro q h; simp [wp] at h
  | LinkedFrom _ _ _ => intro q h; simp [wp] at h
  | LinkedCount _ =>
    intro q h w hw
    simp only [wp, Option.some.injEq] at h
    subst h
    simpa only [eval, after] using hw
  | LinkedEach _ _ _ _ _ | LinkedSum _ _ _ _ => intro q h; simp [wp] at h
  | Presence _ _ _ => intro q h; simp [wp] at h
  | ElementsOf _ _ _ _ _ _ _ => intro q h; simp [wp] at h
  | Parts _ _ _ _ _ _ => intro q h; simp [wp] at h
  | Reachable _ _ _ _ _ _ _ => intro q h; simp [wp] at h
  | Distinct _ _ _ _ _ _ _ => intro q h; simp [wp] at h
  | AllDistinct _ => intro q h; simp [wp] at h
  | Consecutive _ _ _ _ _ => intro q h; simp [wp] at h
  | EachWord _ _ _ _ _ _ => intro q h; simp [wp] at h
  | OneOf _ _ _ _ _ => intro q h; simp [wp] at h
  | TextTest _ _ _ => intro q h; simp [wp] at h
  | KindTest _ _ _ => intro q h; simp [wp] at h
  | Concat _ _ _ _ | Slice _ _ _ _ _ _ | Lowercase _ _ | Spell _ _ _ _ _ _ | EndOf _ _ =>
    intro q h; simp [wp] at h
  | Count a =>
    intro q h w hw
    simp only [wp, wpCount] at h
    simp only [eval, after, afterList] at hw
    split at h
    next hu =>
      simp only [hu, ↓reduceIte] at hw
      split at h
      next v hv =>
        cases h
        rw [hv] at hw
        simp only [Option.map_eq_some_iff, Option.bind_eq_some_iff] at hw
        obtain ⟨ys, ⟨xs, hxs, hys⟩, rfl⟩ := hw
        obtain ⟨x, _, rfl⟩ := hys
        simp [eval, hxs, intOp]
      next hv =>
        cases h
        rw [hv] at hw
        simp only [Option.map_some, Option.some.injEq] at hw
        subst hw
        simp [eval]
      next => cases h
    next hu =>
      cases h
      simp only [hu, Bool.false_eq_true, ↓reduceIte] at hw
      simpa only [eval] using hw
  | Sum a =>
    intro q h w hw
    simp only [wp, wpSum] at h
    simp only [eval, after, afterList] at hw
    split at h
    next hu =>
      simp only [hu, ↓reduceIte] at hw
      split at h
      next v hv =>
        cases h
        rw [hv] at hw
        simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at hw
        obtain ⟨ys, ⟨xs, hxs, hys⟩, s, hs, rfl⟩ := hw
        obtain ⟨x, hx, rfl⟩ := hys
        obtain ⟨s', u, h1, rfl, rfl⟩ := sumVals_append xs x s hs
        simp [eval, hxs, h1, hx, intOp]
      next hv =>
        cases h
        rw [hv] at hw
        simp [sumVals] at hw
        simp [eval, ← hw]
      next => cases h
    next hu =>
      cases h
      simp only [hu, Bool.false_eq_true, ↓reduceIte] at hw
      simpa only [eval] using hw
  | Extreme a w k =>
    intro q h v hw
    simp only [wp] at h
    simp only [eval, after, afterList] at hw
    split at h
    next => cases h
    next hu =>
      cases h
      simp only [hu, Bool.false_eq_true, ↓reduceIte] at hw
      simpa only [eval] using hw
  | Unary op e ih =>
    intro q h w hw
    simp only [wp, Option.map_eq_some_iff] at h
    obtain ⟨e', he, rfl⟩ := h
    cases op with
    | Neg =>
      simp only [eval] at hw ⊢
      cases hx : eval (after ρ t) e with
      | none => simp [hx] at hw
      | some x => rw [ih e' he x hx]; simpa [hx] using hw
    | Not =>
      simp only [eval] at hw ⊢
      cases hx : eval (after ρ t) e with
      | none => simp [hx] at hw
      | some x => rw [ih e' he x hx]; simpa [hx] using hw
  | Binary op l r ihl ihr =>
    intro q h w hw
    simp only [wp] at h
    split at h
    next l' r' hl hr =>
      cases h
      simp only [eval] at hw ⊢
      exact binop_mono (ihl l' hl) (ihr r' hr) hw
    next => cases h
  | Length e ih =>
    intro q h w hw
    simp only [wp, Option.map_eq_some_iff] at h
    obtain ⟨e', he, rfl⟩ := h
    simp only [eval] at hw ⊢
    cases hx : eval (after ρ t) e with
    | none => simp [hx] at hw
    | some x => rw [ih e' he x hx]; simpa [hx] using hw
  | PowerOfTwo e ih =>
    intro q h w hw
    simp only [wp, Option.map_eq_some_iff] at h
    obtain ⟨e', he, rfl⟩ := h
    simp only [eval] at hw ⊢
    cases hx : eval (after ρ t) e with
    | none => simp [hx] at hw
    | some x => rw [ih e' he x hx]; simpa [hx] using hw
  | Convert e u f ih =>
    intro q h w hw
    simp only [wp, Option.map_eq_some_iff] at h
    obtain ⟨e', he, rfl⟩ := h
    simp only [eval] at hw ⊢
    cases hx : eval (after ρ t) e with
    | none => simp [hx] at hw
    | some x => rw [ih e' he x hx]; simpa [hx] using hw
  | Contains x y ihx ihy =>
    intro q h w hw
    simp only [wp] at h
    split at h
    next x' y' hx' hy' =>
      cases h
      simp only [eval] at hw ⊢
      cases ha : eval (after ρ t) x with
      | none => simp [ha] at hw
      | some a =>
        cases hb : eval (after ρ t) y with
        | none => simp [ha, hb] at hw
        | some b => rw [ihx x' hx' a ha, ihy y' hy' b hb]; simpa [ha, hb] using hw
    next => cases h
  | Exists _ _ _ _ => intro q h; simp [wp] at h
  | ForAll _ _ _ _ => intro q h; simp [wp] at h
  | Choice c a b ihc iha ihb =>
    intro q h w hw
    simp only [wp] at h
    split at h
    next c' a' b' hc ha hb =>
      cases h
      simp only [eval] at hw
      split at hw
      next hcv => simp only [eval, ihc c' hc _ hcv]; exact iha a' ha w hw
      next hcv => simp only [eval, ihc c' hc _ hcv]; exact ihb b' hb w hw
      next => cases hw
    next => cases h
  | BoolLit _ => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw
  | IntLit _ => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw
  | DecimalLit _ => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw
  | StringLit _ => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw
  | EnumLit _ => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw
  | ParamRef _ => intro q h w hw; simp only [wp, Option.some.injEq] at h; subst h; exact hw


end Qed.Post
