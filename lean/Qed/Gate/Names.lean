/-
Name rules: every name in the IR has the shape of an identifier, so no markup
or other stray character can reach generated code (table names, types,
functions): the model, its enumerations and their values, classes,
attributes, rules, machines, states, events, associations, ends, derived
values, operations, queries, actors, instances and every parameter. The `.tuml` lexer already guarantees this; the rule also covers IR
written by other tools.

- S.Synonym (step 37a): another name of a class (`A Customer, also called
  Client, has:`) is a capitalised identifier, is not the name of a type or
  an association of the model, and is no other class's; another name of an
  attribute (`- email, also called mail address`) is a lowercase identifier,
  names no attribute or derived value of its class, and is no other
  attribute's of the class. Another name of a state names no state of its
  machine, of a value no value of its enumeration, of an association end
  (`- spaces, also called rooms`) no attribute of the near class and no
  far end of its associations; none is another's of the same scope. So a
  name read in the model means one element.
-/
import Qed.Report
import Qed.Model

namespace Qed.Names
open Qed.Diagnostics (ModelRule)
open Qed Qed.IR

/-- A named element: its id, its name, whether the name is capitalised (for
the hint), and whether it meets the rule "the name of … is an identifier" of
its class in `model/self/qed.tuml` (a capital or a lowercase first letter,
then letters and digits; generated). -/
structure Named where
  id : Id
  name : String
  upper : Bool
  ok : Bool

def ValidName (n : Named) : Prop := n.ok = true

instance (n : Named) : Decidable (ValidName n) := by unfold ValidName; infer_instance

def param (element : Id) (p : Parameter) : Named :=
  ⟨element, p.name, false, decide (Parameter.theNameOfAParameterIsAnIdentifier p)⟩

def named (m : Model) : List Named :=
  m.enums.toList.flatMap (fun e =>
    ⟨e.id, e.name, true, decide (Enum.theNameOfAnEnumerationIsAnIdentifier e)⟩
    :: e.literals.toList.map fun l =>
      ⟨l.id, l.name, true, decide (EnumLiteral.theNameOfAValueOfAnEnumerationIsAnIdentifier l)⟩)
  ++ m.classes.toList.flatMap (fun c =>
    ⟨c.id, c.name, true, decide (Class.theNameOfAClassIsAnIdentifier c)⟩
    :: c.attrs.toList.map (fun a =>
      ⟨a.id, a.name, false, decide (Attribute.theNameOfAnAttributeIsAnIdentifier a)⟩)
    ++ c.invariants.toList.map (fun i =>
      ⟨i.id, i.name, false, decide (Invariant.theNameOfARuleIsAnIdentifier i)⟩))
  ++ (machines m).flatMap (fun sm =>
    ⟨sm.id, sm.name, true, decide (StateMachine.theNameOfAStateMachineIsAnIdentifier sm)⟩
    :: sm.states.toList.map (fun s =>
      ⟨s.id, s.name, true, decide (State.theNameOfAStateIsAnIdentifier s)⟩)
    ++ sm.transitions.toList.flatMap (fun t =>
      ⟨t.id, t.event.name, false, decide (Event.theNameOfAnEventIsAnIdentifier t.event)⟩
      :: t.event.params.toList.map fun p =>
        ⟨t.id, p.name, false, decide (Parameter.theNameOfAParameterIsAnIdentifier p)⟩))
  ++ m.associations.toList.flatMap (fun a =>
    ⟨a.id, a.name, true, decide (Association.theNameOfAnAssociationIsAnIdentifier a)⟩
    :: a.ends.toList.map fun e =>
      ⟨e.id, e.name, false, decide (AssociationEnd.theNameOfAnAssociationEndIsAnIdentifier e)⟩)
  ++ [⟨m.name, m.name, true, decide (Model.theNameOfAModelIsAnIdentifier m)⟩]
  ++ m.classes.toList.flatMap (fun c =>
    c.derived.toList.map (fun d =>
      ⟨d.id, d.name, false, decide (Derived.theNameOfADerivedValueIsAnIdentifier d)⟩)
    ++ c.invariants.toList.flatMap (fun i => i.params.toList.map (param i.id)))
  ++ m.operations.toList.flatMap (fun o =>
    ⟨o.id, o.name, false, decide (Operation.theNameOfAnOperationIsAnIdentifier o)⟩
    :: (o.params.toList ++ [o.result]).map (param o.id))
  ++ m.queries.toList.flatMap (fun q =>
    ⟨q.id, q.name, false, decide (Query.theNameOfAQueryIsAnIdentifier q)⟩
    :: q.params.toList.map (param q.id))
  ++ m.actors.toList.map (fun a =>
    ⟨a.id, a.name, true, decide (Actor.theNameOfAnActorIsAnIdentifier a)⟩)
  ++ m.instances.toList.map (fun i =>
    ⟨i.name, i.name, true, decide (i.theNameOfAnInstanceIsAnIdentifier)⟩)

def NamesValid (m : Model) : Prop := ∀ n ∈ named m, ValidName n

def nameOk (n : Named) : Option Diagnostic :=
  require (ValidName n)
    (err n.id ModelRule.SIdentifier
      s!"the name \"{n.name}\" is not an identifier"
      (if n.upper then "use a capital letter followed by letters and digits, such as Order"
       else "use lowercase words, such as item count"))

