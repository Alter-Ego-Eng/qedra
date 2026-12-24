/-
Units of measures (step 48, brought forward by step 49): numbers added,
subtracted, compared or chosen between are of one unit, and a value set to
an attribute is of the attribute's unit (catalogue entries U.*).

- A measure (`measure in millimetres`) has the unit of its attribute or
  parameter; another integer or decimal is a plain number (unit one).
- A number written in the model (`900`) takes the unit of what it is used
  with: `the width is at least 900` reads 900 millimetres.
- A product has the product of the units (millimetres times millimetres
  are square millimetres). Two units are the same when they have the same
  dimension and the same size; units of the same dimension and another
  size (millimetres, metres) are refused with a hint to convert.
- U.Mismatch: a sum, a difference, a comparison or a choice between two
  values of different units.
- U.Set: a value set to an attribute in another unit than the attribute's.
- A number written with its unit (`1.8 square metres`, a conversion of the
  number by one) is of that unit; with decimals, the lowering has made it
  a count of the resolution of the measure it is used with, and of that
  resolution.
- U.Convert: a conversion (`the width in millimetres`) of a measure to a
  unit of the same quantity, by the whole number of the new unit that one
  of the old makes (the resolver computes the factor; this checks it).

`unitOf` is the analysis; what it does not follow (calls of operations,
derived values read elsewhere, objects at the ends of associations, text
and list operations other than sums, extremes and sums over linked
objects) is of unknown unit (`any`)
and accepted, never refused.
-/
import Qed.Gate.Expressions

namespace Qed.UnitGate
open Qed Qed.IR Qed.Expressions
open Qed.Diagnostics (ModelRule)

/-- The unit of a measure (`Qed.Types.Unit`). -/
abbrev Measure := Qed.Types.Unit

/-! ## Units -/

/-- What is known of the unit of an expression. -/
inductive U where
  /-- A number written in the model: of the unit it is used with. -/
  | poly
  | known (u : Measure)
  /-- A decimal written in the model. Beside a measure it is refused: the
  lowering (`crates/model/src/decimals.rs`) makes every decimal that fits a
  measure's resolution a whole number, so one left there has more
  decimals than the measure holds. -/
  | decimal
  /-- Not a number, or not followed by the analysis. -/
  | any
  deriving Inhabited

/-- The unit of plain numbers: no dimension, size one. -/
def one : Measure :=
  { name := "", length := 0, mass := 0, time := 0, current := 0, temperature := 0,
    amount := 0, luminosity := 0, angle := 0, numerator := 1, denominator := 1 }

def dims (u : Measure) : List Int :=
  [u.length, u.mass, u.time, u.current, u.temperature, u.amount, u.luminosity, u.angle]

/-- The same dimension and the same size. -/
def same (a b : Measure) : Bool :=
  dims a == dims b && a.numerator * b.denominator == b.numerator * a.denominator

def times (a b : Measure) : Measure :=
  { name := if a.name = "" then b.name else if b.name = "" then a.name
      else s!"{a.name} times {b.name}",
    length := a.length + b.length, mass := a.mass + b.mass, time := a.time + b.time,
    current := a.current + b.current, temperature := a.temperature + b.temperature,
    amount := a.amount + b.amount, luminosity := a.luminosity + b.luminosity,
    angle := a.angle + b.angle,
    numerator := a.numerator * b.numerator, denominator := a.denominator * b.denominator }

/-- How a unit is named in messages. -/
def unitText (u : Measure) : String :=
  if u.name ≠ "" then u.name
  else if dims u == dims one then "a plain number" else "a product of units"

def ofType (t : TypeRef) (unit : Option Measure) : U :=
  match unit with
  | some u => .known u
  | none => if t == intT || t == decT then .known one else .any

def ofAttr (x : Attribute) : U := ofType x.type x.unit

