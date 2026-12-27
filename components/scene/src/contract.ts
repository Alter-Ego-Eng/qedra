/**
 * The contract of the view (`contract/scene.tuml`) in plain numbers and texts.
 * Its generated types keep decimals exact and tell an identifier from a text;
 * the view computes with numbers. What comes in and goes out is checked by the
 * generated reader, so both forms say the same.
 */

import {
  type Decimal,
  SceneCommand,
  SceneEvent,
  SceneInputs,
  fromData,
} from "./generated/index.ts";
import type { Branded } from "./generated/values.ts";
import {
  type Description,
  type Schema,
  described,
} from "./generated/values.ts";

/** A type of the contract with numbers for decimals and texts for names. */
export type Plain<T> = T extends Decimal
  ? number
  : T extends Branded<string, string>
    ? string
    : T extends readonly (infer Item)[]
      ? readonly Plain<Item>[]
      : T extends object
        ? {
            readonly [K in keyof T as K extends string ? K : never]: Plain<
              T[K]
            >;
          }
        : T;

export type Inputs = Plain<SceneInputs>;
export type Event = Plain<SceneEvent>;
export type Command = Plain<SceneCommand>;
export type Kind<K extends Event["kind"]> = Extract<Event, { kind: K }>;

/** The digits of a number without an exponent, exact enough to read it back. */
export function digitsOf(value: number): string {
  const text = String(value);
  if (!text.includes("e")) return text;
  if (Math.abs(value) >= 1) return BigInt(value).toString();
  const [digits = "", power = ""] = text.split("e-");
  const places = "0".repeat(Number(power) - 1);
  const sign = value < 0 ? "-" : "";
  return `${sign}0.${places}${digits.replace(/[-.]/g, "")}`;
}

const isNumberLike = (value: object): value is { toNumber(): number } =>
  "toNumber" in value && typeof value.toNumber === "function";

/** Generated objects, of this package or of an application, as plain ones. */
export function plainOf(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(plainOf);
  if (typeof value !== "object" || value === null) return value;
  if (isNumberLike(value)) return value.toNumber();
  return Object.fromEntries(
    Object.entries(value).map(([key, held]) => [key, plainOf(held)]),
  );
}

type Held = { readonly [name: string]: unknown };

/** Plain values as the data that `fromData` reads. What is absent stays so. */
function dataOf(of: Description, value: unknown): unknown {
  if (value === null || value === undefined) return null;
  switch (of.is) {
    case "decimal":
      return typeof value === "number" && Number.isFinite(value)
        ? digitsOf(value)
        : value;
    case "keyed":
    case "initially":
    case "limited":
    case "personal":
    case "optional":
      return dataOf(of.of, value);
    case "list":
      return Array.isArray(value) ? value.map((v) => dataOf(of.of, v)) : value;
    case "union": {
      const kind = of.kinds().find((k) => k.name === (value as Held)["kind"]);
      return kind ? dataOf(kind, value) : value;
    }
    case "record": {
      if (typeof value !== "object") return value;
      const known = new Map(of.fields().map((f) => [f.name, f]));
      return Object.fromEntries(
        Object.entries(value)
          .filter(([, held]) => held !== undefined)
          .map(([name, held]) => {
            const field = known.get(name);
            return field ? [field.key, dataOf(field.of, held)] : [name, held];
          }),
      );
    }
    default:
      return value;
  }
}

/** Plain values that the contract allows, with those left out; or an error. */
function read<T>(type: Schema<T>, value: unknown): Plain<T> {
  const data = dataOf(type[described], value);
  return plainOf(fromData(type, data)) as Plain<T>;
}

/** The inputs of a view that is given none. */
export const NO_INPUTS: Inputs = Object.freeze(read(SceneInputs, {}));

/**
 * The inputs after `given`, where what is the same object as in `last` is not
 * read again: lists of many thousands of elements seldom change.
 */
export function inputsOf(
  given: Partial<Inputs>,
  last: { readonly given: Partial<Inputs>; readonly inputs: Inputs },
): Inputs {
  const changed = Object.entries(given).filter(
    ([name, value]) => value !== last.given[name as keyof Inputs],
  );
  const kept = Object.keys(given).filter((name) => name in last.inputs);
  const all: Held = read(SceneInputs, Object.fromEntries(changed));
  const inputs = { ...all };
  const names = new Set(changed.map(([name]) => name));
  for (const name of kept) {
    if (!names.has(name)) inputs[name] = last.inputs[name as keyof Inputs];
  }
  return Object.freeze(inputs) as unknown as Inputs;
}

export const commandOf = (command: Command): Command =>
  read(SceneCommand, command);

/** An event as the data that the reader of an application takes. */
export const eventData = (event: Event): unknown =>
  dataOf(SceneEvent[described], event);
