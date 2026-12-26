/-
What an accepted model's machines do: every event leaves a valid object
valid.

The gate's rules are each about one part of a model: an effect, a call, a
list update. This file puts them together, on what runs. `Valid` says of an
object that its values lie within the ranges, the lengths and the list sizes
of its class. `step_valid`: when the gate accepts the model, whatever event is
fired (`Qed.Refinement.fire`, the semantics the simulator runs back to back
with, and which the procedures of fixed-size targets refine), with whatever
arguments of the parameters' types, the object is valid after it. With
`new_valid`, every object a machine can reach is valid (`reached_valid`), and
meets the rules of its class (`reached_rules`).

What is assumed is what lies outside the model, and is said in the
hypotheses: the arguments have the types of the parameters (their ranges are
checked by the event itself), and the operations a target binds to a library
keep their contracts (`Kept`). The expressions are those fixed-size targets
hold (`Agreement.modelled`).
-/
import Qed.Safety.State

namespace Qed.Safety
open Qed Qed.IR Qed.Expressions Qed.Refinement Qed.Agreement
open Qed.Ranges (Fits ctxBounds InRange rangeOf ofRange GuardHolds)

/-! ## What a transition does -/

/-- Every expression of a transition is one fixed-size targets hold. -/
def modelledT (t : Transition) : Prop := ∀ e ∈ Procedures.exprs t, modelled e = true

theorem isTrue_eq {v : Option Val} (h : Refinement.isTrue v = true) : v = some (.bool true) := by
  unfold Refinement.isTrue at h
  split at h
  · rfl
  · cases h

theorem valid_set {m : Model} {c : Class} {o : Obj} (ho : Valid m c o) {a : Id} {x : Attribute}
    {v : Val} (hx : attrOf m c a = some x) (hu : x.multiplicity.upper = some 1)
    (hv : KeepsAttr x v) : Valid m c (Refinement.set o a v) where
  single := by
    intro b y u hy hy1 hg
    simp only [Refinement.set] at hg
    split at hg
    next h =>
      have h : b = a := by simpa using h
      subst h
      rw [hx] at hy; cases hy
      simp only [Option.some.injEq] at hg
      subst hg; exact hv
    next => exact ho.single b y u hy hy1 hg
  many := by
    intro b y hy hyu
    have hne : (b == a) = false := by
      by_cases h : b = a
      · subst h; rw [hx] at hy; cases hy; exact absurd hu hyu
      · simp [h]
    simp only [Refinement.set, hne]
    exact ho.many b y hy hyu
  other := by
    intro b hb xs hg
    have hne : (b == a) = false := by
      by_cases h : b = a
      · subst h; rw [hx] at hb; cases hb
      · simp [h]
    simp only [Refinement.set, hne] at hg
    exact ho.other b hb xs hg
  state := ho.state

/-- A value set to a single attribute of the class, within its bounds. -/
def Settable (m : Model) (c : Class) (a : Id) (v : Val) : Prop :=
  ∃ x, attrOf m c a = some x ∧ x.multiplicity.upper = some 1 ∧ KeepsAttr x v

/-- The lists of the class are the same in both objects. -/
def SameLists (m : Model) (c : Class) (o n : Obj) : Prop :=
  ∀ a x, attrOf m c a = some x → x.multiplicity.upper ≠ some 1 → n.get a = o.get a

theorem same_set {m : Model} {c : Class} {o : Obj} {a : Id} {v : Val} (h : Settable m c a v) :
    SameLists m c o (Refinement.set o a v) := by
  obtain ⟨x, hx, hu, _⟩ := h
  intro b y hy hyu
  have hne : (b == a) = false := by
    by_cases h : b = a
    · subst h; rw [hx] at hy; cases hy; exact absurd hu hyu
    · simp [h]
  simp only [Refinement.set, hne]; rfl

theorem writes_valid {m : Model} {c : Class} : ∀ (ws : List (Id × Option Val)) (o n : Obj),
    (∀ a v, (a, some v) ∈ ws → Settable m c a v) → Valid m c o → applyWrites o ws = some n →
    Valid m c n ∧ SameLists m c o n
  | [], o, n, _, ho, h => by
    simp only [applyWrites, Option.some.injEq] at h
    subst h; exact ⟨ho, fun _ _ _ _ => rfl⟩
  | (a, some v) :: ws, o, n, hw, ho, h => by
    simp only [applyWrites] at h
    have hs := hw a v (List.mem_cons_self ..)
    have hv : Valid m c (Refinement.set o a v) := by
      obtain ⟨x, hx, hu, hk⟩ := hs; exact valid_set ho hx hu hk
    obtain ⟨h1, h2⟩ := writes_valid ws _ n (fun b u hb => hw b u (List.mem_cons_of_mem _ hb)) hv h
    exact ⟨h1, fun b y hy hu => (h2 b y hy hu).trans (same_set hs b y hy hu)⟩
  | (_, none) :: _, _, _, _, _, h => by simp [applyWrites] at h