/-! ## Synonyms -/

def upperIdent (s : String) : Bool :=
  !s.isEmpty && s.front.isUpper && s.all Char.isAlphanum

def lowerIdent (s : String) : Bool :=
  !s.isEmpty && s.front.isLower && s.all Char.isAlphanum

/-- The names of the model's types and associations. -/
def topNames (m : Model) : List String :=
  m.enums.toList.map (·.name) ++ m.classes.toList.map (·.name)
    ++ m.associations.toList.map (·.name)

/-- A synonym, the element it names, and why it breaks S.Synonym (none: it
meets it). -/
structure Synonym where
  id : Id
  name : String
  upper : Bool
  fault : Option String
  /-- How to repair it. -/
  repair : String

/-- The first reason a synonym breaks S.Synonym, if any. -/
def synonymFault (shape taken repeated : Bool) (kind : String) : Option String :=
  if !shape then some s!"is not {kind}"
  else if taken then some "is already the name of another element"
  else if repeated then some "is declared more than once"
  else none

/-- Each end of a two-ended association as the far end, with the near one. -/
def farNear (m : Model) : List (AssociationEnd × AssociationEnd) :=
  m.associations.toList.flatMap fun a =>
    match a.ends.toList with
    | [x, y] => [(x, y), (y, x)]
    | _ => []

def synonyms (m : Model) : List Synonym :=
  let classSyns := m.classes.toList.flatMap (·.synonyms.toList)
  let upperFix := "choose a capitalised name that no type, association or other class has, or remove it"
  let lowerFix := "choose lowercase words that no attribute or derived value of the class has, or remove them"
  (m.classes.toList.flatMap fun c =>
    let own := c.attrs.toList.map (·.name) ++ c.derived.toList.map (·.name)
    let attrSyns := c.attrs.toList.flatMap (·.synonyms.toList)
    c.synonyms.toList.map (fun s =>
      ⟨c.id, s, true, synonymFault (upperIdent s) ((topNames m).contains s)
        (classSyns.count s != 1) "a capitalised identifier, such as Client", upperFix⟩)
    ++ c.attrs.toList.flatMap (fun a =>
      a.synonyms.toList.map fun s =>
        ⟨a.id, s, false, synonymFault (lowerIdent s) (own.contains s)
          (attrSyns.count s != 1) "a lowercase identifier, such as mailAddress", lowerFix⟩)
    -- States: unique among the states of the machine.
    ++ (c.statemachine.map (fun sm =>
      let names := sm.states.toList.map (·.name)
      let syns := sm.states.toList.flatMap (·.synonyms.toList)
      sm.states.toList.flatMap fun st =>
        st.synonyms.toList.map fun s =>
          ⟨st.id, s, true, synonymFault (upperIdent s) (names.contains s)
            (syns.count s != 1) "a capitalised identifier, such as Active",
            "choose a capitalised name that no other state of the machine has, or remove it"⟩)).getD [])
  -- Values: unique among the values of the enumeration.
  ++ m.enums.toList.flatMap (fun e =>
    let names := e.literals.toList.map (·.name)
    let syns := e.literals.toList.flatMap (·.synonyms.toList)
    e.literals.toList.flatMap fun l =>
      l.synonyms.toList.map fun s =>
        ⟨l.id, s, true, synonymFault (upperIdent s) (names.contains s)
          (syns.count s != 1) "a capitalised identifier, such as Economy",
          "choose a capitalised name that no other value of the enumeration has, or remove it"⟩)
  -- Ends: unique among what the near class reads by name, its attributes
  -- and the far ends of its associations.
  ++ (farNear m).flatMap (fun (f, n) =>
    let fars := ((farNear m).filter (·.2.participant == n.participant)).map (·.1)
    let attrs := ((m.classes.toList.find? (·.id == n.participant)).map
      (fun c => c.attrs.toList.map (·.name))).getD []
    f.synonyms.toList.map fun s =>
      ⟨f.id, s, false, synonymFault (lowerIdent s) ((fars.map (·.name) ++ attrs).contains s)
        ((fars.flatMap (·.synonyms.toList)).count s != 1) "a lowercase identifier, such as rooms",
        "choose lowercase words that no attribute or other end the class reads has, or remove them"⟩)

def SynonymOk (n : Synonym) : Prop := n.fault = none

instance (n : Synonym) : Decidable (SynonymOk n) := by unfold SynonymOk; infer_instance

def SynonymSpec (m : Model) : Prop := ∀ n ∈ synonyms m, SynonymOk n

def synonymOk (n : Synonym) : Option Diagnostic :=
  require (SynonymOk n)
    (err n.id ModelRule.SSynonym
      s!"the other name \"{n.name}\" {n.fault.getD ""}: a name must mean one element"
      n.repair)

def Spec (m : Model) : Prop := NamesValid m ∧ SynonymSpec m

def check (m : Model) : List Diagnostic :=
  report (named m) nameOk ++ report (synonyms m) synonymOk

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h1 := List.append_eq_nil_iff.mp h
  exact ⟨fun n hn => require_sound (report_sound h1.1 n hn),
    fun n hn => require_sound (report_sound h1.2 n hn)⟩

end Qed.Names
