/**
 * qed as a library: models as named texts, checked, changed and generated
 * from.
 *
 *     const workspace = new Workspace({ "box.tuml": "Model Box, version 1.\n" });
 *     (await workspace.parse("box.tuml")).reads; // true
 *
 * What is wrong with a text is a problem of the result. An error (`QedError`)
 * is a misuse, a time limit, a gate that cannot run, or a fault of qed. The
 * IR has its types in `@qedra/core/qed-types`.
 */

import type { Document } from "./generated/library-types/index.ts";
import { Model, decode } from "./generated/qed-types/index.ts";
import { MisuseError } from "./generated/errors.ts";

export * from "./generated/errors.ts";
export { Workspace } from "./generated/library.ts";
export {
  type Applied,
  Cause,
  type Checked,
  type Conflict,
  type Correction,
  Detail,
  type Document,
  type Edit,
  type Evaluated,
  type Evaluation,
  type Finding,
  type Fix,
  type Formatted,
  type Generated,
  type Judgement,
  type Location,
  type Lowered,
  type Merged,
  Metamodel,
  type Misfit,
  Outcome,
  type Parsed,
  type Problem,
  type Reason,
  Relation,
  type Reviewed,
  Severity,
  type TextFile,
  Verdict,
  type Way,
} from "./generated/library-types/index.ts";
export { type Fact, type FactValue, type Facts, Unknown } from "./facts.ts";
export type { Options, Settings, Texts } from "./runtime.ts";

/** The model a document holds, typed (`@qedra/core/qed-types`). */
export function load(document: Document): Model {
  if (document.metamodel === "Qed") return decode(Model, document.json);
  throw new MisuseError(`a document of ${document.metamodel} is no model`);
}
