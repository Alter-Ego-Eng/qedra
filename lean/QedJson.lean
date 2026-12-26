/-
JSON for the gate: just what canonical IR JSON needs (null, true/false,
integers, strings, arrays, objects), with only Lean's core library.

`Lean.Data.Json` imports a large part of the Lean library: a program using it
is about 120 MB and starts in about 70 ms; with this module the gate is a few
MB and starts in a few ms. The printer writes canonical JSON as the Rust side
does (`qed ir compact`): no spaces, object keys sorted, strings escaped as
serde_json escapes them.
-/

namespace QedJson

inductive Json where
  | null
  | bool (b : Bool)
  | num (n : Int)
  | str (s : String)
  | arr (a : Array Json)
  | obj (kvs : Array (String × Json))
  deriving Inhabited

namespace Json

/-- The value of a key of an object; `null` when absent (an absent optional
value), or when this is not an object. -/
def field (j : Json) (k : String) : Json :=
  match j with
  | .obj kvs => (kvs.find? (·.1 == k)).map (·.2) |>.getD .null
  | _ => .null

/-- An externally tagged variant: `"Tag"` or `{"Tag": {...}}`. -/
def variant (j : Json) : Except String (String × Json) :=
  match j with
  | .str t => .ok (t, .null)
  | .obj #[(t, body)] => .ok (t, body)
  | _ => .error "expected a variant: a string or an object with one key"

/-! Walks of a JSON tree. They are total: the gate reasons about what they
find (`mem_walk`), which it could not of a `partial` function. -/

theorem value_lt {kvs : Array (String × Json)} {p : String × Json} (h : p ∈ kvs) :
    sizeOf p.2 < sizeOf (Json.obj kvs) := by
  have h1 := Array.sizeOf_lt_of_mem h
  have h2 : sizeOf p.2 < sizeOf p := by cases p; simp; omega
  simp only [Json.obj.sizeOf_spec]; omega

theorem item_lt {a : Array Json} {j : Json} (h : j ∈ a) : sizeOf j < sizeOf (Json.arr a) := by
  have := Array.sizeOf_lt_of_mem h
  simp only [Json.arr.sizeOf_spec]; omega

/-- What `f` finds at a node and at every node below it, from the top, in
order. -/
def walk {α : Type} (f : Json → List α) (j : Json) : List α :=
  f j ++ match j with
    | .obj kvs => kvs.toList.attach.flatMap fun p => walk f p.1.2
    | .arr a => a.toList.attach.flatMap fun p => walk f p.1
    | _ => []
termination_by j
decreasing_by
  · exact value_lt (Array.mem_toList_iff.mp p.2)
  · exact item_lt (Array.mem_toList_iff.mp p.2)

/-- `n` is `j`, or a value or an item somewhere in it. -/
inductive Within : Json → Json → Prop
  | self {j : Json} : Within j j
  | value {n : Json} {kvs : Array (String × Json)} {p : String × Json} :
      p ∈ kvs → Within n p.2 → Within n (.obj kvs)
  | item {n j : Json} {a : Array Json} : j ∈ a → Within n j → Within n (.arr a)

theorem walk_within {α : Type} {f : Json → List α} {x : α} :
    ∀ (j : Json), x ∈ walk f j → ∃ n, Within n j ∧ x ∈ f n
  | .obj kvs, h => by
    unfold walk at h
    rcases List.mem_append.mp h with h | h
    · exact ⟨_, .self, h⟩
    · obtain ⟨⟨p, hp⟩, _, h⟩ := List.mem_flatMap.mp h
      have hp := Array.mem_toList_iff.mp hp
      obtain ⟨n, hn, hx⟩ := walk_within p.2 h
      exact ⟨n, .value hp hn, hx⟩
  | .arr a, h => by
    unfold walk at h
    rcases List.mem_append.mp h with h | h
    · exact ⟨_, .self, h⟩
    · obtain ⟨⟨p, hp⟩, _, h⟩ := List.mem_flatMap.mp h
      have hp := Array.mem_toList_iff.mp hp
      obtain ⟨n, hn, hx⟩ := walk_within p h
      exact ⟨n, .item hp hn, hx⟩
  | .null, h | .bool _, h | .num _, h | .str _, h => by
    unfold walk at h
    exact ⟨_, .self, by simpa using h⟩
