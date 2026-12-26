/** Right uses of the generated types: no line is an error. */

import {
  Contact,
  ContactId,
  CountryCode,
  EmailAddress,
  Personal,
  PersonName,
  type Schema,
  UNCHECKED_RULES,
  decode,
  encode,
  fromData,
} from "contacts-types";
// Each package has types and functions of its own.
import {
  type Box,
  Decimal,
  type Millimetres,
  Moment,
  type Parcel,
  Speed,
  Wrapping,
  decode as decodeParcels,
} from "parcels-types";

export function send(address: string): string {
  return address;
}

export const ada: Contact = Contact({
  id: ContactId("7"),
  name: new Personal(PersonName("Ada")),
  email: new Personal(EmailAddress("ada@example.org")),
  country: CountryCode("IT"),
  employer: "Analytical Engines",
  notes: "" as Contact["notes"],
});

// A copy is made, and checked, by the function of the type.
export const moved: Contact = Contact({ ...ada, country: CountryCode("FR") });

export function widest(wrapping: Wrapping): Millimetres {
  switch (wrapping.kind) {
    case "Box":
      return wrapping.width;
    case "Tube":
      return wrapping.diameter;
  }
}

export function days(speed: Speed): number {
  switch (speed) {
    case Speed.Slow:
    case "None":
      return 9;
    case Speed.Fast:
      return 1;
  }
}

export function use(parcel: Parcel, box: Box, answer: unknown): void {
  send(ada.email.reveal());
  if (ada.phone !== null) send(ada.phone.reveal());
  const revealed: EmailAddress = ada.email.reveal();
  const total: number = box.width + box.width;
  const price: Decimal = parcel.price.times(2).plus(new Decimal("1.5"));
  const later: boolean = parcel.due !== null && parcel.due > parcel.booked;
  const sent: Moment = Moment(new Date());
  // What `decode` gives has the type it was asked for, a union too.
  const wrapping: Wrapping = decodeParcels(Wrapping, "{}");
  const contact: Contact = fromData(Contact, answer);
  const reason: string | undefined = UNCHECKED_RULES["Order.late"];
  void [revealed, total, price, later, sent, wrapping, contact, reason];
}

/** A function for any type of any model. */
export function copied<T>(type: Schema<T>, value: T): T {
  return decode(type, encode(type, value));
}
