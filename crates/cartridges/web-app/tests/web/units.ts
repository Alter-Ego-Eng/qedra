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
  type Moment,
  atLeast,
  decimal,
  integer,
  limited,
  list,
  moment,
  optional,
  record,
  text,
} from "./app/src/model/values.ts";
import type { Operation, Service } from "./app/src/runtime/declare.ts";
import { client } from "./app/src/runtime/service.ts";
import { read, recordOf, rounded, shape } from "./app/src/runtime/values.ts";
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
const wire = sent(Change, toData(Change, command), names, {});
assert.deepEqual(wire, { kind: "widen-room", room: "r1", by_CM: 30 });
assert.deepEqual(
  fromData(
    Change,
    received(Change, { ...(wire as object), more: 1 }, names, {}),
  ),
  command,
);
const Load = record<
  { readonly most: Decimal; readonly least: Decimal | null },
  "least"
>("Load", () => ({
  most: limited(decimal, atLeast(0)),
  least: optional(decimal),
}));
// Numbers with an exponent, as Python writes a difference that is nearly none.
const written = (text: string): unknown => parsed(`[${text}]`);
assert.deepEqual(written("1.1368e-13"), ["0.00000000000011368"]);
assert.deepEqual(written("-2.5E-1"), ["-0.25"]);
assert.deepEqual(written("12.5e-1"), ["1.25"]);
assert.deepEqual(written("1.5e+20"), ["150000000000000000000"]);
assert.deepEqual(written("1e3"), [1000]);
// As many decimals as asked, the nearest, and nothing has no sign.
const near = (text: string, decimals: number): string =>
  String(rounded(new Decimal(text), decimals));
assert.equal(near("1234.5678", 1), "1234.6");
assert.equal(near("1234.5", 0), "1235");
assert.equal(near("0.995", 2), "1.00");
assert.equal(near("-0.04", 1), "0.0");
assert.equal(near("-0.06", 1), "-0.1");
assert.equal(near("7", 2), "7.00");
assert.equal(rounded("text", 1), "text");

const load = fromData(Load, received(Load, parsed('{"most": 0.1}'), {}, {}));
assert.equal(load.most.toString(), "0.1");
assert.deepEqual(sent(Load, toData(Load, load), {}, {}), { most: 0.1 });

// A list that is left out, or null, has nothing in it.
const Gaps = record<{ readonly rooms: readonly string[] }, never>(
  "Gaps",
  () => ({ rooms: list(text) }),
);
assert.deepEqual(received(Gaps, {}, {}, {}), { rooms: [] });
assert.deepEqual(received(Gaps, { rooms: null }, {}, {}), { rooms: [] });
assert.deepEqual(received(Gaps, { rooms: ["r1"] }, {}, {}), { rooms: ["r1"] });

// A list that the service has as one object, each entry by its name.
interface Material {
  readonly name: string;
  readonly density: Decimal | null;
}
const Material = record<Material, "density">("Material", () => ({
  name: text,
  density: optional(decimal),
}));
const Stock = record<{ readonly all: readonly Material[] }, never>(
  "Stock",
  () => ({ all: list(Material) }),
);
const byName = { "Stock.all": "Material.name" };
const held = { all: { Brick: { density: 1800 }, "": {} } };
const stock = fromData(Stock, received(Stock, held, {}, byName));
assert.deepEqual(
  stock.all.map((one) => [one.name, one.density?.toString()]),
  [
    ["Brick", "1800"],
    ["", undefined],
  ],
);
assert.deepEqual(sent(Stock, toData(Stock, stock), {}, byName), held);
assert.deepEqual(received(Stock, {}, {}, byName), { all: [] });
assert.throws(
  () => sent(Stock, { all: [{ name: "a" }, { name: "a" }] }, {}, byName),
  /two entries have the same name/,
);
assert.throws(
  () => received(Stock, held, {}, { "Stock.all": "Material.id" }),
  /no entry has Material.id/,
);

// Its moments may have the offset of any place.
const At = record<{ readonly at: Moment }, never>("At", () => ({
  at: moment,
}));
const moments = (text: string): unknown =>
  (received(At, { at: text }, {}, {}) as { at: unknown }).at;
assert.equal(moments("2026-12-28T00:52:43+00:00"), "2026-12-28T00:52:43Z");
assert.equal(
  moments("2026-12-28T00:52:43.125+05:30"),
  "2026-12-27T19:22:43.125Z",
);
assert.equal(moments("2026-12-28T00:52:43Z"), "2026-12-28T00:52:43Z");
assert.equal(moments("yesterday"), "yesterday");
assert.equal(moments("2026-13-28T00:52:43+00:00"), "2026-13-28T00:52:43+00:00");