/-- A unit of the catalogue or a product of units, not a plain number. -/
def isMeasure (u : Measure) : Bool := !same u one

def finer (verb joiner : String) (a : Measure) : String :=
  s!"{verb} {unitText a} {joiner} a number with more decimals than they hold"

/-- `a` and `b` are of one unit: that unit. -/
def agree (verb joiner : String) : U → U → Except String U
  | .poly, b => .ok b
  | a, .poly => .ok a
  | .any, _ => .ok .any
  | _, .any => .ok .any
  | .decimal, .decimal => .ok .decimal
  | .known a, .decimal | .decimal, .known a =>
    if isMeasure a then .error (finer verb joiner a) else .ok (.known a)
  | .known a, .known b =>
    if same a b then .ok (.known a)
    else if dims a == dims b then
      .error s!"{verb} {unitText a} {joiner} {unitText b}: the same quantity in two units"
    else .error s!"{verb} {unitText a} {joiner} {unitText b}, which measure different quantities"

def mul : U → U → U
  | .poly, b => b
  | a, .poly => a
  | .decimal, b => b
  | a, .decimal => a
  | .known a, .known b => .known (times a b)
  | _, _ => .any

/-- One over a unit: `one divided by seconds` from `seconds`. -/
def inverse (a : Measure) : Measure :=
  { name := if a.name = "" then "" else s!"one divided by {a.name}",
    length := -a.length, mass := -a.mass, time := -a.time, current := -a.current,
    temperature := -a.temperature, amount := -a.amount, luminosity := -a.luminosity,
    angle := -a.angle, numerator := a.denominator, denominator := a.numerator }

/-- The unit of a quotient (step 57): a number written in the model or a
decimal is a plain number there. -/
def quot : U → U → U
  | a, .poly => a
  | a, .decimal => a
  | .poly, .known b => .known (inverse b)
  | .decimal, .known b => .known (inverse b)
  | .known a, .known b =>
    let q := times a (inverse b)
    -- Unit names are plural: `metres divided by seconds`.
    .known { q with name := if b.name = "" then a.name
      else if a.name = "" then s!"one divided by {b.name}"
      else s!"{a.name} divided by {b.name}" }
  | _, _ => .any

/-- The square root of a whole number, if it has one. -/
def exactRoot (n : Int) : Option Int :=
  let r := Nat.sqrt n.natAbs
  if n ≥ 0 ∧ (r * r : Nat) = n.natAbs then some r else none

/-- The unit whose square is `u`: half its dimension, the root of its size. -/
def root (u : Measure) : Option Measure :=
  if (dims u).all (· % 2 == 0) then
    match exactRoot u.numerator, exactRoot u.denominator with
    | some n, some d =>
      some { name := if u.name = "" then "" else s!"the square root of {u.name}",
             length := u.length / 2, mass := u.mass / 2, time := u.time / 2,
             current := u.current / 2, temperature := u.temperature / 2,
             amount := u.amount / 2, luminosity := u.luminosity / 2, angle := u.angle / 2,
             numerator := n, denominator := d }
    | _, _ => none
  else none

/-- A plain number, or one whose unit is not known. -/
def plainOrUnknown : U → Bool
  | .known u => dims u == dims one
  | _ => true

/-- An angle or a plain number: what trigonometry reads. -/
def angleOrPlain : U → Bool
  | .known u => dims u == dims one || dims u == dims { one with angle := 1 }
  | _ => true

/-- The unit of a function of a formula of the argument's unit `a`. -/
def applied (f : Function) (a : U) : Except String U :=
  match f with
  | .Floor | .Ceiling | .Abs | .Min | .Max => .ok a
  | .Sqrt =>
    match a with
    | .known u =>
      match root u with
      | some r => .ok (.known r)
      | none => .error s!"takes the square root of {unitText u}, which is not the square of a unit"
    | other => .ok other
  | .Exp | .Ln =>
    if plainOrUnknown a then .ok (.known one)
    else .error "takes the exponential or the logarithm of a measure: divide it by its unit first"
  | .Sin | .Cos | .Tan =>
    if angleOrPlain a then .ok (.known one)
    else .error "takes a trigonometric function of a measure that is not an angle"

