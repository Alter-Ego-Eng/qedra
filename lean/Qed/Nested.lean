/-
States inside other states, and what states do when they are entered and
left (roadmap step 42a). `docs/reference/state-machines.md` states the
meaning; `Qed.NestedMeaning` defines it (`event`), and proves that the flat
machine made here does the same (`flat_fires`).

The gate reads a model with its machines as written. This module checks
what only a nested machine can get wrong, then makes each machine flat
(`flatten`), exactly as the Rust side does (`qed_model::nested::flatten`,
compared by `scripts/check-ir-agreement.sh`), so that every rule and proof of
the gate applies to the flat machine unchanged.

- `SM.Nested`: inner states are inside states that start in one of them, no
  state is inside itself, a final state holds no other.
- `SM.Inside`: a transition that stays in its source moves to a state inside
  it.
- `SM.Finished`: the transitions `when finished` that follow an event come to
  an end, and a new object does not start in a state that one leaves.
- `SM.Sequence`: what an event does in turn reads only what is known, so it
  is one effect on the object before the event.
- `SM.Entered`: entering its first states gives a new object values known
  beforehand.
-/
import Qed.Gate.StateMachine

namespace Qed.Nested
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

/-- Whether a machine says anything a flat one cannot. -/
def isNested (sm : StateMachine) : Bool :=
  sm.states.any (fun s => s.parent.isSome || s.innerInitial.isSome || s.entry.isSome || s.exit.isSome)
  || sm.transitions.any fun t => t.stays || t.completion

/-! ## Values read after others were set -/

/-- The value of each attribute set so far, read before the event. -/
abbrev Values := List (Id × Expr)

def valueOf (vs : Values) (a : Id) : Option Expr := (vs.find? (·.1 == a)).map (·.2)

mutual
/-- What an expression reads after these values were set, read before. Under
a quantifier nothing changes: `known` lets it read nothing that was set. -/
def put (vs : Values) : Expr → Expr
  | .AttrRef a => (valueOf vs a).getD (.AttrRef a)
  | .Unary op e => .Unary op (put vs e)
  | .Binary op l r => .Binary op (put vs l) (put vs r)
  | .Length e => .Length (put vs e)
  | .Contains t p => .Contains (put vs t) (put vs p)
  | .Choice c a b => .Choice (put vs c) (put vs a) (put vs b)
  | .Member o a => .Member (put vs o) a
  | .Presence v p => .Presence (put vs v) p
  | .ElementsOf q v o l b => .ElementsOf q v (put vs o) l b
  | .Reachable v o e s t => .Reachable (put vs v) (put vs o) e s t
  | .TextTest t s => .TextTest (put vs t) s
  | .Invoke o args => .Invoke o (putAll vs args)
  | .Repeat v s st u n => .Repeat v (put vs s) st u n
  | .Parts q v o b => .Parts q v (put vs o) b
  | .Concat a b => .Concat (put vs a) (put vs b)
  | .Slice t s e => .Slice (put vs t) (put vs s) (put vs e)
  | .Lowercase t => .Lowercase (put vs t)
  | .Spell v i t b => .Spell v i (put vs t) b
  | .PowerOfTwo e => .PowerOfTwo (put vs e)
  | .LinkedFrom o e => .LinkedFrom (put vs o) e
  | .Convert e u f => .Convert (put vs e) u f
  | .EachWord q v t b => .EachWord q v (put vs t) b
  | .Formula e => .Formula (put vs e)
  | .Apply f x others => .Apply f (put vs x) (putAll vs others)
  | .KindTest v k => .KindTest (put vs v) k
  | e => e
def putAll (vs : Values) : ExprList → ExprList
  | .nil => .nil
  | .cons h t => .cons (put vs h) (putAll vs t)
end

