/-
Valid objects (`Valid`), and the state an object is in: it fits the bounds
of its class (`state_fits`), so what the range rules prove of every state
holds of the objects of an accepted model. Part of `Qed.Safety`.
-/
import Qed.Gate
import Qed.Agreement

namespace Qed.Safety
open Qed Qed.IR Qed.Expressions Qed.Refinement Qed.Agreement
open Qed.Ranges (Fits ctxBounds InRange rangeOf ofRange GuardHolds)

/-! ## Valid objects -/

/-- The attributes of the objects of a class, its superclasses' included. -/
def attrsOf (m : Model) (c : Class) : List Attribute := inheritedAttrs m m.classes.size c

def attrOf (m : Model) (c : Class) (a : Id) : Option Attribute := (attrsOf m c).find? (·.id == a)

/-- One value of an attribute, or of its elements: a single value, within the
range and the length declared. -/
def Keeps (t : TypeRef) (r : Option Range) (l : Option Int) (v : Val) : Prop :=
  ∃ w, conv v = some w ∧ (∀ r', r = some r' → InRange t r' w)
    ∧ ∀ n s, l = some n → w = .text s → (s.length : Int) ≤ n

def KeepsAttr (x : Attribute) (v : Val) : Prop := Keeps x.type x.range x.length v

/-- An object of the class: each single attribute holds a value within its
range and length, or none, and each list a number of such values within its
bounds. -/
structure Valid (m : Model) (c : Class) (o : Obj) : Prop where
  single : ∀ a x v, attrOf m c a = some x → x.multiplicity.upper = some 1 → o.get a = some v →
    KeepsAttr x v
  many : ∀ a x, attrOf m c a = some x → x.multiplicity.upper ≠ some 1 →
    ∃ xs, o.get a = some (.list xs) ∧ (∀ v ∈ xs, KeepsAttr x v)
      ∧ x.multiplicity.lower ≤ xs.length ∧ ∀ n, x.multiplicity.upper = some n → (xs.length : Int) ≤ n
  /-- What the class does not declare holds no lists of lists. -/
  other : ∀ a, attrOf m c a = none → ∀ xs, o.get a = some (.list xs) → ∃ ys, convAll xs = some ys
  state : ∀ sm, c.statemachine = some sm → o.state ∈ stateIds sm

theorem keeps_convAll {x : Attribute} : ∀ {xs : List Val}, (∀ v ∈ xs, KeepsAttr x v) →
    ∃ ys, convAll xs = some ys
  | [], _ => ⟨[], rfl⟩
  | v :: xs, h => by
    obtain ⟨w, hw, _⟩ := h v (List.mem_cons_self ..)
    obtain ⟨ys, hys⟩ := keeps_convAll (xs := xs) fun u hu => h u (List.mem_cons_of_mem _ hu)
    exact ⟨w :: ys, by simp [convAll, hw, hys]⟩

theorem valid_flat {m : Model} {c : Class} {o : Obj} (h : Valid m c o) : Flat o := by
  intro a xs hg
  cases hx : attrOf m c a with
  | none => exact h.other a hx xs hg
  | some x =>
    by_cases hu : x.multiplicity.upper = some 1
    · obtain ⟨w, hw, _⟩ := h.single a x _ hx hu hg
      cases hw
    · obtain ⟨ys, hy, hk, _⟩ := h.many a x hx hu
      rw [hg] at hy; cases hy
      exact keeps_convAll hk

/-! ## Arguments -/

/-- An argument has the type of its parameter: a whole number for an
integer, whose range the event checks; a text within its length. -/
def Argued (p : Parameter) (v : Val) : Prop :=
  ∃ w, conv v = some w ∧ (p.type = intT → ∃ n, v = .int n)
    ∧ (∀ r, p.type = decT → p.range = some r → InRange p.type r w)
    ∧ ∀ n s, p.length = some n → w = .text s → (s.length : Int) ≤ n

/-- Every argument given is one of its parameter. -/
def Arguments (ps : List Parameter) (env : Env) : Prop :=
  ∀ q p v, ps.find? (·.name == q) = some p → lookup env q = some v → Argued p v

/-- A range the gate accepts is of a decimal, or of whole numbers with both
bounds in it. -/
theorem bounded_type {t : TypeRef} {r : Range} (h : Ranges.Bounded t r) :
    t = decT ∨ (t = intT ∧ ofRange r = ⟨r.min, r.max⟩) := by
  unfold Ranges.Bounded Qed.Types.bounds at h
  cases t with
  | PrimTypeRef p =>
    simp only at h
    split at h
    next hd => exact .inl (by subst hd; rfl)
    next =>
      split at h
      next hi =>
        obtain ⟨⟨⟨⟨hp, hd⟩, hm⟩, hx⟩, hu⟩ := hi
        refine .inr ⟨by subst hp; rfl, ?_⟩
        have hs : r.scale = 1 := by
          unfold Qed.Types.Range.scale
          rw [Option.isNone_iff_eq_none.mp hd]; rfl
        unfold ofRange
        rw [Option.isNone_iff_eq_none.mp hu, hs, hm, hx]
        simp
      next => cases h
  | _ => simp at h

/-! ## The state of an object fits the bounds of its class -/

/-- The context of the transition, as the gate checks it. -/
abbrev ctxOf (m : Model) (c : Class) (t : Transition) : Ctx := transitionCtx m (c, t)

/-- The ranges of an event's parameters are ones the gate accepts. -/
theorem param_bounded {m : Model} (hs : Spec m) {c : Class} {t : Transition}
    (ht : (c, t) ∈ classTransitions m) {p : Parameter} (hp : p ∈ t.event.params.toList) {r : Range}
    (hr : p.range = some r) : Ranges.Bounded p.type r := by
  obtain ⟨_, _, _, _, hR, _⟩ := hs
  exact (hR.2.1 (t, p) (List.mem_flatMap.mpr ⟨(c, t), ht, List.mem_map.mpr ⟨p, hp, rfl⟩⟩) r hr).1

theorem state_fits {m : Model} (hs : Spec m) {c : Class} {t : Transition}
    (ht : (c, t) ∈ classTransitions m) {o : Obj} (ho : Valid m c o) {env : Env}
    (ha : Arguments t.event.params.toList env)
    (hr : ∀ p ∈ t.event.params.toList, inRange p.range (lookup env p.name) = true) :
    Fits (ctxBounds (ctxOf m c t)) (stateOf o none env) := by
  -- A bound of an attribute is one of a declared range.
  have found : ∀ {a : Id} {i : Ranges.Iv}, Ranges.attrBounds (attrsOf m c) a = some i →
      ∃ x r, attrOf m c a = some x ∧ x.type ≠ decT ∧ x.range = some r ∧ i = ofRange r := by
    intro a i h
    simp only [Ranges.attrBounds, Option.bind_eq_some_iff] at h
    obtain ⟨x, hx, h⟩ := h
    unfold rangeOf at h
    split at h
    · cases h
    next hd =>
      simp only [Option.bind_eq_some_iff] at h
      obtain ⟨r, hr, h⟩ := h
      split at h
      · cases h
      · cases h; exact ⟨x, r, hx, hd, hr, rfl⟩
  have inIv : ∀ {t : TypeRef} {r : Range} {w : RVal}, t ≠ decT → InRange t r w →
      w.isIn (ofRange r) := by
    intro t r w hd h
    unfold InRange at h
    simpa only [hd, ↓reduceIte] using h
  have getv : ∀ {a : Id} {w : RVal}, (stateOf o none env).attr a = some w →
      ∃ v, o.get a = some v ∧ conv v = some w := by
    intro a w h
    simpa only [stateOf, Option.bind_eq_some_iff] using h
  -- A value of an attribute, single as it is no list.
  have attrKeeps : ∀ {a : Id} {x : Attribute} {w : RVal}, attrOf m c a = some x →
      (stateOf o none env).attr a = some w →
      (∀ r', x.range = some r' → InRange x.type r' w)
        ∧ ∀ n s, x.length = some n → w = .text s → (s.length : Int) ≤ n := by
    intro a x w hx hw
    obtain ⟨v, hv, hc⟩ := getv hw
    by_cases hu : x.multiplicity.upper = some 1
    · obtain ⟨w', hw', h⟩ := ho.single a x v hx hu hv
      rw [hc] at hw'; cases hw'; exact h
    · obtain ⟨xs, hl, _⟩ := ho.many a x hx hu
      rw [hv] at hl; cases hl; cases hc
  have listKeeps : ∀ {a : Id} {x : Attribute} {ys : List RVal}, attrOf m c a = some x →
      (stateOf o none env).list a = some ys →
      x.multiplicity.upper ≠ some 1 → (∀ w ∈ ys, ∀ r', x.range = some r' → InRange x.type r' w)
        ∧ x.multiplicity.lower ≤ ys.length
        ∧ ∀ n, x.multiplicity.upper = some n → (ys.length : Int) ≤ n := by
    intro a x ys hx hl hu
    obtain ⟨xs, hg, hk, h1, h2⟩ := ho.many a x hx hu
    simp only [stateOf, hg] at hl
    rw [convAll_length hl]
    refine ⟨fun w hw r' hr' => ?_, h1, h2⟩
    obtain ⟨v, hv, hc⟩ := convAll_mem hl w hw
    obtain ⟨w', hw', h, _⟩ := hk v hv
    rw [hc] at hw'; cases hw'; exact h r' hr'
  have argKeeps : ∀ {q : String} {p : Parameter} {w : RVal},
      t.event.params.toList.find? (·.name == q) = some p → (stateOf o none env).param q = some w →
      (∀ r', p.range = some r' → InRange p.type r' w)
        ∧ ∀ n s, p.length = some n → w = .text s → (s.length : Int) ≤ n := by
    intro q p w hp hw
    simp only [stateOf, Option.bind_eq_some_iff] at hw
    obtain ⟨v, hv, hc⟩ := hw
    obtain ⟨w', hw', hi, hd, hl⟩ := ha q p v hp hv
    rw [hc] at hw'; cases hw'
    refine ⟨fun r' hr' => ?_, hl⟩
    have hmem := List.mem_of_find?_eq_some hp
    rcases bounded_type (param_bounded hs ht hmem hr') with hdec | ⟨hint, hb⟩
    · exact hd r' hdec hr'
    · obtain ⟨n, rfl⟩ := hi hint
      cases hc
      have hn : p.name = q := by simpa using List.find?_some hp
      have := hr p hmem
      rw [hr', hn, hv] at this
      simp only [inRange, decide_eq_true_eq] at this
      unfold InRange
      rw [hint, ite_eq_right (by decide), hb]
      exact ⟨n, rfl, this⟩
  exact {
    attr := by
      intro a i w hi hw
      obtain ⟨x, r, hx, hd, hr', rfl⟩ := found hi
      exact inIv hd ((attrKeeps hx hw).1 r hr')
    param := by
      intro q i w hi hw
      simp only [ctxBounds, Ranges.paramBounds, Option.bind_eq_some_iff] at hi
      obtain ⟨p, hp, hi⟩ := hi
      unfold rangeOf at hi
      split at hi
      · cases hi
      next hd =>
        simp only [Option.bind_eq_some_iff] at hi
        obtain ⟨r, hr', hi⟩ := hi
        split at hi
        · cases hi
        · cases hi; exact inIv hd ((argKeeps hp hw).1 r hr')
    count := by
      intro a i xs hi hxs
      simp only [ctxBounds, Ranges.countBounds, Option.bind_eq_some_iff] at hi
      obtain ⟨x, hx, hi⟩ := hi
      split at hi
      next n hn =>
        split at hi
        next h1 =>
          cases hi
          obtain ⟨_, h2, h3⟩ := listKeeps (a := a) hx hxs (by rw [hn]; simpa using h1)
          exact ⟨h2, h3 n hn⟩
        next => cases hi
      next => cases hi
    elem := by
      intro a i xs hi hxs w hw
      simp only [ctxBounds, Ranges.elemBounds, Option.bind_eq_some_iff] at hi
      obtain ⟨x, hx, hi⟩ := hi
      split at hi
      next hu =>
        unfold rangeOf at hi
        split at hi
        · cases hi
        next hd =>
          simp only [Option.bind_eq_some_iff] at hi
          obtain ⟨r, hr', hi⟩ := hi
          split at hi
          · cases hi
          · cases hi; exact inIv hd ((listKeeps (a := a) hx hxs hu).1 w hw r hr')
      next => cases hi
    len := by
      intro a i s hi hw
      simp only [ctxBounds, Ranges.lenBounds, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hi
      obtain ⟨x, hx, n, hn, rfl⟩ := hi
      exact ⟨Int.natCast_nonneg _, (attrKeeps (a := a) hx hw).2 n s hn rfl⟩
    plen := by
      intro q i s hi hw
      simp only [ctxBounds, Ranges.plenBounds, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hi
      obtain ⟨p, hp, n, hn, rfl⟩ := hi
      exact ⟨Int.natCast_nonneg _, (argKeeps hp hw).2 n s hn rfl⟩
    exprs := by intro e i w h; cases h
    result := by intro o args i w _ h; cases h
    member := by intro o a i w _ h; cases h
    memberLen := by intro o a i s _ h; cases h
    dattr := by
      intro a i w hi hw
      simp only [ctxBounds, Ranges.attrDecs, Option.bind_eq_some_iff] at hi
      obtain ⟨x, hx, hi⟩ := hi
      unfold Ranges.decOf at hi
      split at hi
      next hd =>
        simp only [Option.map_eq_some_iff] at hi
        obtain ⟨r, hr', rfl⟩ := hi
        have := (attrKeeps (a := a) hx hw).1 r hr'
        unfold InRange at this
        simpa only [hd, ↓reduceIte] using this
      next => cases hi
    dparam := by
      intro q i w hi hw
      simp only [ctxBounds, Ranges.paramDecs, Option.bind_eq_some_iff] at hi
      obtain ⟨p, hp, hi⟩ := hi
      unfold Ranges.decOf at hi
      split at hi
      next hd =>
        simp only [Option.map_eq_some_iff] at hi
        obtain ⟨r, hr', rfl⟩ := hi
        have := (argKeeps hp hw).1 r hr'
        unfold InRange at this
        simpa only [hd, ↓reduceIte] using this
      next => cases hi
    delem := by
      intro a i xs hi hxs w hw
      simp only [ctxBounds, Ranges.elemDecs, Option.bind_eq_some_iff] at hi
      obtain ⟨x, hx, hi⟩ := hi
      split at hi
      next hu =>
        unfold Ranges.decOf at hi
        split at hi
        next hd =>
          simp only [Option.map_eq_some_iff] at hi
          obtain ⟨r, hr', rfl⟩ := hi
          have := (listKeeps (a := a) hx hxs hu).1 w hw r hr'
          unfold InRange at this
          simpa only [hd, ↓reduceIte] using this
        next => cases hi
      next => cases hi
    dresult := by intro o args i w _ h; cases h }

/-! ## Values set are single values -/

theorem convAll_get : ∀ {xs : List Val} {ys : List RVal}, convAll xs = some ys → ∀ v ∈ xs,
    ∃ w, conv v = some w
  | [], _, _, v, hv => by cases hv
  | x :: xs, ys, h, v, hv => by
    simp only [convAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨z, hz, zs, hzs, _⟩ := h
    cases hv with
    | head => exact ⟨z, hz⟩
    | tail _ hv => exact convAll_get hzs v hv

/-- A typed expression gives a single value, never a list. -/
theorem evalE_single {m : Model} {c : Class} {o : Obj} (ho : Valid m c o) :
    ∀ (e : Expr), modelled e = true → ∀ {Γ : Ctx} {τ : TypeRef}, HasType Γ e τ →
      Γ.attrs = attrsOf m c → ∀ {env : Env},
      (∀ q p v, Γ.params.find? (·.name == q) = some p → lookup env q = some v → ∃ w, conv v = some w) →
      ∀ {v : Val}, evalE o none env e = some v → ∃ w, conv v = some w := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | BoolLit _ | IntLit _ | StringLit _ | EnumLit _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE, Option.some.injEq] at h
    subst h; exact ⟨_, rfl⟩
  | AttrRef a =>
    intro _ Γ τ hT hΓ env _ v h
    cases hT with
    | attr ht =>
      unfold Ctx.attrType at ht
      split at ht
      next x hx =>
        split at ht
        next hu =>
          rw [hΓ] at hx
          obtain ⟨w, hw, _⟩ := ho.single a x v hx hu h
          exact ⟨w, hw⟩
        next => cases ht
      next => cases ht
  | ParamRef p =>
    intro _ Γ τ hT _ env hp v h
    cases hT with
    | param ht =>
      simp only [Ctx.paramType, Option.map_eq_some_iff] at ht
      obtain ⟨q, hq, _⟩ := ht
      exact hp p q v hq h
  | Before a => intro _ Γ τ _ _ env _ v h; simp [evalE] at h
  | Count a =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    unfold count at h
    split at h
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
    next => cases h
  | Sum a =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    unfold total at h
    split at h
    next => simp only [Option.map_eq_some_iff] at h; obtain ⟨_, _, rfl⟩ := h; exact ⟨_, rfl⟩
    next => cases h
  | Extreme a x k =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    unfold pick at h
    split at h
    next =>
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨ns, _, h⟩ := h
      cases ns <;> subst h <;> exact ⟨_, rfl⟩
    next => cases h
  | EndOf a x =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    unfold item at h
    split at h
    next xs hg =>
      obtain ⟨ys, hys⟩ := valid_flat ho a xs hg
      refine convAll_get hys v ?_
      split at h
      · exact List.mem_of_getLast? h
      · exact List.mem_of_mem_head? h
    next => cases h
  | Unary op x _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE, Option.bind_eq_some_iff] at h
    obtain ⟨u, _, h⟩ := h
    cases op <;> cases u <;>
      simp only [Procedures.unary, op1, Option.some.injEq, reduceCtorEq] at h <;> subst h <;>
      exact ⟨_, rfl⟩
  | Binary op l r _ _ =>
    intro hm Γ τ _ _ env _ v h
    simp only [modelled, Bool.and_eq_true] at hm
    have ne : ∀ {x : BinaryOp}, (op != x) = true → op ≠ x := by
      intro x h e; subst e; cases op <;> exact absurd h (by decide)
    obtain ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, _⟩, _⟩ := hm
    have he : evalE o none env (.Binary op l r)
        = bin (Procedures.binary op) (evalE o none env l) (evalE o none env r) := by
      have h1 := ne h1
      have h2 := ne h2
      cases op <;> first | rfl | contradiction
    rw [he] at h
    unfold bin at h
    split at h
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
    next =>
      split at h
      next =>
        obtain ⟨_, _, w, _, _, hw, _⟩ := op2_valOp (ne h1) (ne h2) (ne h3) (ne h4) h
        exact ⟨w, hw⟩
      next => cases h
  | Length t _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    unfold length at h
    split at h
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
    next => cases h
  | Convert e u f _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    split at h
    next a _ =>
      cases a <;> simp only [Procedures.binary, op2, Option.some.injEq, reduceCtorEq] at h
      subst h; exact ⟨_, rfl⟩
    next => cases h
  | Formula e ih =>
    intro hm Γ τ hT hΓ env hp v h
    cases hT with
    | formula ht => exact ih hm ht hΓ hp h
  | Contains t p _ _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    unfold contains at h
    split at h
    next => simp only [Option.some.injEq] at h; subst h; exact ⟨_, rfl⟩
    next => cases h
  | Exists x a b _ | ForAll x a b _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    split at h
    next => simp only [Option.map_eq_some_iff] at h; obtain ⟨_, _, rfl⟩ := h; exact ⟨_, rfl⟩
    next => cases h
  | Accumulate x a b _ =>
    intro _ Γ τ _ _ env _ v h
    simp only [evalE] at h
    split at h
    next =>
      simp only [sumOf, Option.map_eq_some_iff] at h
      obtain ⟨_, _, rfl⟩ := h; exact ⟨_, rfl⟩
    next => cases h
  | Choice cd a b _ iha ihb =>
    intro hm Γ τ hT hΓ env hp v h
    simp only [modelled, Bool.and_eq_true] at hm
    cases hT with
    | choice _ ha hb =>
      simp only [evalE] at h
      unfold choose at h
      split at h
      next => exact iha hm.1.2 ha hΓ hp h
      next => exact ihb hm.2 hb hΓ hp h
      next => cases h
  | Repeat x s st u n ihs ihst _ =>
    intro hm Γ τ hT hΓ env hp v h
    simp only [modelled, Bool.and_eq_true] at hm
    cases hT with
    | repeat_ hs hst _ =>
      simp only [evalE, Option.bind_eq_some_iff] at h
      obtain ⟨x0, hx0, h⟩ := h
      have go : ∀ (k : Nat) (a : Val), (∃ w, conv a = some w) →
          rounds (fun y => evalE o none ((x, y) :: env) u) (fun y => evalE o none ((x, y) :: env) st)
            k a = some v → ∃ w, conv v = some w := by
        intro k
        induction k with
        | zero => intro a ha hr; simp only [rounds, Option.some.injEq] at hr; subst hr; exact ha
        | succ k ih =>
          intro a ha hr
          cases a <;> simp only [rounds, reduceCtorEq] at hr
          split at hr
          next => simp only [Option.some.injEq] at hr; subst hr; exact ha
          next =>
            simp only [Option.bind_eq_some_iff] at hr
            obtain ⟨y, hy, hr⟩ := hr
            refine ih y (ihst hm.1.2 hst hΓ ?_ hy) hr
            intro q p z hq hz
            simp only [Ctx.bindInt, List.find?_cons] at hq
            simp only [lookup, List.find?_cons] at hz
            by_cases hqx : x = q
            · subst hqx
              simp only [beq_self_eq_true, Option.map_some, Option.some.injEq] at hz
              subst hz; exact ⟨_, rfl⟩
            · have hne : (x == q) = false := by simp [hqx]
              simp only [hne] at hq hz
              exact hp q p z hq hz
          next => cases hr
      exact go n.toNat x0 (ihs hm.1.1 hs hΓ hp hx0) h
  | _ => intros; rename_i hm _ _ _ _ _ _ _ _; simp [modelled] at hm

end Qed.Safety
