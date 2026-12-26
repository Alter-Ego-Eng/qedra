/-
Calls of library operations in values (`the result of fault margin with
(the raw)`, step 35d): the canonical IR keeps each call as `Invoke`, so a
model prints back as written. Like derived values, calls are checked here and
then expanded: every call replaced by the operation's cases, the arguments put
for the parameters, exactly as the Rust side does (`qed_model::invoke::expand`),
so every rule and proof of the gate applies to the expanded model unchanged.

Rules of their own, on the model before expansion:
- `L.Call`: a value calls an operation with a body that never refuses, with
  one value per parameter; a body calls only operations written before it, or
  itself when it states a measure, so expansion ends. Every call is one the
  gate follows (in a rule, a guard, an effect, a call's argument or a body):
  one elsewhere is refused.
- `L.CallType`: every argument has the type of its parameter.
- `L.Measure` (step 35b): an operation calling itself names an integer
  parameter with a range, and every call its body makes of it passes a
  strictly smaller value for that parameter (`measure_sound`). With
  `L.CallPre` keeping that value within the range, the calls end: the
  operation's contract, which `L.Meets` proves of each case assuming the
  calls in it meet the contract, then holds by induction on the measure.
  Such an operation is not expanded: its calls stay calls, known to the gate
  by the contract (`Env.call`, `Fits.result`).
- `L.CallPre`: every argument lies within its parameter's range and length,
  in every state that fits the bounds of the call's context, refined by the
  conditions of the conditional values it is chosen in (`pre_sound`).
-/
import Qed.Gate.Ranges
import Qed.Gate.Lists
import Qed.Gate.Post
import Qed.Report

namespace Qed.Calls
open QedJson Qed Qed.IR Qed.Expressions Qed.Ranges Qed.Lists
open Qed.Diagnostics (ModelRule)


/-! ## Calls as written: found in the JSON of the model -/

/-- The call at a node of a JSON tree: the operation and the number of
arguments. -/
def callAt : Json → List (String × Nat)
  | .obj #[("Invoke", .obj inner)] =>
    match inner.toList.lookup "operation", inner.toList.lookup "args" with
    | some (.str o), some (.arr xs) => [(o, xs.size)]
    | _, _ => []
  | _ => []

/-- Every call in a JSON tree (`QedJson.Json.mem_walk`: exactly the calls at
its nodes). -/
def found (j : Json) : List (String × Nat) := j.walk callAt

/-- An operation that can be called in a value: a body, never refusing. -/
def callable (o : Operation) : Bool := !o.cases.isEmpty && !o.refuses

/-- `L.Call` for one call, at an element of the class `cls` (none: a library
operation's body or a finder); `before`: the operations it may call. An
operation of a class is called by that class's elements only (step 35d). -/
def callOk (element : Id) (cls : Option Id) (before : List Operation) (c : String × Nat) :
    Option Diagnostic :=
  match before.find? (·.id == c.1) with
  | none => some (err element ModelRule.LCall
      s!"the call of {words (lastSegment c.1)} names no operation written before it"
      "call only operations written earlier in the model; none may call itself")
  | some o =>
    if o.context.isSome && o.context != cls then some (err element ModelRule.LCall
      s!"{words o.name} is an operation of {(o.context.map lastSegment).getD ""}: it reads the attributes of its objects"
      "call it from the rules, transitions, derived values and operations of its class")
    else if !callable o then some (err element ModelRule.LCall
      s!"{words o.name} {if o.cases.isEmpty then "is a bridge to a library" else "may refuse"}: it is not a value"
      "set an attribute to its result in a transition instead")
    else if o.params.size != c.2 then some (err element ModelRule.LCall
      s!"{words o.name} takes {o.params.size} values, given {c.2}"
      "pass one value per parameter, in order")
    else none

/-- `L.Call`: bodies call earlier operations, or themselves with a measure;
classes and queries any. -/
def shape (m : Model) : List Diagnostic :=
  let ops := m.operations.toList
  let rec bodies (seen : List Operation) : List Operation → List Diagnostic
    | [] => []
    | o :: rest =>
      let callee := if o.measure.isSome then seen ++ [o] else seen
      (o.cases.toList.flatMap fun c => found (toJson c)).filterMap (callOk o.id o.context callee)
        ++ bodies (seen ++ [o]) rest
  bodies [] ops
  ++ m.classes.toList.flatMap (fun c => (found (toJson c)).filterMap (callOk c.id (some c.id) ops))
  ++ m.queries.toList.flatMap (fun q => (found (toJson q)).filterMap (callOk q.id q.context ops))

/-- What `callOk` requires: an operation written before, called where its
objects are, with a body that never refuses, and one value per parameter. -/
def CallOk (cls : Option Id) (before : List Operation) (c : String × Nat) : Prop :=
  ∃ o ∈ before, o.id = c.1 ∧ (o.context.isSome → o.context = cls) ∧ callable o = true
    ∧ o.params.size = c.2

theorem callOk_sound {el : Id} {cls : Option Id} {before : List Operation} {c : String × Nat}
    (h : callOk el cls before c = none) : CallOk cls before c := by
  unfold callOk at h
  split at h
  next => cases h
  next o ho =>
    split at h
    next => cases h
    next h1 =>
      split at h
      next => cases h
      next h2 =>
        split at h
        next => cases h
        next h3 =>
          refine ⟨o, List.mem_of_find?_eq_some ho, by simpa using List.find?_some ho, ?_,
            by simpa using h2, by simpa using h3⟩
          intro hs
          simpa [hs] using h1

/-- `L.Call`: every call of a class or a query is of a callable operation. -/
theorem shape_sound {m : Model} (h : shape m = []) :
    (∀ c ∈ m.classes.toList, ∀ k ∈ found (toJson c), CallOk (some c.id) m.operations.toList k)
    ∧ ∀ q ∈ m.queries.toList, ∀ k ∈ found (toJson q), CallOk q.context m.operations.toList k := by
  unfold shape at h
  simp only at h
  have hq := append_eq_nil_right h
  have hc := append_eq_nil_right (append_eq_nil_left h)
  exact ⟨fun c hm k hk => callOk_sound (List.filterMap_eq_nil_iff.mp (List.flatMap_eq_nil_iff.mp hc c hm) k hk),
    fun q hm k hk => callOk_sound (List.filterMap_eq_nil_iff.mp (List.flatMap_eq_nil_iff.mp hq q hm) k hk)⟩

/-! ## Calls with the bounds of the states they are evaluated in -/

/-- A call in a value, with the bounds of every state it is evaluated in. -/
structure CallSite where
  element : Id
  bounds : Bounds
  op : Id
  args : List Expr

mutual
/-- The calls in an expression: a chosen value sees its condition hold, the
other value sees it fail; the right side of `and` sees the left hold, that of
`or` sees it fail. Quantifier bodies are sites of their own
(`Ranges.bodies`), with their element's bounds: not entered here. -/
def callsIn (el : Id) (B : Bounds) : Expr → List CallSite
  | .Invoke o args => ⟨el, B, o, (ExprList.toArray args).toList⟩ :: callsInList el B args
  | .Choice c a b => callsIn el B c ++ callsIn el (refine B c) a ++ callsIn el (refineFalse B c) b
  | .Binary .And l r => callsIn el B l ++ callsIn el (refine B l) r
  | .Binary .Or l r => callsIn el B l ++ callsIn el (refineFalse B l) r
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .OneOf l r _ =>
    callsIn el B l ++ callsIn el B r
  | .Slice t s e => callsIn el B t ++ callsIn el B s ++ callsIn el B e
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .LinkedFrom e _ | .Lowercase e | .Formula e
  | .Repeat _ e _ _ _ | .Spell _ _ e _ | .EachWord _ _ e _ | .ElementsOf _ _ e _ _
  | .Parts _ _ e _ => callsIn el B e
  | .Apply _ x others => callsIn el B x ++ callsInList el B others
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .DerivedRef _ | .Extreme _ _ _ | .EndOf _ _ | .AllDistinct _
  | .Count _ | .Sum _ | .Linked _ | .LinkedCount _ | .Exists _ _ _ | .ForAll _ _ _
  | .Accumulate _ _ _ | .Consecutive _ _ _ _ | .Distinct _ _ _ _ _ | .LinkedEach _ _ _ _
  | .LinkedSum _ _ _ => []
def callsInList (el : Id) (B : Bounds) : ExprList → List CallSite
  | .nil => []
  | .cons h t => callsIn el B h ++ callsInList el B t
end

/-- **Every call that is evaluated is followed**, with bounds that hold in
the state it is evaluated in. -/
theorem calls_here {ρ : Env} {e : Expr} {o : Id} {args : ExprList} (el : Id)
    (h : Here ρ e (.Invoke o args)) :
    ∀ B, Fits B ρ → ∃ c ∈ callsIn el B e, c.op = o ∧ c.args = (ExprList.toArray args).toList
      ∧ Fits c.bounds ρ := by
  generalize hn : Expr.Invoke o args = n at h
  induction h with
  | self =>
    intro B hB
    subst hn
    exact ⟨_, List.mem_cons_self .., rfl, rfl, hB⟩
  | @part e p n hp _ ih =>
    intro B hB
    have args : ∀ {a : Expr} {l : ExprList} {c : CallSite}, Arg a l → c ∈ callsIn el B a →
        c ∈ callsInList el B l := by
      intro a l c ha hm
      induction ha with
      | head => simp only [callsInList, List.mem_append]; exact .inl hm
      | tail _ ih => simp only [callsInList, List.mem_append]; exact .inr ih
    cases hp with
    | argument ha =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      exact ⟨c, List.mem_cons_of_mem _ (args ha hc), h⟩
    | others ha =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      exact ⟨c, by simp only [callsIn, List.mem_append]; exact .inr (args ha hc), h⟩
    | chosen ht =>
      obtain ⟨c, hc, h⟩ := ih hn _ (refine_sound _ B hB ht)
      exact ⟨c, by simp only [callsIn, List.mem_append]; exact .inl (.inr hc), h⟩
    | other ht =>
      obtain ⟨c, hc, h⟩ := ih hn _ (refineFalse_sound _ B hB ht)
      exact ⟨c, by simp only [callsIn, List.mem_append]; exact .inr hc, h⟩
    | @left op l r =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      refine ⟨c, ?_, h⟩
      cases op <;> simp only [callsIn, List.mem_append] <;> exact .inl hc
    | @right op l r h1 h2 =>
      cases op with
      | And =>
        obtain ⟨c, hc, h⟩ := ih hn _ (refine_sound _ B hB (h1 rfl))
        exact ⟨c, by simp only [callsIn, List.mem_append]; exact .inr hc, h⟩
      | Or =>
        obtain ⟨c, hc, h⟩ := ih hn _ (refineFalse_sound _ B hB (h2 rfl))
        exact ⟨c, by simp only [callsIn, List.mem_append]; exact .inr hc, h⟩
      | _ =>
        obtain ⟨c, hc, h⟩ := ih hn B hB
        exact ⟨c, by simp only [callsIn, List.mem_append]; exact .inr hc, h⟩
    | _ =>
      obtain ⟨c, hc, h⟩ := ih hn B hB
      refine ⟨c, ?_, h⟩
      simp only [callsIn, List.mem_append]
      simp only [hc, or_true, true_or]

def callSites (m : Model) : List CallSite :=
  (sites m).flatMap fun s => callsIn s.element (refineOpt s.bounds s.guard) s.expr

/-- Every call is followed: as many call sites as calls written. -/
def followed (m : Model) : List Diagnostic :=
  let written := (found (toJson m)).length
  if (callSites m).length == written then []
  else [err m.name ModelRule.LCall
    s!"{written - (callSites m).length} call(s) of operations are where the gate does not follow them yet"
    "call operations in rules, guards, effects and bodies; not in postconditions, queries, or conditions over another object's list"]

/-- An argument, with its call and its parameter. -/
def argSites (m : Model) : List (CallSite × Parameter × Expr) :=
  (callSites m).flatMap fun s =>
    match m.operations.toList.find? (·.id == s.op) with
    | some o => (o.params.toList.zip s.args).map fun (p, a) => (s, p, a)
    | none => []

def argWhat (a : CallSite × Parameter × Expr) : String :=
  s!"the value passed to {words (lastSegment a.1.op)} for {words a.2.1.name}"

def rangeOk (a : CallSite × Parameter × Expr) : Option Diagnostic :=
  match a.2.1.range with
  | none => none
  | some r =>
    match fit a.1.bounds a.2.1.type r a.2.2 with
    | .within => none
    | .unbounded => some (err a.1.element ModelRule.LCallPre
        s!"cannot show that {argWhat a} is within the parameter's range ({rangeText r})"
        "pass a value whose integers all have ranges; a call is not yet an argument")
    | .outside values => some (err a.1.element ModelRule.LCallPre
        s!"{argWhat a} may be {values}, outside the parameter's range ({rangeText r})"
        "choose the call only when the value fits, (… if the … is at most …, otherwise …), or narrow a range")

def lengthOk (a : CallSite × Parameter × Expr) : Option Diagnostic :=
  match a.2.1.length with
  | none => none
  | some n =>
    match lengthBound a.1.bounds a.2.2 with
    | some i =>
      if i.hi ≤ n then none
      else some (err a.1.element ModelRule.LCallPre
        s!"{argWhat a} may have {num i.hi} characters, more than its {num n}"
        "pass a text with a stated length no longer than the parameter's")
    | none => some (err a.1.element ModelRule.LCallPre
        s!"cannot show that {argWhat a} fits its {num n} characters"
        "pass a text attribute or parameter with a stated length")

/-- `L.CallPre`. -/
def pre (m : Model) : List Diagnostic :=
  report (argSites m) rangeOk ++ report (argSites m) lengthOk

/-! ## Specification and soundness of `L.CallPre` -/

/-- A value passed for a parameter is within its range and its length. -/
def Passes (p : Parameter) (w : Val) : Prop :=
  (∀ r, p.range = some r → InRange p.type r w)
  ∧ (∀ n s, p.length = some n → w = .text s → (s.length : Int) ≤ n)

/-- Whenever a rule, a condition, an effect, a call or a body evaluates a
call, wherever in it, every value it passes is within its parameter's range
and length. -/
def Spec (m : Model) : Prop :=
  ∀ s ∈ baseSites m, ∀ ρ, Fits s.bounds ρ → GuardHolds ρ s.guard →
    ∀ ρ' o args, Runs ρ s.expr ρ' (.Invoke o args) →
    ∀ op, m.operations.toList.find? (·.id == o) = some op →
    ∀ x ∈ op.params.toList.zip (ExprList.toArray args).toList,
    ∀ w, eval ρ' x.2 = some w → Passes x.1 w

theorem rangeOk_sound {a : CallSite × Parameter × Expr} (h : rangeOk a = none) :
    ∀ r, a.2.1.range = some r → ∀ ρ, Fits a.1.bounds ρ →
      ∀ w, eval ρ a.2.2 = some w → InRange a.2.1.type r w := by
  intro r hr ρ hB w hw
  unfold rangeOk at h
  rw [hr] at h
  simp only at h
  split at h
  next hf => exact fit_sound hB hf hw
  · cases h
  · cases h

theorem lengthOk_sound {a : CallSite × Parameter × Expr} (h : lengthOk a = none) :
    ∀ n, a.2.1.length = some n → ∀ ρ, Fits a.1.bounds ρ →
      ∀ s, eval ρ a.2.2 = some (.text s) → (s.length : Int) ≤ n := by
  intro n hn ρ hB s hs
  unfold lengthOk at h
  rw [hn] at h
  simp only at h
  split at h
  next i hi =>
    split at h
    next hw =>
      have := lengthBound_sound hB hi hs
      unfold Iv.has at this
      omega
    · cases h
  · cases h

theorem pre_sound (m : Model) (h : pre m = []) : Spec m := by
  unfold pre at h
  have hr := report_sound (append_eq_nil_left h)
  have hl := report_sound (append_eq_nil_right h)
  intro s hs ρ hB hg ρ' o args hrun op hop x hx w hw
  obtain ⟨s', hs', hf, hm⟩ := site_of_run hs hB hg hrun
  obtain ⟨c, hc, ho, ha, hfc⟩ := calls_here s'.element hm _ hf
  have hsite : (c, x.1, x.2) ∈ argSites m := by
    refine List.mem_flatMap.mpr ⟨c, List.mem_flatMap.mpr ⟨s', hs', hc⟩, ?_⟩
    rw [ho, hop]
    simp only [ha]
    exact List.mem_map.mpr ⟨x, hx, rfl⟩
  exact ⟨fun r hr' => rangeOk_sound (hr _ hsite) r hr' ρ' hfc w hw,
    fun n t hn ht => lengthOk_sound (hl _ hsite) n hn ρ' hfc t (ht ▸ hw)⟩

/-! ## Types of arguments (`L.CallType`) -/

mutual
/-- The calls in an expression, with the context they are typed in: a
quantifier's condition sees its element (as `infer` does). -/
def typedCalls (Γ : Ctx) : Expr → List (Ctx × Id × List Expr)
  | .Invoke o args => (Γ, o, (ExprList.toArray args).toList) :: typedCallsList Γ args
  | .Choice c a b => typedCalls Γ c ++ typedCalls Γ a ++ typedCalls Γ b
  | .Unary _ x => typedCalls Γ x
  | .Length x => typedCalls Γ x
  | .Convert x _ _ => typedCalls Γ x
  | .Member x _ => typedCalls Γ x
  | .Presence x _ => typedCalls Γ x
  | .TextTest x _ | .KindTest x _ | .PowerOfTwo x | .LinkedFrom x _ | .Formula x => typedCalls Γ x
  | .Apply _ x others => typedCalls Γ x ++ typedCallsList Γ others
  | .Binary _ l r => typedCalls Γ l ++ typedCalls Γ r
  | .Contains l r => typedCalls Γ l ++ typedCalls Γ r
  | .Reachable l r _ _ _ => typedCalls Γ l ++ typedCalls Γ r
  | .Exists v a b =>
    match Γ.listAttr a with
    | some x => typedCalls (Γ.bind v x) b
    | none => []
  | .ForAll v a b =>
    match Γ.listAttr a with
    | some x => typedCalls (Γ.bind v x) b
    | none => []
  | .Parts _ v o b =>
    typedCalls Γ o ++
      match infer Γ o with
      | some (.ClassTypeRef c) => typedCalls (Γ.bindObj v (Γ.root c)) b
      | _ => []
  | .LinkedEach _ v e b =>
    match Γ.self with
    | some c =>
      match Γ.linkList c e with
      | some k => typedCalls (Γ.bindObj v k) b
      | none => []
    | none => []
  | .LinkedSum v e b =>
    match Γ.self with
    | some c =>
      match Γ.linkList c e with
      | some k => typedCalls (Γ.bindObj v k) b
      | none => []
    | none => []
  | .ElementsOf _ v o a b =>
    typedCalls Γ o ++
      match infer Γ o with
      | some (.ClassTypeRef c) =>
        match Γ.memberList c a with
        | some x => typedCalls (Γ.bind v x) b
        | none => []
      | _ => []
  | .Distinct v o a f s =>
    match Γ.listAttr a with
    | some x => typedCalls (Γ.bind v x) f ++ typedCalls ((Γ.bind v x).bind o x) s
    | none => []
  | .Accumulate v a b =>
    match Γ.listAttr a with
    | some x => typedCalls (Γ.bind v x) b
    | none => []
  | .Repeat v s st u _ =>
    typedCalls Γ s ++ typedCalls (Γ.bindInt v) st ++ typedCalls (Γ.bindInt v) u
  -- Texts made from texts (step 35e).
  | .Concat a b => typedCalls Γ a ++ typedCalls Γ b
  | .Slice t s e => typedCalls Γ t ++ typedCalls Γ s ++ typedCalls Γ e
  | .Lowercase t => typedCalls Γ t
  | .Spell v i t b => typedCalls Γ t ++ typedCalls (Γ.bindSpell v i) b
  | .Consecutive v n a b =>
    match Γ.listAttr a with
    | some x => typedCalls ((Γ.bind v x).bind n x) b
    | none => []
  | .EachWord _ v t b => typedCalls Γ t ++ typedCalls (Γ.bindText v) b
  | .OneOf v o _ => typedCalls Γ v ++ typedCalls Γ o
  | _ => []
def typedCallsList (Γ : Ctx) : ExprList → List (Ctx × Id × List Expr)
  | .nil => []
  | .cons h t => typedCalls Γ h ++ typedCallsList Γ t
end

/-- Every call the gate follows, with its element and context. An
expression whose context cannot be found is refused by `E.Type` itself. -/
def typedSites (m : Model) : List (Id × Ctx × Id × List Expr) :=
  let at_ (el : Id) (Γ : Ctx) (e : Expr) := (typedCalls Γ e).map fun (Γ', o, a) => (el, Γ', o, a)
  (classInvariants m).flatMap (fun p => at_ p.2.id (classCtx m p.1 p.2.params.toList) p.2.expr)
  ++ (classTransitions m).flatMap (fun p =>
      let Γ := transitionCtx m p
      p.2.guard.toList.flatMap (at_ p.2.id Γ)
      ++ p.2.effect.toList.flatMap (fun a => at_ p.2.id Γ a.value)
      ++ p.2.updates.toList.flatMap (fun u => u.value.toList.flatMap (at_ p.2.id Γ))
      ++ p.2.calls.toList.flatMap (fun c => c.args.toList.flatMap (at_ p.2.id Γ)))
  ++ m.operations.toList.flatMap (fun o =>
      o.cases.toList.flatMap fun c =>
        (c.condition.toList ++ c.result.toList).flatMap (at_ o.id (caseCtx m o c)))

/-- `an integer`, `a text`: a type's name with its article. -/
def aType (t : TypeRef) : String :=
  let n := typeName t
  if n.startsWith "a" || n.startsWith "e" || n.startsWith "i" || n.startsWith "o" || n.startsWith "u"
  then s!"an {n}" else s!"a {n}"

def typeOk (m : Model) (s : Id × Ctx × Id × List Expr) : List Diagnostic :=
  match m.operations.toList.find? (·.id == s.2.2.1) with
  | none => []
  | some o =>
    (o.params.toList.zip s.2.2.2).filterMap fun (p, a) =>
      let what := s!"the value passed to {words o.name} for {words p.name}"
      match infer s.2.1 a with
      | none => some (err s.1 ModelRule.LCallType s!"{what} is ill-typed: {why s.2.1 a}"
          "fix the value expression")
      | some σ =>
        if Assignable p.type σ then none
        else some (err s.1 ModelRule.LCallType
          s!"{what} is {aType σ}, but {words p.name} is {aType p.type}"
          s!"pass a value of type {typeName p.type}")

/-- `L.CallType`. -/
def types (m : Model) : List Diagnostic := (typedSites m).flatMap (typeOk m)

/-- Every value passed to a called operation has the type of its parameter. -/
theorem types_sound {m : Model} (h : types m = []) :
    ∀ s ∈ typedSites m, ∀ o, m.operations.toList.find? (·.id == s.2.2.1) = some o →
      ∀ x ∈ o.params.toList.zip s.2.2.2, ∃ σ, HasType s.2.1 x.2 σ ∧ Assignable x.1.type σ := by
  intro s hs o ho x hx
  have h1 := List.flatMap_eq_nil_iff.mp h s hs
  unfold typeOk at h1
  rw [ho] at h1
  have h2 := List.filterMap_eq_nil_iff.mp h1 x hx
  obtain ⟨p, a⟩ := x
  simp only at h2
  split at h2
  next => cases h2
  next σ hσ =>
    split at h2
    next hA => exact ⟨σ, infer_sound _ _ _ hσ, hA⟩
    next => cases h2

/-! ## Termination (`L.Measure`) -/

/-- Whether a type is an object's (step 35e): the measure of an operation
over objects is the object, and each call passes one of its parts. -/
def isObject : TypeRef → Bool
  | .ClassTypeRef _ => true
  | _ => false

/-- The parameter an operation names as its measure, when it is an integer
with a range, or an object. -/
def measureParam (o : Operation) : Option Parameter :=
  o.measure.bind fun n =>
    (o.params.toList.find? (·.name == n)).filter fun p =>
      (p.range.isSome || isObject p.type) && p.capacity.isNone

def measureOk (o : Operation) : Option Diagnostic :=
  match o.measure, measureParam o with
  | some n, none => some (err o.id ModelRule.LMeasure
      s!"{words o.name} decreases the {words n}, which is not one of its integer parameters with a range, nor an object"
      "name an integer parameter with a range (\"integer from 0 to 100\"), or an object whose parts it calls itself on, so the calls end")
  | _, _ => none

mutual
/-- The names of the parts of the object `n` in a body: the elements of
`the parts of the n` (`there is a part of the parts of the e such that …`). -/
def partVars (n : String) : Expr → List String
  | .Parts _ v o b =>
    (match o with
      | .ParamRef p => if p == n then [v] else []
      | _ => []) ++ partVars n o ++ partVars n b
  | .BoolLit _ | .IntLit _ | .DecimalLit _ | .StringLit _ | .EnumLit _ | .AttrRef _
  | .ParamRef _ | .Before _ | .DerivedRef _ | .Extreme _ _ _ | .EndOf _ _ | .AllDistinct _
  | .Count _ | .Sum _ | .Linked _ | .LinkedCount _ => []
  | .Unary _ e | .Length e | .Convert e _ _ | .PowerOfTwo e | .Member e _ | .Presence e _
  | .TextTest e _ | .KindTest e _ | .Lowercase e | .Formula e | .Exists _ _ e | .ForAll _ _ e
  | .Accumulate _ _ e | .Consecutive _ _ _ e | .LinkedFrom e _ | .LinkedEach _ _ _ e
  | .LinkedSum _ _ e => partVars n e
  | .Binary _ l r | .Contains l r | .Concat l r | .Reachable l r _ _ _ | .OneOf l r _
  | .ElementsOf _ _ l _ r | .EachWord _ _ l r | .Spell _ _ l r
  | .Distinct _ _ _ l r => partVars n l ++ partVars n r
  | .Choice c a b | .Slice c a b | .Repeat _ c a b _ => partVars n c ++ partVars n a ++ partVars n b
  | .Invoke _ args => partVarsOfArgs n args
  | .Apply _ x others => partVars n x ++ partVarsOfArgs n others
def partVarsOfArgs (n : String) : ExprList → List String
  | .nil => []
  | .cons h t => partVars n h ++ partVarsOfArgs n t
end

/-- Whether a value is a part of the object `n`: one of its attributes
(`the lhs of the e`), or an element of its parts. Elements of other lists
are never named like parts: the parser refuses a name used twice. -/
def isPart (n : String) (parts : List String) : Expr → Bool
  | .Member (.ParamRef p) _ => p == n
  | .ParamRef v => parts.contains v
  | _ => false

/-- A call an operation's body makes of the operation itself, with the value
passed for its measure. -/
def selfCalls (m : Model) : List (CallSite × Parameter × Expr) :=
  (argSites m).filter fun a =>
    a.1.element == a.1.op &&
      match m.operations.toList.find? (·.id == a.1.op) with
      | some o => o.measure == some a.2.1.name
      | none => false

/-- The parts of the object `n` named in the body of the operation `op`. -/
def opParts (m : Model) (op : Id) (n : String) : List String :=
  match m.operations.toList.find? (·.id == op) with
  | some o => o.cases.toList.flatMap fun c =>
      (c.condition.toList ++ c.result.toList).flatMap (partVars n)
  | none => []

def decreaseOk (m : Model) (a : CallSite × Parameter × Expr) : Option Diagnostic :=
  if isObject a.2.1.type then
    if isPart a.2.1.name (opParts m a.1.op a.2.1.name) a.2.2 then none
    else some (err a.1.element ModelRule.LMeasure
      s!"cannot show that {words (lastSegment a.1.op)} calls itself on a part of the {words a.2.1.name}"
      s!"pass a part of the {words a.2.1.name}: one of its attributes in a case that tests its kind, or a part of the parts of the {words a.2.1.name}")
  else if Post.cmpOk a.1.bounds .Lt a.2.2 (.ParamRef a.2.1.name) then none
  else some (err a.1.element ModelRule.LMeasure
    s!"cannot show that {words (lastSegment a.1.op)} calls itself with a smaller {words a.2.1.name}"
    s!"pass the {words a.2.1.name} minus something positive, in a case whose condition keeps it above its lowest value")

/-- `L.Measure`. -/
def measures (m : Model) : List Diagnostic :=
  report m.operations.toList measureOk ++ report (selfCalls m) (decreaseOk m)

/-- Every call an operation makes of itself over an integer passes a smaller
measure, in every state where the call is evaluated. -/
theorem measure_sound (m : Model) (h : report (selfCalls m) (decreaseOk m) = []) :
    ∀ a ∈ selfCalls m, isObject a.2.1.type = false → ∀ ρ, Fits a.1.bounds ρ → ∀ x y,
      eval ρ a.2.2 = some (.int x) → eval ρ (.ParamRef a.2.1.name) = some (.int y) → x < y := by
  intro a ha hobj ρ hB x y hx hy
  have hd := report_sound h a ha
  unfold decreaseOk at hd
  rw [hobj] at hd
  simp only [Bool.false_eq_true, ↓reduceIte] at hd
  split at hd
  next hok =>
    have := Post.cmpOk_sound hB hok (x := x) (y := y) (by simp only [Post.numOf, hx]; rfl)
      (by simp only [Post.numOf, hy]; rfl) (b := decide (x < y))
      (by simp only [decOp, Rat.intCast_lt_intCast])
    exact of_decide_eq_true this
  next => cases hd

/-- Every call an operation makes of itself over an object passes one of
the object's parts: the calls end, as an object holds finitely many. -/
theorem part_sound (m : Model) (h : report (selfCalls m) (decreaseOk m) = []) :
    ∀ a ∈ selfCalls m, isObject a.2.1.type = true →
      isPart a.2.1.name (opParts m a.1.op a.2.1.name) a.2.2 = true := by
  intro a ha hobj
  have hd := report_sound h a ha
  unfold decreaseOk at hd
  rw [hobj] at hd
  simp only [↓reduceIte] at hd
  split at hd
  next hp => exact hp
  next => cases hd

/-! ## Expansion -/

/-- The cases of an operation that always gives a result, as one value:
`(A if C, B if D, otherwise E)`; none when a case lacks its parts. -/
def body (o : Operation) : Option Expr :=
  match o.cases.toList.reverse with
  | [] => none
  | last :: earlier =>
    earlier.foldl (fun acc c => do
      let e ← acc
      let g ← c.condition
      let r ← c.result
      pure (.Choice g r e)) last.result

/-- `{"ParamRef": {"name": P}}` replaced by the argument of P. A body sees
only its parameters (`L.Body`), so no other name can be caught. -/
def substitute (args : List (String × Json)) (j : Json) : Json :=
  j.substitute fun
    | .obj #[("ParamRef", .obj #[("name", .str p)])] => args.lookup p
    | _ => none

/-- Every call replaced by the operation's body (arguments expanded first). -/
def replace (bodies : List (String × List String × Json)) (j : Json) : Json :=
  j.rewrite fun kvs =>
    let direct : Option Json := match kvs with
      | #[("Invoke", .obj inner)] =>
        match inner.toList.lookup "operation", inner.toList.lookup "args" with
        | some (.str o), some (.arr xs) =>
          (bodies.find? (·.1 == o)).map fun (_, ps, b) => substitute (ps.zip xs.toList) b
        | _, _ => none
      | _ => none
    direct.getD (.obj kvs)

/-- The model's JSON with every call expanded: each body expanded by the
operations before it, then the whole model. Assumes `shape` holds. -/
def expand (m : Model) (json : Json) : Json :=
  let bodies := m.operations.toList.foldl (fun acc o =>
    if callable o && o.measure.isNone then
      match body o with
      | some b => acc ++ [(o.id, o.params.toList.map (·.name), replace acc (toJson b))]
      | none => acc
    else acc) []
  replace bodies json

end Qed.Calls