mutual
/-- The expression reads none of these attributes. -/
def bare (z : List Id) : Expr → Bool
  | .AttrRef a => !z.contains a
  | .Count l | .Sum l | .Extreme l _ _ | .EndOf l _ => !z.contains l
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .ParamRef _ | .Before _
  | .Linked _ | .LinkedCount _ => true
  | .DerivedRef _ | .AllDistinct _ => z.isEmpty
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .Lowercase e | .Formula e | .LinkedFrom e _
  | .LinkedEach _ _ _ e | .LinkedSum _ _ e => bare z e
  | .Exists _ l e | .ForAll _ l e | .Accumulate _ l e | .Consecutive _ _ l e =>
    !z.contains l && bare z e
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .ElementsOf _ _ l _ r
  | .EachWord _ _ l r | .Spell _ _ l r | .Parts _ _ l r => bare z l && bare z r
  | .OneOf l r _ => z.isEmpty && bare z l && bare z r
  | .Distinct _ _ l f s => !z.contains l && bare z f && bare z s
  | .Choice c a b | .Slice c a b | .Repeat _ c a b _ => bare z c && bare z a && bare z b
  | .Invoke _ args => bareAll z args
  | .Apply _ x others => bare z x && bareAll z others
def bareAll (z : List Id) : ExprList → Bool
  | .nil => true
  | .cons h t => bare z h && bareAll z t
end

mutual
/-- The expression can be read before the event by `put`: of the attributes
changed (`z`), it reads those whose values are written (not the unknown
ones, `x`), and only outside quantifiers. -/
def known (z x : List Id) : Expr → Bool
  | .AttrRef a => !x.contains a
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .Lowercase e | .Formula e | .LinkedFrom e _ => known z x e
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ => known z x l && known z x r
  | .Choice c a b | .Slice c a b => known z x c && known z x a && known z x b
  | .ElementsOf _ _ o _ b | .EachWord _ _ o b | .Spell _ _ o b | .Parts _ _ o b =>
    known z x o && bare z b
  | .Repeat _ s st u _ => known z x s && bare z st && bare z u
  | .Invoke _ args => knownAll z x args
  | .Apply _ e others => known z x e && knownAll z x others
  | e => bare z e
def knownAll (z x : List Id) : ExprList → Bool
  | .nil => true
  | .cons h t => known z x h && knownAll z x t
end

/-! ## Actions, one after the other -/

/-- What a state does when it is entered or left, or what a transition does:
its values are all read before any is set. -/
structure Act where
  effect : List Assignment
  updates : List ListUpdate
  calls : List Call
  /-- What the person wrote, for diagnostics. -/
  words : String

def ofState (leaving : Bool) (s : State) : List Act :=
  match if leaving then s.exit else s.entry with
  | none => []
  | some a => [{ effect := a.effect.toList, updates := a.updates.toList, calls := [],
                 words := s!"{if leaving then "leaving" else "entering"} {s.name}" }]

/-- What an event has done so far, read before it. -/
structure Done where
  values : Values
  updates : List ListUpdate
  calls : List Call

def Done.empty : Done := ⟨[], [], []⟩

def setValue (a : Id) (e : Expr) : Values → Values
  | [] => [(a, e)]
  | (b, x) :: vs => if b == a then (b, e) :: vs else (b, x) :: setValue a e vs

def Done.andThen (d : Done) (a : Act) : Done where
  values := a.effect.foldl (fun vs x => setValue x.target (put d.values x.value) vs) d.values
  updates := d.updates ++ a.updates.map fun u => { u with value := u.value.map (put d.values) }
  calls := d.calls ++ a.calls.map fun c => { c with args := c.args.map (put d.values) }

/-- The attributes whose value is not known before the event any more. -/
def Done.unknown (d : Done) : List Id := d.updates.map (·.target) ++ d.calls.map (·.target)

def Done.changed (d : Done) : List Id := d.values.map (·.1) ++ d.unknown

