/-
Actors and their rights (step 36): who may do what. `An Owner is an actor
and a kind of Editor, held by:` declares a role (UML's actor) with the
callers who hold it, and `An Editor may create, change and delete a Project
of its team.` a right (UML's use case with its actor). An actor has the
rights of the actors it is a kind of (UML's generalization between actors).

- S.Actor: an actor's name is no class's or enumeration's and is declared
  once; `a kind of` names an actor of the model, and no actor is a kind of
  itself, directly or through others.
- S.Holder: who holds an actor is a single text attribute of a class of the
  model (`the user of a PersonalSpace`), or of the objects of one of its
  lists (`the user of each member of the members of a Team`) whose
  condition is a true/false condition of the element; or every caller. An
  actor is held at most once on a class.
- S.Right: a right names an actor of the model, and either actions on a
  class (`create`, `read`, `change`, `delete` or an event of its state
  machine, each once) or a query, whose `with the caller as` names one of
  its text parameters. Its actor, or an actor that is a kind of it, can be
  held where the right applies: at the end it names (`of its team`, the far
  end of an association of the class, holding at most one object), or at
  that end of an object a part is contained in, directly or through others, on the
  class's objects, on an object the query is asked about (`for a Project`,
  or a parameter; the same ends count), or everywhere (by credentials, or by every caller). Each
  right is declared once.
- S.Creator: an attribute that holds the caller who creates the object
  (`- author: text …, the caller who creates it`) is a single required text
  without an initial value.
-/
import Qed.Report
import Qed.Model
import Qed.Gate.Expressions

namespace Qed.Actors
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR Qed.Expressions

def actorIds (m : Model) : List Id := m.actors.toList.map (·.id)

def findActor (m : Model) (a : Id) : Option Actor := m.actors.toList.find? (·.id == a)

/-- The actors `a` is a kind of, nearest first, following at most `n`
generalizations. -/
def generals (m : Model) : Nat → Id → List Id
  | 0, _ => []
  | n + 1, a =>
    match (findActor m a).bind (·.general) with
    | some g => g :: generals m n g
    | none => []

/-- The actors that have the rights of `a`: itself and every actor that is
a kind of it, directly or through others. -/
def specific (m : Model) (a : Id) : List Actor :=
  m.actors.toList.filter fun x => x.id == a || (generals m m.actors.size x.id).contains a

/-- Whether an actor that has the rights of `a` is held on objects of `c`. -/
def heldOn (m : Model) (a c : Id) : Bool :=
  (specific m a).any fun x => x.holders.toList.any (·.«class» == some c)

/-- Whether an actor that has the rights of `a` is held everywhere: by the
credentials of a caller (no holders), or by every caller. -/
def everywhere (m : Model) (a : Id) : Bool :=
  (specific m a).any fun x => x.holders.isEmpty || x.holders.toList.any (·.«class».isNone)

def actorOk (m : Model) (a : Actor) : Bool :=
  (m.actors.toList.filter (·.id == a.id)).length == 1
    && !(classIds m).contains a.id && !(m.enums.toList.any (·.id == a.id))
    && (match a.general with
        | none => true
        | some g => (actorIds m).contains g)
    && !(generals m m.actors.size a.id).contains a.id

/-- A holder names a single text attribute of its class, or of the objects
of one of its lists, with a true/false condition of the element. -/
def holderOk (m : Model) (h : Holder) : Bool :=
  match h.«class», h.user with
  | none, none => h.list.isNone && h.element.isNone && h.condition.isNone
  | some c, some u =>
    match findClass m c with
    | none => false
    | some k =>
      let Γ := classCtx m k []
      match h.list, h.element with
      | none, none => Γ.attrType u == some textT && h.condition.isNone
      | some l, some v =>
        match Γ.listAttr l with
        | some x =>
          match x.type with
          | .ClassTypeRef t =>
            Γ.member t u == some textT
              && (match h.condition with
                  | none => true
                  | some g => infer (Γ.bind v x) g == some boolT)
          | _ => false
        | none => false
      | _, _ => false
  | _, _ => false

/-- An actor is held at most once on a class. -/
def onceOk (a : Actor) : Bool :=
  let cs := a.holders.toList.filterMap (·.«class»)
  cs.eraseDups.length == cs.length

/-- The actions every class has; any other is an event of its machine. -/
def builtIn : List String := ["create", "read", "change", "delete"]

def actionOk (k : Class) (x : String) : Bool :=
  builtIn.contains x
    || (match k.statemachine with
        | some sm => sm.transitions.toList.any (·.event.name == x)
        | none => false)

/-- The classes that contain objects of `c` (a part's wholes). -/
def wholes (m : Model) (c : Id) : List Id :=
  m.classes.toList.filterMap fun w =>
    if w.attrs.toList.any (fun x => x.kind == .Value && x.type == .ClassTypeRef c) then some w.id
    else none

/-- The class and the classes its objects are contained in, directly or
through others: the containments followed at most `n` times. -/
def withWholes (m : Model) : Nat → Id → List Id
  | 0, c => [c]
  | n + 1, c => c :: (wholes m c).flatMap (withWholes m n)

/-- `of its team`: the far end of an association of two ends, the other at
the class, holding at most one object; the class at that end. -/
def ownerClass (m : Model) (c e : Id) : Option Id :=
  m.associations.toList.findSome? fun a =>
    match a.ends.toList with
    | [x, y] =>
      if x.id == e && y.participant == c && x.multiplicity.upper == some 1 then some x.participant
      else if y.id == e && x.participant == c && y.multiplicity.upper == some 1 then some y.participant
      else none
    | _ => none

/-- An actor can be held where a right on objects of `c` looks: at the end it
names, of `c` or of a whole its objects are in, or on such an object. -/
def reaches (m : Model) (r : Right) (c : Id) : Bool :=
  let places := withWholes m m.classes.size c
  match r.ownerEnd with
  | some e => places.any fun w =>
    match ownerClass m w e with
    | some o => heldOn m r.actor o
    | none => false
  | none => places.any (heldOn m r.actor)

/-- Where a right on a class applies, its actor can be held. -/
def classScopeOk (m : Model) (r : Right) (c : Id) : Bool :=
  reaches m r c || (r.ownerEnd.isNone && everywhere m r.actor)

/-- The classes of the objects a query is asked about: the one it is for,
and those of its parameters. -/
def queryObjects (q : Query) : List Id :=
  q.context.toList ++ q.params.toList.filterMap fun p =>
    match p.type with
    | .ClassTypeRef t => some t
    | _ => none

/-- Where a right on a query applies, its actor can be held: on an object
the query is asked about, at the end the right names, or everywhere. -/
def queryScopeOk (m : Model) (r : Right) (q : Query) : Bool :=
  (queryObjects q).any (reaches m r) || (r.ownerEnd.isNone && everywhere m r.actor)

def rightOk (m : Model) (r : Right) : Bool :=
  (m.rights.toList.filter (·.id == r.id)).length == 1
    && (actorIds m).contains r.actor
    && match r.query, r.«class» with
      | some q, none =>
        r.actions.isEmpty &&
          match m.queries.toList.find? (·.id == q) with
          | some x =>
            (match r.caller with
              | none => true
              | some p => x.params.toList.any fun y => y.name == p && y.type == textT)
              && queryScopeOk m r x
          | none => false
      | none, some c =>
        match findClass m c with
        | some k =>
          !r.actions.isEmpty && r.caller.isNone
            && r.actions.toList.all (actionOk k)
            && r.actions.toList.eraseDups.length == r.actions.size
            && classScopeOk m r c
        | none => false
      | _, _ => false

/-- `the caller who creates it`: a single required text, its value the
caller's identity. -/
def creatorOk (a : Attribute) : Bool :=
  a.type == textT && a.multiplicity.lower == 1 && a.multiplicity.upper == some 1 && a.initial.isNone

inductive Task where
  | creator (a : Attribute)
  | actor (a : Actor)
  | holders (a : Actor)
  | right (r : Right)

def tasks (m : Model) : List Task :=
  (m.classes.toList.flatMap (·.attrs.toList)).filter (·.creator) |>.map .creator |>.append <|
  m.actors.toList.map .actor ++ m.actors.toList.map .holders ++ m.rights.toList.map .right

/-! ## Specification -/

def Good (m : Model) : Task → Prop
  | .creator a => creatorOk a = true
  | .actor a => actorOk m a = true
  | .holders a => (a.holders.toList.all (holderOk m) && onceOk a) = true
  | .right r => rightOk m r = true

def Spec (m : Model) : Prop := ∀ t ∈ tasks m, Good m t

/-! ## Checks -/

def taskCheck (m : Model) : Task → Option Diagnostic
  | .creator a => require (creatorOk a = true) (err a.id ModelRule.SCreator
      s!"{a.name} holds the caller who creates the object, but is not a single required text without an initial value"
      s!"write \"- {words a.name}: text of at most 128 characters, the caller who creates it\"")
  | .actor a => require (actorOk m a = true) (err a.id ModelRule.SActor
      s!"actor {a.name} {match a.general with
        | some g => if (actorIds m).contains g then "is a kind of itself, through " ++ g
          else "is a kind of " ++ g ++ ", which is not an actor of the model"
        | none => "is declared twice, or has the name of a class or an enumeration"}"
      s!"give each actor its own name, and make it a kind of an actor that is not a kind of {a.name}")
  | .holders a => require ((a.holders.toList.all (holderOk m) && onceOk a) = true)
      (err a.id ModelRule.SHolder
      s!"who holds actor {a.name} is not a text of a class or of the objects of one of its lists, or it is held twice on a class"
      "write \"- the user of a Team\" (a text attribute of the class) or \"- the user of each member of the members of a Team such that …\" (a text attribute of the list's objects, a true/false condition), once per class")
  | .right r => require (rightOk m r = true) (err r.id ModelRule.SRight
      s!"the right of {r.actor} {match r.query with
        | some q => "on query \"" ++ words (lastSegment q) ++ "\""
        | none => "on " ++ (r.«class».getD "nothing")} names an action, an end or a parameter it does not have, or applies where {r.actor} cannot be held"
      s!"name create, read, change, delete or events of the class; hold {r.actor} (or an actor that is a kind of it) on the objects the right is about, on the class at `of its …`, or everywhere")

def check (m : Model) : List Diagnostic := report (tasks m) (taskCheck m)

/-! ## Soundness -/

theorem taskCheck_sound (m : Model) (t : Task) (h : taskCheck m t = none) : Good m t := by
  cases t with
  | creator a =>
    show creatorOk a = true
    unfold taskCheck at h
    exact require_sound h
  | actor a =>
    show actorOk m a = true
    unfold taskCheck at h
    exact require_sound h
  | holders a =>
    show (a.holders.toList.all (holderOk m) && onceOk a) = true
    unfold taskCheck at h
    exact require_sound h
  | right r =>
    show rightOk m r = true
    unfold taskCheck at h
    exact require_sound h

theorem sound (m : Model) (h : check m = []) : Spec m := by
  intro t ht
  exact taskCheck_sound m t (report_sound h t ht)

end Qed.Actors
