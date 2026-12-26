/-
Equality of procedures, decided by functions the gate can reason about. The
equality Lean derives for `Value`, which holds lists and optional values of
itself, is opaque: a theorem over it says nothing, and the procedure gate's
once did rest on it. `same` compares by the structure of the first value, and
`same_eq` proves that what it accepts is equal. It never accepts the values
only a target's rewrites make (loops, positions, calls): the procedures the
gate compares are those before the rewrites.
-/
import QedSelf.Procedure

namespace Qed.Procedures
open Qed.Procedure (Value Write Update Invocation Store Branch Procedure Machine Selection Alternative
  Computation Procedures)

/-- The two values are equal; false for the values only rewrites make. -/
def same : Value → Value → Bool
  | .Truth a, .Truth b => decide (a = b)
  | .Constant a, .Constant b => decide (a = b)
  | .Fraction a, .Fraction b => decide (a = b)
  | .Text a, .Text b => decide (a = b)
  | .Literal a, .Literal b => decide (a = b)
  | .Field a, .Field b => decide (a = b)
  | .Earlier a, .Earlier b => decide (a = b)
  | .Name a, .Name b => decide (a = b)
  | .Unary o x, .Unary p y => decide (o = p) && same x y
  | .Binary o x y, .Binary p z w => decide (o = p) && same x z && same y w
  | .Count a, .Count b => decide (a = b)
  | .Total a, .Total b => decide (a = b)
  | .Length x, .Length y => same x y
  | .Contains x y, .Contains z w => same x z && same y w
  | .Exists v l x, .Exists w k y => decide (v = w ∧ l = k) && same x y
  | .ForAll v l x, .ForAll w k y => decide (v = w ∧ l = k) && same x y
  | .Choice a b c, .Choice x y z => same a x && same b y && same c z
  | .Pick a b c, .Pick x y z => decide (a = x ∧ b = y ∧ c = z)
  | .Repeat v a b c n d e f, .Repeat w x y z k g h i =>
    decide (v = w ∧ n = k ∧ d = g ∧ e = h ∧ f = i) && same a x && same b y && same c z
  | .Accumulate v l x a b, .Accumulate w k y c d => decide (v = w ∧ l = k ∧ a = c ∧ b = d) && same x y
  | .Item a b, .Item x y => decide (a = x ∧ b = y)
  | _, _ => false

theorem same_eq : ∀ (a b : Value), same a b = true → a = b := by
  intro a b
  fun_induction same a b <;> intro h <;> simp_all

/-- Lists whose elements are the same, one by one. -/
def sameList {α : Type} (f : α → α → Bool) : List α → List α → Bool
  | [], [] => true
  | a :: as, b :: bs => f a b && sameList f as bs
  | _, _ => false

theorem sameList_eq {α : Type} {f : α → α → Bool} (hf : ∀ a b, f a b = true → a = b) :
    ∀ (as bs : List α), sameList f as bs = true → as = bs
  | [], [], _ => rfl
  | a :: as, b :: bs, h => by
    simp only [sameList, Bool.and_eq_true] at h
    rw [hf a b h.1, sameList_eq hf as bs h.2]
  | [], _ :: _, h | _ :: _, [], h => by simp [sameList] at h

def sameArray {α : Type} (f : α → α → Bool) (a b : Array α) : Bool := sameList f a.toList b.toList

theorem sameArray_eq {α : Type} {f : α → α → Bool} (hf : ∀ a b, f a b = true → a = b) (a b : Array α)
    (h : sameArray f a b = true) : a = b :=
  Array.toList_inj.mp (sameList_eq hf _ _ h)

def sameOption : Option Value → Option Value → Bool
  | none, none => true
  | some a, some b => same a b
  | _, _ => false

theorem sameOption_eq : ∀ (a b : Option Value), sameOption a b = true → a = b
  | none, none, _ => rfl
  | some a, some b, h => by rw [same_eq a b h]
  | none, some _, h | some _, none, h => by simp [sameOption] at h

def sameWrite (a b : Write) : Bool :=
  decide (a.«attribute» = b.«attribute»)
    && same a.value b.value

theorem sameWrite_eq (a b : Write) (h : sameWrite a b = true) : a = b := by
  simp only [sameWrite, Bool.and_eq_true] at h
  obtain ⟨h0, h1⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact same_eq _ _ h1

def sameUpdate (a b : Update) : Bool :=
  decide (a.list = b.list)
    && sameOption a.value b.value

theorem sameUpdate_eq (a b : Update) (h : sameUpdate a b = true) : a = b := by
  simp only [sameUpdate, Bool.and_eq_true] at h
  obtain ⟨h0, h1⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact sameOption_eq _ _ h1

def sameInvocation (a b : Invocation) : Bool :=
  decide (a.«attribute» = b.«attribute»)
    && decide (a.operation = b.operation)
    && sameArray same a.arguments b.arguments
    && decide (a.refuse = b.refuse)

theorem sameInvocation_eq (a b : Invocation) (h : sameInvocation a b = true) : a = b := by
  simp only [sameInvocation, Bool.and_eq_true] at h
  obtain ⟨⟨⟨h0, h1⟩, h2⟩, h3⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact sameArray_eq same_eq _ _ h2
  · exact of_decide_eq_true h3

def sameStore (a b : Store) : Bool :=
  decide (a.list = b.list)
    && decide (a.position = b.position)
    && sameOption a.when b.when
    && same a.value b.value

theorem sameStore_eq (a b : Store) (h : sameStore a b = true) : a = b := by
  simp only [sameStore, Bool.and_eq_true] at h
  obtain ⟨⟨⟨h0, h1⟩, h2⟩, h3⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact sameOption_eq _ _ h2
  · exact same_eq _ _ h3