/-- `SM.Sequence` for one action, after those of `d`: what it reads is known,
and what it changes is changed in one way. Calls are made by one action. -/
def Done.admits (d : Done) (a : Act) : Bool :=
  let reads := known d.changed d.unknown
  (a.effect.all fun x => reads x.value && !d.unknown.contains x.target)
  && decide (a.effect.map (·.target)).Nodup
  && (a.updates.all fun u => u.value.all reads
      && !(d.values.map (·.1)).contains u.target && !(d.calls.map (·.target)).contains u.target
      && !(a.effect.map (·.target)).contains u.target)
  && (a.calls.all fun c => c.args.all reads && !d.changed.contains c.target
      && !(a.effect.map (·.target)).contains c.target && !(a.updates.map (·.target)).contains c.target)
  && (a.calls.isEmpty || d.calls.isEmpty)

/-! ## The states around, and the way of a transition -/

def stateOf (sm : StateMachine) (id : Id) : Option State := sm.states.toList.find? (·.id == id)

def pathFrom (sm : StateMachine) : Nat → Id → List State
  | 0, _ => []
  | n + 1, id => match stateOf sm id with
    | none => []
    | some s => s :: match s.parent with
      | none => []
      | some p => pathFrom sm n p

/-- A state and those around it, from the inside out. -/
def path (sm : StateMachine) (id : Id) : List State := pathFrom sm (sm.states.size + 1) id

def downFrom (sm : StateMachine) : Nat → Id → List State
  | 0, _ => []
  | n + 1, id => match stateOf sm id with
    | none => []
    | some s => s :: match s.innerInitial with
      | none => []
      | some p => downFrom sm n p

/-- The states entered with one, from the outside in, itself first. -/
def down (sm : StateMachine) (id : Id) : List State := downFrom sm (sm.states.size + 1) id

/-- A transition that changes nothing around the object. -/
def within (t : Transition) : Bool := t.stays && t.source == t.target

/-- The innermost state that a transition neither leaves nor enters: its
source when it stays, otherwise the closest one around both its ends. -/
def keeps (sm : StateMachine) (t : Transition) : Option Id :=
  if t.stays then some t.source
  else ((path sm t.source).tail.find? fun s => (path sm t.target).tail.any (·.id == s.id)).map (·.id)

def actOf (t : Transition) : Act where
  effect := t.effect.toList
  updates := t.updates.toList
  calls := t.calls.toList
  words := sentence t

/-- The states a transition enters, from the outside in. -/
def entered (sm : StateMachine) (t : Transition) : List State :=
  ((path sm t.target).takeWhile fun s => some s.id != keeps sm t).reverse ++ (down sm t.target).tail

/-- What a transition does to an object in the state `at_`, one action after
the other: it leaves states from the inside out, does what it says, and
enters states from the outside in. -/
def acts (sm : StateMachine) (at_ : Id) (t : Transition) : List Act :=
  if within t then [actOf t] else
  ((path sm at_).takeWhile fun s => some s.id != keeps sm t).flatMap (ofState true)
  ++ [actOf t] ++ (entered sm t).flatMap (ofState false)

/-- Where the object is after it. -/
def goal (sm : StateMachine) (at_ : Id) (t : Transition) : Id :=
  if within t then at_ else ((entered sm t).getLast?.map (·.id)).getD t.target

/-- The transitions `when finished` that may follow when the state is
entered: its own, or, when it is a final state, those of the state around. -/
def follow (sm : StateMachine) (at_ : Id) : List Transition :=
  let around := ((stateOf sm at_).filter (·.final)).bind (·.parent)
  sm.transitions.toList.filter fun t => t.completion && (t.source == at_ || some t.source == around)

/-- The states an object may be in between two events: those that hold no
others and are not left at once. -/
def rests (sm : StateMachine) : List State :=
  sm.states.toList.filter fun s => s.innerInitial.isNone && !(follow sm s.id).any (·.guard.isNone)

/-! ## The flat machine -/

/-- `a and b and …`. -/
def all_ : List Expr → Option Expr
  | [] => none
  | e :: es => some (es.foldl (.Binary .And) e)

/-- `not (a or b or …)`. -/
def noneOf : List Expr → Option Expr
  | [] => none
  | e :: es => some (.Unary .Not (es.foldl (.Binary .Or) e))

