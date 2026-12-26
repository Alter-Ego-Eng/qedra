/-
The meanings of an expression agree.

The gate reads expressions in three places: on the states of a class, where
the range rules are proved (`Qed.Ranges.eval`); on the objects an interpreter
runs, where procedures are proved to do what the model says
(`Qed.Refinement.evalE`, back to back with the simulator); and on the
instances a model writes (`Qed.InstanceGate.eval`). A rule proved with one
meaning says something of what runs only if they are the same:

- `evalE_eval`: what the interpreters' meaning gives, the range rules'
  meaning gives too, in the state the object is in, for the expressions
  fixed-size targets hold (`modelled`);
- `instance_eval` (`Qed.Agreement.Instances`): on an instance, the two
  meanings never give two different values.
-/
import Qed.Refinement
import Qed.Gate.Ranges

namespace Qed.Agreement
open Qed Qed.IR Qed.Expressions Qed.Refinement

abbrev RVal := Qed.Ranges.Val

/-- A value of an object as a value of a state; a list is none (a state keeps
the lists of an object apart). -/
def conv : Val → Option RVal
  | .int n => some (.int n)
  | .bool b => some (.bool b)
  | .lit l => some (.enum l)
  | .text s => some (.text s)
  | .list _ => none

def convAll : List Val → Option (List RVal)
  | [] => some []
  | x :: xs => (conv x).bind fun y => (convAll xs).map (y :: ·)

/-- The state an object is in, with the names in scope. -/
def stateOf (o : Obj) (before : Option Obj) (env : Env) : Ranges.Env where
  attr a := (o.get a).bind conv
  param p := (lookup env p).bind conv
  list a := match o.get a with
    | some (.list xs) => convAll xs
    | _ => none
  pre a := (before.bind (·.get a)).bind conv

/-- The lists of the object hold values, not lists. -/
def Flat (o : Obj) : Prop := ∀ a xs, o.get a = some (.list xs) → ∃ ys, convAll xs = some ys

/-- What fixed-size targets hold: no decimals, times, objects, associations,
or texts made from texts. -/
def modelled : Expr → Bool
  | .BoolLit _ | .IntLit _ | .StringLit _ | .EnumLit _ | .AttrRef _ | .ParamRef _ | .Before _
  | .Count _ | .Sum _ | .Extreme _ _ _ | .EndOf _ _ => true
  | .Unary _ e | .Length e | .Convert e _ _ | .Formula e | .Exists _ _ e | .ForAll _ _ e
  | .Accumulate _ _ e => modelled e
  | .Binary op l r => op != .Div && op != .Pow && op != .Earlier && op != .Later
      && modelled l && modelled r
  | .Contains l r => modelled l && modelled r
  | .Choice c a b | .Repeat _ c a b _ => modelled c && modelled a && modelled b
  | _ => false

theorem conv_int {v : Val} {n : Int} (h : conv v = some (.int n)) : v = .int n := by
  cases v <;> simp [conv] at h; rw [h]

/-- Binding an element: the same in both. -/
theorem stateOf_bind (o : Obj) (before : Option Obj) (env : Env) (v : String) {x : Val} {y : RVal}
    (h : conv x = some y) : stateOf o before ((v, x) :: env) = (stateOf o before env).bind v y := by
  unfold stateOf Ranges.Env.bind
  congr 1
  funext p
  simp only [lookup, List.find?_cons]
  by_cases hp : p = v
  · subst hp; simp [h]
  · have : (v == p) = false := by simp [Ne.symm hp]
    simp [this, hp]

theorem convAll_mem : ∀ {xs : List Val} {ys : List RVal}, convAll xs = some ys →
    ∀ y ∈ ys, ∃ x ∈ xs, conv x = some y
  | [], ys, h, y, hy => by simp only [convAll, Option.some.injEq] at h; subst h; cases hy
  | x :: xs, ys, h, y, hy => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    cases hy with
    | head => exact ⟨x, List.mem_cons_self .., hz⟩
    | tail _ hy =>
      obtain ⟨x', hx', h'⟩ := convAll_mem hzs y hy
      exact ⟨x', List.mem_cons_of_mem _ hx', h'⟩