termination_by j => j
decreasing_by
  · exact value_lt hp
  · exact item_lt hp

/-- A walk finds exactly what is found at some node of the tree. -/
theorem mem_walk {α : Type} {f : Json → List α} {x : α} {j : Json} :
    x ∈ walk f j ↔ ∃ n, Within n j ∧ x ∈ f n := by
  refine ⟨walk_within j, ?_⟩
  rintro ⟨n, hn, hx⟩
  induction hn with
  | self => unfold walk; exact List.mem_append_left _ hx
  | value hp _ ih =>
    unfold walk
    exact List.mem_append_right _
      (List.mem_flatMap.mpr ⟨⟨_, Array.mem_toList_iff.mpr hp⟩, List.mem_attach .., ih⟩)
  | item hp _ ih =>
    unfold walk
    exact List.mem_append_right _
      (List.mem_flatMap.mpr ⟨⟨_, Array.mem_toList_iff.mpr hp⟩, List.mem_attach .., ih⟩)

/-- The texts of a tree, but for the values of the keys `skip` leaves out. -/
def texts (skip : String → Bool) (j : Json) : List String :=
  match j with
  | .str s => [s]
  | .obj kvs => kvs.toList.attach.flatMap fun p => if skip p.1.1 then [] else texts skip p.1.2
  | .arr a => a.toList.attach.flatMap fun p => texts skip p.1
  | _ => []
termination_by j
decreasing_by
  · exact value_lt (Array.mem_toList_iff.mp p.2)
  · exact item_lt (Array.mem_toList_iff.mp p.2)

/-- The text `s` stands somewhere in the tree, not under a key `skip` leaves
out. -/
inductive Says (skip : String → Bool) (s : String) : Json → Prop
  | str : Says skip s (.str s)
  | value {kvs : Array (String × Json)} {p : String × Json} :
      p ∈ kvs → skip p.1 = false → Says skip s p.2 → Says skip s (.obj kvs)
  | item {j : Json} {a : Array Json} : j ∈ a → Says skip s j → Says skip s (.arr a)

theorem says_texts {skip : String → Bool} {s : String} {j : Json} (h : Says skip s j) :
    s ∈ j.texts skip := by
  induction h with
  | str => unfold texts; exact List.mem_singleton_self _
  | value hp hs _ ih =>
    unfold texts
    refine List.mem_flatMap.mpr ⟨⟨_, Array.mem_toList_iff.mpr hp⟩, List.mem_attach .., ?_⟩
    simp only [hs, Bool.false_eq_true, ↓reduceIte]; exact ih
  | item hp _ ih =>
    unfold texts
    exact List.mem_flatMap.mpr ⟨⟨_, Array.mem_toList_iff.mpr hp⟩, List.mem_attach .., ih⟩

/-- The tree with each node `f` replaces put in its place, from the top; what
is put is not walked again. -/
def substitute (f : Json → Option Json) (j : Json) : Json :=
  match f j with
  | some r => r
  | none => match j with
    | .obj kvs => .obj (kvs.attach.map fun p => (p.1.1, substitute f p.1.2))
    | .arr a => .arr (a.attach.map fun p => substitute f p.1)
    | j => j
termination_by j
decreasing_by
  · exact value_lt p.2
  · exact item_lt p.2

/-- The tree with `f` applied to each object, from the bottom: to an object
whose values are rewritten already. -/
def rewrite (f : Array (String × Json) → Json) (j : Json) : Json :=
  match j with
  | .obj kvs => f (kvs.attach.map fun p => (p.1.1, rewrite f p.1.2))
  | .arr a => .arr (a.attach.map fun p => rewrite f p.1)
  | j => j
termination_by j
decreasing_by
  · exact value_lt p.2
  · exact item_lt p.2

private def hex (n : Nat) : Char :=
  if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

