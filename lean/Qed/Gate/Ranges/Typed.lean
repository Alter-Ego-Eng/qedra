/-
What well typed means: the value of an expression has its type
(`typed_sound`). The expression rules (E.*, `Qed.Gate.Expressions`) state the
type system as the relation `HasType`; this theorem relates it to the meaning
of expressions, `eval`. In a state whose attributes, parameters, elements,
objects and results of operations have their types (`Typed`), an expression
of type integer gives a whole number or nothing, one of type boolean a truth
value or nothing, and so on: never a value of another type.

An expression may have no value (`eval` is none): an optional value not
given, the last of an empty list (`R.ListEnd` rules that one out), or what
`eval` does not model.
-/
import Qed.Gate.Ranges.Eval

namespace Qed.Ranges
open Qed Qed.IR Qed.Expressions

/-- The value has the type; `isA o c`: the object `o` is of class `c`. A
decimal may be a whole number. -/
def Val.ofType (isA : Nat → Id → Prop) (w : Val) : TypeRef → Prop
  | .PrimTypeRef .Int => ∃ v, w = .int v
  | .PrimTypeRef .Decimal => ∃ q, w.num = some q
  | .PrimTypeRef .Bool => ∃ b, w = .bool b
  | .PrimTypeRef .String | .PrimTypeRef .Id => ∃ s, w = .text s
  | .PrimTypeRef .Moment | .PrimTypeRef .Date => ∃ t, w = .time t
  | .EnumTypeRef _ => ∃ l, w = .enum l
  | .ClassTypeRef c => ∃ o, w = .obj o ∧ isA o c

/-- A state of a context: every value it holds has its type. -/
structure Typed (isA : Nat → Id → Prop) (Γ : Ctx) (ρ : Env) : Prop where
  attr : ∀ a t w, Γ.attrType a = some t → ρ.attr a = some w → w.ofType isA t
  pre : ∀ a t w, Γ.attrType a = some t → ρ.pre a = some w → w.ofType isA t
  param : ∀ p t w, Γ.paramType p = some t → ρ.param p = some w → w.ofType isA t
  list : ∀ a x xs, Γ.listAttr a = some x → ρ.list a = some xs → ∀ w ∈ xs,
    w.ofType isA (readType x) ∧ (x.type.isClass = false → w.ofType isA x.type)
  call : ∀ o args t w, Γ.opType o = some t → ρ.call o args = some w → w.ofType isA t
  member : ∀ o c a t w, isA o c → Γ.member c a = some t → ρ.objAttr o a = some w → w.ofType isA t
  link : ∀ c e t o, Γ.self = some c → Γ.link c e = some t → o ∈ ρ.link e → (Val.obj o).ofType isA t
  objLink : ∀ o c e t p, isA o c → Γ.link c e = some t → p ∈ ρ.objLink o e →
    (Val.obj p).ofType isA t
  linkList : ∀ c e k o, Γ.self = some c → Γ.linkList c e = some k → o ∈ ρ.link e → isA o k
  /-- `eval` does not decide the kind of another object, so what runs has
  passed no kind test. -/
  known : Γ.known = []

variable {isA : Nat → Id → Prop}