theorem convAll_length : ∀ {xs : List Val} {ys : List RVal}, convAll xs = some ys →
    ys.length = xs.length
  | [], ys, h => by simp only [convAll, Option.some.injEq] at h; subst h; rfl
  | x :: xs, ys, h => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, _, zs, hzs, rfl⟩ := h
    simp [convAll_length hzs]

theorem convAll_append : ∀ {xs : List Val} {ys : List RVal} {x : Val} {y : RVal},
    convAll xs = some ys → conv x = some y → convAll (xs ++ [x]) = some (ys ++ [y])
  | [], ys, x, y, h, hx => by
    simp only [convAll, Option.some.injEq] at h
    subst h; simp [convAll, hx]
  | z :: xs, ys, x, y, h, hx => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨w, hw, zs, hzs, rfl⟩ := h
    simp [convAll, hw, convAll_append hzs hx]

/-- The whole numbers of a list, when it holds only those. -/
def intsOf (v : Val) : Option Int := match v with | .int n => some n | _ => none

theorem ints_conv : ∀ {xs : List Val} {ns : List Int} {ys : List RVal}, xs.mapM intsOf = some ns →
    convAll xs = some ys → ys = ns.map .int
  | [], ns, ys, h, hy => by
    simp only [List.mapM_nil, Option.pure_def, Option.some.injEq] at h
    simp only [convAll, Option.some.injEq] at hy
    subst h; subst hy; rfl
  | x :: xs, ns, ys, h, hy => by
    simp only [List.mapM_cons, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
      Option.some.injEq] at h
    obtain ⟨n, hn, ms, hms, rfl⟩ := h
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hy
    obtain ⟨z, hz, zs, hzs, rfl⟩ := hy
    cases x <;> simp only [intsOf, Option.some.injEq, reduceCtorEq] at hn
    subst hn
    simp only [conv, Option.some.injEq] at hz
    subst hz
    rw [ints_conv hms hzs]; rfl

theorem sumVals_ints : ∀ (ns : List Int), Ranges.sumVals (ns.map .int) = some ns.sum
  | [] => rfl
  | n :: ns => by simp [Ranges.sumVals, sumVals_ints ns]

theorem extFrom_ints (largest : Bool) : ∀ (ns : List Int) (m : Int),
    Ranges.extFrom largest m (ns.map .int) = some (ns.foldl (if largest then max else min) m)
  | [], _ => rfl
  | n :: ns, m => by
    simp only [List.map_cons, Ranges.extFrom, List.foldl_cons]
    rw [extFrom_ints largest ns]
    cases largest <;> rfl

/-- The operators agree on values that are not lists. -/
theorem op2_valOp {op : BinaryOp} (h1 : op ≠ .Div) (h2 : op ≠ .Pow) (h3 : op ≠ .Earlier)
    (h4 : op ≠ .Later) {a b v : Val} (h : op2 (Procedures.binary op) a b = some v) :
    ∃ x y w, conv a = some x ∧ conv b = some y ∧ conv v = some w ∧ Ranges.valOp op x y = some w := by
  cases op <;> first
    | contradiction
    | (cases a <;> cases b <;>
        simp only [Procedures.binary, op2, Option.some.injEq, reduceCtorEq] at h <;> subst h <;>
        exact ⟨_, _, _, rfl, rfl, rfl, by
          simp [Ranges.valOp, Ranges.intOp, Ranges.boolOp, Ranges.otherOp]⟩)

/-- What decides a quantifier for the interpreters decides it in the state. -/
theorem seqAny_conv {f : Val → Option Bool} {g : RVal → Option Bool} :
    ∀ {xs : List Val} {ys : List RVal} {b : Bool}, convAll xs = some ys →
      (∀ x y c, conv x = some y → f x = some c → g y = some c) → seqAny f xs = some b →
      seqAny g ys = some b
  | [], ys, b, h, _, hs => by simp only [convAll, Option.some.injEq] at h; subst h; exact hs
  | x :: xs, ys, b, h, hfg, hs => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    unfold seqAny at hs ⊢
    cases hx : f x with
    | none => rw [hx] at hs; cases hs
    | some c =>
      rw [hfg x z c hz hx]
      rw [hx] at hs
      cases c with
      | true => exact hs
      | false => exact seqAny_conv hzs hfg hs