/-- A way an event may go for an object: what it does, where it ends, and
the conditions it takes. -/
structure Way where
  done : Done
  at_ : Id
  conditions : List Expr
  afterwards : List Expr
  /-- What tells it from the others made from the same transition. -/
  id : Id
  words : String

def moves (t : Transition) : String :=
  let (s, g) := (lastSegment t.source, lastSegment t.target)
  if !t.stays then s!"{s} becomes {g}"
  else if t.source == t.target then s!"{s} stays"
  else s!"{s} stays and moves to {g}"

/-- A duration in its canonical words: the largest unit that divides it. -/
def duration (ms : Int) : String :=
  let units : List (String × Int) :=
    [("hour", 3600000), ("minute", 60000), ("second", 1000), ("millisecond", 1)]
  match units.find? fun u => ms % u.2 == 0 with
  | some (name, size) => s!"{ms / size} {name}{if ms / size == 1 then "" else "s"}"
  | none => s!"{ms} milliseconds"

/-- How a transition is introduced. -/
def trigger (t : Transition) : String :=
  match t.after with
  | some ms => s!"after {duration ms}"
  | none => s!"on {words t.event.name}"

/-- The way after a transition `when finished` too. -/
def Way.next (sm : StateMachine) (w : Way) (t : Transition) : Way where
  done := (acts sm w.at_ t).foldl Done.andThen w.done
  at_ := goal sm w.at_ t
  conditions := w.conditions ++ (t.guard.map (put w.done.values)).toList
  afterwards := w.afterwards ++ t.afterwards.toList
  id := s!"{w.id}, then {moves t}"
  words := s!"{w.words}, then {moves t}"

/-- The ways that go on from one, so many transitions at most. -/
def finish (sm : StateMachine) : Nat → Way → List Way
  | 0, w => [w]
  | n + 1, w =>
    let next := follow sm w.at_
    (if next.any (·.guard.isNone) then []
      else [{ w with conditions := w.conditions
                ++ (noneOf (next.filterMap fun t => t.guard.map (put w.done.values))).toList }])
    ++ next.flatMap fun t => finish sm n (w.next sm t)

/-- The states inside the source of the transition an object in `at_` is in,
from the inside out: their transitions on the event come first. -/
def inner (sm : StateMachine) (at_ : Id) (t : Transition) : List State :=
  (path sm at_).takeWhile fun s => s.id != t.source

/-- The transitions on an event. -/
def on (sm : StateMachine) (event : String) : List Transition :=
  sm.transitions.toList.filter fun t => !t.completion && t.event.name == event

/-- The transitions on the same event from the states further inside. -/
def before (sm : StateMachine) (at_ : Id) (t : Transition) : List Transition :=
  (inner sm at_ t).flatMap fun s => (on sm t.event.name).filter (·.source == s.id)

def start (sm : StateMachine) (at_ : State) (t : Transition) : Way :=
  let told := s!"\"{trigger t}, {moves t}\""
  { done := (acts sm at_.id t).foldl Done.andThen .empty
    at_ := goal sm at_.id t
    conditions := t.guard.toList ++ (noneOf ((before sm at_.id t).filterMap (·.guard))).toList
    afterwards := t.afterwards.toList
    id := if at_.id == t.source then t.id else s!"{t.id} in {at_.name}"
    words := if at_.id == t.source then told else s!"{told}, in {at_.name}" }

/-- The ways a transition may go for an object in `at_`: none when one from
a state further inside always happens instead. -/
def ways (sm : StateMachine) (at_ : State) (t : Transition) : List Way :=
  if (before sm at_.id t).any (·.guard.isNone) then []
  else finish sm sm.states.size (start sm at_ t)

/-- A description with a line after it. -/
def noted (d : Option String) (note : String) : String :=
  match d with
  | some d => s!"{d}\n{note}"
  | none => note

def made (t : Transition) (at_ : State) (w : Way) : Transition where
  id := w.id
  source := at_.id
  target := w.at_
  event := t.event
  guard := all_ w.conditions
  effect := (w.done.values.map fun v => { target := v.1, value := v.2 }).toArray
  description := if w.id == t.id then t.description else some (noted t.description s!"{w.words}.")
  updates := w.done.updates.toArray
  calls := w.done.calls.toArray
  afterwards := all_ w.afterwards
  after := t.after
  stays := false
  completion := false