/-- Why units do not agree, and whether a conversion is at fault. -/
structure Fault where
  convert : Bool
  msg : String

abbrev R := Except Fault U

def plain : Except String U → R
  | .ok u => .ok u
  | .error m => .error ⟨false, m⟩

/-- `e in u` by the factor `f`: `e` is a measure of the same quantity, and
one of its unit is `f` of `u`. -/
def convertOk (u : Measure) (f : Int) : U → R
  | .known s =>
    if dims s != dims u then
      .error ⟨true, s!"converts {unitText s} to {unitText u}, which measure different quantities"⟩
    else if 1 ≤ f && s.numerator * u.denominator == f * u.numerator * s.denominator then
      .ok (.known u)
    else
      .error ⟨true, s!"converts {unitText s} to {unitText u} by {f}, the wrong factor: one in {unitText s} is not {f} in {unitText u}"⟩
  | _ => .error ⟨true, s!"converts a value that is not a measure to {unitText u}"⟩

/-- The unit of an expression, or why its units do not agree. -/
def unitOf (Γ : Ctx) : Expr → R
  | .IntLit _ => .ok .poly
  | .DecimalLit _ => .ok .decimal
  | .AttrRef a => .ok ((Γ.attrs.find? (·.id == a)).elim .any ofAttr)
  | .Before a => .ok ((Γ.attrs.find? (·.id == a)).elim .any ofAttr)
  | .ParamRef p => .ok ((Γ.params.find? (·.name == p)).elim .any fun x => ofType x.type x.unit)
  | .Unary .Neg e => unitOf Γ e
  | .Unary .Not e => do let _ ← unitOf Γ e; pure .any
  | .Binary op l r => do
    let a ← unitOf Γ l
    let b ← unitOf Γ r
    match op with
    | .Add => plain (agree "adds" "and" a b)
    | .Sub => plain (agree "subtracts" "and" a b)
    | .Mul => pure (mul a b)
    | .Div => pure (quot a b)
    -- Whole powers up to 16 are products before the gate; any other
    -- power is of a plain number.
    | .Pow =>
      if plainOrUnknown a ∧ plainOrUnknown b then pure (mul a b)
      else .error ⟨false, "raises a measure to a power that is not a whole number up to 16"⟩
    | .Eq | .Ne | .Lt | .Le | .Gt | .Ge | .Earlier | .Later => do
      let _ ← plain (agree "compares" "with" a b); pure .any
    | .And | .Or => pure .any
  | .Count _ => .ok (.known one)
  | .LinkedCount _ => .ok (.known one)
  | .Sum a => .ok ((Γ.listAttr a).elim .any ofAttr)
  | .Extreme a _ _ => .ok ((Γ.listAttr a).elim .any ofAttr)
  | .Member o a =>
    match infer Γ o with
    | some (.ClassTypeRef c) => .ok ((Γ.attrOf (some c) a).elim .any ofAttr)
    | _ => .ok .any
  | .Choice c x y => do
    let _ ← unitOf Γ c
    let a ← unitOf Γ x
    let b ← unitOf Γ y
    plain (agree "chooses between" "and" a b)
  | .Exists v a b | .ForAll v a b =>
    match Γ.listAttr a with
    | some x => do let _ ← unitOf (Γ.bind v x) b; pure .any
    | none => .ok .any
  | .LinkedSum v e b =>
    match Γ.self.bind (Γ.linkList · e) with
    | some k => unitOf (Γ.bindObj v k) b
    | none => .ok .any
  | .LinkedEach _ v e b =>
    match Γ.self.bind (Γ.linkList · e) with
    | some k => do let _ ← unitOf (Γ.bindObj v k) b; pure .any
    | none => .ok .any
  -- A number written with its unit (`1.8 square metres`): of that unit,
  -- once the lowering has placed it; a decimal left there has more
  -- decimals than the measure it is used with holds.
  | .Convert (.IntLit _) u 1 => .ok (.known u)
  | .Convert (.DecimalLit v) u 1 =>
    .error ⟨false, s!"{v} {unitText u} has more decimals than the measure it is used with holds"⟩
  | .Convert e u f => do convertOk u f (← unitOf Γ e)
  | .Formula e => unitOf Γ e
  | .Apply f x .nil => do plain (applied f (← unitOf Γ x))
  | _ => .ok .any