/-- A string as JSON, escaped as serde_json does. -/
def quote (s : String) : String := Id.run do
  let mut out := "\""
  for c in s.toList do
    out := match c with
      | '"' => out ++ "\\\""
      | '\\' => out ++ "\\\\"
      | '\n' => out ++ "\\n"
      | '\r' => out ++ "\\r"
      | '\t' => out ++ "\\t"
      | '\x08' => out ++ "\\b"
      | '\x0c' => out ++ "\\f"
      | c =>
        if c.toNat < 0x20 then
          out ++ "\\u00" |>.push (hex (c.toNat / 16)) |>.push (hex (c.toNat % 16))
        else out.push c
  return out.push '"'

/-- Compact canonical JSON: no spaces, keys sorted. -/
partial def compress : Json → String
  | .null => "null"
  | .bool true => "true"
  | .bool false => "false"
  | .num n => toString n
  | .str s => quote s
  | .arr a => "[" ++ ",".intercalate (a.toList.map compress) ++ "]"
  | .obj kvs =>
    let sorted := kvs.qsort (fun a b => a.1 < b.1)
    "{" ++ ",".intercalate (sorted.toList.map fun (k, v) => quote k ++ ":" ++ compress v) ++ "}"

/-! The parser: over the characters of the text, by position. -/

private abbrev P := StateT Nat (Except String)

private def peek (cs : Array Char) : P (Option Char) := do
  return cs[(← get)]?

private def bump : P Unit := modify (· + 1)

private partial def skipWs (cs : Array Char) : P Unit := do
  match ← peek cs with
  | some ' ' | some '\n' | some '\r' | some '\t' => bump; skipWs cs
  | _ => pure ()

private def fail {α} (cs : Array Char) (what : String) : P α := do
  let i ← get
  let found := match cs[i]? with
    | some c => s!"\"{c}\""
    | none => "the end"
  throw s!"offset {i}: expected {what}, found {found}"

private def expect (cs : Array Char) (c : Char) : P Unit := do
  if (← peek cs) == some c then bump else fail cs s!"\"{c}\""

private def word (cs : Array Char) (w : String) : P Unit :=
  w.toList.forM (expect cs)

private def hexDigit (cs : Array Char) : P Nat := do
  match ← peek cs with
  | some c =>
    let n := c.toNat
    if 48 ≤ n ∧ n ≤ 57 then bump; return n - 48
    else if 97 ≤ n ∧ n ≤ 102 then bump; return n - 87
    else if 65 ≤ n ∧ n ≤ 70 then bump; return n - 55
    else fail cs "a hexadecimal digit"
  | none => fail cs "a hexadecimal digit"

private def hex4 (cs : Array Char) : P Nat := do
  let a ← hexDigit cs; let b ← hexDigit cs; let c ← hexDigit cs; let d ← hexDigit cs
  return ((a * 16 + b) * 16 + c) * 16 + d

private partial def stringBody (cs : Array Char) (acc : String) : P String := do
  match ← peek cs with
  | none => fail cs "the end of a string"
  | some '"' => bump; return acc
  | some '\\' =>
    bump
    match ← peek cs with
    | some '"' => bump; stringBody cs (acc.push '"')
    | some '\\' => bump; stringBody cs (acc.push '\\')
    | some '/' => bump; stringBody cs (acc.push '/')
    | some 'n' => bump; stringBody cs (acc.push '\n')
    | some 'r' => bump; stringBody cs (acc.push '\r')
    | some 't' => bump; stringBody cs (acc.push '\t')
    | some 'b' => bump; stringBody cs (acc.push '\x08')
    | some 'f' => bump; stringBody cs (acc.push '\x0c')
    | some 'u' =>
      bump
      let hi ← hex4 cs
      if 0xD800 ≤ hi ∧ hi < 0xDC00 then
        expect cs '\\'; expect cs 'u'
        let lo ← hex4 cs
        stringBody cs (acc.push (Char.ofNat (0x10000 + (hi - 0xD800) * 0x400 + (lo - 0xDC00))))
      else stringBody cs (acc.push (Char.ofNat hi))
    | _ => fail cs "an escape"
  | some c => bump; stringBody cs (acc.push c)

