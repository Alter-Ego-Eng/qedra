/-
What a comparison with a number establishes: the interval of an attribute, a
parameter or a count, whole or decimal, narrowed (`narrow`, `narrowDec`), and
what the condition of a conditional value establishes for its branches
(`assume`, `assumeNot`), with their soundness proofs.
-/
import Qed.Gate.Ranges.Lengths

namespace Qed.Ranges
open Qed Qed.IR Qed.Expressions

/-- Narrow an interval by `v op k` (the variable on the left). -/
def narrow (op : BinaryOp) (k : Int) (i : Iv) : Iv :=
  match op with
  | .Lt => ⟨i.lo, min i.hi (k - 1)⟩
  | .Le => ⟨i.lo, min i.hi k⟩
  | .Gt => ⟨max i.lo (k + 1), i.hi⟩
  | .Ge => ⟨max i.lo k, i.hi⟩
  | .Eq => ⟨max i.lo k, min i.hi k⟩
  -- Different from an end of the interval: that end is left out (`the n is
  -- equal to 0` false, for an n from 0 to 100, leaves 1 to 100).
  | .Ne => if i.lo = k then ⟨k + 1, i.hi⟩ else if i.hi = k then ⟨i.lo, k - 1⟩ else i
  | _ => i

/-- `k op v` is `v (flip op) k`. -/
def flip : BinaryOp → BinaryOp
  | .Lt => .Gt
  | .Le => .Ge
  | .Gt => .Lt
  | .Ge => .Le
  | op => op

def Comparison (op : BinaryOp) : Prop := op = .Lt ∨ op = .Le ∨ op = .Gt ∨ op = .Ge ∨ op = .Eq

instance (op : BinaryOp) : Decidable (Comparison op) := by unfold Comparison; infer_instance

theorem narrow_sound {op : BinaryOp} {x k : Int} {i : Iv} (hi : i.has x)
    (h : intOp op x k = some (.bool true)) : (narrow op k i).has x := by
  unfold Iv.has at *
  cases op <;> simp [intOp, narrow] at h ⊢ <;> (try split) <;> (try split) <;> simp_all <;> omega

theorem flip_sound {op : BinaryOp} {x k : Int} (h : intOp op k x = some (.bool true)) :
    intOp (flip op) x k = some (.bool true) := by
  cases op <;> simp [intOp, flip] at h ⊢ <;> omega

def setAttr (B : Bounds) (a : Id) (f : Iv → Iv) : Bounds :=
  { B with attr := fun x => if x = a then (B.attr a).map f else B.attr x }

def setParam (B : Bounds) (p : String) (f : Iv → Iv) : Bounds :=
  { B with param := fun x => if x = p then (B.param p).map f else B.param x }

def setCount (B : Bounds) (a : Id) (f : Iv → Iv) : Bounds :=
  { B with count := fun x => if x = a then (B.count a).map f else B.count x }

theorem setAttr_sound {B : Bounds} {ρ : Env} {a : Id} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i v, ρ.attr a = some (.int v) → i.has v → (f i).has v) : Fits (setAttr B a f) ρ :=
  { hB with
    attr := by
      intro x i w hx hw
      simp only [setAttr] at hx
      split at hx
      next he =>
        subst he
        simp only [Option.map_eq_some_iff] at hx
        obtain ⟨j, hj, rfl⟩ := hx
        obtain ⟨v, rfl, hv⟩ := hB.attr x j w hj hw
        exact ⟨v, rfl, hf j v hw hv⟩
      next => exact hB.attr x i w hx hw }

theorem setParam_sound {B : Bounds} {ρ : Env} {p : String} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i v, ρ.param p = some (.int v) → i.has v → (f i).has v) :
    Fits (setParam B p f) ρ :=
  { hB with
    param := by
      intro x i w hx hw
      simp only [setParam] at hx
      split at hx
      next he =>
        subst he
        simp only [Option.map_eq_some_iff] at hx
        obtain ⟨j, hj, rfl⟩ := hx
        obtain ⟨v, rfl, hv⟩ := hB.param x j w hj hw
        exact ⟨v, rfl, hf j v hw hv⟩
      next => exact hB.param x i w hx hw }

