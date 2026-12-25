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

/-- Whether a decimal lies in the range, each bound excluded or not. -/
def Range.holds (r : Range) (x : Dec) : Bool :=
  (if r.minExcluded then r.lo.lt x else r.lo.le x)
  && (if r.maxExcluded then x.lt r.hi else x.le r.hi)

/-- A range of whole numbers: whole bounds, both included. Only a decimal
excludes a bound; an integer takes the next whole number. -/
def Range.whole (r : Range) : Bool := r.decimals.isNone && !r.minExcluded && !r.maxExcluded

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
than 1`. -/
def rangeText (r : Range) : String :=
  match r.minExcluded, r.maxExcluded with
  | false, false => s!"from {r.lo.text} to {r.hi.text}"
  | true, false => s!"greater than {r.lo.text} and at most {r.hi.text}"
  | false, true => s!"at least {r.lo.text} and less than {r.hi.text}"
  | true, true => s!"greater than {r.lo.text} and less than {r.hi.text}"

/-! ## Intervals of decimals -/

/-- One end of an interval of decimals: the number, and whether the
interval leaves it out. -/
structure End where
  val : Dec
  out : Bool
  deriving DecidableEq, Repr

/-- The values a decimal expression may take: between its ends. -/
structure DIv where
  lo : End
  hi : End
  deriving DecidableEq, Repr

def DIv.ofRange (r : Range) : DIv := ⟨⟨r.lo, r.minExcluded⟩, ⟨r.hi, r.maxExcluded⟩⟩

def DIv.point (x : Dec) : DIv := ⟨⟨x, false⟩, ⟨x, false⟩⟩

/-- The smaller lower end: an end left out only if both are, at one value. -/
def lowest (a b : End) : End :=
  if a.val.lt b.val then a else if b.val.lt a.val then b else ⟨a.val, a.out && b.out⟩

def highest (a b : End) : End :=
  if b.val.lt a.val then a else if a.val.lt b.val then b else ⟨a.val, a.out && b.out⟩

def DIv.hull (i j : DIv) : DIv := ⟨lowest i.lo j.lo, highest i.hi j.hi⟩

/-- A sum reaches its lower end only when both terms reach theirs. -/
def DIv.add (i j : DIv) : DIv :=
  ⟨⟨i.lo.val.add j.lo.val, i.lo.out || j.lo.out⟩, ⟨i.hi.val.add j.hi.val, i.hi.out || j.hi.out⟩⟩

def DIv.neg (i : DIv) : DIv := ⟨⟨i.hi.val.neg, i.hi.out⟩, ⟨i.lo.val.neg, i.lo.out⟩⟩

/-- A product, with its ends kept in: a wider interval, never a narrower. -/
def DIv.mul (i j : DIv) : DIv :=
  let ps := [i.lo.val.mul j.lo.val, i.lo.val.mul j.hi.val, i.hi.val.mul j.lo.val, i.hi.val.mul j.hi.val]
  let lo := ps.foldl (fun m x => if x.lt m then x else m) (i.lo.val.mul j.lo.val)
  let hi := ps.foldl (fun m x => if m.lt x then x else m) (i.lo.val.mul j.lo.val)
  ⟨⟨lo, false⟩, ⟨hi, false⟩⟩

/-- The interval lies within the range. -/
def DIv.within (i : DIv) (r : Range) : Bool :=
  (if r.minExcluded then r.lo.lt i.lo.val || (r.lo.le i.lo.val && i.lo.out) else r.lo.le i.lo.val)
  && (if r.maxExcluded then i.hi.val.lt r.hi || (i.hi.val.le r.hi && i.hi.out) else i.hi.val.le r.hi)

def DIv.text (i : DIv) : String :=
  if i.lo.val.text = i.hi.val.text ∧ !i.lo.out ∧ !i.hi.out then i.lo.val.text else
  match i.lo.out, i.hi.out with
  | false, false => s!"anything from {i.lo.val.text} to {i.hi.val.text}"
  | true, false => s!"anything greater than {i.lo.val.text} and at most {i.hi.val.text}"
  | false, true => s!"anything at least {i.lo.val.text} and less than {i.hi.val.text}"
  | true, true => s!"anything greater than {i.lo.val.text} and less than {i.hi.val.text}"

end Qed.Ranges
