/**
 * Wrong uses of the generated types of Contacts and Parcels. A line that ends
 * in `// tsc: CODE` must be an error of that code, and no other line one
 * (`check_uses.ts`).
 */

import {
  Contact,
  ContactId,
  CountryCode,
  Decimal,
  EmailAddress,
  Moment,
  Personal,
  PersonName,
  type TaxCode,
  decode,
  encode,
} from "contacts-types";
import {
  Box,
  Depot,
  DepotId,
  Label,
  Millimetres,
  MetresWith2Decimals,
  type Parcel,
  Speed,
  type Wrapping,
} from "parcels-types";

declare function byCode(code: TaxCode): void;
declare function send(address: string): void;

export function look(
  contact: Contact,
  parcel: Parcel,
  email: EmailAddress,
): void {
  // One kind of text where another is asked.
  byCode(email); // tsc: 2345
  byCode("RSSMRA80A01H501U"); // tsc: 2345
  // Personal data where a text is asked.
  send(contact.email); // tsc: 2345
  let line: string = contact.name; // tsc: 2322
  contact.email.toLowerCase(); // tsc: 2339
  line = contact.email.length.toString(); // tsc: 2339
  new Map<string, number>().get(contact.name); // tsc: 2345
  JSON.parse(contact.email); // tsc: 2345
  // One personal value where another is asked.
  const name: Personal<PersonName> = contact.email; // tsc: 2322
  // A value that may be absent.
  contact.phone.reveal(); // tsc: 18047
  // The identifier of another class.
  const owner: DepotId = contact.id; // tsc: 2322
  // An object is never changed, nor is a list of one.
  contact.country = CountryCode("IT"); // tsc: 2540
  parcel.weights.push(3); // tsc: 2339
  delete contact.site; // tsc: 2704
  // A name the model does not have.
  void parcel.colour; // tsc: 2339
  void Speed.Quick; // tsc: 2339
  // A choice the model does not have, and a comparison never true.
  const speed: Speed = "Quick"; // tsc: 2322
  void (parcel.class === "Quick"); // tsc: 2367
  void [line, name, owner, speed];
}

export function widest(wrapping: Wrapping): Millimetres { // tsc: 2366
  // The kind Tube is missing.
  switch (wrapping.kind) {
    case "Box":
      return wrapping.width;
  }
}

export function days(speed: Speed): number { // tsc: 2366
  // Speed.None is missing.
  switch (speed) {
    case Speed.Slow:
      return 9;
    case Speed.Fast:
      return 1;
  }
}

export function kinds(wrapping: Wrapping): void {
  // A value of one kind only, before asking which kind it is.
  void wrapping.diameter; // tsc: 2339
  if (wrapping.kind === "Box") void wrapping.diameter; // tsc: 2339
  if (wrapping.kind === "Bag") return; // tsc: 2367
}

export function make(box: Box, parcel: Parcel): void {
  // A unit for another, and a number without a unit.
  Box({ width: MetresWith2Decimals(3) }); // tsc: 2322
  Box({ width: 300 }); // tsc: 2322
  const total: Millimetres = box.width + box.width; // tsc: 2322
  // A value of the class left out, and one it does not have.
  Box({}); // tsc: 2345
  Box({ width: Millimetres(3), height: 3 }); // tsc: 2353
  // A name that is not marked as personal, nor its text named.
  Label({ code: "AA123456789IT", lines: [] }); // tsc: 2322
  // An object that nothing has checked: written in place, or a copy.
  const depot: Depot = { id: DepotId("1"), name: "North" }; // tsc: 2741
  const other: Box = { kind: "Box", width: box.width, depth: box.depth }; // tsc: 2741
  const wider: Box = { ...box, width: Millimetres(0) }; // tsc: 2741
  // A decimal is no number, and a moment no text nor a day.
  const price: Decimal = 1.5; // tsc: 2322
  void (parcel.price * 2); // tsc: 2362
  const sent: Moment = "2026-12-24T09:30:00Z"; // tsc: 2322
  const booked: Moment = parcel.booked; // tsc: 2322
  // The text and the type are not to be exchanged.
  decode(Contact, 3); // tsc: 2345
  encode(Contact, box); // tsc: 2740 or 2345
  const read: Depot = decode(Box, "{}"); // tsc: 2741 or 2345
  const named: PersonName = ContactId("7"); // tsc: 2322
  void [total, depot, other, wider, price, sent, booked, read, named];
}

/**
 * What the compiler does not see: these lines are no error, since a template,
 * `+` with a text, and a console take any object. There the value is protected
 * when it is printed: it shows as `[personal data]`.
 */
export function unseen(contact: Contact): void {
  console.info(contact.email);
  console.info(`wrote to ${contact.email}`);
  console.info("wrote to " + contact.email);
  console.info([contact.email].join(", "), JSON.stringify(contact));
  // Nor these, once revealed: nothing protects a text.
  console.info(contact.email.reveal(), encode(Contact, contact));
}