theorem setCount_sound {B : Bounds} {ρ : Env} {a : Id} {f : Iv → Iv} (hB : Fits B ρ)
    (hf : ∀ i xs, ρ.list a = some xs → i.has xs.length → (f i).has xs.length) :
    Fits (setCount B a f) ρ :=
  { hB with
    count := by
      intro x i xs hx hxs
      simp only [setCount] at hx
      split at hx
      next he =>
        subst he
        simp only [Option.map_eq_some_iff] at hx
        obtain ⟨j, hj, rfl⟩ := hx
        exact hf j xs hxs (hB.count x j xs hj hxs)
      next => exact hB.count x i xs hx hxs }

/-- `v op k` is false exactly when `v (negOp op) k` is true. -/
def negOp : BinaryOp → Option BinaryOp
  | .Lt => some .Ge
  | .Le => some .Gt
  | .Gt => some .Le
  | .Ge => some .Lt
  | .Eq => some .Ne
  | .Ne => some .Eq
  | _ => none

theorem negOp_sound {op n : BinaryOp} (hn : negOp op = some n) {a b : Option Val}
    (h : binop op a b = some (.bool false)) : binop n a b = some (.bool true) := by
  have h1 : op ≠ .And := by intro he; subst he; cases hn
  have h2 : op ≠ .Or := by intro he; subst he; cases hn
  have h3 : n ≠ .And := by intro he; subst he; cases op <;> cases hn
  have h4 : n ≠ .Or := by intro he; subst he; cases op <;> cases hn
  obtain ⟨x, y, rfl, rfl, hv⟩ := binop_strict h1 h2 h
  rw [binop_vals h3 h4]
  clear h
  cases x <;> cases y <;> try (simp [valOp] at hv; done)
  all_goals
    cases op <;> cases hn <;>
      simp only [valOp, intOp, decOp, boolOp, otherOp, timeOp, Option.some.injEq, Val.bool.injEq,
        reduceCtorEq, decide_eq_false_iff_not, decide_eq_true_eq, Int.not_lt, Int.not_le,
        Rat.not_lt, Rat.not_le, Decidable.not_not, ne_eq, ge_iff_le, gt_iff_lt] at hv ⊢ <;>
      first | assumption | cases hv

/-- Narrow an interval of decimals by `v op k` (the variable on the left). -/
def narrowDec (op : BinaryOp) (k : Dec) (i : DIv) : DIv :=
  match op with
  | .Lt => ⟨i.lo, innerHi i.hi ⟨some k, true⟩⟩
  | .Le => ⟨i.lo, innerHi i.hi ⟨some k, false⟩⟩
  | .Gt => ⟨innerLo i.lo ⟨some k, true⟩, i.hi⟩
  | .Ge => ⟨innerLo i.lo ⟨some k, false⟩, i.hi⟩
  | .Eq => ⟨innerLo i.lo ⟨some k, false⟩, innerHi i.hi ⟨some k, false⟩⟩
  | _ => i

theorem narrowDec_sound {op : BinaryOp} {k : Dec} {i : DIv} {q : Rat} (hi : i.has q)
    (h : decOp op q k.val = some (.bool true)) : (narrowDec op k i).has q := by
  obtain ⟨h1, h2⟩ := hi
  cases op <;> simp only [decOp, Option.some.injEq, Val.bool.injEq, decide_eq_true_eq,
    reduceCtorEq] at h <;> unfold narrowDec
  case Lt => exact ⟨h1, innerHi_sound h2 ⟨Rat.le_of_lt h, fun _ => h⟩⟩
  case Le => exact ⟨h1, innerHi_sound h2 ⟨h, fun h => by cases h⟩⟩
  case Gt => exact ⟨innerLo_sound h1 ⟨Rat.le_of_lt h, fun _ => h⟩, h2⟩
  case Ge => exact ⟨innerLo_sound h1 ⟨h, fun h => by cases h⟩, h2⟩
  case Eq =>
    subst h
    exact ⟨innerLo_sound h1 ⟨Rat.le_refl, fun h => by cases h⟩,
      innerHi_sound h2 ⟨Rat.le_refl, fun h => by cases h⟩⟩
  all_goals exact ⟨h1, h2⟩

theorem decOp_flip {op : BinaryOp} {p q : Rat} (h : decOp op q p = some (.bool true)) :
    decOp (flip op) p q = some (.bool true) := by
  cases op <;> simp only [decOp, Ranges.flip, Option.some.injEq, Val.bool.injEq, reduceCtorEq,
    decide_eq_true_eq] at h ⊢ <;> first | exact h | exact h.symm | exact Ne.symm h