theorem calls_valid {m : Model} {c : Class} {w : World} : ∀ (cs : List (Id × Id × Option (List Val) × Bool))
    (o n : Obj), (∀ a op args r v, (a, op, some args, r) ∈ cs → w.call op args = some (some v) →
      Settable m c a v) → Valid m c o → applyCalls w o cs = (none, n) → Valid m c n
  | [], o, n, _, ho, h => by
    simp only [applyCalls, Prod.mk.injEq, true_and] at h
    subst h; exact ho
  | (a, op, some args, r) :: cs, o, n, hc, ho, h => by
    simp only [applyCalls] at h
    cases hr : applyCalls w o cs with
    | mk q k =>
      rw [hr] at h
      cases hw : w.call op args with
      | none => simp [hw] at h
      | some u =>
        cases u with
        | none => rw [hw] at h; cases r <;> simp at h
        | some v =>
          rw [hw] at h
          simp only [Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          have hk := calls_valid cs o k (fun a' op' args' r' v' hm =>
            hc a' op' args' r' v' (List.mem_cons_of_mem _ hm)) ho hr
          obtain ⟨x, hx, hu, hv⟩ := hc a op args r v (List.mem_cons_self ..) hw
          exact valid_set hk hx hu hv
  | (_, _, none, _) :: _, _, _, _, _, h => by simp [applyCalls] at h

/-- An update adds a value or takes none. -/
def Shaped (u : ListUpdate) : Prop :=
  (u.op = .Append ∧ ∃ e, u.value = some e) ∨ (u.op = .Clear ∧ u.value = none)

/-- How many values the updates add to a list. -/
def added (a : Id) (us : List ListUpdate) : Int :=
  (us.filter fun u => u.target == a && u.op == .Append).length

def refill (a : Id) (s : Option Int) (us : List ListUpdate) : Option Int :=
  us.foldl (fun k u =>
    if u.target = a then
      match u.op with
      | .Clear => some 0
      | .Append => k.map (· + 1)
    else k) s

/-- What the updates of a transition make of one list: its values, how many
at most, and how many at least. -/
theorem updates_list {w : World} {f : Expr → Option Val} {a : Id} {K : Val → Prop} :
    ∀ (us : List ListUpdate) (o n : Obj), (∀ u ∈ us, Shaped u) →
      (∀ u ∈ us, u.target = a → ∀ e v, u.value = some e → f e = some v → K v) →
      applyUpdates w o (us.map fun u => (u.target, u.value.map f)) = some n →
      ∀ xs, o.get a = some (.list xs) → (∀ v ∈ xs, K v) →
      ∀ s : Option Int, (∀ k, s = some k → k ≤ xs.length) →
      ∃ ys, n.get a = some (.list ys) ∧ (∀ v ∈ ys, K v)
        ∧ (ys.length : Int) ≤ xs.length + added a us
        ∧ (∀ k, refill a s us = some k → k ≤ ys.length)
        ∧ (refill a s us = none → xs.length ≤ ys.length)
  | [], o, n, _, _, h, xs, hx, hk, s, hs => by
    simp only [List.map_nil, applyUpdates, Option.some.injEq] at h
    subst h
    exact ⟨xs, hx, hk, by simp [added], hs, fun _ => Nat.le_refl _⟩
  | u :: us, o, n, hsh, hK, h, xs, hx, hk, s, hs => by
    have hsh' := fun v hv => hsh v (List.mem_cons_of_mem _ hv)
    have hK' := fun v hv => hK v (List.mem_cons_of_mem _ hv)
    have get_set : ∀ (b : Id) (v : Val), (Refinement.set o b v).get a = if a == b then some v else o.get a :=
      fun _ _ => rfl
    rcases hsh u (List.mem_cons_self ..) with ⟨hop, e, he⟩ | ⟨hop, he⟩
    · simp only [List.map_cons, he, Option.map_some] at h
      cases hv : f e with
      | none => rw [hv] at h; simp [applyUpdates] at h
      | some v =>
        rw [hv] at h
        simp only [applyUpdates] at h
        split at h
        next zs hz =>
          split at h
          next =>
            by_cases ha : u.target = a
            · rw [ha, hx] at hz
              cases hz
              rw [ha] at h
              have hg : (Refinement.set o a (.list (xs ++ [v]))).get a = some (.list (xs ++ [v])) := by
                rw [get_set]; simp
              have hkv := hK u (List.mem_cons_self ..) ha e v he hv
              obtain ⟨ys, h1, h2, h3, h4, h5⟩ := updates_list us _ n hsh' hK' h (xs ++ [v]) hg
                (by intro z hz; rcases List.mem_append.mp hz with hz | hz
                    · exact hk z hz
                    · rw [List.mem_singleton.mp hz]; exact hkv)
                (s.map (· + 1)) (by
                  intro k hk'
                  simp only [Option.map_eq_some_iff] at hk'
                  obtain ⟨k', hk', rfl⟩ := hk'
                  have := hs k' hk'; simp; omega)
              have hr : refill a s (u :: us) = refill a (s.map (· + 1)) us := by
                simp [refill, ha, hop]
              have hadd : added a (u :: us) = added a us + 1 := by
                unfold added
                rw [List.filter_cons]
                have : (u.target == a && u.op == .Append) = true := by rw [ha, hop]; simp; rfl
                rw [ite_eq_left this]; simp
              refine ⟨ys, h1, h2, ?_, by rw [hr]; exact h4, ?_⟩
              · rw [hadd]; simp at h3; omega
              · rw [hr]; intro hn; have := h5 hn; simp at this; omega
            · have hg : (Refinement.set o u.target (.list (zs ++ [v]))).get a = some (.list xs) := by
                rw [get_set]; simp [Ne.symm ha, hx]
              obtain ⟨ys, h1, h2, h3, h4, h5⟩ := updates_list us _ n hsh' hK' h xs hg hk s hs
              have hr : refill a s (u :: us) = refill a s us := by simp [refill, ha]
              have hadd : added a (u :: us) = added a us := by
                unfold added; rw [List.filter_cons]; simp [ha]
              exact ⟨ys, h1, h2, by rw [hadd]; exact h3, by rw [hr]; exact h4, by rw [hr]; exact h5⟩
          next => cases h
        next => cases h
    · simp only [List.map_cons, he, Option.map_none, applyUpdates] at h
      by_cases ha : u.target = a
      · rw [ha] at h
        have hg : (Refinement.set o a (.list [])).get a = some (.list []) := by rw [get_set]; simp
        obtain ⟨ys, h1, h2, h3, h4, h5⟩ := updates_list us _ n hsh' hK' h [] hg
          (by intro z hz; cases hz) (some 0) (by intro k hk'; cases hk'; simp)
        have hr : refill a s (u :: us) = refill a (some 0) us := by simp [refill, ha, hop]
        have hadd : added a (u :: us) = added a us := by
          unfold added; rw [List.filter_cons]
          have : (u.target == a && u.op == .Append) = false := by rw [hop]; simp; intro _; rfl
          rw [this]; simp
        -- After a clearing the count is known.
        have some_ : ∀ (vs : List ListUpdate) (k : Int), refill a (some k) vs ≠ none := by
          intro vs
          induction vs with
          | nil => intro k h; cases h
          | cons z zs ih =>
            intro k
            by_cases hz : z.target = a
            · cases hzo : z.op with
              | Append =>
                have : refill a (some k) (z :: zs) = refill a (some (k + 1)) zs := by
                  simp [refill, hz, hzo]
                rw [this]; exact ih _
              | Clear =>
                have : refill a (some k) (z :: zs) = refill a (some 0) zs := by
                  simp [refill, hz, hzo]
                rw [this]; exact ih _
            · have : refill a (some k) (z :: zs) = refill a (some k) zs := by simp [refill, hz]
              rw [this]; exact ih _
        refine ⟨ys, h1, h2, ?_, by rw [hr]; exact h4, ?_⟩
        · rw [hadd]; simp at h3; omega
        · rw [hr]; intro hn; exact absurd hn (some_ us 0)
      · have hg : (Refinement.set o u.target (.list [])).get a = some (.list xs) := by
          rw [get_set]; simp [Ne.symm ha, hx]
        obtain ⟨ys, h1, h2, h3, h4, h5⟩ := updates_list us _ n hsh' hK' h xs hg hk s hs
        have hr : refill a s (u :: us) = refill a s us := by simp [refill, ha]
        have hadd : added a (u :: us) = added a us := by
          unfold added; rw [List.filter_cons]; simp [ha]
        exact ⟨ys, h1, h2, by rw [hadd]; exact h3, by rw [hr]; exact h4, by rw [hr]; exact h5⟩

/-- What no update names stays, and so does the state. -/
theorem updates_other {w : World} {f : Expr → Option Val} : ∀ (us : List ListUpdate) (o n : Obj),
    applyUpdates w o (us.map fun u => (u.target, u.value.map f)) = some n →
    n.state = o.state ∧ ∀ a, (∀ u ∈ us, u.target ≠ a) → n.get a = o.get a
  | [], o, n, h => by
    simp only [List.map_nil, applyUpdates, Option.some.injEq] at h
    subst h; exact ⟨rfl, fun _ _ => rfl⟩
  | u :: us, o, n, h => by
    have step : ∀ v, applyUpdates w (Refinement.set o u.target v) (us.map fun u => (u.target, u.value.map f)) = some n →
        n.state = o.state ∧ ∀ a, (∀ z ∈ u :: us, z.target ≠ a) → n.get a = o.get a := by
      intro v h
      obtain ⟨h1, h2⟩ := updates_other us _ n h
      refine ⟨h1, fun a ha => ?_⟩
      rw [h2 a fun z hz => ha z (List.mem_cons_of_mem _ hz)]
      have : (a == u.target) = false := by simp [Ne.symm (ha u (List.mem_cons_self ..))]
      simp only [Refinement.set, this]; rfl
    simp only [List.map_cons] at h
    cases hv : u.value.map f with
    | none => rw [hv] at h; exact step _ h
    | some x =>
      rw [hv] at h
      cases x with
      | none => simp [applyUpdates] at h
      | some v =>
        simp only [applyUpdates] at h
        split at h
        next =>
          split at h
          next => exact step _ h
          next => cases h
        next => cases h

/-! ## An event leaves a valid object valid -/

/-- The operations the world gives keep their contracts: each result is a
value the contract of the operation allows. Library operations do, by
`Library.body_meets`; those of a target's libraries are checked or assumed
there. -/
def Kept (m : Model) (w : World) : Prop :=
  ∀ id op args v, Bridges.opOf m id = some op → w.call id args = some (some v) →
    ∃ u, conv v = some u ∧ Bridges.Allowed op u

theorem params_scalar {ps : List Parameter} {env : Env} (ha : Arguments ps env) :
    ∀ q p v, ps.find? (·.name == q) = some p → lookup env q = some v → ∃ w, conv v = some w := by
  intro q p v hp hv
  obtain ⟨w, hw, _⟩ := ha q p v hp hv
  exact ⟨w, hw⟩

/-- **A transition taken leaves a valid object valid.** -/
theorem runT_valid {m : Model} (hs : Spec m) {c : Class} {t : Transition}
    (ht : (c, t) ∈ classTransitions m) (hm : modelledT t) {w : World} (hw : Kept m w) {o : Obj}
    (ho : Valid m c o) {env : Env} (ha : Arguments t.event.params.toList env)
    (hr : ∀ p ∈ t.event.params.toList, inRange p.range (lookup env p.name) = true)
    (hg : guardHolds o env t.guard = true) : Valid m c (runT w o env t).2 := by
  have hfit := state_fits hs ht ho ha hr
  obtain ⟨_, _, hmachines, hexpr, hranges, hlists, hbridges, _⟩ := hs
  have hflat := valid_flat ho
  have mem : ∀ {e : Expr}, (e ∈ t.guard.toList ∨ (∃ a ∈ t.effect.toList, a.value = e)
      ∨ (∃ u ∈ t.updates.toList, u.value = some e)) → modelled e = true := by
    intro e he
    apply hm
    unfold Procedures.exprs
    simp only [List.mem_append, List.mem_map, List.mem_filterMap]
    rcases he with he | ⟨a, ha, he⟩ | ⟨u, hu, he⟩
    · exact .inl (.inl (.inl (.inl he)))
    · exact .inl (.inl (.inl (.inr ⟨a, ha, he⟩)))
    · exact .inl (.inl (.inr ⟨u, hu, he⟩))
  -- The condition holds in the state of the object.
  have hguard : GuardHolds (stateOf o none env) t.guard := by
    cases hgd : t.guard with
    | none => trivial
    | some g =>
      rw [hgd] at hg
      exact evalE_eval hflat g (mem (.inl (by rw [hgd]; exact List.mem_singleton_self _))) env _ _
        (isTrue_eq hg) rfl
  have hattrs : (ctxOf m c t).attrs = attrsOf m c := rfl
  have single_of : ∀ {a : Id} {τ : TypeRef}, (ctxOf m c t).attrType a = some τ →
      ∃ x, attrOf m c a = some x ∧ x.multiplicity.upper = some 1 := by
    intro a τ h
    unfold Ctx.attrType at h
    split at h
    next x hx => split at h
                 next hu => exact ⟨x, hx, hu⟩
                 next => cases h
    next => cases h
  have list_of : ∀ {a : Id} {x : Attribute}, (ctxOf m c t).listAttr a = some x →
      attrOf m c a = some x ∧ x.multiplicity.upper ≠ some 1 := by
    intro a x h
    unfold Ctx.listAttr at h
    split at h
    next y hy => split at h
                 next hu => cases h; exact ⟨hy, hu⟩
                 next => cases h
    next => cases h
  have range_of : ∀ {a : Id} {x : Attribute} {r : Range}, attrOf m c a = some x →
      x.range = some r → Ranges.rangeFor (ctxOf m c t) a = some (x.type, r) := by
    intro a x r hx hr
    show ((attrsOf m c).find? (·.id == a)).bind _ = _
    unfold attrOf at hx
    rw [hx]; simp [hr]
  have length_of : ∀ {a : Id} {x : Attribute} {n : Int}, attrOf m c a = some x →
      x.length = some n → Lists.lengthOf (ctxOf m c t) a = some n := by
    intro a x n hx hn
    show ((attrsOf m c).find? (·.id == a)).bind _ = _
    unfold attrOf at hx
    rw [hx]; exact hn
  -- Values set.
  have hwrites : ∀ a v, (a, some v) ∈ (t.effect.toList.map fun a => (a.target, evalE o none env a.value)) →
      Settable m c a v := by
    intro a v h
    obtain ⟨e, he, heq⟩ := List.mem_map.mp h
    simp only [Prod.mk.injEq] at heq
    obtain ⟨rfl, hv⟩ := heq
    have hq : (c, t, e) ∈ classAssignments m :=
      List.mem_flatMap.mpr ⟨(c, t), ht, List.mem_map.mpr ⟨e, he, rfl⟩⟩
    obtain ⟨τ, σ, hτ, hT, _⟩ := hexpr.2.2.1 _ hq
    obtain ⟨x, hx, hu⟩ := single_of hτ
    have hmod := mem (.inr (.inl ⟨e, he, rfl⟩))
    obtain ⟨u, hu'⟩ := evalE_single ho e.value hmod hT hattrs (params_scalar ha) hv
    have hval := evalE_eval hflat e.value hmod env v u hv hu'
    refine ⟨x, hx, hu, u, hu', fun r hr' => ?_, fun n s hn hs' => ?_⟩
    · exact hranges.2.2.2.1 _ hq x.type r (range_of hx hr') _ hfit hguard u hval
    · subst hs'
      exact hlists.2.2.2.2.2.2.1 _ hq n (length_of hx hn) _ hfit hguard s hval
  -- Lists changed.
  have upd : ∀ {u : ListUpdate}, u ∈ t.updates.toList → (c, t, u) ∈ Lists.classUpdates m :=
    fun hu => List.mem_flatMap.mpr ⟨(c, t), ht, List.mem_map.mpr ⟨_, hu, rfl⟩⟩
  have hshape : ∀ u ∈ t.updates.toList, Shaped u ∧
      ∃ x, (ctxOf m c t).listAttr u.target = some x ∧
        ∀ e, u.value = some e → ∃ σ, HasType (ctxOf m c t) e σ := by
    intro u hu
    have h : Lists.UpdateTyped (ctxOf m c t) u := hlists.2.2.1 _ (upd hu)
    unfold Lists.UpdateTyped at h
    split at h
    next v hop hv =>
      obtain ⟨x, σ, hx, hT, _⟩ := h
      exact ⟨.inl ⟨hop, v, hv⟩, x, hx, fun e he => by rw [hv] at he; cases he; exact ⟨σ, hT⟩⟩
    next hop hv =>
      obtain ⟨x, hx⟩ := h
      exact ⟨.inr ⟨hop, hv⟩, x, hx, fun e he => by rw [hv] at he; cases he⟩
    next => exact h.elim
  have hupdates : ∀ {n k : Obj}, Valid m c n → SameLists m c o n →
      applyUpdates w n (t.updates.toList.map fun u => (u.target, u.value.map (evalE o none env)))
        = some k → Valid m c k := by
    intro n k hn hsame hk
    obtain ⟨hstate, hother⟩ := updates_other _ _ _ hk
    -- An attribute that is no list of the class is not updated.
    have untouched : ∀ {a : Id}, (∀ x, attrOf m c a = some x → x.multiplicity.upper = some 1) →
        k.get a = n.get a := by
      intro a h
      apply hother
      intro u hu he
      obtain ⟨_, x, hx, _⟩ := hshape u hu
      obtain ⟨h1, h2⟩ := list_of hx
      rw [he] at h1
      exact h2 (h x h1)
    refine ⟨fun a x v hx hu hv => ?_, fun a x hx hu => ?_, fun a ha' xs hxs => ?_, ?_⟩
    · rw [untouched fun y hy => by rw [hx] at hy; cases hy; exact hu] at hv
      exact hn.single a x v hx hu hv
    · obtain ⟨xs, hget, hkeep, hlow, hhigh⟩ := hn.many a x hx hu
      have hget0 : o.get a = some (.list xs) := by rw [← hsame a x hx hu]; exact hget
      obtain ⟨ys, h1, h2, h3, h4, h5⟩ := updates_list (K := KeepsAttr x) (a := a)
        t.updates.toList n k (fun u hu => (hshape u hu).1) (by
          intro u hu hta e v he hv
          obtain ⟨hsh, y, hy, hT⟩ := hshape u hu
          obtain ⟨σ, hT⟩ := hT e he
          have hop : u.op = .Append := by
            rcases hsh with ⟨h, _⟩ | ⟨_, h⟩
            · exact h
            · rw [h] at he; cases he
          have hmod := mem (.inr (.inr ⟨u, hu, he⟩))
          obtain ⟨z, hz⟩ := evalE_single ho e hmod hT hattrs (params_scalar ha) hv
          have hval := evalE_eval hflat e hmod env v z hv hz
          refine ⟨z, hz, fun r hr' => ?_, fun l s hl hs' => ?_⟩
          · exact hlists.2.2.2.2.2.1 _ (upd hu) e x.type r hop he
              (by rw [hta]; exact range_of hx hr') _ hfit hguard z hval
          · subst hs'
            exact hlists.2.2.2.2.2.2.2.1 _ (upd hu) e l hop he
              (by rw [hta]; exact length_of hx hl) _ hfit hguard s hval) hk xs hget hkeep none
          (by intro k hk; cases hk)
      have hlist : (ctxOf m c t).listAttr a = some x := by
        unfold Ctx.listAttr
        have : (ctxOf m c t).attrs.find? (·.id == a) = some x := hx
        rw [this]; simp [hu]
      refine ⟨ys, h1, h2, ?_, fun j hj => ?_⟩
      · -- As many as it always holds.
        cases hre : refill a none t.updates.toList with
        | none => have := h5 hre; omega
        | some j =>
          have h6 := h4 j hre
          -- Some update of the transition clears it.
          have hex : ∃ u ∈ t.updates.toList, u.target = a := by
            by_cases hex : ∃ u ∈ t.updates.toList, u.target = a
            · exact hex
            · exfalso
              have : ∀ (us : List ListUpdate), (∀ u ∈ us, u.target ≠ a) → refill a none us = none := by
                intro us
                induction us with
                | nil => intro _; rfl
                | cons u us ih =>
                  intro h
                  have hu := h u (List.mem_cons_self ..)
                  have : refill a none (u :: us) = refill a none us := by simp [refill, hu]
                  rw [this]; exact ih fun v hv => h v (List.mem_cons_of_mem _ hv)
              rw [this _ fun u hu he => hex ⟨u, hu, he⟩] at hre
              cases hre
          obtain ⟨u, hu, hta⟩ := hex
          have := hlists.2.2.2.2.1 _ (upd hu) x j (by rw [hta]; exact hlist) (by rw [hta]; exact hre)
          omega
      · -- At most as many as it can hold.
        by_cases hadd : added a t.updates.toList = 0
        · have := hhigh j hj; omega
        · have : ∃ u ∈ t.updates.toList, u.target = a ∧ u.op = .Append := by
            unfold added at hadd
            cases hf : t.updates.toList.filter fun u => u.target == a && u.op == .Append with
            | nil => rw [hf] at hadd; exact absurd rfl hadd
            | cons u us =>
              have hmem : u ∈ t.updates.toList.filter fun u => u.target == a && u.op == .Append := by
                rw [hf]; exact List.mem_cons_self ..
              obtain ⟨h1, h2⟩ := List.mem_filter.mp hmem
              simp only [Bool.and_eq_true, beq_iff_eq] at h2
              refine ⟨u, h1, h2.1, ?_⟩
              cases hop : u.op with
              | Append => rfl
              | Clear => rw [hop] at h2; exact absurd h2.2 (by decide)
          obtain ⟨u, hu, hta, hop⟩ := this
          obtain ⟨zs, hzs⟩ := hflat a xs hget0
          have := hlists.2.2.2.1 _ (upd hu) hop x j (by rw [hta]; exact hlist) hj _ hfit hguard zs
            (by rw [hta]; simp only [stateOf, hget0]; exact hzs)
          rw [hta, convAll_length hzs] at this
          have hsame' : Lists.adds t a = added a t.updates.toList := rfl
          rw [hsame'] at this
          omega
    · rw [untouched fun y hy => by rw [ha'] at hy; cases hy] at hxs
      exact hn.other a ha' xs hxs
    · intro sm hsm; rw [hstate]; exact hn.state sm hsm
  -- Results of operations.
  have hcalls : ∀ a op args r v, (a, op, some args, r) ∈ (t.calls.toList.map fun c =>
        (c.target, c.operation, c.args.toList.mapM (evalE o none env), c.refuse)) →
      w.call op args = some (some v) → Settable m c a v := by
    intro a op args r v h hcall
    obtain ⟨k, hk, heq⟩ := List.mem_map.mp h
    simp only [Prod.mk.injEq] at heq
    obtain ⟨rfl, rfl, _, _⟩ := heq
    have hq : (c, t, k) ∈ Bridges.classCalls m :=
      List.mem_flatMap.mpr ⟨(c, t), ht, List.mem_map.mpr ⟨k, hk, rfl⟩⟩
    obtain ⟨p, hp⟩ := Option.isSome_iff_exists.mp (hbridges.2.2.2.1 _ hq)
    have hsite : (⟨ctxOf m c t, t, p, k⟩ : Bridges.CallSite) ∈ Bridges.callSites m :=
      List.mem_filterMap.mpr ⟨_, hq, by simp only [hp, Option.map_some]⟩
    have htarget := (hbridges.2.2.2.2.1 _ hsite).1
    have hpost := hbridges.2.2.2.2.2.2.2.1 _ hsite
    simp only at htarget
    cases hτ : (ctxOf m c t).attrType k.target with
    | none => rw [hτ] at htarget; exact htarget.elim
    | some τ =>
      obtain ⟨x, hx, hu⟩ := single_of hτ
      obtain ⟨u, hu', hallowed⟩ := hw _ p args v hp hcall
      refine ⟨x, hx, hu, u, hu', fun r hr' => ?_, fun n s hn hs' => ?_⟩
      · exact Bridges.result_fits hpost hallowed (range_of hx hr')
      · have h2 := hpost.2
        simp only [length_of hx hn, Bridges.OptAll] at h2
        cases hl : p.result.length with
        | none => rw [hl] at h2; exact h2.elim
        | some l =>
          rw [hl] at h2
          have := hallowed.2 l s hl hs'
          simp only [Bridges.OptSome] at h2
          omega
  -- Together.
  unfold runT take
  split
  next => exact ho
  next n hn =>
    obtain ⟨hv1, hsame⟩ := writes_valid _ _ _ hwrites ho hn
    split
    next => exact ho
    next k hk =>
      have hv2 := hupdates hv1 hsame hk
      split
      next => exact ho
      next j hj =>
        have hv3 := calls_valid _ _ _ hcalls hv2 hj
        simp only
        split
        next =>
          refine ⟨hv3.single, hv3.many, hv3.other, ?_⟩
          intro sm hsm
          have hmem : (sm, t) ∈ smTransitions m := by
            unfold classTransitions at ht
            obtain ⟨c', hc', ht'⟩ := List.mem_flatMap.mp ht
            cases hsm' : c'.statemachine with
            | none => rw [hsm'] at ht'; cases ht'
            | some sm' =>
              rw [hsm'] at ht'
              simp only [List.mem_map, Prod.mk.injEq] at ht'
              obtain ⟨t', ht', rfl, rfl⟩ := ht'
              rw [hsm] at hsm'; cases hsm'
              exact List.mem_flatMap.mpr ⟨sm, List.mem_filterMap.mpr ⟨c', hc', hsm⟩,
                List.mem_map.mpr ⟨t', ht', rfl⟩⟩
          obtain ⟨_, ⟨s, hs, he⟩⟩ := hmachines.2.1 (sm, t) hmem
          exact List.mem_map.mpr ⟨s, hs, he⟩
        next => exact ho

/-- The transitions of a class on an event, in the machine's order. -/
def onEvent (c : Class) (event : String) : List Transition :=
  ((c.statemachine.map (·.transitions.toList)).getD []).filter (·.event.name == event)

/-- What the event of a machine is called with: the parameters of its
transitions, which share them (`Qed.ViewGate.event` gives an event no view
otherwise). -/
def Shares (ts : List Transition) (ps : List Parameter) : Prop :=
  ∀ t ∈ ts, t.event.params.toList = ps

/-- **Every step keeps the ranges**: whatever event is fired on a valid
object of a class of an accepted model, with whatever arguments of the
parameters' types, the object is valid after it, whether the event runs, is
refused, or breaks a rule. -/
theorem step_valid {m : Model} (hs : Spec m) {c : Class} (hc : c ∈ m.classes.toList) (event : String)
    {ps : List Parameter} (hp : Shares (onEvent c event) ps)
    (hm : ∀ t ∈ onEvent c event, modelledT t) {w : World} (hw : Kept m w) {o : Obj}
    (ho : Valid m c o) {env : Env} (ha : Arguments ps env) :
    Valid m c (fire w (onEvent c event) o env).2 := by
  have hts : ∀ t ∈ onEvent c event, (c, t) ∈ classTransitions m := by
    intro t ht
    have ht := (List.mem_filter.mp ht).1
    cases hsm : c.statemachine with
    | none => rw [hsm] at ht; cases ht
    | some sm =>
      rw [hsm] at ht
      exact List.mem_flatMap.mpr ⟨c, hc, by rw [hsm]; exact List.mem_map.mpr ⟨t, ht, rfl⟩⟩
  unfold fire
  simp only
  split
  next => exact ho
  next hrange =>
    split
    next t hfind =>
      have hmem := List.mem_of_find?_eq_some hfind
      have hcond := List.find?_some hfind
      simp only [Bool.and_eq_true] at hcond
      refine runT_valid hs (hts t hmem) (hm t hmem) hw ho (by rw [hp t hmem]; exact ha) ?_ hcond.2
      intro p hpm
      have hall : (((onEvent c event).head?.map (·.event.params.toList)).getD []).all
          (fun p => inRange p.range (lookup env p.name)) = true := by simpa using hrange
      cases hh : onEvent c event with
      | nil => rw [hh] at hmem; cases hmem
      | cons u us =>
        have hu : u ∈ onEvent c event := by rw [hh]; exact List.mem_cons_self ..
        rw [hh] at hall
        simp only [List.head?_cons, Option.map_some, Option.getD_some] at hall
        rw [hp u hu] at hall
        rw [hp t hmem] at hpm
        exact List.all_eq_true.mp hall p hpm
    next => split <;> exact ho

/-- An event that runs leaves an object that meets the rules the world
checks; any other leaves the object as it was. -/
theorem step_rules (w : World) (ts : List Transition) (o : Obj) (env : Env) :
    (fire w ts o env).2 = o ∨ w.rules (fire w ts o env).2 = true := by
  unfold fire
  simp only
  split
  next => exact .inl rfl
  next =>
    split
    next t _ =>
      unfold runT take
      split
      next => exact .inl rfl
      next =>
        split
        next => exact .inl rfl
        next =>
          split
          next => exact .inl rfl
          next =>
            simp only
            split
            next h => simp only [Bool.and_eq_true] at h; exact .inr h.1
            next => exact .inl rfl
    next => split <;> exact .inl rfl

/-- The objects a machine can reach from one: any number of events, with
arguments of their parameters' types. -/
inductive Reached (w : World) (c : Class) (o : Obj) : Obj → Prop
  | start : Reached w c o o
  | step {n : Obj} {event : String} {ps : List Parameter} {env : Env} :
      Reached w c o n → Shares (onEvent c event) ps → (∀ t ∈ onEvent c event, modelledT t) →
      Arguments ps env → Reached w c o (fire w (onEvent c event) n env).2

/-- **Every object a machine reaches from a valid one is valid.** -/
theorem reached_valid {m : Model} (hs : Spec m) {c : Class} (hc : c ∈ m.classes.toList) {w : World}
    (hw : Kept m w) {o n : Obj} (ho : Valid m c o) (h : Reached w c o n) : Valid m c n := by
  induction h with
  | start => exact ho
  | step _ hp hm ha ih => exact step_valid hs hc _ hp hm hw ih ha

/-- Every object a machine reaches meets the rules, or is the first one. -/
theorem reached_rules {c : Class} {w : World} {o n : Obj} (h : Reached w c o n) :
    n = o ∨ w.rules n = true := by
  induction h with
  | start => exact .inl rfl
  | @step n event _ env _ _ _ _ ih =>
    rcases step_rules w (onEvent c event) n env with h | h
    · rw [h]; exact ih
    · exact .inr h

/-! ## New objects -/

/-- The value a literal gives an object. -/
def initialVal : Expr → Option Val
  | .IntLit n => some (.int n)
  | .BoolLit b => some (.bool b)
  | .StringLit s => some (.text s)
  | .EnumLit l => some (.lit l)
  | _ => none

/-- A new object: in the initial state, with its initial values and empty
lists. -/
def newObj (m : Model) (c : Class) (sm : StateMachine) : Obj where
  state := sm.initial
  get a := (attrOf m c a).bind fun x =>
    if x.multiplicity.upper = some 1 then x.initial.bind initialVal else some (.list [])

theorem inherited_declared {m : Model} : ∀ (n : Nat) (c : Class), c ∈ m.classes.toList →
    ∀ x ∈ inheritedAttrs m n c, x ∈ allAttrs m
  | 0, c, hc, x, hx => List.mem_flatMap.mpr ⟨c, hc, hx⟩
  | n + 1, c, hc, x, hx => by
    unfold inheritedAttrs at hx
    rcases List.mem_append.mp hx with hx | hx
    · exact List.mem_flatMap.mpr ⟨c, hc, hx⟩
    · split at hx
      next s hs =>
        obtain ⟨i, _, hf⟩ := Option.bind_eq_some_iff.mp hs
        exact inherited_declared n s (List.mem_of_find?_eq_some hf) x hx
      next => cases hx

/-- **A new object is valid**, when its lists may be empty and its class holds
no decimals (fixed-size targets refuse them). -/
theorem new_valid {m : Model} (hs : Spec m) {c : Class} (hc : c ∈ m.classes.toList)
    {sm : StateMachine} (hsm : c.statemachine = some sm)
    (hempty : ∀ a x, attrOf m c a = some x → x.multiplicity.upper ≠ some 1 → x.multiplicity.lower ≤ 0)
    (hdec : ∀ a x, attrOf m c a = some x → x.type ≠ decT) : Valid m c (newObj m c sm) := by
  obtain ⟨_, hstructure, hmachines, _, hranges, hlists, _⟩ := hs
  refine ⟨fun a x v hx hu hv => ?_, fun a x hx hu => ?_, fun a hx xs hv => ?_, fun sm' h => ?_⟩
  · simp only [newObj, hx, Option.bind_some, hu, ↓reduceIte, Option.bind_eq_some_iff] at hv
    obtain ⟨e, he, hv⟩ := hv
    have hmem : x ∈ allAttrs m := inherited_declared _ c hc x (List.mem_of_find?_eq_some hx)
    obtain ⟨_, _, ⟨σ, hT, hA⟩, hin⟩ := hranges.2.2.1 x hmem e he
    have hw : ∃ w, conv v = some w := by
      cases e <;> simp only [initialVal, Option.some.injEq, reduceCtorEq] at hv <;> subst hv <;>
        exact ⟨_, rfl⟩
    obtain ⟨w, hw⟩ := hw
    refine ⟨w, hw, fun r hr => ?_, fun n s hn hs => ?_⟩
    · rcases bounded_type (hranges.1 x hmem r hr).1 with h | ⟨hint, _⟩
      · exact absurd h (hdec a x hx)
      · have hσ : σ = intT := by
          rcases hA with h | ⟨h, _⟩
          · exact h.trans hint
          · exact absurd h (hdec a x hx)
        subst hσ
        cases e <;> simp only [initialVal, Option.some.injEq, reduceCtorEq] at hv <;> subst hv <;>
          cases hw
        · cases hT
        · have h := of_decide_eq_true (hin r hr)
          unfold InRange
          rw [hint, ite_eq_right (by decide)]
          exact ⟨_, rfl, h⟩
        · cases hT
        · cases hT
    · subst hs
      cases e <;> simp only [initialVal, Option.some.injEq, reduceCtorEq] at hv <;> subst hv <;>
        cases hw
      exact hlists.2.2.2.2.2.2.2.2 x hmem n s hn he
  · refine ⟨[], by simp [newObj, hx, hu], fun v hv => (by cases hv), ?_, fun n hn => ?_⟩
    · exact hempty a x hx hu
    · -- An upper bound is at least one.
      have hmem : x ∈ allAttrs m := inherited_declared _ c hc x (List.mem_of_find?_eq_some hx)
      have := (hstructure.2.2.1 x hmem).2
      unfold Structure.MultiplicityOk Qed.Types.Multiplicity.aMultiplicityIsARange at this
      simp [hn] at this
      simp only [List.length_nil]
      omega
  · simp [newObj, hx] at hv
  · rw [hsm] at h; cases h
    exact StateMachines.initial_mem (hmachines.1 sm (List.mem_filterMap.mpr ⟨c, hc, hsm⟩))

/-- **What acceptance means for a machine**: starting from a new object, every
object reached, by any events with arguments of their parameters' types, is
valid, and meets the rules or is the new object. -/
theorem accepted_safe (m : Model) (h : gate m = []) {c : Class} (hc : c ∈ m.classes.toList)
    {sm : StateMachine} (hsm : c.statemachine = some sm)
    (hempty : ∀ a x, attrOf m c a = some x → x.multiplicity.upper ≠ some 1 → x.multiplicity.lower ≤ 0)
    (hdec : ∀ a x, attrOf m c a = some x → x.type ≠ decT)
    {w : World} (hw : Kept m w) {n : Obj} (hr : Reached w c (newObj m c sm) n) :
    Valid m c n ∧ (n = newObj m c sm ∨ w.rules n = true) :=
  ⟨reached_valid (gate_sound m h) hc hw (new_valid (gate_sound m h) hc hsm hempty hdec) hr,
    reached_rules hr⟩

end Qed.Safety
