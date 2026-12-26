/-
The proofs the catalogue of rules claims are there (`scripts/check-gate.sh`).

`model/self/diagnostics.tuml` says of each rule how it is proved, in a line
`Proof: exact.` of its description. This file reads the catalogue as Lean has
it (`QedSelf.Diagnostics`), and for each rule of each gate:
- the theorem `Qed.Proofs.<Gate>.<Rule>` exists, is about that rule, and has
  the form the word promises (`Exact`, `Sound`, `Complete`, `Finding`; a rule
  proved `by definition` has a `Sound` theorem whose property is the check's
  own calculation);
- its property rests on no opaque function (a `partial` one, or an equality
  Lean derives for a nested type): a property over it would say nothing. The
  checker may use one: its theorem then holds whatever the function computes.
Then every theorem of the gate's libraries rests on Lean's three standard
axioms alone: no `sorry`, no `native_decide`.

Prints each problem and the totals, and fails on any problem. The names of
the theorems go to the file `PROVED`, for the checkers of
`scripts/check-proofs.sh`.
-/
import Lean
import Qed
open Lean

/-- The lists of the catalogue the Lean gates report, with the namespace of
their proofs: each value's name and description. -/
def lists : List (Name × Name × List (String × String)) := [
  (`Model, `ModelRule, Qed.Diagnostics.ModelRule.all.map fun r => (r.name, r.description)),
  (`Platform, `PlatformRule, Qed.Diagnostics.PlatformRule.all.map fun r => (r.name, r.description)),
  (`Target, `TargetRule, Qed.Diagnostics.TargetRule.all.map fun r => (r.name, r.description)),
  (`View, `ViewRule, Qed.Diagnostics.ViewRule.all.map fun r => (r.name, r.description)),
  (`Trace, `TraceRule, Qed.Diagnostics.TraceRule.all.map fun r => (r.name, r.description)),
  (`Procedure, `ProcedureRule, Qed.Diagnostics.ProcedureRule.all.map fun r => (r.name, r.description)),
  (`Language, `LanguageRule, Qed.Diagnostics.LanguageRule.all.map fun r => (r.name, r.description)),
  (`Assembly, `AssemblyRule, Qed.Diagnostics.AssemblyRule.all.map fun r => (r.name, r.description)),
  (`Grammar, `GrammarRule, Qed.Diagnostics.GrammarRule.all.map fun r => (r.name, r.description))]

/-- The word after `Proof: ` in a description. -/
def claimed (description : String) : Option String :=
  (description.splitOn "\n").findSome? fun l =>
    if l.startsWith "Proof: " then
      some (((l.drop "Proof: ".length).toString.takeWhile fun c => c != '.' && c != ',').toString)
    else none

/-- The form of the theorem each word promises. -/
def form : String → Option Name
  | "exact" => some ``Qed.Proofs.Exact
  | "sound" => some ``Qed.Proofs.Sound
  | "by definition" => some ``Qed.Proofs.Sound
  | "no false alarm" => some ``Qed.Proofs.Complete
  | "true finding" => some ``Qed.Proofs.Finding
  | _ => none

/-- Every constant a statement means: through definitions, not through the
proofs of theorems. -/
partial def meant (env : Environment) (todo : List Name) (seen : NameSet) : NameSet :=
  match todo with
  | [] => seen
  | n :: rest =>
    if seen.contains n then meant env rest seen else
    let seen := seen.insert n
    match env.find? n with
    | some (.defnInfo d) => meant env (d.value.getUsedConstants.toList ++ d.type.getUsedConstants.toList ++ rest) seen
    | some (.opaqueInfo o) => meant env (o.type.getUsedConstants.toList ++ rest) seen
    | some c => meant env (c.type.getUsedConstants.toList ++ rest) seen
    | none => meant env rest seen