private partial def digits (cs : Array Char) (acc : Nat) (seen : Bool) : P Nat := do
  match ← peek cs with
  | some c =>
    if c.isDigit then bump; digits cs (acc * 10 + (c.toNat - 48)) true
    else if seen then return acc else fail cs "a digit"
  | none => if seen then return acc else fail cs "a digit"

mutual
private partial def value (cs : Array Char) : P Json := do
  skipWs cs
  match ← peek cs with
  | some 'n' => word cs "null"; return .null
  | some 't' => word cs "true"; return .bool true
  | some 'f' => word cs "false"; return .bool false
  | some '"' => bump; return .str (← stringBody cs "")
  | some '[' => do
    bump; skipWs cs
    if (← peek cs) == some ']' then
      bump; return .arr #[]
    elements cs #[]
  | some '{' => do
    bump; skipWs cs
    if (← peek cs) == some '}' then
      bump; return .obj #[]
    members cs #[]
  | some '-' => bump; return .num (- Int.ofNat (← digits cs 0 false))
  | some c =>
    if c.isDigit then return .num (Int.ofNat (← digits cs 0 false))
    else fail cs "a value"
  | none => fail cs "a value"

private partial def elements (cs : Array Char) (acc : Array Json) : P Json := do
  let v ← value cs
  skipWs cs
  match ← peek cs with
  | some ',' => bump; elements cs (acc.push v)
  | some ']' => bump; return .arr (acc.push v)
  | _ => fail cs "\",\" or \"]\""

private partial def members (cs : Array Char) (acc : Array (String × Json)) : P Json := do
  skipWs cs
  expect cs '"'
  let k ← stringBody cs ""
  skipWs cs
  expect cs ':'
  let v ← value cs
  skipWs cs
  match ← peek cs with
  | some ',' => bump; members cs (acc.push (k, v))
  | some '}' => bump; return .obj (acc.push (k, v))
  | _ => fail cs "\",\" or \"}\""
end

/-- Parse a JSON text (integers only: canonical IR has no fractions). -/
def parse (text : String) : Except String Json := do
  let cs := text.toList.toArray
  let (v, i) ← (do let v ← value cs; skipWs cs; return v).run 0
  if i < cs.size then .error s!"offset {i}: unexpected text after the value" else .ok v

end Json

class ToJson (α : Type) where
  toJson : α → Json

class FromJson (α : Type) where
  fromJson? : Json → Except String α

export ToJson (toJson)
export FromJson (fromJson?)

instance : ToJson Json := ⟨id⟩
instance : FromJson Json := ⟨.ok⟩
instance : ToJson String := ⟨.str⟩
instance : ToJson Int := ⟨.num⟩
instance : ToJson Bool := ⟨.bool⟩

instance : FromJson String where
  fromJson? | .str s => .ok s | _ => .error "expected a string"
instance : FromJson Int where
  fromJson? | .num n => .ok n | _ => .error "expected an integer"
instance : FromJson Bool where
  fromJson? | .bool b => .ok b | _ => .error "expected true or false"

namespace Json

/-- An optional value: `null` when absent. -/
def ofOption {α} (f : α → Json) : Option α → Json
  | some a => f a
  | none => .null

def ofArray {α} (f : α → Json) (a : Array α) : Json := .arr (a.map f)

def toOption {α} (f : Json → Except String α) : Json → Except String (Option α)
  | .null => .ok none
  | j => some <$> f j

def toArray {α} (f : Json → Except String α) : Json → Except String (Array α)
  | .arr a => a.mapM f
  | _ => .error "expected an array"

/-- Decode the value of a key with `f`; an error names the key. -/
def getWith {α} (f : Json → Except String α) (j : Json) (k : String) : Except String α :=
  (f (j.field k)).mapError (s!"{k}: " ++ ·)

end Json

instance {α} [ToJson α] : ToJson (Option α) := ⟨Json.ofOption toJson⟩
instance {α} [ToJson α] : ToJson (Array α) := ⟨Json.ofArray toJson⟩
instance {α} [FromJson α] : FromJson (Option α) := ⟨Json.toOption fromJson?⟩
instance {α} [FromJson α] : FromJson (Array α) := ⟨Json.toArray fromJson?⟩

end QedJson
