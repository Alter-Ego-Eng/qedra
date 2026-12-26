# Types of a model's data in TypeScript

`qed gen types` writes the [types of a model's data](types.md) in TypeScript too:
the compiler refuses a wrong use before the program runs, and an object refuses a
wrong value while it does.

```text
qed gen types --model model/fixtures/contacts.tuml
# writes generated/types/contacts/typescript-types/
```

The result is a package without dependencies. Its source runs as it is in Node.js
(22.18 or later), Deno and Bun, and `npm run prepare` compiles it to JavaScript with
declarations, for TypeScript 5.8 or later. What this page does not say is as in
[Python](types.md): what becomes a type, which rules are checked, the settings.

## A first look

```tuml
Model Contacts, version 1.

A TaxCode is text of exactly 16 characters written as 16 uppercase letters or digits, personal data.

A Contact has:
> A person the company writes to.
  - email: email address
  - tax code: optional tax code
  - country: country code
```

gives

```typescript
/** A person the company writes to. */
export interface Contact extends CheckedObject<"Contact"> {
  readonly id: ContactId;
  readonly email: Personal<EmailAddress>;
  readonly taxCode: Personal<TaxCode> | null;
  readonly country: CountryCode;
}

export const Contact: Maker<Contact, "taxCode"> = record("Contact", () => ({
  id: ContactId,
  email: personal(limited(EmailAddress, longest(254))),
  taxCode: keyed(
    "tax_code",
    optional(personal(limited(TaxCode, shortest(16), longest(16)))),
  ),
  country: limited(CountryCode, shortest(2), longest(2)),
}));
```

and it is used like this:

```typescript
import { Contact, ContactId, CountryCode, EmailAddress } from "contacts-types";
import { Personal, decode, encode } from "contacts-types";

const ada = Contact({
  id: ContactId("7"),
  email: new Personal(EmailAddress("ada@example.org")),
  country: CountryCode("IT"),
});
send(ada.email); // an error of types: personal data is no text
send(ada.email.reveal()); // said in so many words
console.log(ada.email); // Personal(...)
const again: Contact = decode(Contact, encode(Contact, ada));
```

Types are gone when a program runs, so each name stands for two things: the type,
and a value beside it that says the same to the program. That value makes objects
(`Contact({…})`), names texts and numbers (`CountryCode("IT")`), and tells `decode`
and `encode` what to read and write.

## What each part of a model becomes

| In the model | In TypeScript |
| --- | --- |
| a class | an interface with `readonly` fields, and a function that makes and freezes its objects |
| an abstract class | a union told apart by `kind`: a `switch` narrows it, and the compiler reports a missing case |
| an enumeration, the states of a state machine | a union of texts, `"Slow" \| "Fast"`, and an object with its values: `Speed.Slow` |
| a [kind of text](kinds-of-text.md), a text format, an identifier | a branded `string`: an `EmailAddress` is no `TaxCode` |
| a measure | a branded number for each unit: `Millimetres` |
| an integer | a `number` when its range is within ±(2^53 − 1), else a `bigint` |
| `decimal` | a `Decimal`, exact, of the package |
| `moment`, `date` | `Moment` and `Day`, branded texts: `2026-12-24T09:30:00Z`, `2026-12-24` |
| `optional`, `list of …` | `… \| null`; `readonly …[]`, empty by default |
| `personal data` | `Personal<…>` |

- **Only the function of a type makes an object of it.** An object written in place, or
  a copy with `...`, is an error of types where a `Contact` is asked, since nothing would
  have checked it: write `Contact({ ...ada, country })`. While the program runs, an
  object that no function made is refused as a part of another.
- **The function of a named type checks** what is written: `EmailAddress("nonsense")`
  throws. (In Python a `NewType` checks nothing, the object does.) How long or large the
  value may be is said where it is held, so the object checks that.
- **An enumeration is a union of texts**, not an `enum`: the source stays JavaScript with
  types that can be erased, and a text of the right spelling needs no name. The price:
  two enumerations that share a value are not told apart on that value.
- **Integers.** A `number` rounds beyond 2^53 − 1 without a word. A model that gives no range
  allows such values, so its type is a `bigint`; give the attribute a range and it is a
  `number`. The values of one unit are of one type.
- **Decimals.** `0.1 + 0.2` is not `0.3` in JavaScript. A `Decimal` has `plus`, `minus`,
  `times`, `compare`, `equals` and `toNumber`, and keeps the digits it is written with.
  The compiler accepts `a < b` between two; the program then stops with an error rather
  than round.
- **Moments** are texts because a `Date` stops at milliseconds, and the services keep
  microseconds. `Moment(new Date())` makes one, `new Date(moment)` goes back. Compare two
  as dates: as texts, `09:30:00.5Z` comes before `09:30:00Z`. Days compare as texts.
- A field called as something every object has (`constructor`), or `kind` in one of the
  kinds of a class in qed's own data, gets a `_`, and its own name in JSON.
- Each package has types of its own: the `Personal` of one is not that of another.

## Personal data

| Written | Compiler | What is shown |
| --- | --- | --- |
| `send(ada.email)`, `ada.email.length` | an error | |
| `` `to ${ada.email}` ``, `"to " + ada.email`, `[ada.email].join()` | **nothing** | `[personal data]` |
| `console.log(ada)`, `util.inspect`, an error that shows it | nothing | `Personal(...)` |
| `JSON.stringify(ada)`, a logger that writes JSON | nothing | `[personal data]` |
| `console.log(ada.email.reveal())`, `encode(Contact, ada)` | **nothing** | **the value** |

`JSON.stringify` is therefore not how an object is sent: `encode` is, and it asks for the
type. In a review, look for `reveal(`, `encode(` and `toData(`.

Two personal values are compared with `equals`. A deep comparison
(`assert.deepEqual`) finds any two alike, since it cannot see what they hold.

## JSON

`encode(Type, object)` writes JSON and `decode(Type, text)` reads it, or throws a
`DecodeError` that says where and what was expected and never repeats a value. The type of
the result is the one asked for, a union too. The JSON is that of Python's types, [byte
for byte](types.md#json): a file of cases that both must read, write and refuse alike
holds them to it.

`fromData(Type, data)` takes `unknown`: what `JSON.parse` or `response.json()` gave.
Prefer `decode` on the text. `JSON.parse` has already rounded a large number and dropped
the first of two equal keys; `fromData` refuses a number it cannot trust, `decode` reads
it exactly.

## What an object checks

As in [Python](types.md#what-an-object-checks): every value at once, then the rules the
code can evaluate, with exact numbers. `UNCHECKED_RULES` and the comment of the type name
the others with the reason.

```text
InvalidValueError: Contact.country must have at most 2 characters; Contact.country
must be written as CountryCode
```

## qed's own data

`generated/self/typescript/qed-types` holds the IR, made from qed's metamodel by the same
cartridge, and `library-types` the results of [the library](library.md):

```typescript
import { Model, decode, encode } from "./qed-types/index.ts";

const model = decode(Model, irJson); // what `qed parse` prints
encode(Model, model) === irJson; // byte for byte
```

Nothing is checked there when an object is made, so one may be written in place. An
expression is told apart by `kind`: `if (e.kind === "Binary") … e.lhs`.

## How it is made

- `model/transformations/data-types.tuml` makes the types from the model, as for Python;
- `model/transformations/typescript-types.tuml` writes them in TypeScript
  (`model/self/typescript.tuml`), and `typescript-imports.tuml` adds the names they use;
- `model/grammar/typescript.print.ebnf` prints them, laid out as `prettier` does.

`scripts/check-typescript-types.sh` tests the result, with the newest compiler and the
oldest one served: the packages of every model of the repository under the strictest
options; a file of wrong uses in which the compiler must report each one, and no other
line; objects, logs, numbers and untrusted data while a program runs; the cases of JSON
shared with Python; and every IR JSON of the repository read and written again.