def flatState (sm : StateMachine) (s : State) : State :=
  let around := (path sm s.id).tail.map fun p => s!"nside {p.name}"
  { s with
    final := s.final && !((path sm s.id).any fun p =>
      sm.transitions.any fun t => !t.completion && t.source == p.id)
    description := if around.isEmpty then s.description
      else some (noted s.description s!"I{String.intercalate ", i" around}.")
    parent := none, innerInitial := none, entry := none, exit := none }

/-- The transitions of the flat machine made from one. -/
def flatOf (sm : StateMachine) (t : Transition) : List Transition :=
  (rests sm).flatMap fun s =>
    if (path sm s.id).any (·.id == t.source) then (ways sm s t).map (made t s) else []

/-- The machine without states inside others: its states are those an
object may be in between two events. -/
def flat (sm : StateMachine) : StateMachine :=
  { sm with
    initial := ((down sm sm.initial).getLast?.map (·.id)).getD sm.initial
    states := ((rests sm).map (flatState sm)).toArray
    transitions := ((sm.transitions.toList.filter (!·.completion)).flatMap (flatOf sm)).toArray }

/-! ## A new object -/

/-- What entering the states a new object starts in does. -/
def startActs (sm : StateMachine) : List Act := (down sm sm.initial).flatMap (ofState false)

def startDone (sm : StateMachine) : Done := (startActs sm).foldl Done.andThen .empty

/-- The values a new object has before it enters them. -/
def initials (c : Class) : Values :=
  c.attrs.toList.filterMap fun a => a.initial.map (a.id, ·)

/-- The class whose new objects have done what entering their first states
does. -/
def flatClass (c : Class) : Class :=
  match c.statemachine with
  | none => c
  | some sm =>
    if !isNested sm then c else
    let vs := (startDone sm).values
    { c with
      statemachine := some (flat sm)
      attrs := c.attrs.map fun a => match valueOf vs a.id with
        | some v => { a with initial := some (put (initials c) v) }
        | none => a }

/-- What an element of a nested machine that a requirement names is in the
flat one: the states inside a state, the transitions made from one. -/
def standsFor (sm : StateMachine) (id : Id) : List Id :=
  if (stateOf sm id).isSome then
    ((rests sm).filter fun s => (path sm s.id).any (·.id == id)).map (·.id)
  else match sm.transitions.toList.find? (·.id == id) with
    | none => [id]
    | some t =>
      ((flat sm).transitions.toList.filter fun f =>
        let parts := f.id.splitOn ", then "
        if t.completion then parts.tail.contains (moves t)
        else ((parts.headD "").splitOn "]").headD "" ++ "]" == t.id).map (·.id)

def flatten (m : Model) : Model :=
  { m with
    classes := m.classes.map flatClass
    requirements := m.requirements.map fun r =>
      { r with satisfiedBy := (((machines m).filter isNested).foldl
          (fun ids sm => ids.flatMap (standsFor sm)) r.satisfiedBy.toList).toArray }
    scenarios := m.scenarios.map fun s =>
      { s with steps := s.steps.map fun st =>
        { st with states := (((machines m).filter isNested).foldl
            (fun ids sm => ids.flatMap (standsFor sm)) st.states.toList).toArray } } }

def anyNested (m : Model) : Bool := (machines m).any isNested

/-! ## Checks -/

/-- Every chain of transitions `when finished` from the state ends within so
many. -/
def ends (sm : StateMachine) : Nat → Id → Bool
  | 0, at_ => (follow sm at_).isEmpty
  | n + 1, at_ => (follow sm at_).all fun t => ends sm n (goal sm at_ t)

/-- Going outwards from the state ends at a state of the machine itself, and
going inwards at one without inner states. -/
def Grounded (sm : StateMachine) (s : State) : Prop :=
  (path sm s.id).getLast?.any (·.parent.isNone) = true
  ∧ (down sm s.id).getLast?.any (·.innerInitial.isNone) = true

