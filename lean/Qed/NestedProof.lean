/-
The flat machine does what the nested one means (roadmap step 42a):
`flat_fires`. `Qed.NestedMeaning` defines the meaning and shows that actions
done one after the other are one effect on the object before the event; here
the ways an event may go, and the choice among them, are those of the flat
machine's transitions.
-/
import Qed.NestedMeaning

namespace Qed.Nested
open Qed Qed.IR Qed.Expressions Qed.Refinement

/-! ## Conditions -/

theorem isTrue_and (a b : Option Val) : isTrue (bin .And a b) = (isTrue a && isTrue b) := by
  cases a with
  | none => cases b <;> rfl
  | some x =>
    cases x with
    | bool x =>
      cases x with
      | false => rfl
      | true => cases b with
        | none => rfl
        | some y => cases y <;> first | rfl | (rename_i y; cases y <;> rfl)
    | _ => cases b <;> first | rfl | (rename_i y; cases y <;> rfl)

theorem asBool_or (a b : Option Val) :
    asBool (bin .Or a b) = some false ↔ asBool a = some false ∧ asBool b = some false := by
  cases a with
  | none => cases b <;> simp [bin, asBool]
  | some x =>
    cases x with
    | bool x =>
      cases x with
      | true => simp [bin, asBool]
      | false => cases b with
        | none => simp [bin, asBool]
        | some y => cases y <;> simp [bin, op2, asBool]
    | _ => cases b with
      | none => simp [bin, asBool]
      | some y => cases y <;> simp [bin, op2, asBool]

theorem all_fold (n : Obj) (b : Option Obj) (env : Env) : ∀ (es : List Expr) (e : Expr),
    isTrue (evalE n b env (es.foldl (.Binary .And) e))
      = (isTrue (evalE n b env e) && es.all fun e => isTrue (evalE n b env e))
  | [], e => by simp
  | x :: es, e => by
    rw [List.foldl_cons, all_fold n b env es]
    show (isTrue (bin .And _ _) && _) = _
    rw [isTrue_and, List.all_cons, Bool.and_assoc]

theorem all_true (n : Obj) (b : Option Obj) (env : Env) (es : List Expr) :
    ((all_ es).all fun e => isTrue (evalE n b env e)) = es.all fun e => isTrue (evalE n b env e) := by
  cases es with
  | nil => rfl
  | cons e es => simp only [all_, Option.all_some, all_fold, List.all_cons]

theorem or_fold (o : Obj) (env : Env) : ∀ (es : List Expr) (e : Expr),
    asBool (evalE o none env (es.foldl (.Binary .Or) e)) = some false
      ↔ ∀ x ∈ e :: es, asBool (evalE o none env x) = some false
  | [], e => by simp
  | x :: es, e => by
    rw [List.foldl_cons, or_fold o env es]
    have : asBool (evalE o none env (.Binary .Or e x)) = some false
        ↔ asBool (evalE o none env e) = some false ∧ asBool (evalE o none env x) = some false :=
      asBool_or _ _
    simp only [List.forall_mem_cons, this, and_assoc]

theorem isTrue_not (v : Option Val) : isTrue (v.bind (op1 .Not)) = true ↔ asBool v = some false := by
  cases v with
  | none => simp [Refinement.isTrue, asBool]
  | some x =>
    cases x with
    | bool b => cases b <;> simp [Refinement.isTrue, asBool, op1]
    | _ => simp [Refinement.isTrue, asBool, op1]

theorem none_true (o : Obj) (env : Env) (es : List Expr) :
    ((noneOf es).toList.all fun e => isTrue (evalE o none env e)) = true
      ↔ ∀ x ∈ es, asBool (evalE o none env x) = some false := by
  cases es with
  | nil => simp [noneOf]
  | cons e es =>
    simp only [noneOf, Option.toList_some, List.all_cons, List.all_nil, Bool.and_true]
    rw [← or_fold]
    exact isTrue_not _

/-- The conditions of a way hold before the event. -/
def holds (o : Obj) (env : Env) (w : Way) : Bool :=
  w.conditions.all fun e => isTrue (evalE o none env e)

theorem holds_made (o : Obj) (env : Env) (t : Transition) (s : State) (w : Way) :
    guardHolds o env (made t s w).guard = holds o env w := by
  have := all_true o none env w.conditions
  unfold holds
  rw [← this]
  show guardHolds o env (all_ w.conditions) = _
  cases all_ w.conditions <;> rfl

/-! ## Choices -/

theorem pick_none {o : Obj} {env : Env} {here : Transition → Bool} : ∀ {ts : List Transition},
    pick o env here ts = some none → ∀ t ∈ ts, here t = true → truth o env t.guard = some false
  | [], _ => by intro t ht; cases ht
  | t :: ts, h => by
    unfold pick at h
    intro x hx hh
    split at h
    next ht =>
      split at h
      · cases h
      · cases h
      next hf =>
        rcases List.mem_cons.mp hx with rfl | hx
        · exact hf
        · exact pick_none h x hx hh
    next ht =>
      rcases List.mem_cons.mp hx with rfl | hx
      · exact absurd hh ht
      · exact pick_none h x hx hh