/-- A number written in the model. -/
def litNumber : Expr → Option Dec
  | .IntLit k => some (.ofInt k)
  | .DecimalLit s => parseDecimal s
  | _ => none

theorem litNumber_eval {ρ : Env} {e : Expr} {k : Dec} (h : litNumber e = some k) :
    ∃ w, eval ρ e = some w ∧ w.num = some k.val := by
  cases e <;> simp only [litNumber, Option.some.injEq, reduceCtorEq] at h
  · subst h; exact ⟨_, rfl, by rw [val_ofInt]; rfl⟩
  · exact ⟨_, by simp only [eval, h]; rfl, rfl⟩

/-- A decimal attribute or parameter narrowed by `v op k`. -/
def setDec (B : Bounds) (op : BinaryOp) (k : Dec) : Expr → Bounds
  | .AttrRef a =>
    { B with dattr := fun x => if x = a then (B.dattr a).map (narrowDec op k) else B.dattr x }
  | .ParamRef p =>
    { B with dparam := fun x => if x = p then (B.dparam p).map (narrowDec op k) else B.dparam x }
  | _ => B

/-- What a comparison of a decimal attribute or parameter with a number
establishes. -/
def decFact (B : Bounds) (op : BinaryOp) (l r : Expr) : Bounds :=
  match litNumber r with
  | some k => setDec B op k l
  | none =>
    match litNumber l with
    | some k => setDec B (flip op) k r
    | none => B

theorem setDec_sound {B : Bounds} {ρ : Env} {op : BinaryOp} {k : Dec} {e : Expr} (hB : Fits B ρ)
    (h : ∀ w q, eval ρ e = some w → w.num = some q → decOp op q k.val = some (.bool true)) :
    Fits (setDec B op k e) ρ := by
  unfold setDec
  split
  next a =>
    exact { hB with
      dattr := by
        intro x i w hx hw
        simp only at hx
        split at hx
        next he =>
          subst he
          simp only [Option.map_eq_some_iff] at hx
          obtain ⟨j, hj, rfl⟩ := hx
          obtain ⟨q, hq, hi⟩ := hB.dattr x j w hj hw
          exact ⟨q, hq, narrowDec_sound hi (h w q hw hq)⟩
        next => exact hB.dattr x i w hx hw }
  next p =>
    exact { hB with
      dparam := by
        intro x i w hx hw
        simp only at hx
        split at hx
        next he =>
          subst he
          simp only [Option.map_eq_some_iff] at hx
          obtain ⟨j, hj, rfl⟩ := hx
          obtain ⟨q, hq, hi⟩ := hB.dparam x j w hj hw
          exact ⟨q, hq, narrowDec_sound hi (h w q hw hq)⟩
        next => exact hB.dparam x i w hx hw }
  next => exact hB

/-- A comparison of two numbers that holds, as one of fractions. -/
theorem binop_num {op : BinaryOp} (hop : isCmp op = true) {a b : Option Val}
    (h : binop op a b = some (.bool true)) {x y : Val} {p q : Rat} (hx : a = some x)
    (hy : b = some y) (hp : x.num = some p) (hq : y.num = some q) :
    decOp op p q = some (.bool true) := by
  have h1 : op ≠ .And ∧ op ≠ .Or := by cases op <;> first | exact ⟨by decide, by decide⟩ | cases hop
  subst hx; subst hy
  rw [binop_vals h1.1 h1.2, valOp_num hop hp hq] at h
  exact h

theorem decFact_sound {B : Bounds} {ρ : Env} {op : BinaryOp} (hop : isCmp op = true) {l r : Expr}
    (hB : Fits B ρ) (h : binop op (eval ρ l) (eval ρ r) = some (.bool true)) :
    Fits (decFact B op l r) ρ := by
  unfold decFact
  split
  next k hk =>
    obtain ⟨y, hy, hq⟩ := litNumber_eval (ρ := ρ) hk
    exact setDec_sound hB fun w p hw hp => binop_num hop h hw hy hp hq
  next =>
    split
    next k hk =>
      obtain ⟨x, hx, hp⟩ := litNumber_eval (ρ := ρ) hk
      exact setDec_sound hB fun w q hw hq => decOp_flip (binop_num hop h hx hw hp hq)
    next => exact hB

