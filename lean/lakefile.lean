import Lake
open Lake DSL

package qed where
  -- Proofs are part of the build: any `sorry` fails CI.
  leanOptions := #[⟨`warningAsError, true⟩]

/-- JSON for canonical IR with Lean's core library only (fast start, small binary). -/
lean_lib QedJson where
  roots := #[`QedJson]

/-- Closures for the rules of qed's metamodels (`Reaches`, decided by a search
proved sound and complete), with Lean's core library only. -/
lean_lib QedRules where
  roots := #[`QedRules]

/-- IR, PSM and target structures generated from model/self/*.tuml (do not edit). -/
lean_lib QedGenerated where
  srcDir := "../generated/self/lean"
  roots := #[`QedSelf.IR, `QedSelf.Expressions, `QedSelf.Types, `QedSelf.Machines, `QedSelf.Instances, `QedSelf.Psm, `QedSelf.Target, `QedSelf.Bounded, `QedSelf.Language, `QedSelf.Procedure, `QedSelf.Transformation, `QedSelf.Trace, `QedSelf.Binding, `QedSelf.Diagnostics, `QedSelf.Profile, `QedSelf.Ownership, `QedSelf.Naming, `QedSelf.Process, `QedSelf.Structure, `QedSelf.Alf, `QedSelf.Grammars, `QedSelf.Sql, `QedSelf.Wit, `QedSelf.C, `QedSelf.SystemVerilog, `QedSelf.Rust, `QedSelf.DataTypes, `QedSelf.Python, `QedSelf.TypeScript, `QedSelf.Contracts, `QedSelf.ToolServer, `QedSelf.Application, `QedSelf.DocumentStore, `QedSelf.Firestore, `QedSelf.Sentences, `QedSelf.Patches, `QedSelf.Questions, `QedSelf.Answers, `QedSelf.Interpreters, `QedSelf.Commands, `QedSelf.Library, `QedSelf.Interface]

/-- Specs, checkers and soundness proofs of the verification gate. -/
@[default_target]
lean_lib Qed where
  roots := #[`Qed]

/-- `qed-check IR.json`: prints diagnostics JSON, exits 1 if any error. -/
@[default_target]
lean_exe «qed-check» where
  root := `Main
