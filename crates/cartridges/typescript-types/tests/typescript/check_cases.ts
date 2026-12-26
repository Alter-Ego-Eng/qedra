/**
 * The JSON that the types of every language read, write and refuse alike
 * (`cases.json`, shared with `python-types`), in TypeScript: the same bytes,
 * the same words, and no value in them. Usage: check_cases.ts CASES.
 */

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { inspect } from "node:util";

import * as contacts from "contacts-types";
import * as parcels from "parcels-types";

interface Case {
  readonly model: "contacts" | "parcels";
  readonly type: string;
  readonly reads: string;
  readonly writes?: string;
  readonly refuses?: string;
  /** Where the words differ from Python's. */
  readonly typescript?: string;
}

const SECRET = "ada@example.org";
const cases = JSON.parse(readFileSync(process.argv[2] ?? "", "utf8")) as Case[];
let wrong = 0;
for (const c of cases) {
  // The two packages have the same functions, on types of their own.
  const types = (c.model === "contacts"
    ? contacts
    : parcels) as unknown as Omit<typeof contacts, "Contact"> &
    Record<string, contacts.Schema<unknown>>;
  const type = types[c.type];
  assert(type, c.type);
  const expected = c.typescript ?? c.refuses ?? c.writes ?? c.reads;
  let given: string;
  try {
    given = types.encode(type, types.decode(type, c.reads));
  } catch (e) {
    assert(e instanceof types.DecodeError, inspect(e));
    given = e.message;
    assert(!inspect(e, { showHidden: true }).includes(SECRET), inspect(e));
  }
  if (given !== expected) {
    console.error(`${c.type} ${c.reads.slice(0, 200)}\n  ${given}\n  ${expected}`);
    wrong += 1;
  }
}
if (wrong > 0) {
  console.error(`${wrong} cases differ`);
  process.exit(1);
}
console.log(`${cases.length} cases of JSON: read, written and refused as they say`);
