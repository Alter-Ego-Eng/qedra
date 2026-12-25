/-
Decimals in ranges: the bounds of a decimal (`from 0.05 to 1`, `greater than
0 and at most 1`), the decimal numbers written in a model, and intervals of
decimals for the values set to a ranged decimal.

A bound is a whole number of parts of one: `min` and `max` count tenths to
the power of the range's `decimals` (none: whole numbers, or a measure's
counts). A decimal written in a model (`"0.05"`) is read exactly, as a
whole number of tenths to the power of its own decimals, and compared with
a bound as fractions are: by cross-multiplying. Nothing is rounded.
-/
import Qed.IR

namespace Qed.Ranges
open Qed Qed.IR

/-! ## Decimal numbers -/

/-- A decimal number exactly: `n` divided by 10 to the power `k`. -/
structure Dec where
  n : Int
  k : Nat
  deriving DecidableEq, Repr

def Dec.ofInt (v : Int) : Dec := ⟨v, 0⟩

/-- `a ≤ b`, compared at one scale. -/
def Dec.le (a b : Dec) : Bool := decide (a.n * 10 ^ b.k ≤ b.n * 10 ^ a.k)

/-- `a < b`. -/
def Dec.lt (a b : Dec) : Bool := decide (a.n * 10 ^ b.k < b.n * 10 ^ a.k)

def Dec.add (a b : Dec) : Dec := ⟨a.n * 10 ^ b.k + b.n * 10 ^ a.k, a.k + b.k⟩

def Dec.neg (a : Dec) : Dec := ⟨-a.n, a.k⟩

def Dec.mul (a b : Dec) : Dec := ⟨a.n * b.n, a.k + b.k⟩

/-- The digits of a whole number, at least `w` of them (zeros first). -/
def padded (v : Nat) (w : Nat) : String :=
  let s := toString v
  String.ofList (List.replicate (w - s.length) '0') ++ s

/-- A decimal as the language writes it: `0.05`, `negative 2.5`, `30`. -/
def Dec.text (a : Dec) : String :=
  let s := 10 ^ a.k
  let whole := a.n.natAbs / s
  let part := a.n.natAbs % s
  let sign := if a.n < 0 then "negative " else ""
  if part = 0 then s!"{sign}{whole}"
  else
    let digits := (padded part a.k).toList.reverse.dropWhile (· = '0') |>.reverse
    s!"{sign}{whole}.{String.ofList digits}"

/-- A decimal as the IR writes it (`"0.05"`, `"-2.5"`, `"3"`): none if it
is not one. -/
def parseDecimal (s : String) : Option Dec :=
  let (neg, body) := match s.toList with
    | '-' :: r => (true, r)
    | r => (false, r)
  let w := body.takeWhile (· ≠ '.')
  let rest := body.dropWhile (· ≠ '.')
  let f := rest.drop 1
  if w.isEmpty || !w.all Char.isDigit || !f.all Char.isDigit || (!rest.isEmpty && f.isEmpty) then none
  else
    let v : Int := (String.ofList (w ++ f)).toNat!
    some ⟨if neg then -v else v, f.length⟩

end Qed.Ranges

/-! ## Bounds -/

namespace Qed.Types
open Qed.Ranges (Dec)

/-- A bound of a range as a decimal: a count of its decimals. -/
def Range.lo (r : Range) : Dec := ⟨r.min, (r.decimals.getD 0).toNat⟩
def Range.hi (r : Range) : Dec := ⟨r.max, (r.decimals.getD 0).toNat⟩

/-- `10` to the power of the range's decimals. -/
def Range.scale (r : Range) : Int := 10 ^ (r.decimals.getD 0).toNat

/-- Whether the range has a lower bound (`at most 1` has none). -/
def Range.hasMin (r : Range) : Bool := r.unbounded != some .Below

/-- Whether the range has an upper bound (`at least 0` has none). -/
def Range.hasMax (r : Range) : Bool := r.unbounded != some .Above

/-- Whether a decimal lies in the range, each bound excluded or not; a
missing bound holds every value. -/
def Range.holds (r : Range) (x : Dec) : Bool :=
  (!r.hasMin || if r.minExcluded then r.lo.lt x else r.lo.le x)
  && (!r.hasMax || if r.maxExcluded then x.lt r.hi else x.le r.hi)

/-- A range of whole numbers: whole bounds, both written and both
included. Only a decimal excludes a bound or has one only; an integer takes
the next whole number. -/
def Range.whole (r : Range) : Bool :=
  r.decimals.isNone && !r.minExcluded && !r.maxExcluded && r.unbounded.isNone

/-- The same range with whole bounds, the next whole numbers inside: what
an integer writes instead (`greater than 0 and at most 5` is `from 1 to 5`). -/
def Range.wholeText (r : Range) : String :=
  let s := r.scale
  let lo := -((-r.min) / s) + (if r.minExcluded ∧ r.min % s = 0 then 1 else 0)
  let hi := r.max / s - (if r.maxExcluded ∧ r.max % s = 0 then 1 else 0)
  s!"from {(Dec.ofInt lo).text} to {(Dec.ofInt hi).text}"

end Qed.Types

namespace Qed.Ranges
open Qed.IR