// Asking such a service: its answers are checked, whatever it sends.
const asks: Operation = {
  id: "Load",
  path: "/load",
  reading: false,
  takes: Load,
  gives: Load,
};
const service: Service = {
  path: "/api",
  session: asks,
  signedIn: "",
  personName: "",
  roles: null,
  rolesInside: null,
  rolesFor: null,
  actors: [],
  token: null,
  tokenHeader: "X",
  refusal: Load,
  refusalReason: "most",
  refusalField: null,
  foreign: true,
  names: { "Load.most": "MOST" },
  keys: {},
};
let body = "";
let line: string | null = null;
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
  line = found.is === "failed" ? found.line : null;
  return found.is === "failed" ? found.why : found.is;
};
console.error = () => undefined;
assert.equal(await answer(200, '{"MOST": 2.5, "unknown": []}'), "done");
assert.equal(body, '{"MOST":1.5}');
assert.equal(await answer(200, '{"MOST": -1}'), "unexpected");
// The place and what was expected, for whoever runs the service; never what
// came, of which the browser's own errors about JSON quote a part.
assert.match(line ?? "", /answered out of its contract: Load: .*most/i);
assert.doesNotMatch(line ?? "", /-1/);
assert.equal(await answer(200, "secret"), "unexpected");
assert.match(line ?? "", /: the text is not JSON$/);
assert.equal(await answer(200, "<html>"), "unexpected");
assert.equal(await answer(401, ""), "signedOut");
assert.equal(await answer(409, ""), "outdated");
assert.equal(await answer(422, '{"MOST": 1}'), "refused");
assert.equal(await answer(500, "{}"), "failed");
assert.equal(await answer(503, '{"MOST": 1}'), "refused");
assert.equal(await answer(503, "<html>"), "unexpected");

// Values in a path and in a query: percent-encoded, never a step in a path;
// what only reads has no body and no token.
const Find = record<
  {
    readonly houseId: string;
    readonly page: number | null;
    readonly by: string | null;
  },
  "page" | "by"
>("Find", () => ({
  houseId: text,
  page: optional(integer),
  by: optional(text),
}));
const asked: [string, RequestInit | undefined][] = [];
globalThis.fetch = (address, init) => {
  asked.push([address as string, init]);
  return Promise.resolve(new Response("{}", { status: 200 }));
};
const found = client({ ...service, names: { "Find.houseId": "ID" } });
const find = (reading: boolean, given: { [name: string]: unknown }) =>
  found.ask(
    { id: "Find", path: "/a/{ID}/b", reading, takes: Find, gives: null },
    given,
  );
await find(true, { houseId: "a/../b ?#é", by: "x&page=9" });
assert.equal(
  asked.at(-1)?.[0],
  "/api/a/a%2F..%2Fb%20%3F%23%C3%A9/b?by=x%26page%3D9",
);
assert.equal(asked.at(-1)?.[1]?.method, "GET");
assert.equal(asked.at(-1)?.[1]?.body, undefined);
await find(false, { houseId: "h1", page: 2 });
assert.equal(asked.at(-1)?.[0], "/api/a/h1/b");
assert.equal(asked.at(-1)?.[1]?.body, '{"page":2}');
// A decimal is a number in a body too when the address has a value of it, and
// of an object that says what changes, only that: `null` takes a value back.
const Keep = record<
  { readonly houseId: string; readonly load: unknown },
  never
>("Keep", () => ({ houseId: text, load: Load }));
const keep = (load: object, changed: readonly string[] | null) =>
  client({
    ...service,
    names: { "Keep.houseId": "ID", "Load.least": "LEAST" },
  }).ask(
    { id: "Keep", path: "/k/{ID}", reading: false, takes: Keep, gives: null },
    { houseId: "h1", load },
    undefined,
    undefined,
    changed === null ? undefined : { inside: "load", names: changed },
  );
await keep({ most: "2.5" }, null);
assert.equal(asked.at(-1)?.[1]?.body, '{"load":{"most":2.5}}');
await keep({ most: "2.5" }, ["least"]);
assert.equal(asked.at(-1)?.[1]?.body, '{"load":{"LEAST":null}}');
const before = asked.length;
for (const step of [".", "..", ""]) {
  await assert.rejects(find(true, { houseId: step }), /no ID for its path/);
}
assert.equal(asked.length, before);
console.log("units: reading, languages, another service's JSON, answers");
