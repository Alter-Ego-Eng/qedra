import Qed
open QedJson Qed.IR

/-- The first part of the JSON `a` that its decoded value, encoded
again as `b`, does not have: a field this gate does not know. -/
partial def unknown (path : String) (a b : Json) : Option String :=
  match a, b with
  | .obj fs, .obj gs => fs.toList.findSome? fun (k, v) =>
      let here := if path.isEmpty then k else path ++ "." ++ k
      match gs.toList.find? (·.1 == k) with
      | some (_, w) => unknown here v w
      | none => some here
  | .arr xs, .arr ys =>
    if xs.size != ys.size then some path
    else (xs.toList.zip ys.toList).findSome? fun (x, y) => unknown (path ++ "[]") x y
  | .obj _, _ | .arr _, _ => some path
  | _, _ => none

/-- Decode canonical JSON, all of it: a part this gate does not know is
refused, never passed over. A gate older than the `qed` that wrote the file
would otherwise accept what it did not check. -/
def decode {α} [FromJson α] [ToJson α] (text : String) : Except String α := do
  let json ← Json.parse text
  let value : α ← fromJson? json
  match unknown "" json (toJson value) with
  | some part => .error s!"it has a part this gate does not know, {part}: qed-check is older than the qed that wrote it; build both from the same version"
  | none => .ok value

/-- Decode a model from canonical IR JSON. -/
def decodeModel (text : String) : Except String Model :=
  decode text

/-- Decode a platform-specific model from canonical PSM JSON. -/
def decodePlatform (text : String) : Except String Qed.Psm.Platform :=
  decode text

/-- Decode a target model from canonical target JSON. -/
def decodeTarget (text : String) : Except String Qed.Target.Target :=
  decode text

/-- Decode a bounded view from canonical JSON (`qed view`). -/
def decodeView (text : String) : Except String Qed.Bounded.View :=
  decode text

/-- Decode procedures from canonical JSON (`qed view --procedures`). -/
def decodeProcedures (text : String) : Except String Qed.Procedure.Procedures :=
  decode text

/-- Decode a trace from canonical JSON (`qed trace MODEL --dir DIR`). -/
def decodeTrace (text : String) : Except String Qed.Trace.Trace :=
  decode text

/-- Decode the words of the language from canonical JSON (`qed language`). -/
def decodeLanguage (text : String) : Except String Qed.Language.Language :=
  decode text

/-- Decode a grammar in plain BNF (`qed grammar KIND --format bnf`). -/
def decodeGrammar (text : String) : Except String Qed.Grammars.BnfGrammar :=
  decode text

/-- Decode the models of an assembly: a JSON array of IR models. -/
def decodeAssembly (text : String) : Except String (Array Model) :=
  decode text

/-- Print the diagnostics as JSON; exit 1 if any is an error. -/
def emit (diagnostics : List Diagnostic) : IO UInt32 := do
  IO.println (toJson diagnostics.toArray).compress
  return if diagnostics.any (·.severity == .Error) then 1 else 0

/-- The version of the gate, which is qed's (`Cargo.toml`): results of the
library say which gate answered (step 60). -/
def version : String := "0.1.0"

def usage : String :=
  "usage: qed-check IR.json | qed-check --roundtrip IR.json | qed-check --expand IR.json\n" ++
  "       qed-check --platform PSM.json | qed-check --platform-roundtrip PSM.json\n" ++
  "       qed-check --target TARGET.json | qed-check --target-roundtrip TARGET.json\n" ++
  "       qed-check --view-roundtrip VIEW.json\n" ++
  "       qed-check --view VIEW.json IR.json\n" ++
  "       qed-check --trace TRACE.json IR.json\n" ++
  "       qed-check --procedures VIEW.json IR.json PROCEDURES.json\n" ++
  "       qed-check --language LANGUAGE.json | qed-check --language-roundtrip LANGUAGE.json\n" ++
  "       qed-check --assembly MODELS.json\n" ++
  "       qed-check --evaluate IR.json\n" ++
  "       qed-check --interpret CALLS.json\n" ++
  "       qed-check --version\n" ++
  "       qed-check --known … : as above; `qed` asks this of the gate, and a gate that\n" ++
  "       passes over parts it does not know (before 2026-12-25) refuses the option"

