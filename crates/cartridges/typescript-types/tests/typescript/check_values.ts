/**
 * The generated types of Contacts and Parcels while a program runs: what an
 * object refuses when it is made, what personal data shows, exact numbers,
 * and what a program may be given that no compiler has seen.
 */

import assert from "node:assert/strict";
import { Console } from "node:console";
import { Writable } from "node:stream";
import { inspect } from "node:util";

import * as c from "contacts-types";
import * as p from "parcels-types";

const SECRET = "ada@example.org";

/** What the error says, which holds each of the words and never the value. */
function refused(make: () => unknown, ...words: string[]): string {
  try {
    make();
  } catch (e) {
    assert(e instanceof Error);
    for (const word of words) assert(e.message.includes(word), `${word}: ${e}`);
    const shown = inspect(e, { showHidden: true, depth: 9 });
    assert(!shown.includes(SECRET), shown);
    return e.message;
  }
  assert.fail(`accepted, not refused for ${words}`);
}

type Loose = Record<string, unknown>;
const contact = (values: Loose = {}): c.Contact =>
  c.Contact({
    id: c.ContactId("7"),
    name: new c.Personal(c.PersonName("Ada")),
    email: new c.Personal(c.EmailAddress(SECRET)),
    country: c.CountryCode("IT"),
    employer: "Analytical Engines",
    notes: c.LongText(""),
    ...values,
  });

const label = p.Label({
  code: p.TrackingCode("AA123456789IT"),
  lines: [new p.Personal("Ada")],
});
const parcel = (values: Loose = {}): p.Parcel =>
  p.Parcel({
    id: p.ParcelId("1"),
    wrapping: p.Box({ width: p.Millimetres(300) }),
    label,
    sent: p.Moment("2026-12-24T09:30:00Z"),
    booked: p.Day("2026-12-23"),
    depotId: p.DepotId("d1"),
    ...values,
  });

function values(): void {
  contact();
  refused(() => contact({ country: "Italy" }), "Contact.country", "at most 2");
  refused(() => contact({ country: "it" }), "must be written as CountryCode");
  refused(() => contact({ name: SECRET }), "personal data", "new Personal(...)");
  refused(() => contact({ name: new c.Personal(3) }), "must be a text");
  const bad = new c.Personal(`${SECRET} `);
  refused(() => contact({ email: bad }), "written as EmailAddress");
  refused(() => contact({ life: "active" }), "one of Active, Closed");
  refused(() => contact({ id: undefined }), "Contact.id must be a text");
  // Every value at fault is named at once.
  refused(
    () => contact({ country: "Italy", employer: 3 }),
    "Contact.country",
    "Contact.employer",
  );
  // The function of a named type refuses what its format does.
  refused(() => c.EmailAddress(SECRET + " "), "EmailAddress");
  refused(() => c.ContactId(7 as never), "the ContactId must be a text");

  const made = parcel();
  assert(made.price.equals(new p.Decimal("1.50")) && made.class === p.Speed.Slow);
  refused(() => p.Box({ width: p.Millimetres(0) }), "Box.width must be at least 1");
  refused(() => p.Millimetres(1.5), "a whole number");
  refused(() => p.Millimetres(2 ** 53), "a whole number");
  refused(() => parcel({ price: 1.5 }), "Parcel.price must be a Decimal");
  refused(() => parcel({ discount: new p.Decimal(0) }), "greater than 0");
  refused(() => parcel({ weights: 1 }), "Parcel.weights must be a list");
  refused(() => parcel({ weights: [1, 1, 1, 1, 1, 1] }), "at most 5 values");
  refused(() => parcel({ weights: [1, 0] }), "Parcel.weights[1] must be at least 1");
  refused(() => parcel({ sent: "2026-01-01" }), "UTC");
  refused(() => parcel({ sent: "2026-12-24T09:30:00.10Z" }), "made by Moment");
  refused(() => parcel({ booked: made.sent }), "Parcel.booked must be a day");
  refused(() => parcel({ wrapping: made.label }), "of the kinds Box, Tube");
  // A copy that nothing checked is no object of the type, whatever it holds.
  refused(() => parcel({ label: { ...label } }), "an object made by Label(...)");
  refused(() => p.Label({ code: label.code, lines: [] }), "at least 1 values");
}

function rules(): void {
  const dear = new p.Decimal(501);
  refused(() => parcel({ value: dear }), "Parcel.insuredWhenValuable");
  parcel({ value: dear, insured: true });
  // What a number would round.
  const price = new p.Decimal(`1000.${"0".repeat(40)}1`);
  refused(() => parcel({ price }), "Parcel.discountedPrice");
  refused(() => parcel({ due: p.Day("2026-12-23") }), "Parcel.dueAfterBooked");
  parcel({ due: p.Day("2026-12-24") });
  refused(() => parcel({ weights: [1, 30000] }), "Parcel.nothingTooHeavy");
  refused(() => parcel({ contact: new p.Personal("nobody") }), "namedContact");
  refused(() => parcel({ depotId: null }), "exactly one: depotId or vanId");
  refused(() => parcel({ vanId: p.VanId("v") }), "exactly one");
  // What is not checked is said, with the reason: never left to be found out.
  assert.deepEqual(p.UNCHECKED_RULES, {
    "Parcel.aFullDepotName": "reads other objects",
    "Parcel.returnedAfterBooked": "reads a value that may be absent",
  });
}

