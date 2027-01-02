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

/**
 * A number known within limits: `new Within(1.2, { limit: 0.01 })`, give or take
 * 0.01 in the unit of the model, or `{ percent: 0.5 }`, a part of the value. The
 * limits are ends that the value is never beyond, and not a standard deviation.
 */
export class Within {
  readonly value: FactNumber;
  readonly by:
    { readonly limit: FactNumber } | { readonly percent: FactNumber };
  /** Said where a rule is undecided because of the limits. */
  readonly source: string;

  constructor(value: FactNumber, by: Within["by"], source = "") {
    this.value = value;
    this.by = by;
    this.source = source;
  }
}

/** A number of a fact: a text or a `Decimal` loses no digit. */
export type FactNumber = number | bigint | string | { toJSON(): string };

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
  | Within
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
  if (value instanceof Within) {
    const { by, source } = value;
    return "limit" in by
      ? keys({ value: value.value, within: by.limit, source })
      : keys({ value: value.value, percent: by.percent, source });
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