theorem seqAll_conv {f : Val → Option Bool} {g : RVal → Option Bool} :
    ∀ {xs : List Val} {ys : List RVal} {b : Bool}, convAll xs = some ys →
      (∀ x y c, conv x = some y → f x = some c → g y = some c) → seqAll f xs = some b →
      seqAll g ys = some b
  | [], ys, b, h, _, hs => by simp only [convAll, Option.some.injEq] at h; subst h; exact hs
  | x :: xs, ys, b, h, hfg, hs => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    unfold seqAll at hs ⊢
    cases hx : f x with
    | none => rw [hx] at hs; cases hs
    | some c =>
      rw [hfg x z c hz hx]
      rw [hx] at hs
      cases c with
      | true => exact seqAll_conv hzs hfg hs
      | false => exact hs

/-- The sum of a value of each element. -/
theorem sumOf_conv {f : Val → Option Val} {g : RVal → Option RVal} :
    ∀ {xs : List Val} {ys : List RVal} {ns : List Int}, convAll xs = some ys →
      (∀ x y v w, conv x = some y → f x = some v → conv v = some w → g y = some w) →
      (xs.map f).mapM (fun v => match v with | some (.int n) => some n | _ => none) = some ns →
      Ranges.evalEach g ys = some (ns.map .int)
  | [], ys, ns, h, _, hs => by
    simp only [convAll, Option.some.injEq] at h
    simp only [List.map_nil, List.mapM_nil, Option.pure_def, Option.some.injEq] at hs
    subst h; subst hs; rfl
  | x :: xs, ys, ns, h, hfg, hs => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    simp only [List.map_cons, List.mapM_cons, Option.bind_eq_bind, Option.bind_eq_some_iff,
      Option.pure_def, Option.some.injEq] at hs
    obtain ⟨n, hn, ms, hms, rfl⟩ := hs
    split at hn
    next v k hv =>
      cases hn
      simp [Ranges.evalEach, hfg x z _ _ hz hv rfl, sumOf_conv hzs hfg hms]
    next => cases hn