def sameBranch (a b : Branch) : Bool :=
  decide (a.transition = b.transition)
    && decide (a.source = b.source)
    && decide (a.target = b.target)
    && decide (a.guarded = b.guarded)
    && sameOption a.condition b.condition
    && sameArray sameWrite a.writes b.writes
    && sameArray sameUpdate a.updates b.updates
    && sameArray sameInvocation a.calls b.calls
    && sameOption a.afterwards b.afterwards
    && sameArray sameStore a.stores b.stores

theorem sameBranch_eq (a b : Branch) (h : sameBranch a b = true) : a = b := by
  simp only [sameBranch, Bool.and_eq_true] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨h0, h1⟩, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩, h7⟩, h8⟩, h9⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact of_decide_eq_true h2
  · exact of_decide_eq_true h3
  · exact sameOption_eq _ _ h4
  · exact sameArray_eq sameWrite_eq _ _ h5
  · exact sameArray_eq sameUpdate_eq _ _ h6
  · exact sameArray_eq sameInvocation_eq _ _ h7
  · exact sameOption_eq _ _ h8
  · exact sameArray_eq sameStore_eq _ _ h9

def sameProcedure (a b : Procedure) : Bool :=
  decide (a.event = b.event)
    && decide (a.arguments = b.arguments)
    && sameArray sameBranch a.branches b.branches
    && decide (a.refused = b.refused)
    && decide (a.callsRefuse = b.callsRefuse)

theorem sameProcedure_eq (a b : Procedure) (h : sameProcedure a b = true) : a = b := by
  simp only [sameProcedure, Bool.and_eq_true] at h
  obtain ⟨⟨⟨⟨h0, h1⟩, h2⟩, h3⟩, h4⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact sameArray_eq sameBranch_eq _ _ h2
  · exact of_decide_eq_true h3
  · exact of_decide_eq_true h4

def sameMachine (a b : Machine) : Bool :=
  decide (a.«class» = b.«class»)
    && decide (a.machine = b.machine)
    && sameArray sameProcedure a.procedures b.procedures

theorem sameMachine_eq (a b : Machine) (h : sameMachine a b = true) : a = b := by
  simp only [sameMachine, Bool.and_eq_true] at h
  obtain ⟨⟨h0, h1⟩, h2⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact sameArray_eq sameProcedure_eq _ _ h2

def sameRule (a b : Qed.Procedure.Rule) : Bool :=
  decide (a.«class» = b.«class»)
    && decide (a.rule = b.rule)
    && decide (a.name = b.name)
    && same a.value b.value

theorem sameRule_eq (a b : Qed.Procedure.Rule) (h : sameRule a b = true) : a = b := by
  simp only [sameRule, Bool.and_eq_true] at h
  obtain ⟨⟨⟨h0, h1⟩, h2⟩, h3⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact of_decide_eq_true h2
  · exact same_eq _ _ h3

def sameSelection (a b : Selection) : Bool :=
  decide (a.query = b.query)
    && decide (a.«class» = b.«class»)
    && decide (a.list = b.list)
    && decide (a.element = b.element)
    && sameOption a.condition b.condition
    && sameArray same a.positions b.positions

theorem sameSelection_eq (a b : Selection) (h : sameSelection a b = true) : a = b := by
  simp only [sameSelection, Bool.and_eq_true] at h
  obtain ⟨⟨⟨⟨⟨h0, h1⟩, h2⟩, h3⟩, h4⟩, h5⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact of_decide_eq_true h2
  · exact of_decide_eq_true h3
  · exact sameOption_eq _ _ h4
  · exact sameArray_eq same_eq _ _ h5

def sameAlternative (a b : Alternative) : Bool :=
  sameOption a.condition b.condition
    && sameOption a.result b.result

theorem sameAlternative_eq (a b : Alternative) (h : sameAlternative a b = true) : a = b := by
  simp only [sameAlternative, Bool.and_eq_true] at h
  obtain ⟨h0, h1⟩ := h
  cases a; cases b
  congr
  · exact sameOption_eq _ _ h0
  · exact sameOption_eq _ _ h1

def sameComputation (a b : Computation) : Bool :=
  decide (a.operation = b.operation)
    && sameArray sameAlternative a.cases b.cases

theorem sameComputation_eq (a b : Computation) (h : sameComputation a b = true) : a = b := by
  simp only [sameComputation, Bool.and_eq_true] at h
  obtain ⟨h0, h1⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact sameArray_eq sameAlternative_eq _ _ h1

def sameProcedures (a b : Procedures) : Bool :=
  decide (a.model = b.model)
    && decide (a.target = b.target)
    && sameArray sameMachine a.machines b.machines
    && sameArray sameRule a.rules b.rules
    && sameArray sameSelection a.selections b.selections
    && sameArray sameComputation a.computations b.computations

theorem sameProcedures_eq (a b : Procedures) (h : sameProcedures a b = true) : a = b := by
  simp only [sameProcedures, Bool.and_eq_true] at h
  obtain ⟨⟨⟨⟨⟨h0, h1⟩, h2⟩, h3⟩, h4⟩, h5⟩ := h
  cases a; cases b
  congr
  · exact of_decide_eq_true h0
  · exact of_decide_eq_true h1
  · exact sameArray_eq sameMachine_eq _ _ h2
  · exact sameArray_eq sameRule_eq _ _ h3
  · exact sameArray_eq sameSelection_eq _ _ h4
  · exact sameArray_eq sameComputation_eq _ _ h5

end Qed.Procedures