/-- A name bound to a value of its type. -/
theorem typed_name {Γ : Ctx} {ρ : Env} (hT : Typed isA Γ ρ) {v : String} {x : Val} {p : Parameter}
    (hn : p.name = v) (hx : x.ofType isA p.type) :
    Typed isA { Γ with params := p :: Γ.params } (ρ.bind v x) :=
  { hT with
    param := by
      intro q t w ht hw
      simp only [Ctx.paramType, List.find?_cons, hn] at ht
      simp only [Env.bind] at hw
      by_cases h : q = v
      · subst h
        simp only [beq_self_eq_true, Option.map_some, Option.some.injEq] at ht
        simp only [↓reduceIte, Option.some.injEq] at hw
        subst ht; subst hw; exact hx
      · have h' : (v == q) = false := by simp [Ne.symm h]
        simp only [h', h, ↓reduceIte] at ht hw
        exact hT.param q t w ht hw }

/-- A condition that holds has shown no kind. -/
theorem shown_true {ρ : Env} : ∀ (e : Expr), eval ρ e = some (.bool true) → shown e = [] := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | KindTest _ _ _ => intro h; simp [eval] at h
  | Binary op l r ihl ihr =>
    intro h
    cases op with
    | And =>
      simp only [eval] at h
      obtain ⟨hl, hr⟩ := binop_and h
      simp only [shown, ihl hl, ihr hr, List.append_nil]
    | _ => rfl
  | _ => intro _; rfl

theorem shownFalse_false {ρ : Env} : ∀ (e : Expr), eval ρ e = some (.bool false) →
    shownFalse e = [] := by
  intro e
  induction e using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Unary op x _ =>
    intro h
    cases op with
    | Not =>
      simp only [eval] at h
      split at h
      next b hb =>
        simp only [Option.some.injEq, Val.bool.injEq, Bool.not_eq_false'] at h
        subst h
        exact shown_true x hb
      next => cases h
    | Neg => rfl
  | Binary op l r ihl ihr =>
    intro h
    cases op with
    | Or =>
      simp only [eval] at h
      obtain ⟨hl, hr⟩ := binop_or_false h
      simp only [shownFalse, ihl hl, ihr hr, List.append_nil]
    | _ => rfl
  | _ => intro _; rfl

theorem learn_eq {Γ : Ctx} {ρ : Env} {c : Expr} (h : eval ρ c = some (.bool true)) : Γ.learn c = Γ := by
  unfold Ctx.learn; rw [shown_true c h]; rfl

theorem learnNot_eq {Γ : Ctx} {ρ : Env} {c : Expr} (h : eval ρ c = some (.bool false)) :
    Γ.learnNot c = Γ := by
  unfold Ctx.learnNot; rw [shownFalse_false c h]; rfl

theorem memberAt_eq {Γ : Ctx} (h : Γ.known = []) (o : Expr) (c a : Id) :
    Γ.memberAt o c a = Γ.member c a := by
  unfold Ctx.memberAt Ctx.kindsOf; rw [h]
  cases Γ.member c a <;> rfl

theorem ofType_num {w : Val} {t : TypeRef} (ht : Numeric t) (h : w.ofType isA t) :
    ∃ q, w.num = some q := by
  rcases ht with rfl | rfl
  · obtain ⟨v, rfl⟩ := h; exact ⟨_, rfl⟩
  · exact h

/-- An operator on values of its types gives a value of its type. -/
theorem valOp_typed {op : BinaryOp} {a b t : TypeRef} (hr : BinRule op a b t) {x y w : Val}
    (hx : x.ofType isA a) (hy : y.ofType isA b) (h : valOp op x y = some w) : w.ofType isA t := by
  cases op with
  | Add | Sub | Mul =>
    obtain ⟨ha, hb, rfl⟩ := hr
    unfold numJoin
    split
    next hi =>
      obtain ⟨rfl, rfl⟩ := hi
      obtain ⟨u, rfl⟩ := hx
      obtain ⟨v, rfl⟩ := hy
      simp only [valOp, intOp, Option.some.injEq] at h
      exact ⟨_, h.symm⟩
    next =>
      obtain ⟨p, hp⟩ := ofType_num ha hx
      obtain ⟨q, hq⟩ := ofType_num hb hy
      obtain ⟨_, _, r, _, _, hr, _⟩ := valOp_arith (by simp) h
      exact ⟨r, hr⟩
  | Div | Pow => cases x <;> cases y <;> simp [valOp, intOp, decOp, boolOp, otherOp, timeOp] at h
  | Earlier | Later =>
    obtain ⟨_, _, rfl⟩ := hr
    cases x <;> cases y <;>
      simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, reduceCtorEq] at h <;>
      exact ⟨_, h.symm⟩
  | And | Or =>
    obtain ⟨rfl, rfl, rfl⟩ := hr
    obtain ⟨u, rfl⟩ := hx
    obtain ⟨v, rfl⟩ := hy
    simp only [valOp, boolOp, Option.some.injEq] at h
    exact ⟨_, h.symm⟩
  | Lt | Le | Gt | Ge =>
    obtain ⟨_, _, rfl⟩ := hr
    cases x <;> cases y <;>
      simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, reduceCtorEq] at h <;>
      exact ⟨_, h.symm⟩
  | Eq | Ne =>
    obtain ⟨_, rfl⟩ := hr
    cases x <;> cases y <;>
      simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, reduceCtorEq] at h <;>
      exact ⟨_, h.symm⟩