function objects(): void {
  "use strict";
  const weights = [1, 2];
  const made = parcel({ weights });
  weights.push(0);
  assert.deepEqual(made.weights, [1, 2]);
  assert.throws(() => (made.weights as number[]).push(0), TypeError);
  assert.throws(() => {
    (made as { insured: boolean }).insured = true;
  }, TypeError);
  assert.deepEqual(parcel(), parcel());
  assert.equal(p.Box({ width: p.Millimetres(3) }).kind, "Box");
}

function shown(...values: unknown[]): string {
  let written = "";
  const stream = new Writable({
    write(chunk, _, done) {
      written += String(chunk);
      done();
    },
  });
  new Console(stream).log(...values);
  return written;
}

function personal(): void {
  const made = contact();
  const { email } = made;
  assert.equal(`${email}`, "[personal data]");
  assert.equal("to " + String(email), "to [personal data]");
  assert.equal(JSON.stringify({ email }), '{"email":"[personal data]"}');
  assert.equal(inspect(email), "Personal(...)");
  const ways = [
    shown(email, made, [email], { deep: { deeper: { deepest: [made] } } }),
    shown("%s %o %O %j %d", email, email, email, email, email),
    inspect(made, { showHidden: true, depth: 9, getters: true }),
    inspect(email, { customInspect: false, showHidden: true }),
    JSON.stringify(made),
    [email].join(),
    Object.entries(email).join() + Object.getOwnPropertyNames(email).join(),
    Object.prototype.toString.call(email),
    inspect(structuredClone({ ...email }), { showHidden: true }),
  ];
  for (const way of ways) assert(!way.includes(SECRET), way);
  assert.equal(email.reveal(), SECRET);
  assert(email.equals(contact().email) && !email.equals(made.name));
  // An error of a value given in the wrong place holds nothing of it either.
  refused(() => contact({ country: email }), "Contact.country must be a text");
}

function numbers(): void {
  const d = (text: string): p.Decimal => new p.Decimal(text);
  assert.equal(String(d("0.1").plus(d("0.2"))), "0.3");
  assert.equal(String(d("1.50").times(2)), "3.00");
  assert.equal(String(d("0.05").minus(1)), "-0.95");
  assert.equal(String(d("-0.05").plus("0" as never)), "-0.05");
  assert(d("-1.5").compare(-1) < 0 && d("2").equals(2n) && !d("2").equals("2"));
  assert.equal(d("12.5").toNumber(), 12.5);
  for (const wrong of ["", "1.", ".5", "1e3", " 1", "1\n", "NaN", "0x1"]) {
    refused(() => d(wrong), "must be written in digits");
  }
  refused(() => new p.Decimal(0.1), "must be written in digits");
  // The compiler takes these: a program is stopped rather than told a lie.
  assert.throws(() => d("1.5") < d("1.25"), TypeError);
  assert.throws(() => Number(d("1.5")), TypeError);
  assert.equal(inspect(d("1.50")), "Decimal(1.50)");
}

function times(): void {
  assert.equal(p.Moment(new Date(0)), "1970-01-01T00:00:00Z");
  assert.equal(p.Moment("2026-12-24T09:30:00.120Z"), "2026-12-24T09:30:00.12Z");
  refused(() => p.Moment("2026-12-24"), "must be in UTC");
  refused(() => p.Day("2026-02-30"), "2026-12-24");
  // The compiler takes `<` between texts; two fractions may be of two lengths,
  // so a moment is compared as a Date or by a rule.
}

/** What no compiler has seen: `unknown`, from `JSON.parse` or a cast. */
function untrusted(): void {
  const text = c.encode(c.Contact, contact());
  const data = JSON.parse(text) as Loose;
  assert.deepEqual(c.encode(c.Contact, c.fromData(c.Contact, data)), text);
  assert.deepEqual(c.toData(c.Contact, contact()), data);
  const read = (value: unknown) => () => c.fromData(c.Contact, value);
  for (const wrong of [undefined, null, 3, SECRET, [data], new Map(), () => 1]) {
    refused(read(wrong), "Contact");
  }
  refused(read({ ...data, [SECRET]: 1 }), "has a key that is none of id, name");
  refused(read({ ...data, email: { toString: () => SECRET } }), "expected a text");
  // What an object inherits is not what it holds.
  refused(read(Object.create(data)), "has no id");
  const cyclic: unknown[] = [];
  cyclic.push(cyclic);
  refused(read({ ...data, name: cyclic }), "Contact.name: expected a text");
  // Deep enough to overflow, wherever it is read.
  refused(() => c.decode(c.Contact, "[".repeat(200_000)), "nested too deeply");
  refused(() => c.decode(c.Contact, '{"a":'.repeat(200_000)), "too deeply");
  // Numbers that `JSON.parse` has rounded already.
  const box = (width: unknown) => () => p.fromData(p.Box, { width });
  refused(box(2 ** 53), "expected a whole number");
  refused(box(1.5), "expected a whole number");
  refused(box(10n ** 30n), "at most 2^53 - 1");
  assert.equal(p.fromData(p.Box, { width: 3n }).width, 3);
}

values();
rules();
objects();
personal();
numbers();
times();
untrusted();
console.log("the generated types hold what the models say");