/-- **One meaning**: what an expression gives on an object, for the
interpreters and the procedures proved to refine the model, it gives in the
state of the object, on which the range rules are proved. -/
theorem evalE_eval {o : Obj} {before : Option Obj} (ho : Flat o) :
    ∀ (e : Expr), modelled e = true → ∀ (env : Env) (v : Val) (w : RVal),
      evalE o before env e = some v → conv v = some w →
      Ranges.eval (stateOf o before env) e = some w := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | BoolLit _ | IntLit _ | StringLit _ | EnumLit _ =>
    intro _ env v w h hw
    simp only [evalE, Option.some.injEq] at h
    subst h
    exact hw
  | AttrRef a =>
    intro _ env v w h hw
    simp only [evalE] at h
    simp only [Ranges.eval, stateOf, h, Option.bind_some, hw]
  | ParamRef p =>
    intro _ env v w h hw
    simp only [evalE] at h
    simp only [Ranges.eval, stateOf, h, Option.bind_some, hw]
  | Before a =>
    intro _ env v w h hw
    simp only [evalE] at h
    simp only [Ranges.eval, stateOf, h, Option.bind_some, hw]
  | Count a =>
    intro _ env v w h hw
    simp only [evalE] at h
    cases hg : o.get a with
    | none => simp [hg, count] at h
    | some x =>
      rw [hg] at h
      cases x <;> simp only [count, Option.some.injEq, reduceCtorEq] at h
      subst h
      cases hw
      obtain ⟨ys, hys⟩ := ho a _ hg
      simp [Ranges.eval, stateOf, hg, hys, convAll_length hys]
  | Sum a =>
    intro _ env v w h hw
    simp only [evalE] at h
    cases hg : o.get a with
    | none => simp [hg, total] at h
    | some x =>
      rw [hg] at h
      cases x <;> simp only [total, reduceCtorEq] at h
      rename_i xs
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨ns, hns, rfl⟩ := h
      cases hw
      obtain ⟨ys, hys⟩ := ho a _ hg
      have := ints_conv (xs := xs) (ns := ns) hns hys
      subst this
      simp [Ranges.eval, stateOf, hg, hys, sumVals_ints]
  | Extreme a x k =>
    intro _ env v w h hw
    simp only [evalE] at h
    cases hg : o.get a with
    | none => simp [hg, pick] at h
    | some x =>
      rw [hg] at h
      cases x <;> simp only [pick, reduceCtorEq] at h
      rename_i xs
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨ns, hns, rfl⟩ := h
      obtain ⟨ys, hys⟩ := ho a _ hg
      have := ints_conv (xs := xs) (ns := ns) hns hys
      subst this
      cases ns with
      | nil => cases hw; simp [Ranges.eval, stateOf, hg, hys, Ranges.extremeVals]
      | cons n ns =>
        cases hw
        simp [Ranges.eval, stateOf, hg, hys, Ranges.extremeVals, extFrom_ints]
  | EndOf a x =>
    intro _ env v w h hw
    simp only [evalE] at h
    cases hg : o.get a with
    | none => simp [hg, item] at h
    | some y =>
      rw [hg] at h
      cases y <;> simp only [item, reduceCtorEq] at h
      rename_i xs
      obtain ⟨ys, hys⟩ := ho a _ hg
      simp only [Ranges.eval, stateOf, hg, hys, Option.bind_some]
      have first : ∀ {xs : List Val} {ys : List RVal}, convAll xs = some ys → xs.head? = some v →
          ys.head? = some w := by
        intro xs ys h1 h2
        cases xs with
        | nil => cases h2
        | cons z zs =>
          simp only [List.head?_cons, Option.some.injEq] at h2
          subst h2
          simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h1
          obtain ⟨u, hu, us, _, rfl⟩ := h1
          rw [hw] at hu; cases hu; rfl
      have final : ∀ {xs : List Val} {ys : List RVal}, convAll xs = some ys → xs.getLast? = some v →
          ys.getLast? = some w := by
        intro xs
        induction xs with
        | nil => intro ys _ h2; cases h2
        | cons z zs ih =>
          intro ys h1 h2
          simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h1
          obtain ⟨u, hu, us, hus, rfl⟩ := h1
          cases zs with
          | nil =>
            simp only [convAll, Option.some.injEq] at hus
            subst hus
            simp only [List.getLast?_singleton, Option.some.injEq] at h2 ⊢
            subst h2; rw [hw] at hu; cases hu; rfl
          | cons y zs =>
            rw [List.getLast?_cons_cons] at h2
            have hl := convAll_length hus
            cases us with
            | nil => simp at hl
            | cons t us => rw [List.getLast?_cons_cons]; exact ih hus h2
      cases x with
      | First => exact first hys (show xs.head? = some v from h)
      | Last => exact final hys (show xs.getLast? = some v from h)
  | Unary op x ih =>
    intro hm env v w h hw
    simp only [evalE, Option.bind_eq_some_iff] at h
    obtain ⟨u, hu, h⟩ := h
    cases op <;> cases u <;>
      simp only [Procedures.unary, op1, Option.some.injEq, reduceCtorEq] at h <;> subst h <;>
      cases hw <;> simp [Ranges.eval, ih hm env _ _ hu rfl]
  | Binary op l r ihl ihr =>
    intro hm env v w h hw
    simp only [modelled, Bool.and_eq_true] at hm
    have ne : ∀ {x : BinaryOp}, (op != x) = true → op ≠ x := by
      intro x h e; subst e; cases op <;> exact absurd h (by decide)
    obtain ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, hl⟩, hr⟩ := hm
    have h1 := ne h1
    have h2 := ne h2
    have h3 := ne h3
    have h4 := ne h4
    have he : evalE o before env (.Binary op l r)
        = bin (Procedures.binary op) (evalE o before env l) (evalE o before env r) := by
      cases op <;> first | rfl | contradiction
    rw [he] at h
    simp only [Ranges.eval]
    unfold bin at h
    split at h
    next hop hb =>
      have : op = .And := by cases op <;> first | rfl | (simp [Procedures.binary] at hop)
      subst this
      simp only [Option.some.injEq] at h
      subst h; cases hw
      rw [ihl hl env _ _ hb rfl]; rfl
    next hop hb =>
      have : op = .Or := by cases op <;> first | rfl | (simp [Procedures.binary] at hop)
      subst this
      simp only [Option.some.injEq] at h
      subst h; cases hw
      rw [ihl hl env _ _ hb rfl]; rfl
    next hn1 hn2 =>
      split at h
      next a b ha hb =>
        obtain ⟨x, y, w', hx, hy, hw', hv⟩ := op2_valOp h1 h2 h3 h4 h
        rw [hw] at hw'; cases hw'
        rw [ihl hl env _ _ ha hx, ihr hr env _ _ hb hy]
        unfold Ranges.binop
        split
        next =>
          have hx' : x = .bool false := by simpa using ‹some x = some (Ranges.Val.bool false)›
          subst hx'
          cases a <;> simp only [conv, Option.some.injEq, reduceCtorEq, Ranges.Val.bool.injEq] at hx
          subst hx
          exact absurd ha (hn1 rfl)
        next =>
          have hx' : x = .bool true := by simpa using ‹some x = some (Ranges.Val.bool true)›
          subst hx'
          cases a <;> simp only [conv, Option.some.injEq, reduceCtorEq, Ranges.Val.bool.injEq] at hx
          subst hx
          exact absurd ha (hn2 rfl)
        next => exact hv
      next => cases h
  | Length t ih =>
    intro hm env v w h hw
    simp only [evalE] at h
    cases hx : evalE o before env t with
    | none => simp [hx, length] at h
    | some x =>
      rw [hx] at h
      cases x <;> simp only [length, Option.some.injEq, reduceCtorEq] at h
      subst h; cases hw
      simp [Ranges.eval, ih hm env _ _ hx rfl]
  | Convert e u f ih =>
    intro hm env v w h hw
    simp only [evalE] at h
    split at h
    next a ha =>
      cases a <;> simp only [Procedures.binary, op2, Option.some.injEq, reduceCtorEq] at h
      subst h; cases hw
      simp [Ranges.eval, ih hm env _ _ ha rfl]
    next => cases h
  | Formula e ih => intro hm env v w h hw; exact ih hm env v w h hw
  | Contains t p iht ihp =>
    intro hm env v w h hw
    simp only [modelled, Bool.and_eq_true] at hm
    simp only [evalE] at h
    cases hx : evalE o before env t with
    | none => simp [hx, contains] at h
    | some x =>
      cases hy : evalE o before env p with
      | none => rw [hx, hy] at h; cases x <;> simp [contains] at h
      | some y =>
        rw [hx, hy] at h
        cases x <;> cases y <;> simp only [contains, Option.some.injEq, reduceCtorEq] at h
        subst h; cases hw
        simp [Ranges.eval, iht hm.1 env _ _ hx rfl, ihp hm.2 env _ _ hy rfl]
  | Exists x a b ih =>
    intro hm env v w h hw
    simp only [evalE] at h
    split at h
    next xs hg =>
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨c, hc, rfl⟩ := h
      cases hw
      obtain ⟨ys, hys⟩ := ho a _ hg
      simp only [Ranges.eval, stateOf, hg, hys, Option.bind_some, Option.map_eq_some_iff]
      refine ⟨c, seqAny_conv hys ?_ hc, rfl⟩
      intro u y d hu hd
      unfold Refinement.asBool at hd
      split at hd
      next b' hb' =>
        cases hd
        have := ih hm _ _ _ hb' rfl
        rw [stateOf_bind _ _ _ _ hu] at this
        show Ranges.asBool (Ranges.eval ((stateOf o before env).bind x y) b) = _
        rw [this]; rfl
      next => cases hd
    next => cases h
  | ForAll x a b ih =>
    intro hm env v w h hw
    simp only [evalE] at h
    split at h
    next xs hg =>
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨c, hc, rfl⟩ := h
      cases hw
      obtain ⟨ys, hys⟩ := ho a _ hg
      simp only [Ranges.eval, stateOf, hg, hys, Option.bind_some, Option.map_eq_some_iff]
      refine ⟨c, seqAll_conv hys ?_ hc, rfl⟩
      intro u y d hu hd
      unfold Refinement.asBool at hd
      split at hd
      next b' hb' =>
        cases hd
        have := ih hm _ _ _ hb' rfl
        rw [stateOf_bind _ _ _ _ hu] at this
        show Ranges.asBool (Ranges.eval ((stateOf o before env).bind x y) b) = _
        rw [this]; rfl
      next => cases hd
    next => cases h
  | Accumulate x a b ih =>
    intro hm env v w h hw
    simp only [evalE] at h
    split at h
    next xs hg =>
      simp only [sumOf, Option.map_eq_some_iff] at h
      obtain ⟨ns, hns, rfl⟩ := h
      cases hw
      obtain ⟨ys, hys⟩ := ho a _ hg
      have he := sumOf_conv (g := fun y => Ranges.eval ((stateOf o before env).bind x y) b) hys
        (fun u y v w hu hv hw => by
          have := ih hm _ _ _ hv hw
          rwa [stateOf_bind _ _ _ _ hu] at this) hns
      simp only [Ranges.eval, stateOf, hg, hys, Option.bind_some]
      show (Ranges.evalEach (fun y => Ranges.eval ((stateOf o before env).bind x y) b) ys).bind _ = _
      rw [he]; simp [sumVals_ints]
    next => cases h
  | Choice c a b ihc iha ihb =>
    intro hm env v w h hw
    simp only [modelled, Bool.and_eq_true] at hm
    simp only [evalE] at h
    unfold choose at h
    split at h
    next hc => simp only [Ranges.eval, ihc hm.1.1 env _ _ hc rfl]; exact iha hm.1.2 env v w h hw
    next hc => simp only [Ranges.eval, ihc hm.1.1 env _ _ hc rfl]; exact ihb hm.2 env v w h hw
    next => cases h
  | Repeat x s st u n ihs ihst ihu =>
    intro hm env v w h hw
    simp only [modelled, Bool.and_eq_true] at hm
    simp only [evalE, Option.bind_eq_some_iff] at h
    obtain ⟨x0, hx0, h⟩ := h
    rw [Ranges.eval_repeat]
    -- One round after the other.
    have go : ∀ (k : Nat) (a : Val) (a' : RVal), conv a = some a' →
        rounds (fun y => evalE o before ((x, y) :: env) u) (fun y => evalE o before ((x, y) :: env) st)
          k a = some v →
        Ranges.rounds (Ranges.roundStep (stateOf o before env) x st u) k a' = some w := by
      intro k
      induction k with
      | zero =>
        intro a a' ha hr
        simp only [rounds, Option.some.injEq] at hr
        subst hr; rw [hw] at ha; cases ha; rfl
      | succ k ih =>
        intro a a' ha hr
        cases a <;> simp only [rounds, reduceCtorEq] at hr
        rename_i i
        cases ha
        have hb := stateOf_bind o before env x (x := .int i) (y := .int i) rfl
        split at hr
        next hu =>
          have hu' := ihu hm.2 _ _ _ hu rfl
          rw [hb] at hu'
          have hfix : Ranges.roundStep (stateOf o before env) x st u (.int i) = some (.int i) := by
            simp [Ranges.roundStep, hu']
          simp only [Option.some.injEq] at hr
          subst hr; cases hw
          exact Ranges.rounds_fix hfix (k + 1)
        next hu =>
          have hu' := ihu hm.2 _ _ _ hu rfl
          rw [hb] at hu'
          simp only [Option.bind_eq_some_iff] at hr
          obtain ⟨y, hy, hr⟩ := hr
          -- The step gives a value of a state: only then do more rounds run
          -- or does the last value count.
          have hy' : ∃ y', conv y = some y' := by
            cases k with
            | zero => simp only [rounds, Option.some.injEq] at hr; subst hr; exact ⟨w, hw⟩
            | succ k => cases y <;> simp only [rounds, reduceCtorEq] at hr; exact ⟨_, rfl⟩
          obtain ⟨y', hy'⟩ := hy'
          have hs := ihst hm.1.2 _ _ _ hy hy'
          rw [hb] at hs
          simp only [Ranges.rounds, Ranges.roundStep, hu', hs, Option.bind_some]
          exact ih y y' hy' hr
        next => cases hr
    have hx' : ∃ y', conv x0 = some y' := by
      cases hk : n.toNat with
      | zero => rw [hk] at h; simp only [rounds, Option.some.injEq] at h; subst h; exact ⟨w, hw⟩
      | succ k => rw [hk] at h; cases x0 <;> simp only [rounds, reduceCtorEq] at h; exact ⟨_, rfl⟩
    obtain ⟨y', hy'⟩ := hx'
    rw [ihs hm.1.1 env _ _ hx0 hy']
    exact go n.toNat x0 y' hy' h
  | _ => intros; rename_i hm _ _ _ _ _; simp [modelled] at hm

end Qed.Agreement