/-- A value computed in rounds from a whole number is a whole number. -/
theorem rounds_int {f : Val → Option Val} (hf : ∀ a w, f (.int a) = some w → ∃ v, w = .int v) :
    ∀ (n : Nat) (a : Int) (w : Val), rounds f n (.int a) = some w → ∃ v, w = .int v
  | 0, a, w, h => by simp only [rounds, Option.some.injEq] at h; exact ⟨a, h.symm⟩
  | n + 1, a, w, h => by
    simp only [rounds, Option.bind_eq_some_iff] at h
    obtain ⟨x, hx, h⟩ := h
    obtain ⟨v, rfl⟩ := hf a x hx
    exact rounds_int hf n v w h

/-- **Well typed is meant**: in a state whose values have their types, the
value of an expression has its type. -/
theorem typed_sound {Γ : Ctx} {e : Expr} {t : TypeRef} (h : HasType Γ e t) :
    ∀ {ρ : Env}, Typed isA Γ ρ → ∀ {w : Val}, eval ρ e = some w → w.ofType isA t := by
  induction h with
  | bool v => intro ρ _ w hw; simp only [eval, Option.some.injEq] at hw; exact ⟨v, hw.symm⟩
  | int v => intro ρ _ w hw; simp only [eval, Option.some.injEq] at hw; exact ⟨v, hw.symm⟩
  | decimal v =>
    intro ρ _ w hw
    simp only [eval, Option.map_eq_some_iff] at hw
    obtain ⟨d, _, rfl⟩ := hw
    exact ⟨_, rfl⟩
  | string v => intro ρ _ w hw; simp only [eval, Option.some.injEq] at hw; exact ⟨v, hw.symm⟩
  | enumLit _ => intro ρ _ w hw; simp only [eval, Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
  | attr h => intro ρ hT w hw; exact hT.attr _ _ w h hw
  | param h => intro ρ hT w hw; exact hT.param _ _ w h hw
  | invoke h => intro ρ hT w hw; exact hT.call _ _ _ w h hw
  | before _ h => intro ρ hT w hw; exact hT.pre _ _ w h hw
  | @unary Γ op e a t _ hr ih =>
    intro ρ hT w hw
    cases op with
    | Not =>
      obtain ⟨_, rfl⟩ := hr
      simp only [eval] at hw
      split at hw
      next => simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
      next => cases hw
    | Neg =>
      obtain ⟨hn, rfl⟩ := hr
      simp only [eval] at hw
      split at hw
      next v hv =>
        simp only [Option.some.injEq] at hw
        subst hw
        rcases hn with rfl | rfl
        · exact ⟨_, rfl⟩
        · exact ⟨_, rfl⟩
      next q hq =>
        simp only [Option.some.injEq] at hw
        subst hw
        rcases hn with rfl | rfl
        · obtain ⟨v, hv⟩ := ih hT hq; cases hv
        · exact ⟨_, rfl⟩
      next => cases hw
  | @binary Γ op l r a b t _ _ hr ihl ihr =>
    intro ρ hT w hw
    simp only [eval] at hw
    rcases binop_some hw with ⟨rfl, _, rfl⟩ | ⟨rfl, _, rfl⟩ | ⟨x, y, hx, hy, hv⟩
    · obtain ⟨_, _, rfl⟩ := hr; exact ⟨_, rfl⟩
    · obtain ⟨_, _, rfl⟩ := hr; exact ⟨_, rfl⟩
    · have hx' := ihl hT hx
      cases op with
      | And =>
        obtain ⟨rfl, rfl, rfl⟩ := hr
        obtain ⟨u, rfl⟩ := hx'
        cases u with
        | true =>
          simp only [Ctx.after, learn_eq hx] at ihr
          exact valOp_typed (op := .And) ⟨rfl, rfl, rfl⟩ ⟨true, rfl⟩ (ihr hT hy) hv
        | false => rw [hx] at hw; exact ⟨false, by simpa only [binop, Option.some.injEq] using hw.symm⟩
      | Or =>
        obtain ⟨rfl, rfl, rfl⟩ := hr
        obtain ⟨u, rfl⟩ := hx'
        cases u with
        | false =>
          simp only [Ctx.after, learnNot_eq hx] at ihr
          exact valOp_typed (op := .Or) ⟨rfl, rfl, rfl⟩ ⟨false, rfl⟩ (ihr hT hy) hv
        | true => rw [hx] at hw; exact ⟨true, by simpa only [binop, Option.some.injEq] using hw.symm⟩
      | _ => exact valOp_typed hr hx' (ihr hT hy) hv
  | count _ =>
    intro ρ _ w hw
    simp only [eval, Option.map_eq_some_iff] at hw
    obtain ⟨_, _, rfl⟩ := hw
    exact ⟨_, rfl⟩
  | sum _ _ | extreme _ _ =>
    intro ρ _ w hw
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hw
    obtain ⟨_, _, _, _, rfl⟩ := hw
    exact ⟨_, rfl⟩
  | member _ hm ih =>
    intro ρ hT w hw
    rw [memberAt_eq hT.known] at hm
    simp only [eval] at hw
    split at hw
    next o ho => obtain ⟨_, he, hc⟩ := ih hT ho; cases he; exact hT.member o _ _ _ w hc hm hw
    next => cases hw
  | kindTest _ _ _ => intro ρ _ w hw; simp [eval] at hw
  | linked hs hl =>
    intro ρ hT w hw
    simp only [eval] at hw
    split at hw
    next o ho => simp only [Option.some.injEq] at hw; subst hw
                 exact hT.link _ _ _ o hs hl (by rw [ho]; exact List.mem_singleton_self _)
    next => cases hw
  | linkedFrom _ hl ih =>
    intro ρ hT w hw
    simp only [eval] at hw
    split at hw
    next o ho =>
      obtain ⟨_, he, hc⟩ := ih hT ho
      cases he
      split at hw
      next p hp => simp only [Option.some.injEq] at hw; subst hw
                   exact hT.objLink o _ _ _ p hc hl (by rw [hp]; exact List.mem_singleton_self _)
      next => cases hw
    next => cases hw
  | linkedCount _ _ => intro ρ _ w hw; simp only [eval, Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
  | linkedEach _ _ _ _ =>
    intro ρ _ w hw
    simp only [eval, Option.map_eq_some_iff] at hw
    obtain ⟨_, _, rfl⟩ := hw
    exact ⟨_, rfl⟩
  | linkedSum _ _ _ ht _ =>
    intro ρ _ w hw
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hw
    obtain ⟨_, _, _, _, rfl⟩ := hw
    rcases ht with rfl | rfl
    · exact ⟨_, rfl⟩
    · exact ⟨_, rfl⟩
  | @presence Γ v t p _ _ =>
    intro ρ _ w hw
    unfold eval at hw
    split at hw <;> try (simp only [reduceCtorEq] at *; done)
    all_goals
      first
        | (simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩)
        | (split at hw
           · simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
           · cases hw)
  | endOf hl hc =>
    intro ρ hT w hw
    simp only [eval, Option.bind_eq_some_iff] at hw
    obtain ⟨xs, hxs, hv⟩ := hw
    have hm : w ∈ xs := by
      split at hv
      · exact List.mem_of_mem_head? hv
      · exact List.mem_of_getLast? hv
    exact (hT.list _ _ xs hl hxs w hm).2 hc
  | length _ _ | powerOfTwo _ _ =>
    intro ρ _ w hw
    simp only [eval] at hw
    repeat (split at hw)
    all_goals first | cases hw; done | (simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩)
  | convert _ ht _ =>
    intro ρ _ w hw
    simp only [eval] at hw
    split at hw
    next =>
      simp only [Option.some.injEq] at hw
      subst hw
      rcases ht with rfl | rfl
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩
    next => cases hw
  | formula _ ih => intro ρ hT w hw; exact ih hT hw
  | @apply Γ f x a t _ hf ih =>
    intro ρ hT w hw
    have whole : (∃ v, w = .int v) → (t = intT ∨ t = decT) → w.ofType isA t := by
      rintro ⟨v, rfl⟩ (rfl | rfl)
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩
    have ht : (f = .Floor ∨ f = .Ceiling ∨ f = .Abs ∨ f = .Min ∨ f = .Max) → (t = intT ∨ t = decT) := by
      rintro (rfl | rfl | rfl | rfl | rfl)
      · exact .inl hf.2
      · exact .inl hf.2
      all_goals obtain ⟨hn, rfl⟩ := hf; exact hn
    cases f with
    | Sqrt | Exp | Ln | Sin | Cos | Tan => simp [eval] at hw
    | _ =>
      refine whole ?_ (ht (by simp))
      unfold eval at hw
      split at hw <;> try (simp only [reduceCtorEq] at *; done)
      all_goals
        repeat (split at hw)
        all_goals first | (cases hw; done) | (simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩)
  | rounded _ _ hf _ =>
    intro ρ _ w hw
    rcases hf with rfl | rfl <;>
      · simp only [eval] at hw
        split at hw
        next =>
          split at hw
          next => cases hw
          next => simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
        next => cases hw
  | contains _ _ _ _ | textTest _ _ =>
    intro ρ _ w hw
    simp only [eval] at hw
    split at hw
    next => simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
    next => cases hw
  | elementsOf _ _ _ _ _ | parts _ _ _ _ | reachable _ _ _ _ _ _ _ _ | distinct _ _ _ _ _
  | allDistinct _ _ _ | consecutive _ _ _ | eachWord _ _ _ _ | oneOf _ _ _ _ _ _ _ _ =>
    intro ρ _ w hw; simp [eval] at hw
  | exists_ _ _ _ | forAll _ _ _ =>
    intro ρ _ w hw
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hw
    obtain ⟨_, _, _, _, rfl⟩ := hw
    exact ⟨_, rfl⟩
  | choice _ _ _ _ iha ihb =>
    intro ρ hT w hw
    simp only [eval] at hw
    split at hw
    next hc => rw [learn_eq hc] at iha; exact iha hT hw
    next hc => rw [learnNot_eq hc] at ihb; exact ihb hT hw
    next => cases hw
  | accumulate _ _ _ =>
    intro ρ _ w hw
    simp only [eval, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hw
    obtain ⟨_, _, _, _, _, _, rfl⟩ := hw
    exact ⟨_, rfl⟩
  | @repeat_ Γ v s st u n _ _ _ ihs ihst _ =>
    intro ρ hT w hw
    rw [eval_repeat] at hw
    simp only [Option.bind_eq_some_iff] at hw
    obtain ⟨x, hx, hw⟩ := hw
    obtain ⟨a, rfl⟩ := ihs hT hx
    refine rounds_int (fun b y hy => ?_) n.toNat a w hw
    simp only [roundStep] at hy
    split at hy
    next => simp only [Option.some.injEq] at hy; exact ⟨b, hy.symm⟩
    next => exact ihst (typed_name hT rfl ⟨b, rfl⟩) hy
    next => cases hy
  | concat _ _ _ _ | slice _ _ _ _ _ _ | lowercase _ _ =>
    intro ρ _ w hw
    simp only [eval] at hw
    split at hw
    next => simp only [Option.some.injEq] at hw; exact ⟨_, hw.symm⟩
    next => cases hw
  | spell _ _ _ _ =>
    intro ρ _ w hw
    simp only [eval] at hw
    split at hw
    next =>
      simp only [Option.map_eq_some_iff] at hw
      obtain ⟨_, _, rfl⟩ := hw
      exact ⟨_, rfl⟩
    next => cases hw

end Qed.Ranges
