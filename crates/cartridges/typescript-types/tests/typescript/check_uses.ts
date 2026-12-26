/**
 * The types themselves, tested: tsc accepts `right_uses.ts`, and reports in
 * `wrong_uses.ts` each error it announces, and no other. `a or b` is one of the two. Usage:
 * check_uses.ts TSC, in a folder with both and a tsconfig.json.
 */

import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";

const [, , tsc = "tsc"] = process.argv;
const run = spawnSync(process.execPath, [tsc, "--noEmit", "--pretty", "false"], {
  encoding: "utf8",
});
const errors = /^([^\s(]+)\((\d+),\d+\): error TS(\d+): (.*)$/gm;
const found = [...run.stdout.matchAll(errors)].map(
  ([, file = "", line = "", code = "", message = ""]) => ({
    place: `${file}:${line}`,
    code,
    message,
  }),
);
if (found.length === 0) {
  console.error(`tsc reports nothing:\n${run.stdout}${run.stderr}`);
  process.exit(1);
}
/** The codes each line announces: compilers of two ages may give two. */
const announced = new Map<string, readonly string[]>();
readFileSync("wrong_uses.ts", "utf8")
  .split("\n")
  .forEach((line, i) => {
    const codes = / \/\/ tsc: ([\d or]+)$/.exec(line)?.[1]?.split(" or ");
    if (codes) announced.set(`wrong_uses.ts:${i + 1}`, codes);
  });
const met = ({ place, code }: { place: string; code: string }): boolean =>
  announced.get(place)?.includes(code) ?? false;
const missing = [...announced].filter(
  ([place]) => !found.some((e) => e.place === place && met(e)),
);
const extra = found.filter((e) => !met(e));
for (const [place, codes] of missing) {
  console.error(`${place}: ${codes.join(" or ")} is not reported`);
}
for (const { place, code, message } of extra) {
  console.error(`${place}: ${code} is not announced: ${message}`);
}
if (missing.length + extra.length > 0) process.exit(1);
console.log(
  `tsc reports the ${announced.size} wrong uses, and none of the right ones`,
);