/-- The range as the language writes it: `from 0 to 1200`, `greater than 0
and at most 1`, `at least 0 and less than 1`, `greater than 0 and less
than 1`, or one bound: `at least 0`, `greater than 0`, `at most 1`, `less
than 1`. -/
def rangeText (r : Range) : String :=
  let low := if r.minExcluded then s!"greater than {r.lo.text}" else s!"at least {r.lo.text}"
  let high := if r.maxExcluded then s!"less than {r.hi.text}" else s!"at most {r.hi.text}"
  if !r.hasMax then low
  else if !r.hasMin then high
  else match r.minExcluded, r.maxExcluded with
  | false, false => s!"from {r.lo.text} to {r.hi.text}"
  | _, _ => s!"{low} and {high}"

/-! ## Intervals of decimals -/

/-- One end of an interval of decimals: the number, none when the interval
has no end on that side (below every number for a lower end, above every
number for an upper end), and whether the interval leaves it out. -/
structure End where
  val : Option Dec
  out : Bool
  deriving DecidableEq, Repr

/-- The values a decimal expression may take: between its ends. -/
structure DIv where
  lo : End
  hi : End
  deriving DecidableEq, Repr

def DIv.ofRange (r : Range) : DIv :=
  ⟨⟨if r.hasMin then some r.lo else none, r.minExcluded⟩,
   ⟨if r.hasMax then some r.hi else none, r.maxExcluded⟩⟩

def DIv.point (x : Dec) : DIv := ⟨⟨some x, false⟩, ⟨some x, false⟩⟩

/-- The smaller lower end: an end left out only if both are, at one value. -/
def lowest (a b : End) : End :=
  match a.val, b.val with
  | none, _ => a
  | _, none => b
  | some x, some y => if x.lt y then a else if y.lt x then b else ⟨a.val, a.out && b.out⟩

def highest (a b : End) : End :=
  match a.val, b.val with
  | none, _ => a
  | _, none => b
  | some x, some y => if y.lt x then a else if x.lt y then b else ⟨a.val, a.out && b.out⟩

def DIv.hull (i j : DIv) : DIv := ⟨lowest i.lo j.lo, highest i.hi j.hi⟩

/-- Two ends added: none if either is. -/
def End.add (a b : End) : End :=
  match a.val, b.val with
  | some x, some y => ⟨some (x.add y), a.out || b.out⟩
  | _, _ => ⟨none, false⟩

/-- A sum reaches its lower end only when both terms reach theirs. -/
def DIv.add (i j : DIv) : DIv := ⟨i.lo.add j.lo, i.hi.add j.hi⟩

def DIv.neg (i : DIv) : DIv := ⟨⟨i.hi.val.map Dec.neg, i.hi.out⟩, ⟨i.lo.val.map Dec.neg, i.lo.out⟩⟩

/-- A number, or beyond every number below or above: the ends of a
product of intervals with a missing end. -/
inductive Ext where
  | below
  | num (x : Dec)
  | above
  deriving DecidableEq, Repr

def Ext.sign : Ext → Int
  | .below => -1
  | .above => 1
  | .num x => if x.n < 0 then -1 else if x.n = 0 then 0 else 1

/-- A product, where a missing end times zero is zero. -/
def Ext.mul : Ext → Ext → Ext
  | .num x, .num y => .num (x.mul y)
  | a, b =>
    let s := a.sign * b.sign
    if s = 0 then .num (Dec.ofInt 0) else if s < 0 then .below else .above

def Ext.lt : Ext → Ext → Bool
  | .below, .below => false
  | .below, _ => true
  | .num _, .below => false
  | .num x, .num y => x.lt y
  | .num _, .above => true
  | .above, _ => false

/-- A product, with its ends kept in: a wider interval, never a narrower. -/
def DIv.mul (i j : DIv) : DIv :=
  let lo := fun (e : End) => match e.val with | some x => Ext.num x | none => Ext.below
  let hi := fun (e : End) => match e.val with | some x => Ext.num x | none => Ext.above
  let p := (lo i.lo).mul (lo j.lo)
  let ps := [p, (lo i.lo).mul (hi j.hi), (hi i.hi).mul (lo j.lo), (hi i.hi).mul (hi j.hi)]
  let least := ps.foldl (fun m x => if x.lt m then x else m) p
  let most := ps.foldl (fun m x => if m.lt x then x else m) p
  let val := fun (x : Ext) => match x with | .num d => some d | _ => none
  ⟨⟨val least, false⟩, ⟨val most, false⟩⟩

/-- The interval lies within the range: each bound the range has, the
interval's end meets. -/
def DIv.within (i : DIv) (r : Range) : Bool :=
  (!r.hasMin || match i.lo.val with
    | none => false
    | some v => if r.minExcluded then r.lo.lt v || (r.lo.le v && i.lo.out) else r.lo.le v)
  && (!r.hasMax || match i.hi.val with
    | none => false
    | some v => if r.maxExcluded then v.lt r.hi || (v.le r.hi && i.hi.out) else v.le r.hi)

def DIv.text (i : DIv) : String :=
  let low := fun (v : Dec) => if i.lo.out then s!"greater than {v.text}" else s!"at least {v.text}"
  let high := fun (v : Dec) => if i.hi.out then s!"less than {v.text}" else s!"at most {v.text}"
  match i.lo.val, i.hi.val with
  | none, none => "any number"
  | some x, none => s!"anything {low x}"
  | none, some y => s!"anything {high y}"
  | some x, some y =>
    if x.text = y.text ∧ !i.lo.out ∧ !i.hi.out then x.text else
    match i.lo.out, i.hi.out with
    | false, false => s!"anything from {x.text} to {y.text}"
    | _, _ => s!"anything {low x} and {high y}"

end Qed.Ranges
