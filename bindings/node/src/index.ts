/**
 * qed as a library: models as named texts, checked, changed and generated
 * from.
 *
 *     const workspace = new Workspace({ "box.tuml": "Model Box, version 1.\n" });
 *     (await workspace.parse("box.tuml")).reads; // true
 *
 * What is wrong with a text is a problem of the result. An error (`QedError`)
 * is a misuse, a time limit, a gate that cannot run, or a fault of qed. The
 * IR has its types in `qedra/qed-types`.
 */

import type { Document } from "./generated/library-types/index.ts";
import { Model, decode } from "./generated/qed-types/index.ts";
import { MisuseError } from "./generated/errors.ts";

export * from "./generated/errors.ts";
export { Workspace } from "./generated/library.ts";
export {
  Alteration,
  type Answered,
  type Applied,
  type AppliedAll,
  type Asked,
  type Awaiting,
  Cause,
  type Change,
  type Checked,
  type Compared,
  type Conflict,
  type Correction,
  Detail,
  type Difference,
  type Document,
  type Edit,
  type Element,
  ElementKind,
  type Evaluated,
  type Evaluation,
  type Finding,
  type Fix,
  type Formatted,
  type Generated,
  type Hazard,
  type Held,
  type Inquired,
  type Inquiry,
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
  type Rebased,
  Relation,
  type Reviewed,
  type Rewording,
  Severity,
  Stake,
  type Stated,
  Strictness,
  type TextFile,
  Verdict,
  type Way,
} from "./generated/library-types/index.ts";
export {
  type Fact,
  type FactNumber,
  type FactValue,
  type Facts,
  Unknown,
  Within,
} from "./facts.ts";
export type { Options, Settings, Texts } from "./runtime.ts";

/** The model a document holds, typed (`qedra/qed-types`). */
export function load(document: Document): Model {
  if (document.metamodel === "Qed") return decode(Model, document.json);
  throw new MisuseError(`a document of ${document.metamodel} is no model`);
}
