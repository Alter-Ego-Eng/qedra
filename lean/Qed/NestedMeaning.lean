/-
What a machine with states inside others means (`event`, roadmap step 42a),
and the proof that its flat machine (`Qed.Nested.flat`) does the same on every
event (`flat_fires`).

The meaning follows OMG's *Precise Semantics of UML State Machines* for
machines with one region. An object is in one state that holds no others, and
in every state around it. On an event:

1. the transitions of the innermost state come first, then those of the
   states around it, from the inside out (`choose`): the first state with a
   transition on the event whose condition holds has its first such
   transition taken;
2. the states it leaves are left from the inside out, then the transition does
   what it says, then the states it enters are entered from the outside in,
   down to a state that holds no others (`acts`). Each action reads the object
   as the ones before it left it, and sets all its values at once (`act`);
3. when the state reached is finished, a transition `when finished` whose
   condition holds follows in the same event, and so on (`finishing`);
4. the rules, and what the transitions say of the values `afterwards`, are
   checked once, on the object the whole event leaves. If one does not hold, or
   a call refused, the event changes nothing.

The meaning is a partial function: `none` where a value read has none, or a
list has no room. An accepted model has no such event (the gate proves of the
flat machine that its values are defined and its lists have room).
-/
import Qed.Nested
import Qed.Refinement

namespace Qed.Nested
open Qed Qed.IR Qed.Expressions Qed.Refinement

/-! ## The meaning -/

/-- The truth value of a condition, `true` when there is none. -/
def truth (o : Obj) (env : Env) : Option Expr → Option Bool
  | none => some true
  | some g => asBool (evalE o none env g)

/-- The first transition of those `here` whose condition holds; `none` when a
condition read on the way has no value. -/
def pick (o : Obj) (env : Env) (here : Transition → Bool) :
    List Transition → Option (Option Transition)
  | [] => some none
  | t :: ts =>
    if here t then match truth o env t.guard with
      | none => none
      | some true => some (some t)
      | some false => pick o env here ts
    else pick o env here ts

/-- The transition an event takes: of the innermost state that has one. -/
def choose (o : Obj) (env : Env) (ts : List Transition) : List State → Option (Option Transition)
  | [] => some none
  | s :: ss => match pick o env (·.source == s.id) ts with
    | none => none
    | some (some t) => some (some t)
    | some none => choose o env ts ss

/-- What a call refused so far, and the object as it is. -/
abbrev Now := Option Outcome × Obj

/-- One action on the object: assignments, changes of lists and calls, all
read before any is done. -/
def act (w : World) (env : Env) (a : Act) (o : Obj) : Option Now :=
  match applyWrites o (a.effect.map fun x => (x.target, evalE o none env x.value)) with
  | none => none
  | some n =>
    match applyUpdates w n (a.updates.map fun u => (u.target, u.value.map (evalE o none env))) with
    | none => none
    | some n => some (applyCalls w n (a.calls.map fun c =>
        (c.target, c.operation, c.args.toList.mapM (evalE o none env), c.refuse)))

/-- Actions one after the other. -/
def actAll (w : World) (env : Env) : List Act → Now → Option Now
  | [], s => some s
  | a :: as, s => match act w env a s.2 with
    | none => none
    | some s' => actAll w env as (s.1.or s'.1, s'.2)

/-- The transitions `when finished` that follow, so many at most: the object
then, the state it is in, and what is said of it afterwards. -/
def finishing (sm : StateMachine) (w : World) (env : Env) :
    Nat → Now → Id → List Expr → Option (Now × Id × List Expr)
  | 0, s, at_, posts => some (s, at_, posts)
  | n + 1, s, at_, posts => match pick s.2 env (fun _ => true) (follow sm at_) with
    | none => none
    | some none => some (s, at_, posts)
    | some (some t) => match actAll w env (acts sm at_ t) s with
      | none => none
      | some s' => finishing sm w env n s' (goal sm at_ t) (posts ++ t.afterwards.toList)

/-- The end of an event: the object as it is then, if nothing was refused and
the rules and postconditions hold; otherwise as it was before. -/
def conclude (w : World) (o : Obj) (env : Env) (e : Now × Id × List Expr) : Outcome × Obj :=
  match e.1.1 with
  | some r => (r, o)
  | none =>
    let n := { e.1.2 with state := e.2.1 }
    if w.rules n && e.2.2.all fun p => isTrue (evalE n (some o) env p) then (.ok, n)
    else (.ruleBroken, o)

/-- What an event does to an object, its arguments within their ranges. -/
def event (sm : StateMachine) (w : World) (name : String) (o : Obj) (env : Env) :
    Option (Outcome × Obj) :=
  let around := path sm o.state
  match choose o env (on sm name) around with
  | none => none
  | some none =>
    some (if (on sm name).any fun t => around.any (·.id == t.source) then .refused else .notAllowed, o)
  | some (some t) => match actAll w env (acts sm o.state t) (none, o) with
    | none => none
    | some s => (finishing sm w env sm.states.size s (goal sm o.state t) t.afterwards.toList).map
      (conclude w o env)

/-! ## Reading an expression after some values were set -/

