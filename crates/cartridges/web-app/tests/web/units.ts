/**
 * The parts of the runtime that need no browser, run by Node: what somebody
 * writes is read with the model's limits, and the JSON of a service that is
 * not the model's is translated both ways.
 */

import assert from "node:assert/strict";
import { fromData, toData } from "./app/src/model/codec.ts";
import { Change, WidenRoom } from "./app/src/model/model.ts";
import {
  Decimal,
  atLeast,
  decimal,
  limited,
  optional,
  record,
} from "./app/src/model/values.ts";
import type { Operation, Service } from "./app/src/runtime/declare.ts";
import { client } from "./app/src/runtime/service.ts";
import { read, recordOf, shape } from "./app/src/runtime/values.ts";
import { parsed, received, sent } from "./app/src/runtime/wire.ts";
import { speech } from "./app/src/runtime/words.ts";

const english = speech({}, [], ["en"]);

/** What is read of a text in the control of a value. */
function reads(
  text: string,
  name = "by",
  measure = { unit: "metres", decimals: 2 },
): unknown {
  const field = recordOf(WidenRoom)
    .fields()
    .find((one) => one.name === name);
  assert(field);
  const found = read(shape(field.of), text, measure, english);
  return found.is === "right" ? found.data : found.why;
}

assert.equal(reads("2.5"), 250);
assert.equal(reads(" 0,01 "), 1);
assert.equal(reads("1.250"), 125);
assert.equal(reads("0.001"), "Write at most 2 decimals.");
assert.equal(reads("3.01"), "At most 3.00 metres.");
assert.equal(reads("0"), "At least 0.01 metres.");
assert.equal(reads("-1"), "At least 0.01 metres.");
assert.equal(reads("two"), "Write a number, such as 12.5.");
assert.equal(reads(""), "This is needed.");
assert.equal(reads("1e3"), "Write a number, such as 12.5.");

// A language with another word order, and the reader's choice of it.
const page = new Proxy({} as never, {
  get: (_, key) => `{1}/{0} ${String(key)}`,
});
const other = speech(
  { Room: "Room" },
  [{ code: "it", model: { Room: "Stanza" }, page }],
  ["it-CH", "en"],
);
assert.equal(other.named("Room"), "Stanza");
assert.equal(other.say("range", 1, 2), "2/1 range");
assert.equal(speech({}, [], ["fr"]).code, "en");

// The JSON of another service.
const names = {
  WidenRoom: "widen-room",
  "WidenRoom.by": "by_CM",
  "Use.Living": "living-room",
};
const command = fromData(WidenRoom, { kind: "WidenRoom", room: "r1", by: 30 });
const wire = sent(Change, toData(Change, command), names);
assert.deepEqual(wire, { kind: "widen-room", room: "r1", by_CM: 30 });
assert.deepEqual(
  fromData(Change, received(Change, { ...(wire as object), more: 1 }, names)),
  command,
);
const Load = record<
  { readonly most: Decimal; readonly least: Decimal | null },
  "least"
>("Load", () => ({
  most: limited(decimal, atLeast(0)),
  least: optional(decimal),
}));
const load = fromData(Load, received(Load, parsed('{"most": 0.1}'), {}));
assert.equal(load.most.toString(), "0.1");
assert.deepEqual(sent(Load, toData(Load, load), {}), { most: 0.1 });

// Asking such a service: its answers are checked, whatever it sends.
const asks: Operation = { id: "Load", path: "/load", takes: Load, gives: Load };
const service: Service = {
  path: "/api",
  session: asks,
  signedIn: "",
  personName: "",
  roles: null,
  token: null,
  tokenHeader: "X",
  refusal: Load,
  refusalReason: "most",
  refusalField: null,
  foreign: true,
  names: { "Load.most": "MOST" },
};
let body = "";
const answer = async (status: number, text: string): Promise<string> => {
  globalThis.fetch = (_, init) => {
    body = String(init?.body);
    return Promise.resolve(new Response(text, { status }));
  };
  const found = await client(service).ask(
    asks,
    { most: "1.5" },
    undefined,
    409,
  );
  return found.is === "failed" ? found.why : found.is;
};
console.error = () => undefined;
assert.equal(await answer(200, '{"MOST": 2.5, "unknown": []}'), "done");
assert.equal(body, '{"MOST":1.5}');
assert.equal(await answer(200, '{"MOST": -1}'), "unexpected");
assert.equal(await answer(200, "<html>"), "unexpected");
assert.equal(await answer(401, ""), "signedOut");
assert.equal(await answer(409, ""), "outdated");
assert.equal(await answer(422, '{"MOST": 1}'), "refused");
assert.equal(await answer(503, "{}"), "failed");
console.log("units: reading, languages, another service's JSON, answers");
