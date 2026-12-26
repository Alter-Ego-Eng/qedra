/**
 * The types of every model load, and each says what its fields are: a format
 * that is no regular expression, or an initial value that its type refuses,
 * would stop the first program that uses it. Usage: check_load.ts FOLDER
 */

import { globSync } from "node:fs";

import { type Description, type Schema, described } from "./qed-types/values.ts";

const folder = process.argv[2] ?? ".";
let types = 0;
const paths = globSync(`${folder}/*/src/`);
for (const path of paths) {
  // Each package has a symbol of its own.
  const values = (await import(`./${path}/values.ts`)) as {
    readonly described: typeof described;
  };
  const model = (await import(`./${path}/index.ts`)) as Record<string, unknown>;
  for (const type of Object.values(model)) {
    const held = Object(type) as Partial<Schema<unknown>>;
    const of: Description | undefined = held[values.described];
    if (of?.is === "record") of.fields();
    if (of?.is === "union") of.kinds();
    if (of) types += 1;
  }
}
if (types === 0) throw new Error(`no types in ${folder}`);
console.log(`${types} types of ${paths.length} models load`);