theorem bare_eval {n o : Obj} {z : List Id} (h : ∀ a, a ∉ z → n.get a = o.get a) :
    ∀ (e : Expr) (env : Env), bare z e = true → evalE n none env e = evalE o none env e := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | AttrRef a => intro env hb; simp only [bare, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not] at hb; simp only [evalE, h a hb]
  | Count l | Sum l | Extreme l _ _ | EndOf l _ =>
    intro env hb
    simp only [bare, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not] at hb
    simp only [evalE, h l hb]
  | Unary op e ih | Length e ih | Convert e _ _ ih | Formula e ih =>
    intro env hb; simp only [bare] at hb; simp only [evalE, ih env hb]
  | Binary op l r ihl ihr =>
    intro env hb
    simp only [bare, Bool.and_eq_true] at hb
    cases op <;> simp only [evalE, ihl env hb.1, ihr env hb.2]
  | Contains l r ihl ihr =>
    intro env hb
    simp only [bare, Bool.and_eq_true] at hb
    simp only [evalE, ihl env hb.1, ihr env hb.2]
  | Choice c a b ihc iha ihb =>
    intro env hb
    simp only [bare, Bool.and_eq_true] at hb
    simp only [evalE, ihc env hb.1.1, iha env hb.1.2, ihb env hb.2]
  | Repeat v s st u k ihs ihst ihu =>
    intro env hb
    simp only [bare, Bool.and_eq_true] at hb
    simp only [evalE, ihs env hb.1.1, fun y => ihst ((v, y) :: env) hb.1.2, fun y => ihu ((v, y) :: env) hb.2]
  | Exists v l b ih | ForAll v l b ih | Accumulate v l b ih =>
    intro env hb
    simp only [bare, Bool.and_eq_true, Bool.not_eq_true', List.contains_eq_mem,
      decide_eq_false_iff_not] at hb
    simp only [evalE, h l hb.1, fun y => ih ((v, y) :: env) hb.2]
  | _ => intro env _; rfl

/-- **Substitution**: an expression reads after some values were set what
`put` reads before. -/
theorem put_eval {n o : Obj} {env : Env} {vs : Values} {z x : List Id}
    (hz : ∀ a, a ∉ z → n.get a = o.get a) (hx : ∀ a, a ∈ z → a ∉ x → ∃ e, valueOf vs a = some e)
    (hv : ∀ a e, valueOf vs a = some e → evalE o none env e = n.get a) :
    ∀ (e : Expr), known z x e = true → evalE n none env e = evalE o none env (put vs e) := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | AttrRef a =>
    intro hk
    simp only [known, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not] at hk
    simp only [put, evalE]
    cases hs : valueOf vs a with
    | some e => simp only [Option.getD_some, hv a e hs]
    | none =>
      simp only [Option.getD_none, evalE]
      by_cases ha : a ∈ z
      · obtain ⟨e, he⟩ := hx a ha hk; rw [he] at hs; cases hs
      · exact hz a ha
  | Count l | Sum l | Extreme l _ _ | EndOf l _ =>
    intro hk; exact bare_eval hz _ env (by simpa only [known] using hk)
  | Unary op e ih | Length e ih | Convert e _ _ ih | Formula e ih =>
    intro hk; simp only [known] at hk; simp only [put, evalE, ih hk]
  | Binary op l r ihl ihr =>
    intro hk
    simp only [known, Bool.and_eq_true] at hk
    cases op <;> simp only [put, evalE, ihl hk.1, ihr hk.2]
  | Contains l r ihl ihr =>
    intro hk
    simp only [known, Bool.and_eq_true] at hk
    simp only [put, evalE, ihl hk.1, ihr hk.2]
  | Choice c a b ihc iha ihb =>
    intro hk
    simp only [known, Bool.and_eq_true] at hk
    simp only [put, evalE, ihc hk.1.1, iha hk.1.2, ihb hk.2]
  | Repeat v s st u k ihs _ _ =>
    intro hk
    simp only [known, Bool.and_eq_true] at hk
    simp only [put, evalE, ihs hk.1.1, fun y => bare_eval hz st ((v, y) :: env) hk.1.2,
      fun y => bare_eval hz u ((v, y) :: env) hk.2]
  | Exists v l b _ | ForAll v l b _ | Accumulate v l b _ =>
    intro hk; exact bare_eval hz _ env (by simpa only [known] using hk)
  | _ => intro _; rfl

/-! ## Writes, changes of lists and calls -/

