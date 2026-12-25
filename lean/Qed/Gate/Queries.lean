/-
Queries (step 24): a question about the objects of a model, answered without
changing them. A finder (`each Order such that …`) reads its condition on each
stored object of a class, as a rule is read; a query for a class (`each
reading of the readings such that …`) reads it with the list's element named
like a parameter, as a quantifier's condition is.

The gate checks that the source exists, that the condition is a true/false
condition in that context, that a projection (`the currency of each Order`)
is a single-valued attribute of the selected class, that an ordering
(`ordered by the total`, step 27) compares integers, decimals, texts or times
(`Q.Order`), and that the ranges of the parameters are well formed, as an
event's are.

A query that follows an association (`each Part reachable through the
components`, step 35d) starts from an object of its class and reads its
condition on every object reached, as a finder does. The gate checks that the
end it follows belongs to an association whose ends are all of that class,
so every object reached is again one of its objects (`Q.Through`). The
objects reached form a finite set, each taken once, so the search ends even
when the links go round in a circle.
-/
import Qed.Gate.Expressions
import Qed.Gate.Ranges

namespace Qed.Queries
open Qed.Diagnostics (ModelRule)
open Qed.IR Qed.Expressions

/-- The context a query's condition is read in, when its source exists. -/
def ctx (m : Model) (q : Query) : Option Ctx :=
  match q.selects, q.context, q.list, q.element with
  | some c, _, _, _ => (findClass m c).map fun k => classCtx m k q.params.toList
  | none, some c, some l, some v =>
    match findClass m c with
    | some k =>
      let Γ := classCtx m k q.params.toList
      (Γ.listAttr l).map fun x => Γ.bind v x
    | none => none
  | _, _, _, _ => none

/-- A projection names a single-valued attribute of the selected class. -/
def projectionOk (Γ : Ctx) (q : Query) : Bool :=
  match q.projection with
  | none => true
  | some p => q.selects.isSome && (Γ.attrType p).isSome

/-- The types a query can be ordered by: integers, decimals, texts and
times (moments and dates, earliest first). -/
def orderedType (t : TypeRef) : Bool :=
  t == intT || t == .PrimTypeRef .Decimal || t == textT || t == momentT || t == dateT

/-- `ordered by the K` (step 27): a single integer, decimal or text
attribute of the objects a finder selects (the one given, with
`distinct`), the element of a list of values, or such an attribute of the
elements of a list of objects. -/
def orderingOk (Γ : Ctx) (q : Query) : Bool :=
  match q.ordering with
  | none => true
  | some o =>
    -- By a value of the object given beside each answer: `Q.With`.
    if o.end.isSome then true else
    match o.key with
    | none => q.element.isSome
    | some k =>
      (q.selects.isSome && ((Γ.attrType k).map orderedType).getD false
        && (!q.distinct || q.projection == some k))
      -- A list of objects, by an attribute of its elements' class.
      || (q.element.isSome &&
        match q.list.bind Γ.listAttr with
        | some x =>
          match x.type with
          | .ClassTypeRef c => ((Γ.member c k).map orderedType).getD false
          | _ => false
        | none => false)

/-- An end followed again and again belongs to an association of the query's
class with itself, and the query is for that class. -/
def followsOk (m : Model) (q : Query) : Bool :=
  match q.follows with
  | none => true
  | some e =>
    q.selects.isSome && q.context == q.selects &&
      m.associations.toList.any fun a =>
        a.ends.toList.any (·.id == e) && a.ends.toList.all fun x => some x.participant == q.selects

/-- Every parameter of every query, with its query. -/
def queryParams (m : Model) : List (Query × Parameter) :=
  m.queries.toList.flatMap fun q => q.params.toList.map (q, ·)

/-- `in pages of at most N`: at least one answer a page, in a stated order,
each a whole object. -/
def pageOk (q : Query) : Bool :=
  match q.page with
  | none => true
  | some n => decide (1 ≤ n) && q.ordering.isSome && q.projection.isNone && q.follows.isNone

/-- The class of the objects a query answers with: the one a finder selects,
or that of a list's elements. -/
def answerClass (m : Model) (q : Query) : Option Id :=
  match q.selects with
  | some c => some c
  | none =>
    q.list.bind fun l =>
      (m.classes.toList.flatMap (·.attrs.toList)).findSome? fun a =>
        if a.id == l then
          match a.type with
          | .ClassTypeRef c => some c
          | _ => none
        else none

/-- The class at the end `e`, away from `c`, of an association of two ends,
when it holds at most one object. -/
def oneAt (m : Model) (c e : Id) : Option Id :=
  m.associations.toList.findSome? fun a =>
    match a.ends.toList with
    | [x, y] =>
      if x.id == e && y.participant == c && x.multiplicity.upper == some 1 then some x.participant
      else if y.id == e && x.participant == c && y.multiplicity.upper == some 1 then some y.participant
      else none
    | _ => none

/-- `each use of the uses with its run`: an object at most beside each
answer, both whole; `ordered by the finished of the run` names that end, a
value of its class that can be compared, and no pages. -/
def withOk (m : Model) (q : Query) : Bool :=
  let ordered := q.ordering.bind (·.end)
  match q.joined with
  | none => ordered.isNone
  | some e =>
    match (answerClass m q).bind fun c => oneAt m c e with
    | none => false
    | some k =>
      q.projection.isNone && !q.distinct && q.follows.isNone &&
        match ordered with
        | none => true
        | some o =>
          o == e && q.page.isNone &&
            match q.ordering.bind (·.key), findClass m k with
            | some a, some c => (((classCtx m c []).attrType a).map orderedType).getD false
            | _, _ => false