instance (sm : StateMachine) (s : State) : Decidable (Grounded sm s) := by
  unfold Grounded; infer_instance

/-- `SM.Nested`: the rules of `model/self/machines.tuml` on the states around
and inside one. -/
def NestedOk (sm : StateMachine) (s : State) : Prop :=
  StateMachine.anInnerStateIsInsideAStateWithInnerStates sm s
  ∧ StateMachine.aStateStartsInOneOfItsInnerStates sm s
  ∧ StateMachine.aFinalStateHasNoInnerStates sm s ∧ Grounded sm s

instance (sm : StateMachine) (s : State) : Decidable (NestedOk sm s) := by
  unfold NestedOk; infer_instance

def nestedOk (p : StateMachine × State) : Option Diagnostic :=
  require (NestedOk p.1 p.2) (err p.2.id ModelRule.SMNested
    s!"the states around {p.2.name}, or inside it, are not nested: each is in the states of the machine, a state with inner states starts in one of them, no state is inside itself, and a final state holds no other"
    "correct the \"- inside STATE:\" lines, with one state of each marked (initial)")

/-- `SM.Inside`: a transition that stays in its source and moves goes to a
state inside it; one `when finished` leads somewhere. -/
def InsideOk (sm : StateMachine) (t : Transition) : Prop :=
  t.stays = true → if t.source = t.target then t.completion = false
    else (path sm t.target).tail.any (·.id == t.source) = true

instance (sm : StateMachine) (t : Transition) : Decidable (InsideOk sm t) := by
  unfold InsideOk; infer_instance

def insideOk (p : StateMachine × Transition) : Option Diagnostic :=
  let (s, g) := (lastSegment p.2.source, lastSegment p.2.target)
  require (InsideOk p.1 p.2) (err p.2.id ModelRule.SMInside
    (if p.2.source == p.2.target then s!"{s} is finished, and stays: no event would come after"
      else s!"{g} is not inside {s}, which stays")
    s!"to leave {s}, write \"{s} becomes {g}\"")

/-- `SM.Finished`. -/
def FinishedOk (sm : StateMachine) (s : State) : Prop :=
  ends sm sm.states.size s.id = true

instance (sm : StateMachine) (s : State) : Decidable (FinishedOk sm s) := by
  unfold FinishedOk; infer_instance

def finishedOk (p : StateMachine × State) : Option Diagnostic :=
  require (FinishedOk p.1 p.2) (err (((follow p.1 p.2.id).head?.map (·.id)).getD p.2.id)
    ModelRule.SMFinished
    s!"once {p.2.name} is entered, the transitions \"when finished\" may follow each other for ever"
    "let one of them wait for an event (\"on EVENT, …\") instead of \"when finished\"")

/-- A new object rests in the state it starts in. -/
def StartOk (sm : StateMachine) : Prop :=
  ∀ s ∈ (down sm sm.initial).getLast?, follow sm s.id = []

instance (sm : StateMachine) : Decidable (StartOk sm) := by
  unfold StartOk; infer_instance

def startOk (sm : StateMachine) : Option Diagnostic :=
  let last := (down sm sm.initial).getLast?
  require (StartOk sm) (err (((last.bind fun s => (follow sm s.id).head?).map (·.id)).getD sm.id)
    ModelRule.SMFinished
    s!"a new object starts in {(last.map (·.name)).getD ""}, which is finished at once: this transition would happen before any event"
    "start in the state it leads to, or let it wait for an event")

/-- The actions are admitted one after the other. -/
def admitted (d : Done) : List Act → Bool
  | [] => true
  | a :: as => d.admits a && admitted (d.andThen a) as

/-- What an event does from here on, whatever follows, is in order. -/
def inOrder (sm : StateMachine) : Nat → Done → Id → Bool
  | 0, _, _ => true
  | n + 1, d, at_ => (follow sm at_).all fun t =>
    t.guard.all (known d.changed d.unknown) && t.calls.isEmpty
    && admitted d (acts sm at_ t)
    && inOrder sm n ((acts sm at_ t).foldl Done.andThen d) (goal sm at_ t)

