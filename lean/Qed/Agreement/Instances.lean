/-
Rules mean on instances what they mean on states: where an expression has a
value on an instance (`Qed.InstanceGate.eval`) and in the state the instance
is in (`Qed.Ranges.eval`), it is the same value (`instance_eval`). Each may
have none where the other has one: instances read the lists of other objects,
states do not; states hold decimals, instances do not yet.
-/
import Qed.Agreement
import Qed.Gate.Instances

namespace Qed.Agreement
open Qed Qed.IR Qed.Expressions

section Instances
open Qed.InstanceGate (attrValue linked)

abbrev IVal := Qed.InstanceGate.Val

/-- An instance's number: its place among the instances of the model. -/
def number (m : Model) (n : String) : Nat := m.instances.toList.findIdx (·.name == n)

def nameOf (m : Model) (k : Nat) : Option String := m.instances.toList[k]?.map (·.name)

/-- The value of an instance as a value of a state: an object by its number;
none for a value not given and for a list. -/
def convI (m : Model) : IVal → Option RVal
  | .int n => some (.int n)
  | .bool b => some (.bool b)
  | .text s => some (.text s)
  | .lit l => some (.enum l)
  | .obj n => some (.obj (number m n))
  | .list _ | .absent => none

def convAllI (m : Model) : List IVal → Option (List RVal)
  | [] => some []
  | x :: xs => (convI m x).bind fun y => (convAllI m xs).map (y :: ·)

/-- The state an instance is in, with the names in scope. -/
def stateOfI (m : Model) (n : String) (env : InstanceGate.Env) : Ranges.Env where
  attr a := (attrValue m n a).bind (convI m)
  param p := (InstanceGate.lookup env p).bind (convI m)
  list a := match attrValue m n a with
    | some (.list xs) => convAllI m xs
    | _ => none
  link e := (linked m n e).map (number m)
  objLink k e := match nameOf m k with
    | some o => (linked m o e).map (number m)
    | none => []
  objAttr k a := match nameOf m k with
    | some o => (attrValue m o a).bind (convI m)
    | none => none

theorem stateOfI_bind (m : Model) (n : String) (env : InstanceGate.Env) (v : String) {x : IVal}
    {y : RVal} (h : convI m x = some y) :
    stateOfI m n ((v, x) :: env) = (stateOfI m n env).bind v y := by
  unfold stateOfI Ranges.Env.bind
  congr 1
  funext p
  simp only [InstanceGate.lookup, List.find?_cons]
  by_cases hp : p = v
  · subst hp; simp [h]
  · have : (v == p) = false := by simp [Ne.symm hp]
    simp [this, hp]

/-- The number of a name is a number of that name, if it names an instance. -/
theorem nameOf_number {m : Model} {n o : String} (h : nameOf m (number m n) = some o) : o = n := by
  unfold nameOf number at h
  simp only [Option.map_eq_some_iff] at h
  obtain ⟨i, hi, rfl⟩ := h
  have hlt := (List.getElem?_eq_some_iff.mp hi).1
  have hp := List.findIdx_getElem (w := hlt)
  rw [(List.getElem?_eq_some_iff.mp hi).2] at hp
  simpa using hp