/-- An opaque constant of qed's own: a `partial` function, or an equality
derived for a nested type. -/
def hidden (env : Environment) (n : Name) : Bool :=
  match env.find? n with
  | some (.opaqueInfo _) => (`Qed).isPrefixOf n || (`QedJson).isPrefixOf n || (`QedRules).isPrefixOf n
  | _ => false

/-- What a theorem concludes, without its hypotheses. -/
def conclusion : Expr → Expr
  | .forallE _ _ b _ => conclusion b
  | .mdata _ e => conclusion e
  | e => e

def checked : MetaM UInt32 := do
  let env ← getEnv
  let mut bad := 0
  let mut counts : List (String × Nat) := []
  for (gate, enumeration, rules) in lists do
    for (rule, description) in rules do
      let fail (why : String) : MetaM Unit := do IO.println s!"FAIL: {gate}.{rule}: {why}"
      let some word := claimed description
        | fail "the catalogue does not say how it is proved (Proof: …)"; bad := bad + 1; continue
      let some head := form word
        | fail s!"\"{word}\" is no way of proof"; bad := bad + 1; continue
      let name := `Qed.Proofs ++ gate ++ .mkSimple rule
      let some (.thmInfo t) := env.find? name
        | fail s!"no theorem {name}"; bad := bad + 1; continue
      if t.type.getAppFn.constName? != some head then
        fail s!"claimed \"{word}\", but {name} is a {t.type.getAppFn}"; bad := bad + 1
      let about := `Qed.Diagnostics ++ enumeration ++ .mkSimple rule
      unless t.type.getUsedConstants.contains about do
        fail s!"{name} is not about {about}"; bad := bad + 1
      let opaques := (meant env (t.type.getAppArgs.back?.getD t.type).getUsedConstants.toList {}).toList.filter (hidden env)
      unless opaques.isEmpty do
        fail s!"{name} says nothing of what is opaque: {opaques}"; bad := bad + 1
      counts := match counts.lookup word with
        | some k => (word, k + 1) :: counts.filter (·.1 != word)
        | none => (word, 1) :: counts
  -- No theorem of the proofs is of a rule the catalogue does not have.
  let known := lists.flatMap fun (g, _, rs) => rs.map fun (r, _) => `Qed.Proofs ++ g ++ .mkSimple r
  let heads := [``Qed.Proofs.Exact, ``Qed.Proofs.Sound, ``Qed.Proofs.Finding]
  -- Axioms, of every theorem of the gate's libraries.
  let mut theorems := #[]
  for (n, c) in env.constants.map₁.toList do
    if let .thmInfo t := c then
      if let some i := env.getModuleIdxFor? n then
        let root := env.header.moduleNames[i.toNat]!.getRoot
        if [`Qed, `QedRules, `QedJson, `QedSelf].contains root then theorems := theorems.push n
        if (`Qed.Proofs).isPrefixOf n && n.getNumParts == 4 && heads.contains (t.type.getAppFn.constName?.getD .anonymous)
            && !known.contains n && (n.components.getLast!.toString.toList.headD 'a').isUpper then
          IO.println s!"FAIL: {n} is a proof of no rule of the catalogue"; bad := bad + 1
  let mut axioms : NameSet := {}
  for n in theorems do
    for a in ← collectAxioms n do axioms := axioms.insert a
  let extra := axioms.toList.filter fun a => ![``propext, ``Classical.choice, ``Quot.sound].contains a
  unless extra.isEmpty do
    IO.println s!"FAIL: the theorems rest on {extra}"; bad := bad + 1
  -- The theorems about the whole, by name, and what they mean.
  let whole := [``Qed.gate_sound, ``Qed.Proofs.gate_accepted, ``Qed.Proofs.run_sound,
      ``Qed.Safety.accepted_safe, ``Qed.Safety.step_valid, ``Qed.Agreement.evalE_eval,
      ``Qed.Agreement.instance_eval, ``Qed.Ranges.typed_sound, ``Qed.Ranges.runs_covered,
      ``Qed.Refinement.refines, ``Qed.Refinement.ofView_refines, ``Qed.TargetGate.choose_sound,
      ``Qed.TargetGate.choose_total, ``Qed.LanguageGate.opener_capitalised]
  for n in whole do
    let some (.thmInfo t) := env.find? n
      | IO.println s!"FAIL: no theorem {n}"; bad := bad + 1; continue
    let opaques := (meant env (conclusion t.type).getUsedConstants.toList {}).toList.filter (hidden env)
    IO.println s!"{n}{if opaques.isEmpty then "" else s!" (opaque: {opaques})"}"
  if let some file ← IO.getEnv "PROVED" then
    IO.FS.writeFile file ("\n".intercalate ((whole ++ known).map toString) ++ "\n")
  let total := counts.foldl (fun n c => n + c.2) 0
  IO.println s!"rules proved: {total} ({", ".intercalate ((counts.mergeSort fun a b => a.2 ≥ b.2).map fun (w, k) => s!"{k} {w}")}); {theorems.size} theorems on {axioms.toList}"
  return if bad = 0 then 0 else 1

#eval show MetaM Unit from do
  if (← checked) != 0 then throwError "the proofs are not those the catalogue claims"