theorem pick_some {o : Obj} {env : Env} {here : Transition → Bool} {t : Transition} :
    ∀ {ts : List Transition}, pick o env here ts = some (some t) →
      ∃ pre post, ts = pre ++ t :: post ∧ here t = true ∧ truth o env t.guard = some true
        ∧ ∀ y ∈ pre, here y = true → truth o env y.guard = some false
  | [], h => by simp [pick] at h
  | x :: ts, h => by
    unfold pick at h
    split at h
    next hx =>
      split at h
      · cases h
      next ht =>
        simp only [Option.some.injEq] at h
        subst h
        exact ⟨[], ts, rfl, hx, ht, fun _ h => by cases h⟩
      next hf =>
        obtain ⟨pre, post, rfl, h1, h2, h3⟩ := pick_some h
        refine ⟨x :: pre, post, rfl, h1, h2, fun y hy hh => ?_⟩
        rcases List.mem_cons.mp hy with rfl | hy
        · exact hf
        · exact h3 y hy hh
    next hx =>
      obtain ⟨pre, post, rfl, h1, h2, h3⟩ := pick_some h
      refine ⟨x :: pre, post, rfl, h1, h2, fun y hy hh => ?_⟩
      rcases List.mem_cons.mp hy with rfl | hy
      · exact absurd hh hx
      · exact h3 y hy hh

theorem choose_none {o : Obj} {env : Env} {ts : List Transition} : ∀ {ss : List State},
    choose o env ts ss = some none →
      ∀ s ∈ ss, pick o env (·.source == s.id) ts = some none
  | [], _ => by intro s hs; cases hs
  | s :: ss, h => by
    unfold choose at h
    split at h
    · cases h
    · cases h
    next hp =>
      intro x hx
      rcases List.mem_cons.mp hx with rfl | hx
      · exact hp
      · exact choose_none h x hx

theorem choose_some {o : Obj} {env : Env} {ts : List Transition} {t : Transition} :
    ∀ {ss : List State}, choose o env ts ss = some (some t) →
      ∃ a s b, ss = a ++ s :: b ∧ pick o env (·.source == s.id) ts = some (some t)
        ∧ ∀ x ∈ a, pick o env (·.source == x.id) ts = some none
  | [], h => by simp [choose] at h
  | s :: ss, h => by
    unfold choose at h
    split at h
    · cases h
    next u hp =>
      simp only [Option.some.injEq] at h
      subst h
      exact ⟨[], s, ss, rfl, hp, fun _ h => by cases h⟩
    next hp =>
      obtain ⟨a, x, b, rfl, h1, h2⟩ := choose_some h
      refine ⟨s :: a, x, b, rfl, h1, fun y hy => ?_⟩
      rcases List.mem_cons.mp hy with rfl | hy
      · exact hp
      · exact h2 y hy

theorem truth_false {o : Obj} {env : Env} {g : Option Expr} (h : truth o env g = some false) :
    ∃ e, g = some e ∧ asBool (evalE o none env e) = some false := by
  cases g with
  | none => simp [truth] at h
  | some e => exact ⟨e, rfl, h⟩

theorem isTrue_of_asBool {v : Option Val} (h : asBool v = some true) : isTrue v = true := by
  cases v with
  | none => cases h
  | some x => cases x <;> simp_all [asBool, Refinement.isTrue]

theorem not_isTrue {v : Option Val} (h : asBool v = some false) : isTrue v = false := by
  cases v with
  | none => cases h
  | some x => cases x <;> simp_all [asBool, Refinement.isTrue]

/-! ## The ways an event may go -/