def run (args : List String) : IO UInt32 := do
  match args with
  | ["--version"] =>
    IO.println s!"qed-check {version}"
    return 0
  | ["--expand", path] =>
    -- Derived values and calls expanded, compactly; CI compares this with
    -- `qed ir expand`, so the gate proves the model the generators read.
    let text ← IO.FS.readFile path
    match decodeModel text with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode IR from {path}: {err}"
      return 2
    | .ok raw =>
      match (Json.parse text |>.map (Qed.Derived.expand raw)).bind fromJson? with
      | .error err =>
        IO.eprintln s!"qed-check: cannot expand {path}: {err}"
        return 2
      | .ok (called : Qed.IR.Model) =>
        IO.println (Qed.Convert.expand (Qed.Calls.expand called (toJson called))).compress
        return 0
  | ["--roundtrip", path] =>
    -- Decode and re-encode compactly; CI compares this with `qed ir compact`.
    match decodeModel (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode IR from {path}: {err}"
      return 2
    | .ok model =>
      IO.println (toJson model).compress
      return 0
  | ["--platform-roundtrip", path] =>
    match decodePlatform (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a platform model from {path}: {err}"
      return 2
    | .ok p =>
      IO.println (toJson p).compress
      return 0
  | ["--platform", path] =>
    match decodePlatform (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a platform model from {path}: {err}"
      return 2
    | .ok p =>
      -- `Qed.PlatformGate.platform_gate_sound`: no diagnostics means `Spec p`.
      emit (Qed.PlatformGate.gate p)
  | ["--target-roundtrip", path] =>
    match decodeTarget (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a target model from {path}: {err}"
      return 2
    | .ok t =>
      IO.println (toJson t).compress
      return 0
  | ["--view-roundtrip", path] =>
    match decodeView (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a bounded view from {path}: {err}"
      return 2
    | .ok v =>
      IO.println (toJson v).compress
      return 0
  | ["--trace", trace, model] =>
    match decodeTrace (← IO.FS.readFile trace), decodeModel (← IO.FS.readFile model) with
    | .ok t, .ok m =>
      -- `Qed.TraceGate.trace_gate_sound`: no diagnostics means `Spec t m`.
      emit (Qed.TraceGate.gate t m)
    | .error err, _ | _, .error err =>
      IO.eprintln s!"qed-check: cannot decode the trace or its model: {err}"
      return 2
  | ["--view", view, model] =>
    match decodeView (← IO.FS.readFile view), decodeModel (← IO.FS.readFile model) with
    | .ok v, .ok m =>
      -- `Qed.ViewGate.sound`: no diagnostics means the view is the model's.
      emit (Qed.ViewGate.check v m)
    | .error err, _ | _, .error err =>
      IO.eprintln s!"qed-check: cannot decode the bounded view or its model: {err}"
      return 2
  | ["--procedures", view, model, procedures] =>
    match decodeView (← IO.FS.readFile view), decodeModel (← IO.FS.readFile model),
        decodeProcedures (← IO.FS.readFile procedures) with
    | .ok v, .ok m, .ok p =>
      -- Calls of operations are expanded first, as for the gate: the view
      -- and its procedures are made from the expanded model.
      match fromJson? (Qed.Calls.expand m (toJson m)) with
      | .error err =>
        IO.eprintln s!"qed-check: cannot expand the calls of the model: {err}"
        return 2
      | .ok (expanded : Qed.IR.Model) =>
        -- `Qed.Procedures.sound`: no diagnostics means the procedures are
        -- exactly those the model gives.
        emit (Qed.Procedures.check v expanded p)
    | .error err, _, _ | _, .error err, _ | _, _, .error err =>
      IO.eprintln s!"qed-check: cannot decode the procedures, their view or their model: {err}"
      return 2
  | ["--target", path] =>
    match decodeTarget (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a target model from {path}: {err}"
      return 2
    | .ok t =>
      -- `Qed.TargetGate.target_gate_sound`: no diagnostics means `Spec t`.
      emit (Qed.TargetGate.gate t)
  | ["--language-roundtrip", path] =>
    match decodeLanguage (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a language from {path}: {err}"
      return 2
    | .ok l =>
      IO.println (toJson l).compress
      return 0
  | ["--language", path] =>
    match decodeLanguage (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a language from {path}: {err}"
      return 2
    | .ok l =>
      -- `Qed.LanguageGate.language_gate_sound`: no diagnostics means `Spec l`.
      emit (Qed.LanguageGate.gate l)
  | ["--grammar", path] =>
    match decodeGrammar (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode a grammar from {path}: {err}"
      return 2
    | .ok g =>
      -- `Qed.GrammarGate.grammar_gate_sound`: no diagnostics means `Spec g`.
      emit (Qed.GrammarGate.gate g)
  | ["--assembly", path] =>
    match decodeAssembly (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode an assembly from {path}: {err}"
      return 2
    | .ok ms =>
      -- `Qed.AssemblyGate.assembly_gate_sound`: no error means `Spec ms`;
      -- an `A.Cycle` warning is a true cycle (`cycle_sound`).
      emit (Qed.AssemblyGate.check ms.toList ++ Qed.AssemblyGate.advice ms.toList)
  | ["--evaluate", path] =>
    -- The preferences on the instances (step 49): holds, fails, not
    -- applicable or unevaluated, with derived values expanded where used.
    match decodeModel (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode IR from {path}: {err}"
      return 2
    | .ok raw =>
      let expanded := Json.parse (← IO.FS.readFile path) |>.map (Qed.Derived.expand raw)
      let model := match expanded.bind fromJson? with
        | .ok m => m
        | .error _ => raw
      IO.println (toJson (Qed.PreferenceGate.evaluate model).toArray).compress
      return 0
  | ["--interpret", path] =>
    -- The interpreters' ports back to back (step 56e): calls of the
    -- simulator and the procedure interpreter, `{"model", "procedures",
    -- "firings"}`, run as `Qed.Refinement.fire` and `perform` state them,
    -- on the model with derived values and calls expanded, as the gate
    -- reads it.
    match Json.parse (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot read the calls in {path}: {err}"
      return 2
    | .ok j =>
      let mj := j.field "model"
      let model : Except String Model := do
        let raw : Model ← fromJson? mj
        let called : Model ← fromJson? (Qed.Derived.expand raw mj)
        fromJson? (Qed.Calls.expand called (toJson called))
      let procs : Except String (Array Qed.Procedure.Procedure) := j.getWith fromJson? "procedures"
      let calls : Except String (Array Qed.Interpreters.Firing) := j.getWith fromJson? "firings"
      match model, procs, calls with
      | .ok m, .ok ps, .ok fs =>
        IO.println (Qed.Interpret.interpret m ps fs).compress
        return 0
      | .error err, _, _ | _, .error err, _ | _, _, .error err =>
        IO.eprintln s!"qed-check: cannot decode the calls in {path}: {err}"
        return 2
  | [path] =>
    match decodeModel (← IO.FS.readFile path) with
    | .error err =>
      IO.eprintln s!"qed-check: cannot decode IR from {path}: {err}"
      return 2
    | .ok raw =>
      -- Derived values: checked for order, then expanded where used, so
      -- every rule below reads them through their uses.
      let order := Qed.Derived.order raw ++ Qed.Derived.untimed raw
      if !order.isEmpty then return (← emit order)
      let expanded := Json.parse (← IO.FS.readFile path) |>.map (Qed.Derived.expand raw)
      let called ← match expanded.bind fromJson? with
        | .ok m => pure m
        | .error err =>
          IO.eprintln s!"qed-check: cannot expand the derived values of {path}: {err}"
          return 2
      -- Calls of library operations in values: checked for order (`L.Call`),
      -- their arguments proved within the parameters (`L.CallPre`,
      -- `Qed.Calls.pre_sound`), then expanded like derived values.
      let shape := Qed.Calls.shape called ++ Qed.Calls.followed called
      if !shape.isEmpty then return (← emit shape)
      let pre := Qed.Calls.types called ++ Qed.Calls.measures called ++ Qed.Calls.pre called
      let model ← match fromJson? (Qed.Calls.expand called (toJson called)) with
        | .ok m => pure m
        | .error err =>
          IO.eprintln s!"qed-check: cannot expand the calls of {path}: {err}"
          return 2
      -- `Qed.gate_sound`: no error means the model meets `Qed.Spec`;
      -- `Qed.Exclusive.advice_sound`: no warning means rival transitions
      -- never both can happen. `Qed.Coherence`: each of its warnings is a
      -- true finding (`ruleNever_sound`, `transitionNever_sound`,
      -- `stuck_sound`, `progress_sound`).
      emit (pre ++ Qed.gate model ++ Qed.Derived.types model ++ Qed.Exclusive.advice model ++ Qed.Coherence.advice model
        ++ Qed.Requirements.advice model)
  | _ =>
    IO.eprintln usage
    return 2

def main (args : List String) : IO UInt32 :=
  match args with
  | "--known" :: rest => run rest
  | _ => run args