theorem valueOf_setValue (a : Id) (e : Expr) : ∀ (vs : Values) (b : Id),
    valueOf (setValue a e vs) b = if b = a then some e else valueOf vs b
  | [], b => by
    by_cases h : b = a
    · subst h; simp [setValue, valueOf]
    · simp [setValue, valueOf, h, Ne.symm h]
  | (c, x) :: vs, b => by
    have ih := valueOf_setValue a e vs b
    unfold setValue
    by_cases hc : c = a
    · subst hc
      by_cases h : b = c
      · subst h; simp [valueOf]
      · simp [valueOf, h, Ne.symm h]
    · have hc' : (c == a) = false := by simpa using hc
      simp only [hc', Bool.false_eq_true, ↓reduceIte]
      by_cases h : c = b
      · subst h; simp [valueOf, hc]
      · have h' : (c == b) = false := by simpa using h
        simp only [valueOf, List.find?_cons, h'] at ih ⊢
        exact ih

theorem keys_setValue (a : Id) (e : Expr) : ∀ (vs : Values),
    (setValue a e vs).map (·.1) = if a ∈ vs.map (·.1) then vs.map (·.1) else vs.map (·.1) ++ [a]
  | [] => by simp [setValue]
  | (c, x) :: vs => by
    have ih := keys_setValue a e vs
    unfold setValue
    by_cases hc : c = a
    · subst hc; simp
    · have hc' : (c == a) = false := by simpa using hc
      simp only [hc', Bool.false_eq_true, ↓reduceIte, List.map_cons, ih, List.mem_cons,
        Ne.symm hc, false_or]
      split <;> simp

theorem nodup_setValue {a : Id} {e : Expr} {vs : Values} (h : (vs.map (·.1)).Nodup) :
    ((setValue a e vs).map (·.1)).Nodup := by
  rw [keys_setValue]
  split
  · exact h
  · next hn => exact List.nodup_append.mpr ⟨h, by simp, by
      intro x hx y hy; rw [List.mem_singleton.mp hy]; intro he; exact hn (he ▸ hx)⟩

/-- The values set by several assignments, each read before them all. -/
def setAll (f : Expr → Expr) (xs : List Assignment) (vs : Values) : Values :=
  xs.foldl (fun vs x => setValue x.target (f x.value) vs) vs

theorem mem_setAll (f : Expr → Expr) : ∀ (xs : List Assignment) (vs : Values) (b : Id),
    b ∈ (setAll f xs vs).map (·.1) ↔ b ∈ vs.map (·.1) ∨ b ∈ xs.map (·.target)
  | [], vs, b => by simp [setAll]
  | x :: xs, vs, b => by
    have ih := mem_setAll f xs (setValue x.target (f x.value) vs) b
    simp only [setAll, List.foldl_cons] at ih ⊢
    rw [ih, keys_setValue]
    split
    · next hx =>
      simp only [List.map_cons, List.mem_cons]
      constructor
      · rintro (h | h); exact .inl h; exact .inr (.inr h)
      · rintro (h | h | h); exact .inl h; exact .inl (h ▸ hx); exact .inr h
    · simp only [List.mem_append, List.map_cons, List.mem_cons, List.not_mem_nil, or_false, or_assoc]

theorem nodup_setAll (f : Expr → Expr) : ∀ (xs : List Assignment) (vs : Values),
    (vs.map (·.1)).Nodup → ((setAll f xs vs).map (·.1)).Nodup
  | [], _, h => h
  | _ :: xs, _, h => nodup_setAll f xs _ (nodup_setValue h)

theorem valueOf_setAll_other (f : Expr → Expr) : ∀ (xs : List Assignment) (vs : Values) (b : Id),
    b ∉ xs.map (·.target) → valueOf (setAll f xs vs) b = valueOf vs b
  | [], _, _, _ => rfl
  | x :: xs, vs, b, h => by
    simp only [List.map_cons, List.mem_cons, not_or] at h
    have ih := valueOf_setAll_other f xs (setValue x.target (f x.value) vs) b h.2
    simp only [setAll, List.foldl_cons] at ih ⊢
    rw [ih, valueOf_setValue, ite_eq_right h.1]

theorem valueOf_setAll_mem (f : Expr → Expr) : ∀ (xs : List Assignment) (vs : Values) (x : Assignment),
    (xs.map (·.target)).Nodup → x ∈ xs → valueOf (setAll f xs vs) x.target = some (f x.value)
  | y :: ys, vs, x, hn, hx => by
    simp only [List.map_cons, List.nodup_cons] at hn
    rcases List.mem_cons.mp hx with rfl | hx
    · have := valueOf_setAll_other f ys (setValue x.target (f x.value) vs) x.target hn.1
      simp only [setAll, List.foldl_cons] at this ⊢
      rw [this, valueOf_setValue, ite_eq_left rfl]
    · exact valueOf_setAll_mem f ys _ x hn.2 hx

theorem valueOf_mem {vs : Values} {a : Id} (h : a ∈ vs.map (·.1)) : ∃ e, valueOf vs a = some e := by
  obtain ⟨p, hp, rfl⟩ := List.mem_map.mp h
  cases hf : vs.find? (·.1 == p.1) with
  | some q => exact ⟨q.2, by simp [valueOf, hf]⟩
  | none => have := List.find?_eq_none.mp hf p hp; simp at this

theorem valueOf_key {vs : Values} {a : Id} {e : Expr} (h : valueOf vs a = some e) :
    (a, e) ∈ vs := by
  simp only [valueOf, Option.map_eq_some_iff] at h
  obtain ⟨p, hp, rfl⟩ := h
  have := List.mem_of_find?_eq_some hp
  have ha : p.1 = a := by simpa using List.find?_some hp
  rwa [← ha]

theorem mem_valueOf {vs : Values} (hn : (vs.map (·.1)).Nodup) {a : Id} {e : Expr}
    (h : (a, e) ∈ vs) : valueOf vs a = some e := by
  induction vs with
  | nil => cases h
  | cons p vs ih =>
    simp only [List.map_cons, List.nodup_cons] at hn
    rcases List.mem_cons.mp h with rfl | h
    · simp [valueOf]
    · have hne : (p.1 == a) = false := by
        rw [beq_eq_false_iff_ne]; intro he
        exact hn.1 (he ▸ List.mem_map.mpr ⟨(a, e), h, rfl⟩)
      have := ih hn.2 h
      simp only [valueOf, List.find?_cons, hne] at this ⊢
      exact this

/-- What writes do: nothing where they do not write, and each its value. -/
theorem writes_get : ∀ (ws : List (Id × Option Val)) (o n : Obj), applyWrites o ws = some n →
    n.state = o.state ∧ (∀ a, a ∉ ws.map (·.1) → n.get a = o.get a)
      ∧ ((ws.map (·.1)).Nodup → ∀ p ∈ ws, p.2.isSome = true ∧ n.get p.1 = p.2)
  | [], o, n, h => by
    simp only [applyWrites, Option.some.injEq] at h
    subst h; exact ⟨rfl, fun _ _ => rfl, fun _ p hp => by cases hp⟩
  | (a, some v) :: ws, o, n, h => by
    simp only [applyWrites] at h
    obtain ⟨h1, h2, h3⟩ := writes_get ws _ n h
    refine ⟨h1, fun b hb => ?_, fun hn p hp => ?_⟩
    · simp only [List.map_cons, List.mem_cons, not_or] at hb
      rw [h2 b hb.2]
      simp [Refinement.set, hb.1]
    · simp only [List.map_cons, List.nodup_cons] at hn
      rcases List.mem_cons.mp hp with rfl | hp
      · exact ⟨rfl, by rw [h2 a hn.1]; simp [Refinement.set]⟩
      · exact h3 hn.2 p hp
  | (_, none) :: _, _, _, h => by simp [applyWrites] at h

theorem writes_some : ∀ (ws : List (Id × Option Val)) (o : Obj), (∀ p ∈ ws, p.2.isSome = true) →
    ∃ n, applyWrites o ws = some n
  | [], o, _ => ⟨o, rfl⟩
  | (a, some v) :: ws, o, h => writes_some ws _ fun p hp => h p (List.mem_cons_of_mem _ hp)
  | (_, none) :: _, _, h => by have := h _ (List.mem_cons_self ..); cases this

/-- Whether a list has room is said of that list alone. -/
def RoomOfList (w : World) : Prop := ∀ l (o n : Obj), o.get l = n.get l → w.room l o = w.room l n

theorem updates_agree {w : World} (hw : RoomOfList w) {S : Id → Prop} :
    ∀ (us : List (Id × Option (Option Val))) (o o' m : Obj), (∀ p ∈ us, S p.1) →
      (∀ a, S a → o'.get a = o.get a) → applyUpdates w o us = some m →
      ∃ m', applyUpdates w o' us = some m' ∧ ∀ a, S a → m'.get a = m.get a
  | [], o, o', m, _, ho, h => by
    simp only [applyUpdates, Option.some.injEq] at h
    subst h; exact ⟨o', rfl, ho⟩
  | (l, u) :: us, o, o', m, hs, ho, h => by
    have hl := hs _ (List.mem_cons_self ..)
    have next : ∀ v, applyUpdates w (Refinement.set o l v) us = some m →
        ∃ m', applyUpdates w (Refinement.set o' l v) us = some m' ∧ ∀ a, S a → m'.get a = m.get a :=
      fun v h => updates_agree hw us _ _ m (fun p hp => hs p (List.mem_cons_of_mem _ hp))
        (fun a ha => by simp only [Refinement.set]; split; rfl; exact ho a ha) h
    match u with
    | none => simp only [applyUpdates] at h ⊢; exact next _ h
    | some none => simp [applyUpdates] at h
    | some (some v) =>
      simp only [applyUpdates] at h ⊢
      rw [ho l hl]
      split at h
      · next xs hx =>
        split at h
        · next hr => rw [hw l o' o (ho l hl), ite_eq_left hr]; exact next _ h
        · cases h
      · cases h

theorem updates_get {w : World} : ∀ (us : List (Id × Option (Option Val))) (o m : Obj),
    applyUpdates w o us = some m →
    m.state = o.state ∧ ∀ a, a ∉ us.map (·.1) → m.get a = o.get a
  | [], o, m, h => by
    simp only [applyUpdates, Option.some.injEq] at h
    subst h; exact ⟨rfl, fun _ _ => rfl⟩
  | (l, u) :: us, o, m, h => by
    have next : ∀ v, applyUpdates w (Refinement.set o l v) us = some m →
        m.state = o.state ∧ ∀ a, a ∉ ((l, u) :: us).map (·.1) → m.get a = o.get a := by
      intro v h
      obtain ⟨h1, h2⟩ := updates_get us _ m h
      refine ⟨h1, fun a ha => ?_⟩
      simp only [List.map_cons, List.mem_cons, not_or] at ha
      rw [h2 a ha.2]; simp [Refinement.set, ha.1]
    match u with
    | none => simp only [applyUpdates] at h; exact next _ h
    | some none => simp [applyUpdates] at h
    | some (some v) =>
      simp only [applyUpdates] at h
      split at h
      · split at h
        · exact next _ h
        · cases h
      · cases h

theorem updates_append {w : World} : ∀ (us vs : List (Id × Option (Option Val))) (o : Obj),
    applyUpdates w o (us ++ vs) = (applyUpdates w o us).bind fun m => applyUpdates w m vs
  | [], vs, o => rfl
  | (l, u) :: us, vs, o => by
    match u with
    | none => simp only [List.cons_append, applyUpdates]; exact updates_append us vs _
    | some none => simp [applyUpdates]
    | some (some v) =>
      simp only [List.cons_append, applyUpdates]
      split
      · split
        · exact updates_append us vs _
        · rfl
      · rfl

/-- Calls give and refuse the same whatever the object; they change only
their targets. -/
theorem calls_agree {w : World} {S : Id → Prop} :
    ∀ (cs : List (Id × Id × Option (List Val) × Bool)) (o o' : Obj),
      (∀ a, S a → o'.get a = o.get a) →
      (applyCalls w o' cs).1 = (applyCalls w o cs).1
        ∧ ∀ a, S a → (applyCalls w o' cs).2.get a = (applyCalls w o cs).2.get a
  | [], _, _, h => ⟨rfl, h⟩
  | (t, op, args, r) :: cs, o, o', h => by
    obtain ⟨h1, h2⟩ := calls_agree cs o o' h
    match args with
    | none => simp only [applyCalls]; exact ⟨trivial, h2⟩
    | some args =>
      simp only [applyCalls]
      cases w.call op args with
      | none => exact ⟨rfl, h2⟩
      | some v => cases v with
        | none => exact ⟨by rw [h1], h2⟩
        | some v => exact ⟨h1, fun a ha => by simp only [Refinement.set]; split; rfl; exact h2 a ha⟩

theorem calls_get {w : World} : ∀ (cs : List (Id × Id × Option (List Val) × Bool)) (o : Obj),
    (applyCalls w o cs).2.state = o.state
      ∧ ∀ a, a ∉ cs.map (·.1) → (applyCalls w o cs).2.get a = o.get a
  | [], _ => ⟨rfl, fun _ _ => rfl⟩
  | (t, op, args, r) :: cs, o => by
    obtain ⟨h1, h2⟩ := calls_get cs o
    have rest : ∀ a, a ∉ ((t, op, args, r) :: cs).map (·.1) → a ≠ t ∧ a ∉ cs.map (·.1) := by
      intro a ha; simpa only [List.map_cons, List.mem_cons, not_or] using ha
    match args with
    | none => simp only [applyCalls]; exact ⟨h1, fun a ha => h2 a (rest a ha).2⟩
    | some args =>
      simp only [applyCalls]
      cases w.call op args with
      | none => exact ⟨h1, fun a ha => h2 a (rest a ha).2⟩
      | some v => cases v with
        | none => exact ⟨h1, fun a ha => h2 a (rest a ha).2⟩
        | some v => exact ⟨h1, fun a ha => by
            simp only [Refinement.set]
            rw [ite_eq_right (by simpa using (rest a ha).1)]; exact h2 a (rest a ha).2⟩

/-! ## What has been done is one effect on the object before the event -/

def valuesOn (o : Obj) (env : Env) (vs : Values) : List (Id × Option Val) :=
  vs.map fun v => (v.1, evalE o none env v.2)

def updatesOn (o : Obj) (env : Env) (us : List ListUpdate) : List (Id × Option (Option Val)) :=
  us.map fun u => (u.target, u.value.map (evalE o none env))

def callsOn (o : Obj) (env : Env) (cs : List Call) : List (Id × Id × Option (List Val) × Bool) :=
  cs.map fun c => (c.target, c.operation, c.args.toList.mapM (evalE o none env), c.refuse)

theorem keys_updatesOn (o : Obj) (env : Env) (us : List ListUpdate) :
    (updatesOn o env us).map (·.1) = us.map (·.target) := by
  simp [updatesOn, Function.comp_def]

theorem keys_callsOn (o : Obj) (env : Env) (cs : List Call) :
    (callsOn o env cs).map (·.1) = cs.map (·.target) := by
  simp [callsOn, Function.comp_def]

/-- What `d` says has been done to `o` is what made it `s`. -/
structure Follows (w : World) (env : Env) (o : Obj) (d : Done) (s : Now) : Prop where
  state : s.2.state = o.state
  same : ∀ a, a ∉ d.changed → s.2.get a = o.get a
  value : ∀ a e, valueOf d.values a = some e →
    evalE o none env e = s.2.get a ∧ (s.2.get a).isSome = true
  lists : ∃ m, applyUpdates w o (updatesOn o env d.updates) = some m
    ∧ ∀ a ∈ d.updates.map (·.target), s.2.get a = m.get a
  refused : (applyCalls w o (callsOn o env d.calls)).1 = s.1
  results : ∀ a ∈ d.calls.map (·.target),
    s.2.get a = (applyCalls w o (callsOn o env d.calls)).2.get a
  keys : (d.values.map (·.1)).Nodup
  apart : (∀ a ∈ d.values.map (·.1), a ∉ d.unknown)
    ∧ ∀ a ∈ d.updates.map (·.target), a ∉ d.calls.map (·.target)

theorem follows_empty (w : World) (env : Env) (o : Obj) : Follows w env o .empty (none, o) where
  state := rfl
  same _ _ := rfl
  value := by intro a e h; cases h
  lists := ⟨o, rfl, fun _ h => by cases h⟩
  refused := rfl
  results := by intro a h; cases h
  keys := List.nodup_nil
  apart := ⟨fun _ h => by cases h, fun _ h => by cases h⟩

theorem mem_changed {d : Done} {a : Id} : a ∈ d.changed ↔
    a ∈ d.values.map (·.1) ∨ a ∈ d.updates.map (·.target) ∨ a ∈ d.calls.map (·.target) := by
  simp only [Done.changed, Done.unknown, List.mem_append]

theorem mem_unknown {d : Done} {a : Id} : a ∈ d.unknown ↔
    a ∈ d.updates.map (·.target) ∨ a ∈ d.calls.map (·.target) := by
  simp only [Done.unknown, List.mem_append]

/-- What is known is read before the event by `put`. -/
theorem Follows.read {w : World} {env : Env} {o : Obj} {d : Done} {s : Now}
    (h : Follows w env o d s) {e : Expr} (hk : known d.changed d.unknown e = true) :
    evalE s.2 none env e = evalE o none env (put d.values e) := by
  refine put_eval h.same ?_ (fun a e he => (h.value a e he).1) e hk
  intro a ha hn
  rcases mem_changed.mp ha with ha | ha
  · exact valueOf_mem ha
  · exact absurd (mem_unknown.mpr ha) hn

theorem mapM_congr_opt {α β γ : Type} {f : α → Option γ} {g : β → Option γ} {k : α → β} :
    ∀ (xs : List α), (∀ x ∈ xs, f x = g (k x)) → xs.mapM f = (xs.map k).mapM g
  | [], _ => rfl
  | x :: xs, h => by
    have ih := mapM_congr_opt xs fun y hy => h y (List.mem_cons_of_mem _ hy)
    simp only [List.map_cons, List.mapM_cons, h x (List.mem_cons_self ..), ih]

/-- **One action more**: an action the rule `SM.Sequence` admits is one more
part of the effect. -/
theorem Follows.andThen {w : World} (hw : RoomOfList w) {env : Env} {o : Obj} {d : Done} {s s' : Now}
    (h : Follows w env o d s) {a : Act}
    (ha : d.admits a = true)
    (hs : act w env a s.2 = some s') : Follows w env o (d.andThen a) (s.1.or s'.1, s'.2) := by
  -- What the rule says.
  simp only [Done.admits, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq, Bool.not_eq_true',
    List.contains_eq_mem, decide_eq_false_iff_not] at ha
  obtain ⟨⟨⟨⟨hE, hN⟩, hU⟩, hC⟩, hc⟩ := ha
  have hev : ∀ x ∈ a.effect, evalE s.2 none env x.value = evalE o none env (put d.values x.value) :=
    fun x hx => h.read (hE x hx).1
  -- The same lists of changes and of calls, read before the event.
  have hus : (a.updates.map fun u => (u.target, u.value.map (evalE s.2 none env)))
      = updatesOn o env (a.updates.map fun u => { u with value := u.value.map (put d.values) }) := by
    simp only [updatesOn, List.map_map]
    refine List.map_congr_left fun u hu => ?_
    simp only [Function.comp_apply, Prod.mk.injEq, true_and]
    cases hv : u.value with
    | none => rfl
    | some v =>
      simp only [Option.map_some, Option.some.injEq]
      exact h.read ((hU u hu).1.1.1 v hv)
  have hcs : (a.calls.map fun c => (c.target, c.operation, c.args.toList.mapM (evalE s.2 none env), c.refuse))
      = callsOn o env (a.calls.map fun c => { c with args := c.args.map (put d.values) }) := by
    simp only [callsOn, List.map_map]
    refine List.map_congr_left fun c hc => ?_
    simp only [Function.comp_apply, Prod.mk.injEq, true_and, and_true, Array.toList_map]
    exact mapM_congr_opt _ fun e he => h.read ((hC c hc).1.1.1 e (by simpa using he))
  -- What the action does, step by step.
  unfold act at hs
  split at hs
  · cases hs
  next n1 hn1 =>
  split at hs
  · cases hs
  next n2 hn2 =>
  simp only [Option.some.injEq] at hs
  rw [hus] at hn2
  rw [hcs] at hs
  subst hs
  obtain ⟨g1, g2, g3⟩ := writes_get _ _ _ hn1
  obtain ⟨u1, u2⟩ := updates_get _ _ _ hn2
  obtain ⟨c1, c2⟩ := calls_get (w := w)
    (callsOn o env (a.calls.map fun c => { c with args := c.args.map (put d.values) })) n2
  have kW : (a.effect.map fun x => (x.target, evalE s.2 none env x.value)).map (·.1)
      = a.effect.map (·.target) := by simp [Function.comp_def]
  rw [kW] at g2 g3
  have kU : (a.updates.map fun u => { u with value := u.value.map (put d.values) } : List ListUpdate).map (·.target)
      = a.updates.map (·.target) := by simp [Function.comp_def]
  have kC : (a.calls.map fun c => { c with args := c.args.map (put d.values) } : List Call).map (·.target)
      = a.calls.map (·.target) := by simp [Function.comp_def]
  rw [keys_updatesOn, kU] at u2
  rw [keys_callsOn, kC] at c2
  have dv : (d.andThen a).values = setAll (put d.values) a.effect d.values := rfl
  have du : (d.andThen a).updates = d.updates ++ a.updates.map fun u => { u with value := u.value.map (put d.values) } := rfl
  have dc : (d.andThen a).calls = d.calls ++ a.calls.map fun c => { c with args := c.args.map (put d.values) } := rfl
  have tU : (d.andThen a).updates.map (·.target) = d.updates.map (·.target) ++ a.updates.map (·.target) := by
    rw [du, List.map_append, kU]
  have tC : (d.andThen a).calls.map (·.target) = d.calls.map (·.target) ++ a.calls.map (·.target) := by
    rw [dc, List.map_append, kC]
  -- What the action changes is apart.
  have eU : ∀ b ∈ a.effect.map (·.target), b ∉ d.unknown ∧ b ∉ a.updates.map (·.target)
      ∧ b ∉ a.calls.map (·.target) := by
    intro b hb
    obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hb
    refine ⟨(hE x hx).2, fun hu => ?_, fun hc => ?_⟩
    · obtain ⟨u, hu, he⟩ := List.mem_map.mp hu
      exact (hU u hu).2 (he ▸ hb)
    · obtain ⟨c, hc, he⟩ := List.mem_map.mp hc
      exact (hC c hc).1.2 (he ▸ hb)
  have uU : ∀ b ∈ a.updates.map (·.target), b ∉ d.values.map (·.1) ∧ b ∉ d.calls.map (·.target)
      ∧ b ∉ a.effect.map (·.target) ∧ b ∉ a.calls.map (·.target) := by
    intro b hb
    obtain ⟨u, hu, rfl⟩ := List.mem_map.mp hb
    refine ⟨(hU u hu).1.1.2, (hU u hu).1.2, (hU u hu).2, fun hc => ?_⟩
    obtain ⟨c, hc, he⟩ := List.mem_map.mp hc
    exact (hC c hc).2 (he ▸ hb)
  have cU : ∀ b ∈ a.calls.map (·.target), b ∉ d.changed := by
    intro b hb
    obtain ⟨c, hc, rfl⟩ := List.mem_map.mp hb
    exact (hC c hc).1.1.2
  -- The object after the action, attribute by attribute.
  have getE : ∀ x ∈ a.effect, (applyCalls w n2 (callsOn o env (a.calls.map fun c => { c with args := c.args.map (put d.values) }))).2.get x.target
      = evalE o none env (put d.values x.value)
      ∧ (evalE o none env (put d.values x.value)).isSome = true := by
    intro x hx
    have hb := List.mem_map.mpr ⟨x, hx, rfl⟩
    obtain ⟨_, hbu, hbc⟩ := eU _ hb
    have := g3 hN (x.target, evalE s.2 none env x.value) (List.mem_map.mpr ⟨x, hx, rfl⟩)
    rw [c2 _ hbc, u2 _ hbu, this.2, ← hev x hx]
    exact ⟨rfl, this.1⟩
  have getO : ∀ b, b ∉ a.effect.map (·.target) → b ∉ a.updates.map (·.target) →
      b ∉ a.calls.map (·.target) →
      (applyCalls w n2 (callsOn o env (a.calls.map fun c => { c with args := c.args.map (put d.values) }))).2.get b
        = s.2.get b := by
    intro b h1 h2 h3; rw [c2 b h3, u2 b h2, g2 b h1]
  refine {
    state := by rw [c1, u1, g1, h.state]
    same := ?_, value := ?_, lists := ?_, refused := ?_, results := ?_, keys := ?_, apart := ?_ }
  · intro b hb
    rw [mem_changed, tU, tC, dv, mem_setAll] at hb
    simp only [List.mem_append, not_or] at hb
    obtain ⟨⟨h1, h2⟩, ⟨h3, h4⟩, h5, h6⟩ := hb
    show (applyCalls ..).2.get b = _
    rw [getO b h2 h4 h6]
    exact h.same b fun hc => by
      rcases mem_changed.mp hc with hc | hc | hc
      · exact h1 hc
      · exact h3 hc
      · exact h5 hc
  · intro b e he
    rw [dv] at he
    show evalE o none env e = (applyCalls ..).2.get b ∧ _
    by_cases hb : b ∈ a.effect.map (·.target)
    · obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hb
      rw [valueOf_setAll_mem _ _ _ _ hN hx] at he
      cases he
      obtain ⟨h1, h2⟩ := getE x hx
      exact ⟨h1.symm, by rw [h1]; exact h2⟩
    · rw [valueOf_setAll_other _ _ _ _ hb] at he
      have hm : b ∈ d.values.map (·.1) := List.mem_map.mpr ⟨_, valueOf_key he, rfl⟩
      have h2 : b ∉ a.updates.map (·.target) := fun hu => (uU b hu).1 hm
      have h3 : b ∉ a.calls.map (·.target) := fun hu => cU b hu (mem_changed.mpr (.inl hm))
      rw [getO b hb h2 h3]
      exact h.value b e he
  · obtain ⟨m, hm, hma⟩ := h.lists
    obtain ⟨m1, m2⟩ := updates_get _ _ _ hm
    rw [keys_updatesOn] at m2
    -- Before the action's own changes, the lists it changes are the same.
    have agree : ∀ b, (b ∈ d.updates.map (·.target) ∨ b ∈ a.updates.map (·.target)) →
        m.get b = n1.get b := by
      intro b hb
      have hne : b ∉ a.effect.map (·.target) := by
        rcases hb with hb | hb
        · exact fun he => (eU b he).1 (mem_unknown.mpr (.inl hb))
        · exact (uU b hb).2.2.1
      rw [g2 b hne]
      by_cases hd : b ∈ d.updates.map (·.target)
      · exact (hma b hd).symm
      · have hb := hb.resolve_left hd
        rw [m2 b hd]
        refine (h.same b fun hc => ?_).symm
        rcases mem_changed.mp hc with hc | hc | hc
        · exact (uU b hb).1 hc
        · exact hd hc
        · exact (uU b hb).2.1 hc
    obtain ⟨m', hm', hma'⟩ := updates_agree hw
      (S := fun b => b ∈ d.updates.map (·.target) ∨ b ∈ a.updates.map (·.target)) _ n1 m n2
      (by intro p hp
          have : p.1 ∈ (updatesOn o env (a.updates.map fun u => { u with value := u.value.map (put d.values) })).map (·.1) :=
            List.mem_map.mpr ⟨p, hp, rfl⟩
          rw [keys_updatesOn, kU] at this
          exact .inr this) agree hn2
    refine ⟨m', ?_, ?_⟩
    · rw [du]
      simp only [updatesOn, List.map_append] at hm hm' ⊢
      rw [updates_append, hm]
      exact hm'
    · intro b hb
      rw [tU, List.mem_append] at hb
      have h3 : b ∉ a.calls.map (·.target) := by
        rcases hb with hb | hb
        · exact fun hc => cU b hc (mem_changed.mpr (.inr (.inl hb)))
        · exact (uU b hb).2.2.2
      show (applyCalls ..).2.get b = _
      rw [c2 b h3]
      exact (hma' b hb).symm
  · show _ = s.1.or (applyCalls ..).1
    rw [dc]
    simp only [callsOn, List.map_append]
    rcases Bool.or_eq_true_iff.mp hc with hc | hc
    · have : a.calls = [] := List.isEmpty_iff.mp hc
      simp only [this, List.map_nil, List.append_nil, applyCalls, Option.or_none]
      exact h.refused
    · have hd : d.calls = [] := List.isEmpty_iff.mp hc
      have hr := h.refused
      simp only [hd, callsOn, List.map_nil, applyCalls] at hr
      simp only [hd, List.map_nil, List.nil_append, ← hr, Option.none_or]
      exact (calls_agree (S := fun _ => False) _ n2 o (fun _ hf => hf.elim)).1
  · intro b hb
    rw [tC, List.mem_append] at hb
    show (applyCalls ..).2.get b = _
    rw [dc]
    simp only [callsOn, List.map_append]
    rcases Bool.or_eq_true_iff.mp hc with hc | hc
    · have he : a.calls = [] := List.isEmpty_iff.mp hc
      simp only [he, List.map_nil, List.not_mem_nil, or_false] at hb
      simp only [he, List.map_nil, List.append_nil, applyCalls]
      have h1 : b ∉ a.effect.map (·.target) := fun hx => (eU b hx).1 (mem_unknown.mpr (.inr hb))
      have h2 : b ∉ a.updates.map (·.target) := fun hx => (uU b hx).2.1 hb
      have h3 : b ∉ a.calls.map (·.target) := by simp [he]
      have := getO b h1 h2 h3
      simp only [he, callsOn, List.map_nil, applyCalls] at this
      rw [this]
      exact h.results b hb
    · have hd : d.calls = [] := List.isEmpty_iff.mp hc
      simp only [hd, List.map_nil, List.not_mem_nil, false_or] at hb
      simp only [hd, List.map_nil, List.nil_append]
      refine ((calls_agree (S := fun x => x ∈ a.calls.map (·.target)) _ n2 o fun x hx => ?_).2 b hb).symm
      have hx' := cU x hx
      rw [u2 x fun hu => (uU x hu).2.2.2 hx, g2 x fun he => (eU x he).2.2 hx]
      exact (h.same x hx').symm
  · rw [dv]; exact nodup_setAll _ _ _ h.keys
  · constructor
    · intro b hb
      rw [dv, mem_setAll] at hb
      rw [mem_unknown, tU, tC]
      simp only [List.mem_append, not_or]
      rcases hb with hb | hb
      · have h0 := h.apart.1 b hb
        rw [mem_unknown, not_or] at h0
        exact ⟨⟨h0.1, fun hu => (uU b hu).1 hb⟩, h0.2, fun hu => cU b hu (mem_changed.mpr (.inl hb))⟩
      · have h0 := (eU b hb).1
        rw [mem_unknown, not_or] at h0
        exact ⟨⟨h0.1, (eU b hb).2.1⟩, h0.2, (eU b hb).2.2⟩
    · intro b hb
      rw [tU, List.mem_append] at hb
      rw [tC, List.mem_append, not_or]
      rcases hb with hb | hb
      · exact ⟨h.apart.2 b hb, fun hu => cU b hu (mem_changed.mpr (.inr (.inl hb)))⟩
      · exact ⟨(uU b hb).2.1, (uU b hb).2.2.2⟩

end Qed.Nested