theorem comparison_isCmp {op : BinaryOp} (h : Comparison op) : isCmp op = true := by
  rcases h with rfl | rfl | rfl | rfl | rfl <;> rfl

theorem negOp_isCmp {op n : BinaryOp} (h : negOp op = some n) : isCmp n = true := by
  cases op <;> cases h <;> rfl

/-- One comparison of a variable or a count with a number: what a
conditional value's condition establishes for its branches (the facts
about whole calculations, which need `bound`, are left out). -/
def simpleFact (B : Bounds) (op : BinaryOp) : Expr → Expr → Bounds
  | .AttrRef a, .IntLit k => setAttr B a (narrow op k)
  | .ParamRef p, .IntLit k => setParam B p (narrow op k)
  | .IntLit k, .AttrRef a => setAttr B a (narrow (flip op) k)
  | .IntLit k, .ParamRef p => setParam B p (narrow (flip op) k)
  | .Count a, .IntLit k => setCount B a (narrow op k)
  | .IntLit k, .Count a => setCount B a (narrow (flip op) k)
  | _, _ => B

theorem simpleFact_sound {B : Bounds} {ρ : Env} {op : BinaryOp} {l r : Expr} (hB : Fits B ρ)
    (h : binop op (eval ρ l) (eval ρ r) = some (.bool true)) : Fits (simpleFact B op l r) ρ := by
  unfold simpleFact
  split
  next a k =>
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi h
  next p k =>
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi h
  next k a =>
    exact setAttr_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi (flip_sound h)
  next k p =>
    exact setParam_sound hB fun i v hv hi => by
      simp only [eval] at h; rw [hv, binop_ints] at h; exact narrow_sound hi (flip_sound h)
  next a k =>
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, binop_ints] at h; exact narrow_sound hi h
  next k a =>
    exact setCount_sound hB fun i xs hxs hi => by
      simp only [eval, hxs, Option.map_some, binop_ints] at h; exact narrow_sound hi (flip_sound h)
  next => exact hB

/-- What a true condition establishes, through `and`, with `simpleFact`. -/
def assume (B : Bounds) : Expr → Bounds
  | .Binary .And l r => assume (assume B l) r
  | .Binary op l r => if Comparison op then simpleFact (decFact B op l r) op l r else B
  | _ => B

/-- What a false condition establishes, through `or`, with `simpleFact`. -/
def assumeNot (B : Bounds) : Expr → Bounds
  | .Binary .Or l r => assumeNot (assumeNot B l) r
  | .Binary op l r =>
    match negOp op with
    | some n => simpleFact (decFact B n l r) n l r
    | none => B
  | _ => B

theorem assume_sound {ρ : Env} : ∀ (g : Expr) (B : Bounds), Fits B ρ →
    eval ρ g = some (.bool true) → Fits (assume B g) ρ := by
  intro g
  induction g using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro B hB hg
    cases op with
    | And =>
      simp only [eval] at hg
      obtain ⟨hl, hr⟩ := binop_and hg
      exact ihr _ (ihl B hB hl) hr
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | Or | Div | Pow | Earlier | Later =>
      simp only [assume]
      split
      next hc => exact simpleFact_sound (decFact_sound (comparison_isCmp hc) hB hg) hg
      next => exact hB
  | _ => intro B hB _; simp only [assume]; exact hB

theorem assumeNot_sound {ρ : Env} : ∀ (g : Expr) (B : Bounds), Fits B ρ →
    eval ρ g = some (.bool false) → Fits (assumeNot B g) ρ := by
  intro g
  induction g using Qed.Expressions.Expr.rec (motive_2 := fun _ => True) with
  | nil => trivial
  | cons _ _ _ _ => trivial
  | Binary op l r ihl ihr =>
    intro B hB hg
    cases op with
    | Or =>
      simp only [eval] at hg
      obtain ⟨hl, hr⟩ := binop_or_false hg
      exact ihr _ (ihl B hB hl) hr
    | Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne | And | Div | Pow | Earlier | Later =>
      simp only [assumeNot]
      split
      next n hn =>
        simp only [eval] at hg
        exact simpleFact_sound (decFact_sound (negOp_isCmp hn) hB (negOp_sound hn hg)) (negOp_sound hn hg)
      next => exact hB
  | _ => intro B hB _; simp only [assumeNot]; exact hB

end Qed.Ranges
