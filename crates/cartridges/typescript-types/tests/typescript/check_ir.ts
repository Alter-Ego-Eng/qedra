/**
 * qed's own types in TypeScript (generated/self/typescript) read and write its
 * canonical IR JSON byte for byte: every IR JSON of the repository, and what
 * `qed parse` prints of every model. Usage: check_ir.ts ROOT QED
 */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { globSync, readFileSync } from "node:fs";

import { DecodeError, type Expr, Model, decode, encode } from "./qed-types/index.ts";

/** A union narrowed by its kind, as deep as the model goes. */
function binaries(e: Expr): number {
  if (e.kind !== "Binary") return 0;
  return 1 + binaries(e.lhs) + binaries(e.rhs);
}

function refused(text: string, ...words: string[]): void {
  try {
    decode(Model, text);
  } catch (e) {
    assert(e instanceof DecodeError, String(e));
    for (const word of words) assert(e.message.includes(word), e.message);
    return;
  }
  assert.fail(`accepted: ${text.slice(0, 60)}`);
}

const [, , root = ".", qed = "qed"] = process.argv;
let files = 0;
for (const path of globSync("model/**/*.json", { cwd: root }).sort()) {
  const text = readFileSync(`${root}/${path}`, "utf8");
  if (!text.startsWith("{") || !text.includes('\n  "irVersion"')) continue;
  assert(encode(Model, decode(Model, text)) === text, path);
  files += 1;
}
let models = 0;
let operators = 0;
let last = "";
for (const folder of ["model/domain", "model/fixtures", "model/self"]) {
  for (const path of globSync(`${folder}/*.tuml`, { cwd: root }).sort()) {
    const done = spawnSync(qed, ["parse", `${root}/${path}`], {
      encoding: "utf8",
      maxBuffer: 2 ** 30,
    });
    if (done.status !== 0) continue;
    const model = decode(Model, done.stdout);
    assert(encode(Model, model) === done.stdout, path);
    const rules = model.classes.flatMap((c) => c.invariants);
    operators += rules.reduce((n, rule) => n + binaries(rule.expr), 0);
    models += 1;
    last = done.stdout;
  }
}
assert(files > 50 && models > 60 && operators > 100, `${files} ${models} ${operators}`);
refused(last.replace('"irVersion"', '"version2"'), "has a key", "irVersion");
refused(last.replace('"irVersion": 1', '"irVersion": "1"'), "a whole number");
refused("[]", "expected an object (Model)");
console.log(`${files} files and ${models} models: the same bytes after TypeScript's types`);