def isOk : R → Bool
  | .ok _ => true
  | .error _ => false

/-- The value set to `target` is of its unit. -/
def setOk (Γ : Ctx) (a : Assignment) : R := do
  let v ← unitOf Γ a.value
  match Γ.attrs.find? (·.id == a.target) with
  | some x =>
    match agree "" "" (ofAttr x) v, ofAttr x, v with
    | .error _, .known t, .known w =>
      .error ⟨false, s!"sets the {words x.name}, in {unitText t}, to a value in {unitText w}"⟩
    | .error _, .known t, .decimal =>
      .error ⟨false,
        s!"sets the {words x.name}, in {unitText t}, to a number with more decimals than it holds"⟩
    | r, _, _ => plain r
  | none => pure .any

/-! ## Obligations -/

inductive Task where
  | rule (p : Class × Invariant)
  | guard (p : Class × Transition)
  | set (q : Class × Transition × Assignment)
  | derived (c : Class) (d : Derived)

def tasks (m : Model) : List Task :=
  (classInvariants m).map .rule ++ (classTransitions m).map .guard
  ++ (classAssignments m).map .set
  ++ m.classes.toList.flatMap fun c => c.derived.toList.map (.derived c)

def outcome (m : Model) : Task → R
  | .rule p => unitOf (classCtx m p.1 p.2.params.toList) p.2.expr
  | .guard p => match p.2.guard with
    | some g => unitOf (transitionCtx m p) g
    | none => .ok .any
  | .set q => setOk (transitionCtx m (q.1, q.2.1)) q.2.2
  | .derived c d => unitOf (classCtx m c []) d.value

/-- Every value of a rule, a condition, an effect or a derived value is
combined with values of its unit only. -/
def Good (m : Model) (t : Task) : Prop := isOk (outcome m t) = true

def Spec (m : Model) : Prop := ∀ t ∈ tasks m, Good m t

def element : Task → String
  | .rule p => p.2.id
  | .guard p => p.2.id
  | .set q => q.2.1.id
  | .derived _ d => d.id

def taskCheck (m : Model) (t : Task) : Option Diagnostic :=
  match outcome m t, t with
  | .ok _, _ => none
  | .error ⟨true, msg⟩, _ => some (err (element t) ModelRule.UConvert msg
      "convert a measure to a unit of its quantity as fine or finer: write `the X in UNIT`")
  | .error ⟨false, msg⟩, .set _ => some (err (element t) ModelRule.USet msg
      "set a value of the attribute's unit: convert it (`the X in UNIT`), or change the attribute's unit")
  | .error ⟨false, msg⟩, _ => some (err (element t) ModelRule.UMismatch msg
      "combine values of one unit: convert one of them (`the X in UNIT`), or change an attribute's unit")

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  unfold Good isOk
  unfold taskCheck at h
  cases ho : outcome m t with
  | ok _ => rfl
  | error fl =>
    obtain ⟨c, msg⟩ := fl
    cases c <;> cases t <;> simp [ho] at h

theorem sound (m : Model) (h : check m = []) : Spec m :=
  fun t ht => taskCheck_sound m t (report_sound h t ht)

end Qed.UnitGate
