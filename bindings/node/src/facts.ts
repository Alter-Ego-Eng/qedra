/** Facts, written for the library from what a program holds. */

import { MisuseError } from "./generated/errors.ts";

/** A value that is not known, and why: `new Unknown("not drawn")`. */
export class Unknown {
  readonly reason: string;
  /** Of a list, the items it is known to have. */
  readonly known: readonly FactValue[];

  constructor(reason: string, known: readonly FactValue[] = []) {
    this.reason = reason;
    this.known = known;
  }
}

/** An object: its class, its name, and its values by the names of the model. */
export interface Fact {
  readonly class: string;
  readonly name?: string;
  readonly values: { readonly [name: string]: FactValue | undefined };
}

/**
 * A value of a fact. A `Decimal`, a `Moment`, a `Day` and personal data of the
 * types `qed gen types` makes are values too. What is `undefined` is not given.
 */
export type FactValue =
  | null
  | boolean
  | number
  | bigint
  | string
  | Date
  | Unknown
  | Fact
  | { toJSON(): string }
  | readonly FactValue[];

/** Objects, for `evaluate`. */
export type Facts = readonly Fact[];

/** The facts as the library reads them. Personal data is in them. */
export function facts(given: Facts): string {
  if (!Array.isArray(given)) {
    throw new MisuseError("facts are a list of objects");
  }
  return written(given);
}

function written(value: unknown): string {
  switch (typeof value) {
    case "string":
    case "boolean":
      return JSON.stringify(value);
    case "bigint":
      return value.toString();
    case "number":
      if (Number.isFinite(value)) return String(value);
      throw new MisuseError(`a fact cannot hold ${value}`);
    case "object":
      return value === null ? "null" : object(value);
    default:
      throw new MisuseError(`a fact cannot hold a ${typeof value}`);
  }
}

function object(value: object): string {
  if (Array.isArray(value)) return `[${value.map(written).join(",")}]`;
  if (value instanceof Unknown) {
    return keys({ unknown: value.reason, known: value.known });
  }
  // Personal data: the library is told, and does not repeat it.
  if ("reveal" in value && typeof value.reveal === "function") {
    return written(value.reveal());
  }
  if ("toJSON" in value && typeof value.toJSON === "function") {
    return written(value.toJSON());
  }
  return keys(value);
}

function keys(value: object): string {
  const pairs = Object.entries(value)
    .filter(([, held]) => held !== undefined)
    .map(([name, held]) => `${JSON.stringify(name)}:${written(held)}`);
  return `{${pairs.join(",")}}`;
}