/-- `SM.Sequence` for a transition on an event, from a state it leaves. -/
def SequenceOk (sm : StateMachine) (s : State) (t : Transition) : Prop :=
  (admitted .empty (acts sm s.id t)
  && inOrder sm sm.states.size ((acts sm s.id t).foldl Done.andThen .empty) (goal sm s.id t)) = true

instance (sm : StateMachine) (s : State) (t : Transition) : Decidable (SequenceOk sm s t) := by
  unfold SequenceOk; infer_instance

/-- The first action that is not admitted, in its words: only the text of a
diagnostic depends on it. -/
def culprit (d : Done) : List Act → Option String
  | [] => none
  | a :: as => if d.admits a then culprit (d.andThen a) as else some a.words

def sequenceOk (p : StateMachine × State × Transition) : Option Diagnostic :=
  let (sm, s, t) := p
  let who := ((culprit .empty (acts sm s.id t)).map fun w => s!"\"{w}\"").getD
    "what follows \"when finished\""
  require (SequenceOk sm s t) (err t.id ModelRule.SMSequence
    s!"in {s.name}, {who} reads or sets what an earlier action of the same event has changed: a list, or the result of an operation that may refuse"
    "read it from an attribute that is set in the event before, or do both in one action")

/-- The transitions on events, with the states an object may be in when they
happen. -/
def leaves (sm : StateMachine) : List (StateMachine × State × Transition) :=
  (sm.transitions.toList.filter (!·.completion)).flatMap fun t =>
    ((rests sm).filter fun s => (path sm s.id).any (·.id == t.source)).map (sm, ·, t)

def literal : Expr → Bool
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ => true
  | _ => false

/-- `SM.Entered`: entering the first states sets attributes of the class to
values known beforehand, and leaves lists empty. -/
def EnteredOk (c : Class) (sm : StateMachine) : Prop :=
  admitted .empty (startActs sm) = true
  ∧ (∀ v ∈ (startDone sm).values, literal (put (initials c) v.2) = true
      ∧ (c.attrs.toList.map (·.id)).contains v.1 = true)
  ∧ ∀ u ∈ (startDone sm).updates, u.op = .Clear

instance (c : Class) (sm : StateMachine) : Decidable (EnteredOk c sm) := by
  unfold EnteredOk; infer_instance

def enteredOk (p : Class × StateMachine) : Option Diagnostic :=
  let (c, sm) := p
  let states := ((down sm sm.initial).filter (·.entry.isSome)).map (·.name)
  require (EnteredOk c sm) (err (states.head?.elim sm.id fun s => s!"{sm.id}[entering {s}]")
    ModelRule.SMEntered
    s!"a new {c.name} enters {" and ".intercalate states}, whose actions need values that are not known beforehand"
    "set each attribute to a value written in the model there, or start in a state that does nothing when entered")

def ownMachines (m : Model) : List (Class × StateMachine) :=
  m.classes.toList.filterMap fun c =>
    (c.statemachine.filter isNested).map (c, ·)

def states (sm : StateMachine) : List (StateMachine × State) := sm.states.toList.map (sm, ·)
def transitions (sm : StateMachine) : List (StateMachine × Transition) :=
  sm.transitions.toList.map (sm, ·)

/-- What a machine says before the others are asked: they walk its states. -/
def shape (sm : StateMachine) : List Diagnostic :=
  (StateMachines.initialExists sm).toList
  ++ report (transitions sm) StateMachines.endpoints
  ++ report (transitions sm) StateMachines.noExitFromFinal
  ++ report (states sm) nestedOk

def order (c : Class) (sm : StateMachine) : List Diagnostic :=
  report (transitions sm) insideOk ++ report (states sm) finishedOk ++ (startOk sm).toList
  ++ report (leaves sm) sequenceOk ++ (enteredOk (c, sm)).toList