theorem convAllI_length {m : Model} : ∀ {xs : List IVal} {ys : List RVal}, convAllI m xs = some ys →
    ys.length = xs.length
  | [], ys, h => by simp only [convAllI, Option.some.injEq] at h; subst h; rfl
  | x :: xs, ys, h => by
    simp only [convAllI, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, _, zs, hzs, rfl⟩ := h
    simp [convAllI_length hzs]

theorem convAllI_objs (m : Model) : ∀ (os : List String),
    convAllI m (os.map .obj) = some ((os.map (number m)).map .obj)
  | [] => rfl
  | o :: os => by simp [convAllI, convI, convAllI_objs m os]

theorem intsI_conv {m : Model} : ∀ {xs : List IVal} {ns : List Int} {ys : List RVal},
    InstanceGate.ints xs = some ns → convAllI m xs = some ys → ys = ns.map .int
  | [], ns, ys, h, hy => by
    simp only [InstanceGate.ints, List.mapM_nil, Option.pure_def, Option.some.injEq] at h
    simp only [convAllI, Option.some.injEq] at hy
    subst h; subst hy; rfl
  | x :: xs, ns, ys, h, hy => by
    simp only [InstanceGate.ints, List.mapM_cons, Option.bind_eq_bind, Option.bind_eq_some_iff,
      Option.pure_def, Option.some.injEq] at h
    obtain ⟨n, hn, ms, hms, rfl⟩ := h
    simp only [convAllI, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hy
    obtain ⟨z, hz, zs, hzs, rfl⟩ := hy
    cases x <;> simp only [Option.some.injEq, reduceCtorEq] at hn
    subst hn
    simp only [convI, Option.some.injEq] at hz
    subst hz
    rw [intsI_conv (xs := xs) hms hzs]; rfl

/-- Quantifiers that both decide decide alike. -/
theorem seqAny_same {α β : Type} {f : α → Option Bool} {g : β → Option Bool} {c : α → β}
    (hfg : ∀ x a b, f x = some a → g (c x) = some b → a = b) :
    ∀ {xs : List α} {a b : Bool}, seqAny f xs = some a → seqAny g (xs.map c) = some b → a = b
  | [], a, b, h1, h2 => by
    simp only [List.map_nil, seqAny, Option.some.injEq] at h1 h2; rw [← h1, ← h2]
  | x :: xs, a, b, h1, h2 => by
    simp only [List.map_cons] at h2
    unfold seqAny at h1 h2
    cases hx : f x with
    | none => rw [hx] at h1; cases h1
    | some p =>
      cases hy : g (c x) with
      | none => rw [hy] at h2; cases h2
      | some q =>
        have := hfg x p q hx hy
        subst this
        rw [hx] at h1; rw [hy] at h2
        cases p with
        | true => cases h1; cases h2; rfl
        | false => exact seqAny_same hfg h1 h2

theorem seqAll_same {α β : Type} {f : α → Option Bool} {g : β → Option Bool} {c : α → β}
    (hfg : ∀ x a b, f x = some a → g (c x) = some b → a = b) :
    ∀ {xs : List α} {a b : Bool}, seqAll f xs = some a → seqAll g (xs.map c) = some b → a = b
  | [], a, b, h1, h2 => by
    simp only [List.map_nil, seqAll, Option.some.injEq] at h1 h2; rw [← h1, ← h2]
  | x :: xs, a, b, h1, h2 => by
    simp only [List.map_cons] at h2
    unfold seqAll at h1 h2
    cases hx : f x with
    | none => rw [hx] at h1; cases h1
    | some p =>
      cases hy : g (c x) with
      | none => rw [hy] at h2; cases h2
      | some q =>
        have := hfg x p q hx hy
        subst this
        rw [hx] at h1; rw [hy] at h2
        cases p with
        | false => cases h1; cases h2; rfl
        | true => exact seqAll_same hfg h1 h2

/-- A list converted is its elements converted, one by one. -/
theorem convAllI_map {m : Model} : ∀ {xs : List IVal} {ys : List RVal}, convAllI m xs = some ys →
    xs.map (convI m) = ys.map some
  | [], ys, h => by simp only [convAllI, Option.some.injEq] at h; subst h; rfl
  | x :: xs, ys, h => by
    simp only [convAllI, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    simp [hz, convAllI_map hzs]

/-- Values of each element that both have agree. -/
theorem each_same {m : Model} {f : IVal → Option IVal} {g : RVal → Option RVal} :
    ∀ {xs : List IVal} {ys : List RVal} {vs : List IVal} {ws : List RVal}, convAllI m xs = some ys →
      (∀ x y v w, convI m x = some y → f x = some v → g y = some w → convI m v = some w) →
      xs.mapM f = some vs → Ranges.evalEach g ys = some ws → convAllI m vs = some ws
  | [], ys, vs, ws, h, _, hf, hg => by
    simp only [convAllI, Option.some.injEq] at h
    subst h
    simp only [List.mapM_nil, Option.pure_def, Option.some.injEq] at hf
    simp only [Ranges.evalEach, Option.some.injEq] at hg
    subst hf; subst hg; rfl
  | x :: xs, ys, vs, ws, h, hfg, hf, hg => by
    simp only [convAllI, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    simp only [List.mapM_cons, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
      Option.some.injEq] at hf
    obtain ⟨v, hv, us, hus, rfl⟩ := hf
    simp only [Ranges.evalEach, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hg
    obtain ⟨w, hw, ts, hts, rfl⟩ := hg
    simp [convAllI, hfg x z v w hz hv hw, each_same hzs hfg hus hts]

/-- The operators agree where both give a value. -/
theorem op2_same {m : Model} {op : BinaryOp} {a b v : IVal} {x y w : RVal}
    (ha : convI m a = some x) (hb : convI m b = some y) (h : InstanceGate.op2 op a b = some v)
    (hv : Ranges.valOp op x y = some w) : convI m v = some w := by
  cases a <;> simp only [convI, Option.some.injEq, reduceCtorEq] at ha <;> subst ha <;>
    cases b <;> simp only [convI, Option.some.injEq, reduceCtorEq] at hb <;> subst hb <;>
    cases op <;>
    simp only [Ranges.valOp, Ranges.intOp, Ranges.boolOp, Ranges.otherOp, reduceCtorEq,
      Option.some.injEq] at hv <;>
    simp only [InstanceGate.op2, Option.some.injEq] at h <;>
    subst h <;> subst hv <;> simp [convI]

theorem asBoolI {o : Option IVal} {b : Bool} (h : InstanceGate.asBool o = some b) :
    o = some (.bool b) := by
  unfold InstanceGate.asBool at h
  split at h
  · cases h; rfl
  · cases h

theorem asListI {o : Option IVal} {xs : List IVal} (h : InstanceGate.asList o = some xs) :
    o = some (.list xs) := by
  unfold InstanceGate.asList at h
  split at h
  · cases h; rfl
  · cases h

/-- Quantifiers over a list and its conversion decide alike. -/
theorem seqAny_conv_same {m : Model} {f : IVal → Option Bool} {g : RVal → Option Bool} :
    ∀ {xs : List IVal} {ys : List RVal} {a b : Bool}, convAllI m xs = some ys →
      (∀ x y a b, convI m x = some y → f x = some a → g y = some b → a = b) →
      seqAny f xs = some a → seqAny g ys = some b → a = b
  | [], ys, a, b, h, _, h1, h2 => by
    simp only [convAllI, Option.some.injEq] at h
    subst h
    simp only [seqAny, Option.some.injEq] at h1 h2; rw [← h1, ← h2]
  | x :: xs, ys, a, b, h, hfg, h1, h2 => by
    simp only [convAllI, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    unfold seqAny at h1 h2
    cases hx : f x with
    | none => rw [hx] at h1; cases h1
    | some p =>
      cases hy : g z with
      | none => rw [hy] at h2; cases h2
      | some q =>
        have := hfg x z p q hz hx hy
        subst this
        rw [hx] at h1; rw [hy] at h2
        cases p with
        | true => cases h1; cases h2; rfl
        | false => exact seqAny_conv_same hzs hfg h1 h2

theorem seqAll_conv_same {m : Model} {f : IVal → Option Bool} {g : RVal → Option Bool} :
    ∀ {xs : List IVal} {ys : List RVal} {a b : Bool}, convAllI m xs = some ys →
      (∀ x y a b, convI m x = some y → f x = some a → g y = some b → a = b) →
      seqAll f xs = some a → seqAll g ys = some b → a = b
  | [], ys, a, b, h, _, h1, h2 => by
    simp only [convAllI, Option.some.injEq] at h
    subst h
    simp only [seqAll, Option.some.injEq] at h1 h2; rw [← h1, ← h2]
  | x :: xs, ys, a, b, h, hfg, h1, h2 => by
    simp only [convAllI, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, rfl⟩ := h
    unfold seqAll at h1 h2
    cases hx : f x with
    | none => rw [hx] at h1; cases h1
    | some p =>
      cases hy : g z with
      | none => rw [hy] at h2; cases h2
      | some q =>
        have := hfg x z p q hz hx hy
        subst this
        rw [hx] at h1; rw [hy] at h2
        cases p with
        | false => cases h1; cases h2; rfl
        | true => exact seqAll_conv_same hzs hfg h1 h2

theorem seqAny_map {α β : Type} (f : β → Option Bool) (c : α → β) :
    ∀ xs : List α, seqAny f (xs.map c) = seqAny (fun x => f (c x)) xs
  | [] => rfl
  | x :: xs => by simp only [List.map_cons, seqAny, seqAny_map f c xs]

theorem seqAll_map {α β : Type} (f : β → Option Bool) (c : α → β) :
    ∀ xs : List α, seqAll f (xs.map c) = seqAll (fun x => f (c x)) xs
  | [] => rfl
  | x :: xs => by simp only [List.map_cons, seqAll, seqAll_map f c xs]

/-- A name that numbers no instance has no values. -/
theorem unknown {m : Model} {o : String} (h : nameOf m (number m o) = none) :
    (∀ a, attrValue m o a = none) ∧ ∀ e, linked m o e = [] := by
  have hn : InstanceGate.instanceOf m o = none := by
    unfold InstanceGate.instanceOf
    rw [← Array.find?_toList]
    apply List.find?_eq_none.mpr
    intro i hi hp
    unfold nameOf number at h
    have hlt := List.findIdx_lt_length_of_exists (p := fun i : Qed.Instances.Instance => i.name == o)
      ⟨i, hi, hp⟩
    simp [List.getElem?_eq_getElem hlt] at h
  exact ⟨fun a => by unfold attrValue; rw [hn], fun e => by unfold linked; rw [hn]⟩

/-- What `is present` says of the object at an end. -/
theorem end_said {m : Model} {o : String} {e : Id} {p : Bool} {v : IVal}
    (h : (match InstanceGate.endValue m o e with
      | some .absent => some (InstanceGate.Val.bool !p)
      | some (.list _) => none
      | some _ => some (.bool p)
      | none => none) = some v) : v = .bool ((!(linked m o e).isEmpty) == p) := by
  unfold InstanceGate.endValue at h
  simp only at h
  split at h <;> rename_i heq
  · split at heq
    next =>
      split at heq
      next =>
        cases hk : linked m o e with
        | nil => simp only [Option.some.injEq] at h; subst h; cases p <;> rfl
        | cons _ _ => rw [hk] at heq; cases heq
      next => cases heq
    next => cases heq
  · cases h
  · split at heq
    next =>
      split at heq
      next =>
        cases hk : linked m o e with
        | nil => rw [hk] at heq; simp only [Option.some.injEq] at heq; subst heq; simp at *
        | cons _ _ => simp only [Option.some.injEq] at h; subst h; cases p <;> rfl
      next => cases heq
    next => cases heq
  · cases h

/-- Where an expression has a value on the instance and in its state, it is
the same. -/
def Same (m : Model) (n : String) (e : Expr) : Prop :=
  ∀ (env : InstanceGate.Env) (v : IVal) (w : RVal), InstanceGate.eval m n env e = some v →
    Ranges.eval (stateOfI m n env) e = some w → convI m v = some w

/-- The object an attribute or an association is read of. -/
def readOf : Expr → Option Expr
  | .Member y _ | .LinkedFrom y _ => some y
  | _ => none

/-- `Same` of an expression and of the object it is read of, which
`is present` reads by itself. -/
theorem instance_eval_both (m : Model) (n : String) :
    ∀ e, Same m n e ∧ ∀ y, readOf e = some y → Same m n y := by
  intro e
  -- What the lists of the instance and of the state hold.
  have lists : ∀ {env : InstanceGate.Env} {a : Id} {xs : List IVal} {ys : List RVal},
      attrValue m n a = some (.list xs) → (stateOfI m n env).list a = some ys →
      convAllI m xs = some ys := by
    intro env a xs ys h1 h2
    simp only [stateOfI, h1] at h2; exact h2
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | BoolLit _ | IntLit _ | StringLit _ | EnumLit _ =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, Option.some.injEq] at h
    simp only [Ranges.eval, Option.some.injEq] at hw
    subst h; subst hw; rfl
  | AttrRef a =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simpa only [Ranges.eval, stateOfI, h, Option.bind_some] using hw
  | ParamRef p =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simpa only [Ranges.eval, stateOfI, h, Option.bind_some] using hw
  | Member x a ih =>
    refine ⟨?_, fun y hy => by cases hy; exact ih.1⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at hw
    next k hk =>
      split at h
      next o ho =>
        have := ih env _ _ ho hk
        simp only [convI, Option.some.injEq, Ranges.Val.obj.injEq] at this
        subst this
        simp only [stateOfI] at hw
        split at hw
        next o' ho' => rw [nameOf_number ho', h] at hw; exact hw
        next => cases hw
      next ho => have := ih env _ _ ho hk; cases this
      next => cases h
    next => cases hw
  | Linked e =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, InstanceGate.endValue] at h
    simp only [Ranges.eval, stateOfI] at hw
    split at h
    next =>
      split at h
      next =>
        cases hl : linked m n e with
        | nil => rw [hl] at hw; cases hw
        | cons o os =>
          rw [hl] at h hw
          simp only [Option.some.injEq] at h
          subst h
          cases os with
          | nil => simpa [convI] using hw
          | cons _ _ => simp at hw
      next => cases h
    next => cases h
  | LinkedFrom x e ih =>
    refine ⟨?_, fun y hy => by cases hy; exact ih.1⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at hw
    next k hk =>
      split at h
      next o ho =>
        have := ih env _ _ ho hk
        simp only [convI, Option.some.injEq, Ranges.Val.obj.injEq] at this
        subst this
        simp only [InstanceGate.endValue] at h
        simp only [stateOfI] at hw
        split at h
        next =>
          split at h
          next =>
            cases hn : nameOf m (number m o) with
            | none => simp [hn] at hw
            | some o' =>
              rw [hn, nameOf_number hn] at hw
              simp only at hw
              cases hl : linked m o e with
              | nil => rw [hl] at hw; cases hw
              | cons p ps =>
                rw [hl] at h hw
                simp only [Option.some.injEq] at h
                subst h
                cases ps with
                | nil => simpa [convI] using hw
                | cons _ _ => simp at hw
          next => cases h
        next => cases h
      next ho => have := ih env _ _ ho hk; cases this
      next => cases h
    next => cases hw
  | LinkedCount e =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, Option.some.injEq] at h
    simp only [Ranges.eval, stateOfI, Option.some.injEq, List.length_map] at hw
    subst h; subst hw; rfl
  | Presence x p ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    -- What each says of an attribute or a parameter, from its value.
    have said : ∀ {o : Option IVal}, (match o with
        | some .absent => some (.bool !p)
        | some (.list _) => none
        | some _ => some (.bool p)
        | none => none) = some v → v = .bool ((o.bind (convI m)).isSome == p) := by
      intro o h
      split at h
      next => simp only [Option.some.injEq] at h; subst h; cases p <;> rfl
      next => cases h
      next u h1 h2 =>
        simp only [Option.some.injEq] at h
        subst h
        cases u <;> first | (cases p <;> rfl) | exact absurd rfl (h1) | exact absurd rfl (h2 _)
      next => cases h
    cases x with
    | AttrRef a =>
      simp only [Ranges.eval, stateOfI, Option.some.injEq] at hw
      simp only [InstanceGate.eval] at h
      rw [said h, ← hw]; rfl
    | ParamRef q =>
      simp only [Ranges.eval, stateOfI, Option.some.injEq] at hw
      simp only [InstanceGate.eval] at h
      rw [said h, ← hw]; rfl
    | Member y a =>
      have hy : Same m n y := ih.2 y rfl
      simp only [Ranges.eval] at hw
      split at hw
      next k hk =>
        simp only [Option.some.injEq] at hw
        cases ho : InstanceGate.eval m n env y with
        | none => simp [InstanceGate.eval, ho] at h
        | some u =>
          have hu := hy env _ _ ho hk
          cases u <;> simp only [convI, Option.some.injEq, reduceCtorEq, Ranges.Val.obj.injEq] at hu
          rename_i o
          subst hu
          simp only [InstanceGate.eval, ho] at h
          rw [said h, ← hw]
          simp only [stateOfI, convI, Option.some.injEq, Ranges.Val.bool.injEq]
          cases hn : nameOf m (number m o) with
          | some o' => rw [nameOf_number hn]
          | none => rw [(unknown hn).1]; rfl
      next => cases hw
    | Linked e =>
      simp only [Ranges.eval, Option.some.injEq] at hw
      simp only [InstanceGate.eval] at h
      have hl : (stateOfI m n env).link e = (linked m n e).map (number m) := rfl
      rw [end_said h, ← hw, hl]
      simp [convI]
    | LinkedFrom y e =>
      have hy : Same m n y := ih.2 y rfl
      simp only [Ranges.eval] at hw
      split at hw
      next k hk =>
        simp only [Option.some.injEq] at hw
        cases ho : InstanceGate.eval m n env y with
        | none => simp [InstanceGate.eval, ho] at h
        | some u =>
          have hu := hy env _ _ ho hk
          cases u <;> simp only [convI, Option.some.injEq, reduceCtorEq, Ranges.Val.obj.injEq] at hu
          rename_i o
          subst hu
          simp only [InstanceGate.eval, ho] at h
          rw [end_said h, ← hw]
          simp only [stateOfI, convI, Option.some.injEq, Ranges.Val.bool.injEq]
          cases hn : nameOf m (number m o) with
          | some o' => rw [nameOf_number hn]; simp
          | none => rw [(unknown hn).2]; rfl
      next => cases hw
    | _ => simp [Ranges.eval] at hw
  | Unary op x ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    cases op with
    | Not =>
      simp only [InstanceGate.eval] at h
      simp only [Ranges.eval] at hw
      split at h
      next b hb =>
        split at hw
        next c hc =>
          have := ih env _ _ hb hc
          simp only [convI, Option.some.injEq, Ranges.Val.bool.injEq] at this
          subst this
          simp only [Option.some.injEq] at h hw
          subst h; subst hw; rfl
        next => cases hw
      next => cases h
    | Neg =>
      simp only [InstanceGate.eval] at h
      simp only [Ranges.eval] at hw
      split at h
      next b hb =>
        split at hw
        next c hc =>
          have := ih env _ _ hb hc
          simp only [convI, Option.some.injEq, Ranges.Val.int.injEq] at this
          subst this
          simp only [Option.some.injEq] at h hw
          subst h; subst hw; rfl
        next c hc => have := ih env _ _ hb hc; simp [convI] at this
        next => cases hw
      next => cases h
  | Binary op l r ihl ihr =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ihl := ihl.1
    replace ihr := ihr.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    unfold InstanceGate.bin at h
    rcases Ranges.binop_some hw with ⟨rfl, hl, rfl⟩ | ⟨rfl, hl, rfl⟩ | ⟨x, y, hx, hy, hv⟩
    · split at h
      next => cases h; rfl
      next => contradiction
      next h1 _ =>
        split at h
        next a b ha hb =>
          have := ihl env _ _ ha hl
          cases a <;> simp only [convI, Option.some.injEq, reduceCtorEq, Ranges.Val.bool.injEq] at this
          subst this
          exact absurd ha (h1 rfl)
        next => cases h
    · split at h
      next => contradiction
      next => cases h; rfl
      next _ h2 =>
        split at h
        next a b ha hb =>
          have := ihl env _ _ ha hl
          cases a <;> simp only [convI, Option.some.injEq, reduceCtorEq, Ranges.Val.bool.injEq] at this
          subst this
          exact absurd ha (h2 rfl)
        next => cases h
    · split at h
      next ha =>
        have := ihl env _ _ ha hx
        simp only [convI, Option.some.injEq] at this
        subst this
        rw [hx] at hw
        cases h; simpa [Ranges.binop, convI] using hw
      next ha =>
        have := ihl env _ _ ha hx
        simp only [convI, Option.some.injEq] at this
        subst this
        rw [hx] at hw
        cases h; simpa [Ranges.binop, convI] using hw
      next =>
        split at h
        next a b ha hb => exact op2_same (ihl env _ _ ha hx) (ihr env _ _ hb hy) h hv
        next => cases h
  | Count a =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, Option.map_eq_some_iff] at h
    obtain ⟨xs, hxs, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff] at hw
    obtain ⟨ys, hys, rfl⟩ := hw
    rw [convAllI_length (lists (asListI hxs) hys)]; rfl
  | Sum a =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at h
    obtain ⟨ns, ⟨xs, hxs, hns⟩, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at hw
    obtain ⟨ys, hys, s, hs, rfl⟩ := hw
    have := intsI_conv hns (lists (asListI hxs) hys)
    subst this
    rw [sumVals_ints] at hs; cases hs; rfl
  | Extreme a x k =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at h
    obtain ⟨ns, ⟨xs, hxs, hns⟩, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at hw
    obtain ⟨ys, hys, s, hs, rfl⟩ := hw
    have := intsI_conv hns (lists (asListI hxs) hys)
    subst this
    cases ns with
    | nil => simp only [List.map_nil, Ranges.extremeVals, Option.some.injEq] at hs; subst hs; rfl
    | cons n ns =>
      simp only [List.map_cons, Ranges.extremeVals] at hs
      rw [extFrom_ints] at hs; cases hs; rfl
  | EndOf a x =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    simp only [InstanceGate.eval, Option.bind_eq_some_iff] at h
    obtain ⟨xs, hxs, hv⟩ := h
    simp only [Ranges.eval, Option.bind_eq_some_iff] at hw
    obtain ⟨ys, hys, hw⟩ := hw
    have hm := convAllI_map (lists (asListI hxs) hys)
    cases x with
    | First =>
      have h1 : xs.head? = some v := hv
      have h2 : ys.head? = some w := hw
      have := congrArg List.head? hm
      simpa [h1, h2] using this
    | Last =>
      have h1 : xs.getLast? = some v := hv
      have h2 : ys.getLast? = some w := hw
      have := congrArg List.getLast? hm
      simpa [h1, h2] using this
  | Length t ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at h
    next s hs =>
      split at hw
      next u hu =>
        have := ih env _ _ hs hu
        simp only [convI, Option.some.injEq, Ranges.Val.text.injEq] at this
        subst this
        simp only [Option.some.injEq] at h hw
        subst h; subst hw; rfl
      next => cases hw
    next => cases h
  | Lowercase t ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at h
    next s hs =>
      split at hw
      next u hu =>
        have := ih env _ _ hs hu
        simp only [convI, Option.some.injEq, Ranges.Val.text.injEq] at this
        subst this
        simp only [Option.some.injEq] at h hw
        subst h; subst hw; rfl
      next => cases hw
    next => cases h
  | Convert e u f ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at h
    next s hs =>
      split at hw
      next u hu =>
        have := ih env _ _ hs hu
        simp only [convI, Option.some.injEq, Ranges.Val.int.injEq] at this
        subst this
        simp only [Option.some.injEq] at h hw
        subst h; subst hw; rfl
      next => cases hw
    next => cases h
  | Contains t p iht ihp | Concat t p iht ihp =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace iht := iht.1
    replace ihp := ihp.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at h
    next s q hs hq =>
      split at hw
      next s' q' hs' hq' =>
        have h1 := iht env _ _ hs hs'
        have h2 := ihp env _ _ hq hq'
        simp only [convI, Option.some.injEq, Ranges.Val.text.injEq] at h1 h2
        subst h1; subst h2
        simp only [Option.some.injEq] at h hw
        subst h; subst hw; rfl
      next => cases hw
    next => cases h
  | Choice c a b ihc iha ihb =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ihc := ihc.1
    replace iha := iha.1
    replace ihb := ihb.1
    intro env v w h hw
    simp only [InstanceGate.eval] at h
    simp only [Ranges.eval] at hw
    split at h
    next hc =>
      split at hw
      next => exact iha env _ _ h hw
      next hc' => have := ihc env _ _ hc hc'; simp [convI] at this
      next => cases hw
    next hc =>
      split at hw
      next hc' => have := ihc env _ _ hc hc'; simp [convI] at this
      next => exact ihb env _ _ h hw
      next => cases hw
    next => cases h
  | Exists x a b ih | ForAll x a b ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at h
    obtain ⟨xs, hxs, c, hc, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at hw
    obtain ⟨ys, hys, d, hd, rfl⟩ := hw
    have hl := lists (asListI hxs) hys
    have he : ∀ x' y' a' b', convI m x' = some y' →
        InstanceGate.asBool (InstanceGate.eval m n ((x, x') :: env) b) = some a' →
        Ranges.asBool (Ranges.eval ((stateOfI m n env).bind x y') b) = some b' → a' = b' := by
      intro x' y' a' b' hx h1 h2
      have := ih _ _ _ (asBoolI h1) (by rw [stateOfI_bind m n env x hx]; exact Ranges.asBool_some h2)
      simpa [convI] using this
    first
      | rw [show c = d from seqAny_conv_same hl he hc hd]; rfl
      | rw [show c = d from seqAll_conv_same hl he hc hd]; rfl
  | Accumulate x a b ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at h
    obtain ⟨xs, hxs, ns, ⟨vs, hvs, hns⟩, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at hw
    obtain ⟨ys, hys, ws, hws, s, hs, rfl⟩ := hw
    have hv := each_same (lists (asListI hxs) hys) (fun x' y' v w hx h1 h2 =>
      ih _ _ _ h1 (by rw [stateOfI_bind m n env x hx]; exact h2)) hvs hws
    have := intsI_conv hns hv
    subst this
    rw [sumVals_ints] at hs; cases hs; rfl
  | LinkedEach all x e b ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval, InstanceGate.quantify, Option.map_eq_some_iff] at h
    obtain ⟨c, hc, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff] at hw
    obtain ⟨d, hd, rfl⟩ := hw
    have he : ∀ o a' b', InstanceGate.asBool (InstanceGate.eval m n ((x, .obj o) :: env) b) = some a' →
        Ranges.asBool (Ranges.eval ((stateOfI m n env).bind x (.obj (number m o))) b) = some b' →
        a' = b' := by
      intro o a' b' h1 h2
      have := ih _ _ _ (asBoolI h1)
        (by rw [stateOfI_bind m n env x (x := .obj o) rfl]; exact Ranges.asBool_some h2)
      simpa [convI] using this
    have hl : (stateOfI m n env).link e = (linked m n e).map (number m) := rfl
    rw [hl] at hd
    cases all with
    | true =>
      simp only [↓reduceIte] at hc hd
      rw [seqAll_map] at hc
      rw [show c = d from seqAll_same (c := number m) (g := fun o =>
        Ranges.asBool (Ranges.eval ((stateOfI m n env).bind x (.obj o)) b)) he hc hd]; rfl
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte] at hc hd
      rw [seqAny_map] at hc
      rw [show c = d from seqAny_same (c := number m) (g := fun o =>
        Ranges.asBool (Ranges.eval ((stateOfI m n env).bind x (.obj o)) b)) he hc hd]; rfl
  | LinkedSum x e b ih =>
    refine ⟨?_, fun y hy => by cases hy⟩
    replace ih := ih.1
    intro env v w h hw
    simp only [InstanceGate.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at h
    obtain ⟨ns, ⟨vs, hvs, hns⟩, rfl⟩ := h
    simp only [Ranges.eval, Option.map_eq_some_iff, Option.bind_eq_some_iff] at hw
    obtain ⟨ws, hws, s, hs, rfl⟩ := hw
    have hv := each_same (convAllI_objs m (linked m n e)) (fun x' y' v w hx h1 h2 =>
      ih _ _ _ h1 (by rw [stateOfI_bind m n env x hx]; exact h2)) hvs hws
    have := intsI_conv hns hv
    subst this
    rw [sumVals_ints] at hs; cases hs; rfl
  | _ =>
    refine ⟨?_, fun y hy => by cases hy⟩
    intro env v w h hw
    first | (simp [Ranges.eval] at hw; done) | (simp [InstanceGate.eval] at h; done)

/-- **Two meanings, one value**: where an expression has a value on an
instance and in the state the instance is in, it is the same. -/
theorem instance_eval (m : Model) (n : String) (e : Expr) (env : InstanceGate.Env) (v : IVal)
    (w : RVal) (h : InstanceGate.eval m n env e = some v)
    (hw : Ranges.eval (stateOfI m n env) e = some w) : convI m v = some w :=
  (instance_eval_both m n e).1 env v w h hw

end Instances

end Qed.Agreement