def Spec (m : Model) : Prop :=
  (∀ q ∈ m.queries.toList, ∃ Γ, ctx m q = some Γ
    ∧ (∀ g, q.condition = some g → HasType Γ g boolT) ∧ projectionOk Γ q = true
    ∧ followsOk m q = true ∧ orderingOk Γ q = true)
  ∧ (∀ q ∈ queryParams m, ∀ r, q.2.range = some r → Ranges.WellFormed q.2.type r)
  ∧ (∀ q ∈ m.queries.toList, pageOk q = true)
  ∧ (∀ q ∈ m.queries.toList, withOk m q = true)

/-- A parameter's range is well formed (`R.RangeEmpty`, `R.RangeType`). -/
def paramOk (q : Query × Parameter) : Option Diagnostic :=
  match q.2.range with
  | none => none
  | some r => Ranges.wellFormedCheck q.1.id s!"the parameter {words q.2.name}" q.2.type r

def queryOk (m : Model) (q : Query) : Option Diagnostic :=
  if !followsOk m q then some (err q.id ModelRule.QThrough
      s!"query \"{words q.name}\" follows an end that does not lead back to its class: only an association whose ends are all of the query's class is followed again and again"
      "declare an association with two ends of the class (`- assembly: optional Part`, `- components: list of Part`), write the query for that class and select it: `Query NAME for a Part: each Part reachable through the components.`")
  else
  match ctx m q with
  | none => some (err q.id ModelRule.QSource
      s!"query \"{words q.name}\" selects nothing that exists: a finder names a class, a query for a class one of its lists"
      "write \"each Order\" for the stored objects of a class, or \"each reading of the readings\" for a list of the class the query is for")
  | some Γ =>
    if !orderingOk Γ q then some (err q.id ModelRule.QOrder
      s!"query \"{words q.name}\" is ordered by something its answers cannot be compared by"
      "order the objects of a finder by one of their integer, decimal, text, moment or date attributes (with `distinct`, the attribute given), and the elements of a list by themselves")
    else
    if projectionOk Γ q then
      match q.condition with
      | none => none
      | some g =>
        if infer Γ g = some boolT then none
        else some (err q.id ModelRule.QType
          s!"the condition of query \"{words q.name}\" is not a true/false condition: {describe Γ g boolT}"
          "write a comparison such as \"the total is at least the minimum\"")
    else some (err q.id ModelRule.QProjection
      s!"query \"{words q.name}\" gives an attribute the selected objects do not have as a single value"
      "name a single-valued attribute of the class the query selects")

theorem queryOk_sound {m : Model} {q : Query} (h : queryOk m q = none) :
    ∃ Γ, ctx m q = some Γ
      ∧ (∀ g, q.condition = some g → HasType Γ g boolT) ∧ projectionOk Γ q = true
      ∧ followsOk m q = true ∧ orderingOk Γ q = true := by
  unfold queryOk at h
  split at h
  next => cases h
  next hf =>
  have hf : followsOk m q = true := by simpa using hf
  split at h
  next => cases h
  next Γ hΓ =>
    refine ⟨Γ, hΓ, ?_⟩
    split at h
    next => cases h
    next ho =>
    have ho : orderingOk Γ q = true := by simpa using ho
    split at h
    next hp =>
      refine ⟨?_, hp, hf, ho⟩
      intro g hg
      rw [hg] at h
      simp only at h
      split at h
      next hi => exact infer_sound _ _ _ hi
      next => cases h
    next => cases h

def pageCheck (q : Query) : Option Diagnostic :=
  require (pageOk q = true) (err q.id ModelRule.QPage
    s!"query \"{words q.name}\" gives pages without what a page needs: at least one answer each, an order, and whole objects"
    "write \"each run of the runs, ordered by the finished, highest first, in pages of at most 50\"")

def withCheck (m : Model) (q : Query) : Option Diagnostic :=
  require (withOk m q = true) (err q.id ModelRule.QWith
    s!"query \"{words q.name}\" gives an object beside each answer that is not one object at most, or is ordered by a value it does not give, or in pages by such a value"
    "write \"each use of the uses with its run, ordered by the finished of the run\": an end that holds one object at most, whole objects, and pages only when ordered by a value of the answers themselves")

def check (m : Model) : List Diagnostic :=
  report m.queries.toList (queryOk m) ++ report (queryParams m) paramOk
    ++ report m.queries.toList pageCheck ++ report m.queries.toList (withCheck m)

theorem sound (m : Model) (h : check m = []) : Spec m := by
  unfold check at h
  have h123 := append_eq_nil_left h
  have h4 := append_eq_nil_right h
  have h12 := append_eq_nil_left h123
  have h3 := append_eq_nil_right h123
  have h1 := append_eq_nil_left h12
  have h2 := append_eq_nil_right h12
  refine ⟨fun q hq => queryOk_sound (report_sound h1 q hq), ?params, ?pages, ?pairs⟩
  case pairs =>
    intro q hq
    have := report_sound h4 q hq
    unfold withCheck at this
    exact require_sound this
  case pages =>
    intro q hq
    have := report_sound h3 q hq
    unfold pageCheck at this
    exact require_sound this
  intro q hq r hr
  have := report_sound h2 q hq
  unfold paramOk at this; rw [hr] at this
  exact Ranges.wellFormedCheck_sound this

end Qed.Queries