def check (m : Model) : List Diagnostic :=
  let shapes := (ownMachines m).flatMap fun p => shape p.2
  if shapes.isEmpty then (ownMachines m).flatMap fun p => order p.1 p.2 else shapes

/-- `SM.Passed`: a transition that makes none of the flat machine never
happens. A warning. -/
def passed (p : StateMachine × Transition) : Option Diagnostic :=
  if p.2.completion || !(flatOf p.1 p.2).isEmpty then none
  else some (warn p.2.id ModelRule.SMPassed
    s!"{sentence p.2} never happens: every state it could be taken from is left at once \"when finished\", or takes the event itself first"
    "remove it, or give the transition that comes first a condition")

def advice (m : Model) : List Diagnostic :=
  (ownMachines m).flatMap fun p => report (transitions p.2) passed

theorem advice_true {m : Model} {d : Diagnostic} (h : d ∈ advice m) :
    ∃ p ∈ ownMachines m, ∃ t ∈ p.2.transitions.toList, d.element = t.id
      ∧ flatOf p.2 t = [] := by
  obtain ⟨p, hp, h⟩ := List.mem_flatMap.mp h
  obtain ⟨q, hq, h⟩ := List.mem_filterMap.mp h
  obtain ⟨t, ht, rfl⟩ := List.mem_map.mp hq
  unfold passed at h
  split at h
  · cases h
  next hc =>
    simp only [Option.some.injEq] at h
    subst h
    refine ⟨p, hp, t, ht, rfl, ?_⟩
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true', Bool.not_eq_false,
      List.isEmpty_iff] at hc
    exact hc.2

/-! ## What the checks say when they report nothing -/

theorem toList_nil {α : Type} {o : Option α} (h : o.toList = []) : o = none := by
  cases o with
  | none => rfl
  | some _ => cases h

theorem check_sound {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) : shape p.2 = [] ∧ order p.1 p.2 = [] := by
  unfold check at h
  simp only at h
  split at h
  next he => exact ⟨List.flatMap_eq_nil_iff.mp (List.isEmpty_iff.mp he) p hp,
    List.flatMap_eq_nil_iff.mp h p hp⟩
  next he => rw [h] at he; simp at he

/-- `SM.Nested`. -/
theorem nested_sound {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) : ∀ s ∈ p.2.states.toList, NestedOk p.2 s := fun s hs =>
  require_sound (report_sound (append_eq_nil_right (check_sound h hp).1) (p.2, s)
    (List.mem_map.mpr ⟨s, hs, rfl⟩))

/-- `SM.Inside`. -/
theorem inside_sound {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) : ∀ t ∈ p.2.transitions.toList, InsideOk p.2 t := fun t ht =>
  require_sound (report_sound (append_eq_nil_left (append_eq_nil_left (append_eq_nil_left
    (append_eq_nil_left (check_sound h hp).2)))) (p.2, t) (List.mem_map.mpr ⟨t, ht, rfl⟩))

/-- `SM.Finished`. -/
theorem finished_sound {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) : (∀ s ∈ p.2.states.toList, FinishedOk p.2 s) ∧ StartOk p.2 :=
  have ho := append_eq_nil_left (append_eq_nil_left (check_sound h hp).2)
  ⟨fun s hs => require_sound (report_sound (append_eq_nil_right (append_eq_nil_left ho)) (p.2, s)
      (List.mem_map.mpr ⟨s, hs, rfl⟩)),
    require_sound (toList_nil (append_eq_nil_right ho))⟩

/-- `SM.Sequence`. -/
theorem sequence_sound {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) : ∀ q ∈ leaves p.2, SequenceOk q.1 q.2.1 q.2.2 := fun q hq =>
  require_sound (report_sound (append_eq_nil_right (append_eq_nil_left (check_sound h hp).2)) q hq)

/-- `SM.Entered`. -/
theorem entered_sound {m : Model} (h : check m = []) {p : Class × StateMachine}
    (hp : p ∈ ownMachines m) : EnteredOk p.1 p.2 :=
  require_sound (toList_nil (append_eq_nil_right (check_sound h hp).2))

end Qed.Nested