theorem follows_all {w : World} (hw : RoomOfList w) {env : Env} {o : Obj} :
    ∀ (as : List Act) (d : Done) (s s' : Now), Follows w env o d s → admitted d as = true →
      actAll w env as s = some s' → Follows w env o (as.foldl Done.andThen d) s'
  | [], _, _, _, h, _, hs => by
    simp only [actAll, Option.some.injEq] at hs
    subst hs; exact h
  | a :: as, d, s, s', h, ha, hs => by
    simp only [admitted, Bool.and_eq_true] at ha
    unfold actAll at hs
    split at hs
    · cases hs
    next s1 h1 => exact follows_all hw as _ _ s' (h.andThen hw ha.1 h1) ha.2 hs

theorem finish_extends (sm : StateMachine) : ∀ (n : Nat) (w v : Way), v ∈ finish sm n w →
    ∃ cs, v.conditions = w.conditions ++ cs
  | 0, w, v, h => by
    simp only [finish, List.mem_singleton] at h
    subst h; exact ⟨[], by simp⟩
  | n + 1, w, v, h => by
    simp only [finish, List.mem_append, List.mem_flatMap] at h
    rcases h with h | ⟨t, _, h⟩
    · split at h
      · cases h
      · rw [List.mem_singleton] at h; subst h; exact ⟨_, rfl⟩
    · obtain ⟨cs, hc⟩ := finish_extends sm n _ v h
      exact ⟨(t.guard.map (put w.done.values)).toList ++ cs,
        by rw [hc]; simp only [Way.next, List.append_assoc]⟩

/-- No way goes on from one whose conditions do not hold. -/
theorem finish_not {sm : StateMachine} {o : Obj} {env : Env} {n : Nat} {w : Way}
    (h : holds o env w = false) : (finish sm n w).find? (holds o env) = none := by
  rw [List.find?_eq_none]
  intro v hv hh
  obtain ⟨cs, hc⟩ := finish_extends sm n w v hv
  unfold holds at h hh
  rw [hc, List.all_append, h] at hh
  cases hh

theorem findSome_split {α β : Type} {f : α → Option β} {pre post : List α} {x : α} {y : β}
    (h : ∀ z ∈ pre, f z = none) (hx : f x = some y) : (pre ++ x :: post).findSome? f = some y := by
  induction pre with
  | nil => simp [hx]
  | cons z pre ih =>
    simp only [List.cons_append, List.findSome?_cons, h z (List.mem_cons_self ..)]
    exact ih fun w hw => h w (List.mem_cons_of_mem _ hw)

/-- **What follows** `when finished` is the first way whose conditions hold. -/
theorem finish_first {sm : StateMachine} {w : World} (hw : RoomOfList w) {env : Env} {o : Obj} :
    ∀ (n : Nat) (y : Way) (s : Now) (e : Now × Id × List Expr), Follows w env o y.done s →
      holds o env y = true → inOrder sm n y.done y.at_ = true →
      finishing sm w env n s y.at_ y.afterwards = some e →
      ∃ v, (finish sm n y).find? (holds o env) = some v ∧ Follows w env o v.done e.1
        ∧ v.at_ = e.2.1 ∧ v.afterwards = e.2.2
  | 0, y, s, e, hf, hh, _, h => by
    simp only [finishing, Option.some.injEq] at h
    subst h
    exact ⟨y, by simp [finish, hh], hf, rfl, rfl⟩
  | n + 1, y, s, e, hf, hh, hi, h => by
    simp only [inOrder, List.all_eq_true, Bool.and_eq_true] at hi
    -- A condition read on the way is the one the way takes, read before.
    have read : ∀ t ∈ follow sm y.at_, ∀ g, t.guard = some g →
        evalE s.2 none env g = evalE o none env (put y.done.values g) := by
      intro t ht g hg
      have := (hi t ht).1.1.1
      rw [hg] at this
      exact hf.read this
    unfold finishing at h
    split at h
    · cases h
    next hp =>
      simp only [Option.some.injEq] at h
      subst h
      have hall := fun t ht => pick_none hp t ht rfl
      have hg : (follow sm y.at_).any (·.guard.isNone) = false := by
        rw [List.any_eq_false]
        intro t ht
        obtain ⟨g, hg, _⟩ := truth_false (hall t ht)
        simp [hg]
      refine ⟨{ y with conditions := y.conditions
        ++ (noneOf ((follow sm y.at_).filterMap fun t => t.guard.map (put y.done.values))).toList }, ?_,
        hf, rfl, rfl⟩
      simp only [finish, hg, Bool.false_eq_true, ↓reduceIte, List.cons_append, List.nil_append]
      rw [List.find?_cons_of_pos]
      unfold holds at hh ⊢
      rw [List.all_append, hh, Bool.true_and, none_true]
      intro x hx
      obtain ⟨t, ht, hx⟩ := List.mem_filterMap.mp hx
      obtain ⟨g, hg, hv⟩ := truth_false (hall t ht)
      rw [hg] at hx
      simp only [Option.map_some, Option.some.injEq] at hx
      subst hx
      rw [← read t ht g hg]; exact hv
    next t hp =>
      split at h
      · cases h
      next s' hs' =>
      obtain ⟨pre, post, hl, _, ht, hpre⟩ := pick_some hp
      have hm : t ∈ follow sm y.at_ := by rw [hl]; simp
      obtain ⟨⟨⟨_, _⟩, hadm⟩, hord⟩ := hi t hm
      -- The way of the transition that follows.
      have hh' : holds o env (y.next sm t) = true := by
        unfold holds at hh ⊢
        simp only [Way.next, List.all_append, hh, Bool.true_and]
        cases hg : t.guard with
        | none => rfl
        | some g =>
          simp only [Option.map_some, Option.toList_some, List.all_cons, List.all_nil, Bool.and_true]
          rw [← read t hm g hg]
          rw [hg] at ht
          exact isTrue_of_asBool ht
      obtain ⟨v, h1, h2⟩ := finish_first hw n (y.next sm t) s' e
        (follows_all hw _ _ _ _ hf hadm hs') hh' hord h
      refine ⟨v, ?_, h2⟩
      -- Those before it do not go on, nor does the object rest.
      have hrest : (if (follow sm y.at_).any (·.guard.isNone) then [] else
          [({ y with conditions := y.conditions
            ++ (noneOf ((follow sm y.at_).filterMap fun t => t.guard.map (put y.done.values))).toList } : Way)]).find?
            (holds o env) = none := by
        split
        · rfl
        next hn =>
          rw [List.find?_cons_of_neg]
          · rfl
          · intro hx
            unfold holds at hx
            rw [List.all_append, Bool.and_eq_true, none_true] at hx
            have hsome : t.guard.isNone = false := by
              have := List.any_eq_false.mp (Bool.not_eq_true _ ▸ hn : _ = false) t hm
              cases hg : t.guard with
              | none => exact absurd (by rw [hg]; rfl) this
              | some _ => rfl
            obtain ⟨g, hg⟩ : ∃ g, t.guard = some g := by
              cases hg : t.guard with
              | none => rw [hg] at hsome; cases hsome
              | some g => exact ⟨g, rfl⟩
            have := hx.2 (put y.done.values g)
              (List.mem_filterMap.mpr ⟨t, hm, by rw [hg]; rfl⟩)
            rw [← read t hm g hg] at this
            rw [hg] at ht
            have ht : asBool (evalE s.2 none env g) = some true := ht
            rw [ht] at this; cases this
      simp only [finish]
      rw [List.find?_append, hrest, Option.none_or, List.find?_flatMap, hl]
      refine findSome_split (fun u hu => ?_) h1
      refine finish_not ?_
      have hu' : u ∈ follow sm y.at_ := by rw [hl]; exact List.mem_append_left _ hu
      obtain ⟨g, hg, hv⟩ := truth_false (hpre u hu rfl)
      unfold holds
      simp only [Way.next, hg, Option.map_some, Option.toList_some, List.all_append, List.all_cons,
        List.all_nil, Bool.and_true, Bool.and_eq_false_iff]
      right
      rw [← read u hu' g hg]
      exact not_isTrue hv

theorem finish_ne (sm : StateMachine) : ∀ (n : Nat) (w : Way), finish sm n w ≠ []
  | 0, _ => by simp [finish]
  | n + 1, w => by
    intro h
    simp only [finish, List.append_eq_nil_iff, List.flatMap_eq_nil_iff] at h
    obtain ⟨h1, h2⟩ := h
    split at h1
    next ha =>
      obtain ⟨t, ht, _⟩ := List.any_eq_true.mp ha
      exact finish_ne sm n _ (h2 t ht)
    · cases h1

/-! ## What the transition of a way does -/

theorem obj_ext {a b : Obj} (hs : a.state = b.state) (hg : ∀ x, a.get x = b.get x) : a = b := by
  cases a; cases b
  simp only [Obj.mk.injEq]
  exact ⟨hs, funext hg⟩

/-- The transition of the flat machine made from a way does what was done on
it, and ends the event the same way. -/
theorem runT_made {w : World} (hw : RoomOfList w) {env : Env} {o : Obj} {v : Way} {s : Now}
    (h : Follows w env o v.done s) (t : Transition) (l : State) :
    runT w o env (made t l v) = conclude w o env (s, v.at_, v.afterwards) := by
  have hW : (made t l v).effect.toList.map (fun a => (a.target, evalE o none env a.value))
      = valuesOn o env v.done.values := by
    simp [made, valuesOn, Function.comp_def]
  have hU : (made t l v).updates.toList.map (fun u => (u.target, u.value.map (evalE o none env)))
      = updatesOn o env v.done.updates := rfl
  have hC : (made t l v).calls.toList.map
      (fun c => (c.target, c.operation, c.args.toList.mapM (evalE o none env), c.refuse))
      = callsOn o env v.done.calls := rfl
  have keys : (valuesOn o env v.done.values).map (·.1) = v.done.values.map (·.1) := by
    simp [valuesOn, Function.comp_def]
  -- Writes: every value is there.
  have vals : ∀ p ∈ v.done.values, evalE o none env p.2 = s.2.get p.1 ∧ (s.2.get p.1).isSome = true :=
    fun p hp => h.value p.1 p.2 (mem_valueOf h.keys hp)
  obtain ⟨n1, hn1⟩ := writes_some (valuesOn o env v.done.values) o (by
    intro p hp
    obtain ⟨q, hq, rfl⟩ := List.mem_map.mp hp
    simp only [(vals q hq).1, (vals q hq).2])
  obtain ⟨g1, g2, g3⟩ := writes_get _ _ _ hn1
  rw [keys] at g2 g3
  have apart : ∀ a, a ∈ v.done.updates.map (·.target) ∨ a ∈ v.done.calls.map (·.target) →
      a ∉ v.done.values.map (·.1) := fun a ha hv => h.apart.1 a hv (mem_unknown.mpr ha)
  -- Changes of lists.
  obtain ⟨m, hm, hma⟩ := h.lists
  obtain ⟨n2, hn2, hna⟩ := updates_agree hw (S := (· ∈ v.done.updates.map (·.target)))
    _ o n1 m (by intro p hp; rw [← keys_updatesOn o env]; exact List.mem_map.mpr ⟨p, hp, rfl⟩)
    (fun a ha => g2 a (apart a (.inl ha))) hm
  obtain ⟨u1, u2⟩ := updates_get _ _ _ hn2
  rw [keys_updatesOn] at u2
  -- Calls.
  have same2 : ∀ a ∈ v.done.calls.map (·.target), n2.get a = o.get a := by
    intro a ha
    rw [u2 a fun hu => h.apart.2 a hu ha, g2 a (apart a (.inr ha))]
  obtain ⟨c1, c2⟩ := calls_agree (w := w) (S := (· ∈ v.done.calls.map (·.target)))
    (callsOn o env v.done.calls) o n2 same2
  obtain ⟨k1, k2⟩ := calls_get (w := w) (callsOn o env v.done.calls) n2
  rw [keys_callsOn] at k2
  have obj : (applyCalls w n2 (callsOn o env v.done.calls)).2 = s.2 := by
    refine obj_ext (by rw [k1, u1, g1, h.state]) fun a => ?_
    by_cases ha : a ∈ v.done.calls.map (·.target)
    · rw [c2 a ha, h.results a ha]
    · rw [k2 a ha]
      by_cases hb : a ∈ v.done.updates.map (·.target)
      · rw [hna a hb, hma a hb]
      · rw [u2 a hb]
        by_cases hv : a ∈ v.done.values.map (·.1)
        · obtain ⟨p, hp, rfl⟩ := List.mem_map.mp hv
          rw [(g3 h.keys (p.1, evalE o none env p.2) (List.mem_map.mpr ⟨p, hp, rfl⟩)).2, (vals p hp).1]
        · rw [g2 a hv, h.same a fun hc => by
            rcases mem_changed.mp hc with hc | hc | hc
            · exact hv hc
            · exact hb hc
            · exact ha hc]
  have res : applyCalls w n2 (callsOn o env v.done.calls) = s := by
    refine Prod.ext ?_ obj
    rw [c1, h.refused]
  unfold runT take conclude
  rw [hW, hU, hC, hn1]
  simp only [hn2, res]
  obtain ⟨r, n⟩ := s
  cases r with
  | some r => rfl
  | none =>
    simp only
    have := all_true { n with state := v.at_ } (some o) env v.afterwards
    show (if (w.rules { n with state := (made t l v).target }
        && (all_ v.afterwards).all fun e => isTrue (evalE { n with state := v.at_ } (some o) env e)) = true
      then _ else _) = _
    rw [this]
    rfl

/-! ## The ways of the transition an event takes, and of the others -/

theorem conditions_start (sm : StateMachine) (s : State) (t : Transition) :
    (start sm s t).conditions
      = t.guard.toList ++ (noneOf ((before sm s.id t).filterMap (·.guard))).toList := rfl

theorem ways_first {sm : StateMachine} {w : World} (hw : RoomOfList w) {env : Env} {o : Obj}
    {l : State} (hl : l.id = o.state) {t : Transition} (hq : SequenceOk sm l t)
    (ht : truth o env t.guard = some true)
    (hb : ∀ u ∈ before sm l.id t, truth o env u.guard = some false) {s : Now}
    (hs : actAll w env (acts sm o.state t) (none, o) = some s) {e : Now × Id × List Expr}
    (h : finishing sm w env sm.states.size s (goal sm o.state t) t.afterwards.toList = some e) :
    ∃ v, (ways sm l t).find? (holds o env) = some v ∧ Follows w env o v.done e.1
      ∧ v.at_ = e.2.1 ∧ v.afterwards = e.2.2 := by
  have hn : (before sm l.id t).any (·.guard.isNone) = false := by
    rw [List.any_eq_false]
    intro u hu
    obtain ⟨g, hg, _⟩ := truth_false (hb u hu)
    simp [hg]
  unfold ways
  rw [hn]
  simp only [Bool.false_eq_true, ↓reduceIte]
  unfold SequenceOk at hq
  rw [Bool.and_eq_true] at hq
  rw [← hl] at hs h
  refine finish_first hw _ (start sm l t) s e (follows_all hw _ _ _ _ (follows_empty w env o) hq.1 hs)
    ?_ hq.2 h
  unfold holds
  rw [conditions_start, List.all_append, Bool.and_eq_true]
  constructor
  · cases hg : t.guard with
    | none => rfl
    | some g => rw [hg] at ht; simp only [Option.toList_some, List.all_cons, List.all_nil, Bool.and_true]
                exact isTrue_of_asBool ht
  · rw [none_true]
    intro x hx
    obtain ⟨u, hu, hx⟩ := List.mem_filterMap.mp hx
    obtain ⟨g, hg, hv⟩ := truth_false (hb u hu)
    rw [hg] at hx; cases hx; exact hv

/-- A transition whose condition does not hold goes no way. -/
theorem ways_false {sm : StateMachine} {env : Env} {o : Obj} {l : State} {t : Transition}
    (ht : truth o env t.guard = some false) : (ways sm l t).find? (holds o env) = none := by
  unfold ways
  split
  · rfl
  · refine finish_not ?_
    obtain ⟨g, hg, hv⟩ := truth_false ht
    unfold holds
    simp [conditions_start, hg, not_isTrue hv]

/-- Nor does one when a state further inside has a transition to take. -/
theorem ways_inner {sm : StateMachine} {env : Env} {o : Obj} {l : State} {t u : Transition}
    (hm : u ∈ before sm l.id t) (hu : truth o env u.guard = some true) :
    (ways sm l t).find? (holds o env) = none := by
  unfold ways
  split
  · rfl
  next hn =>
    refine finish_not ?_
    unfold holds
    rw [conditions_start, List.all_append, Bool.and_eq_false_iff]
    right
    rw [Bool.eq_false_iff]
    intro hx
    rw [none_true] at hx
    have hsome : u.guard.isNone = false := by
      have := List.any_eq_false.mp (Bool.not_eq_true _ ▸ hn : _ = false) u hm
      cases hg : u.guard with
      | none => exact absurd (by rw [hg]; rfl) this
      | some _ => rfl
    cases hg : u.guard with
    | none => rw [hg] at hsome; cases hsome
    | some g =>
      rw [hg] at hu
      have := hx g (List.mem_filterMap.mpr ⟨u, hm, hg⟩)
      have hu : asBool (evalE o none env g) = some true := hu
      rw [hu] at this; cases this

/-! ## The flat machine -/

/-- A transition of the flat machine an object takes. -/
def takes (o : Obj) (env : Env) (f : Transition) : Bool :=
  f.source == o.state && guardHolds o env f.guard

theorem find_made (o : Obj) (env : Env) (t : Transition) (s : State) (hs : s.id = o.state) :
    ∀ (vs : List Way), (vs.map (made t s)).find? (takes o env) = (vs.find? (holds o env)).map (made t s)
  | [] => rfl
  | v :: vs => by
    have ih := find_made o env t s hs vs
    have : takes o env (made t s v) = holds o env v := by
      unfold takes
      rw [holds_made]
      show (s.id == o.state && _) = _
      simp [hs]
    simp only [List.map_cons, List.find?_cons, this]
    split
    · rfl
    · exact ih

theorem find_elsewhere (o : Obj) (env : Env) (t : Transition) (s : State) (hs : s.id ≠ o.state)
    (vs : List Way) : (vs.map (made t s)).find? (takes o env) = none := by
  rw [List.find?_eq_none]
  intro f hf hh
  obtain ⟨v, _, rfl⟩ := List.mem_map.mp hf
  simp only [takes, Bool.and_eq_true, beq_iff_eq] at hh
  exact hs hh.1

theorem flatOf_none {sm : StateMachine} {o : Obj} {env : Env} {t : Transition}
    (h : (path sm o.state).any (·.id == t.source) = true →
      ∀ s ∈ rests sm, s.id = o.state → (ways sm s t).find? (holds o env) = none) :
    (flatOf sm t).find? (takes o env) = none := by
  unfold flatOf
  rw [List.find?_flatMap, List.findSome?_eq_none_iff]
  intro s hs
  by_cases he : s.id = o.state
  · split
    next hp => rw [find_made o env t s he, h (he ▸ hp) s hs he]; rfl
    · rfl
  · split
    · exact find_elsewhere o env t s he _
    · rfl

theorem flatOf_some {sm : StateMachine} {o : Obj} {env : Env} {t : Transition} {P : Way → Prop}
    (hp : (path sm o.state).any (·.id == t.source) = true) (hr : ∃ s ∈ rests sm, s.id = o.state)
    (h : ∀ s ∈ rests sm, s.id = o.state → ∃ v, (ways sm s t).find? (holds o env) = some v ∧ P v) :
    ∃ s v, (flatOf sm t).find? (takes o env) = some (made t s v) ∧ P v := by
  unfold flatOf
  rw [List.find?_flatMap]
  generalize rests sm = rs at hr h
  induction rs with
  | nil => obtain ⟨_, h, _⟩ := hr; cases h
  | cons s rs ih =>
    simp only [List.findSome?_cons]
    by_cases he : s.id = o.state
    · obtain ⟨v, hv, hP⟩ := h s (List.mem_cons_self ..) he
      refine ⟨s, v, ?_, hP⟩
      rw [he, ite_eq_left hp, find_made o env t s he, hv]
      rfl
    · have hn : (if (path sm s.id).any (·.id == t.source) = true then (ways sm s t).map (made t s) else []).find?
          (takes o env) = none := by
        split
        · exact find_elsewhere o env t s he _
        · rfl
      rw [hn]
      refine ih ?_ fun x hx => h x (List.mem_cons_of_mem _ hx)
      obtain ⟨x, hx, hxs⟩ := hr
      rcases List.mem_cons.mp hx with rfl | hx
      · exact absurd hxs he
      · exact ⟨x, hx, hxs⟩

/-- The flat machine's transitions on an event are those made from the
nested machine's transitions on it. -/
theorem flat_on (sm : StateMachine) (name : String) :
    (flat sm).transitions.toList.filter (·.event.name == name) = (on sm name).flatMap (flatOf sm) := by
  have one : ∀ t, (flatOf sm t).filter (·.event.name == name)
      = if t.event.name == name then flatOf sm t else [] := by
    intro t
    have same : ∀ f ∈ flatOf sm t, f.event = t.event := by
      intro f hf
      obtain ⟨s, _, hf⟩ := List.mem_flatMap.mp hf
      split at hf
      · obtain ⟨v, _, rfl⟩ := List.mem_map.mp hf; rfl
      · cases hf
    split
    next h => exact List.filter_eq_self.mpr fun f hf => by rw [same f hf]; exact h
    next h => exact List.filter_eq_nil_iff.mpr fun f hf => by rw [same f hf]; exact h
  show ((sm.transitions.toList.filter (!·.completion)).flatMap (flatOf sm)).toArray.toList.filter _ = _
  unfold on
  generalize sm.transitions.toList = ts
  rw [List.toList_toArray]
  induction ts with
  | nil => rfl
  | cons t ts ih =>
    cases hc : t.completion <;>
      simp only [List.filter_cons, hc, Bool.not_false, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
        List.flatMap_cons, List.filter_append, one, Bool.true_and, Bool.false_and, ih]
    split <;> simp

/-! ## The theorem -/

theorem mem_before {sm : StateMachine} {l : Id} {t u : Transition} {s : State}
    (hs : s ∈ inner sm l t) (hu : u ∈ on sm t.event.name) (hus : u.source = s.id) :
    u ∈ before sm l t :=
  List.mem_flatMap.mpr ⟨s, hs, List.mem_filter.mpr ⟨hu, by simp [hus]⟩⟩

theorem name_of_on {sm : StateMachine} {name : String} {t : Transition} (h : t ∈ on sm name) :
    t.event.name = name := by
  have := (List.mem_filter.mp h).2
  simp only [Bool.and_eq_true, beq_iff_eq] at this
  exact this.2

theorem takeWhile_append_pos {α : Type} {p : α → Bool} : ∀ {a b : List α}, (∀ x ∈ a, p x = true) →
    (a ++ b).takeWhile p = a ++ b.takeWhile p
  | [], _, _ => rfl
  | x :: a, b, h => by
    simp only [List.cons_append, List.takeWhile_cons, h x (List.mem_cons_self ..), ↓reduceIte,
      takeWhile_append_pos fun y hy => h y (List.mem_cons_of_mem _ hy)]

theorem mem_takeWhile_stop {α : Type} {p : α → Bool} : ∀ {a : List α} {s : α} {b : List α},
    p s = false → ∀ x ∈ (a ++ s :: b).takeWhile p, x ∈ a
  | [], s, b, hs, x, hx => by simp [hs] at hx
  | y :: a, s, b, hs, x, hx => by
    simp only [List.cons_append, List.takeWhile_cons] at hx
    split at hx
    · rcases List.mem_cons.mp hx with rfl | hx
      · exact List.mem_cons_self ..
      · exact List.mem_cons_of_mem _ (mem_takeWhile_stop hs x hx)
    · cases hx

/-- **The flat machine does what the nested machine means**: whatever the
event, its arguments and the object, in a state between two events. The
flat machine checks the arguments first, as every machine does. -/
theorem flat_fires {sm : StateMachine} (hq : ∀ p ∈ leaves sm, SequenceOk p.1 p.2.1 p.2.2)
    {w : World} (hw : RoomOfList w) {o : Obj} (ho : ∃ s ∈ rests sm, s.id = o.state) {env : Env}
    {name : String} {r : Outcome × Obj} (h : event sm w name o env = some r) :
    let ts := (flat sm).transitions.toList.filter (·.event.name == name)
    let params := (ts.head?.map (·.event.params.toList)).getD []
    fire w ts o env = if !(params.all fun p => inRange p.range (lookup env p.name))
      then (.outOfRange, o) else r := by
  intro ts params
  unfold fire
  simp only
  split
  · rfl
  have hts : ts = (on sm name).flatMap (flatOf sm) := flat_on sm name
  show (match ts.find? (takes o env) with | some t => _ | none => _) = _
  rw [hts, List.find?_flatMap]
  -- Where a transition on the event starts from a state around the object.
  have source : ∀ y : Transition, (path sm o.state).any (·.id == y.source) = true →
      ∃ x ∈ path sm o.state, y.source = x.id := by
    intro y hy
    obtain ⟨x, hx, he⟩ := List.any_eq_true.mp hy
    exact ⟨x, hx, (by simpa using he : x.id = y.source).symm⟩
  unfold event at h
  simp only at h
  split at h
  · cases h
  next hc =>
    -- No transition is taken.
    simp only [Option.some.injEq] at h
    subst h
    have off : ∀ y ∈ on sm name, (path sm o.state).any (·.id == y.source) = true →
        truth o env y.guard = some false := by
      intro y hy hp
      obtain ⟨x, hx, he⟩ := source y hp
      exact pick_none (choose_none hc x hx) y hy (by simp [he])
    have hnone : (on sm name).findSome? (fun t => (flatOf sm t).find? (takes o env)) = none := by
      rw [List.findSome?_eq_none_iff]
      intro y hy
      exact flatOf_none fun hp s _ _ => ways_false (off y hy hp)
    rw [hnone]
    simp only
    -- Every transition from the object's state has a condition.
    have guarded : ∀ f ∈ (on sm name).flatMap (flatOf sm), f.source = o.state → f.guard.isSome = true := by
      intro f hf hs
      obtain ⟨y, hy, hf⟩ := List.mem_flatMap.mp hf
      obtain ⟨s, hsr, hf⟩ := List.mem_flatMap.mp hf
      split at hf
      next hp =>
        obtain ⟨v, hv, rfl⟩ := List.mem_map.mp hf
        have hs : s.id = o.state := hs
        rw [hs] at hp
        obtain ⟨g, hg, _⟩ := truth_false (off y hy hp)
        unfold ways at hv
        split at hv
        · cases hv
        · obtain ⟨cs, hcs⟩ := finish_extends _ _ _ _ hv
          show (all_ v.conditions).isSome = true
          rw [hcs, conditions_start, hg]
          rfl
      · cases hf
    have hany : ((on sm name).flatMap (flatOf sm)).any (fun t => t.source == o.state && t.guard.isNone) = false := by
      rw [List.any_eq_false]
      intro f hf hh
      simp only [Bool.and_eq_true, beq_iff_eq] at hh
      have := guarded f hf hh.1
      rw [Option.isNone_iff_eq_none.mp hh.2] at this; cases this
    rw [hany]
    simp only [Bool.not_false, Bool.and_true]
    have : ((on sm name).flatMap (flatOf sm)).any (fun t => t.source == o.state && t.guard.isSome)
        = (on sm name).any fun t => (path sm o.state).any (·.id == t.source) := by
      rw [Bool.eq_iff_iff, List.any_eq_true, List.any_eq_true]
      constructor
      · rintro ⟨f, hf, hh⟩
        simp only [Bool.and_eq_true, beq_iff_eq] at hh
        obtain ⟨y, hy, hf⟩ := List.mem_flatMap.mp hf
        obtain ⟨s, _, hf⟩ := List.mem_flatMap.mp hf
        split at hf
        next hp =>
          obtain ⟨v, _, rfl⟩ := List.mem_map.mp hf
          have hs : s.id = o.state := hh.1
          exact ⟨y, hy, hs ▸ hp⟩
        · cases hf
      · rintro ⟨y, hy, hp⟩
        obtain ⟨s, hsr, hs⟩ := ho
        have hw : ways sm s y ≠ [] := by
          unfold ways
          split
          next hb =>
            exfalso
            obtain ⟨u, hu, hn⟩ := List.any_eq_true.mp hb
            obtain ⟨x, hx, hu⟩ := List.mem_flatMap.mp hu
            obtain ⟨hu, hux⟩ := List.mem_filter.mp hu
            rw [name_of_on hy] at hu
            have hxp : x ∈ path sm o.state := by
              rw [← hs]; exact (List.takeWhile_sublist _).subset hx
            obtain ⟨g, hg, _⟩ := truth_false (off u hu (List.any_eq_true.mpr
              ⟨x, hxp, by have : u.source = x.id := by simpa using hux
                          simp [this]⟩))
            rw [hg] at hn; cases hn
          · exact finish_ne _ _ _
        obtain ⟨v, hv⟩ := List.exists_mem_of_ne_nil _ hw
        have hf : made y s v ∈ (on sm name).flatMap (flatOf sm) := by
          refine List.mem_flatMap.mpr ⟨y, hy, List.mem_flatMap.mpr ⟨s, hsr, ?_⟩⟩
          rw [hs, ite_eq_left hp]
          exact List.mem_map.mpr ⟨v, hv, rfl⟩
        exact ⟨_, hf, by
          have := guarded _ hf hs
          simp only [this, Bool.and_true, beq_iff_eq]; exact hs⟩
    rw [this]
    split <;> rfl
  next t hc =>
    -- One is taken.
    split at h
    · cases h
    next s hs =>
    simp only [Option.map_eq_some_iff] at h
    obtain ⟨e, he, rfl⟩ := h
    obtain ⟨a, x, b, hpath, hpick, ha⟩ := choose_some hc
    obtain ⟨pre, post, hon, htx, ht, hpre⟩ := pick_some hpick
    have htx : t.source = x.id := by simpa using htx
    have hton : t ∈ on sm name := by rw [hon]; simp
    have hpt : (path sm o.state).any (·.id == t.source) = true := by
      rw [hpath]; exact List.any_eq_true.mpr ⟨x, by simp, by simp [htx]⟩
    obtain ⟨l, v, hv, hfol, hat, hpost⟩ := flatOf_some
      (P := fun v => Follows w env o v.done e.1 ∧ v.at_ = e.2.1 ∧ v.afterwards = e.2.2) hpt ho (by
      intro l hl hls
      refine ways_first hw hls ?_ ht ?_ hs he
      · refine hq (sm, l, t) (List.mem_flatMap.mpr ⟨t, ?_, List.mem_map.mpr ⟨l, List.mem_filter.mpr ⟨hl, ?_⟩, rfl⟩⟩)
        · have := List.mem_filter.mp hton
          simp only [Bool.and_eq_true] at this
          exact List.mem_filter.mpr ⟨this.1, this.2.1⟩
        · rw [hls]; exact hpt
      · intro u hu
        obtain ⟨y, hy, hu⟩ := List.mem_flatMap.mp hu
        obtain ⟨hu, huy⟩ := List.mem_filter.mp hu
        rw [name_of_on hton] at hu
        unfold inner at hy
        rw [hls, hpath] at hy
        have := mem_takeWhile_stop (by simp [htx]) y hy
        exact pick_none (ha y this) u hu huy)
    rw [hon, findSome_split (f := fun x => (flatOf sm x).find? (takes o env)) (fun y hy => ?_) hv]
    · simp only
      rw [runT_made hw hfol, hat, hpost]
    · -- Those written before it are not.
      have hyon : y ∈ on sm name := by rw [hon]; exact List.mem_append_left _ hy
      refine flatOf_none fun hp l hl hls => ?_
      by_cases hin : ∃ z ∈ a, z.id = y.source
      · obtain ⟨z, hz, hzy⟩ := hin
        exact ways_false (pick_none (ha z hz) y hyon (by simp [hzy]))
      · by_cases hxy : x.id = y.source
        · exact ways_false (hpre y hy (by simp [hxy]))
        · refine ways_inner (u := t) (mem_before (s := x) ?_ (by rw [name_of_on hyon]; exact hton) htx) ht
          unfold inner
          rw [hls, hpath, takeWhile_append_pos fun z hz => by
            simp only [bne_iff_ne, ne_eq]; exact fun hzy => hin ⟨z, hz, hzy⟩]
          refine List.mem_append_right _ ?_
          rw [List.takeWhile_cons, ite_eq_left (by simpa using hxy)]
          exact List.mem_cons_self ..

/-- For every nested machine of a model the gate accepts. -/
theorem accepted_fires {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) {w : World} (hw : RoomOfList w) {o : Obj}
    (ho : ∃ s ∈ rests p.2, s.id = o.state) {env : Env} {name : String} {r : Outcome × Obj}
    (he : event p.2 w name o env = some r) :
    let ts := (flat p.2).transitions.toList.filter (·.event.name == name)
    let params := (ts.head?.map (·.event.params.toList)).getD []
    fire w ts o env = if !(params.all fun p => inRange p.range (lookup env p.name))
      then (.outOfRange, o) else r :=
  flat_fires (sequence_sound h hp) hw ho he

end Qed.Nested
