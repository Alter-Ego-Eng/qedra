/**
 * Writes the TypeScript examples of the guide as programs, to be compiled and
 * run as they are printed there. Usage: guide.ts GUIDE FOLDER
 */

import { readFileSync, writeFileSync } from "node:fs";

const [, , guide = "", folder = "."] = process.argv;
const blocks = readFileSync(guide, "utf8").matchAll(
  /^```typescript\n(.*?)^```$/gms,
);
let count = 0;
for (const [, block = ""] of blocks) {
  count += 1;
  writeFileSync(`${folder}/example-${count}.ts`, `${block}\nexport {};\n`);
}
if (count === 0) throw new Error(`no example in ${guide}`);
console.log(`${count} examples of the guide`);
