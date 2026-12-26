# Types of a model's data

A model says what a value is: an email address, at most 254 characters, about a
person. `qed gen types` writes that as a typed Python package, so that a type
checker (mypy, pyright) refuses a wrong use before the program runs, and an object
refuses a wrong value while it does. The same command writes them
[in TypeScript](types-in-typescript.md); this page is about Python.

```text
qed gen types --model model/fixtures/contacts.tuml
# writes generated/types/contacts/python-types/
```

The package needs Python 3.10 or later and `annotated-types`, nothing else.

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

```python
@dataclass(frozen=True, slots=True, kw_only=True)
class Contact:
    """A person the company writes to."""

    id: ContactId
    email: Personal[Annotated[EmailAddress, MaxLen(254), EMAIL_ADDRESS_FORMAT]]
    tax_code: (
        Personal[Annotated[TaxCode, MinLen(16), MaxLen(16), TAX_CODE_FORMAT]] | None
    ) = None
    country: Annotated[CountryCode, MinLen(2), MaxLen(2), COUNTRY_CODE_FORMAT]
```

and it is used like this:

```python
from contacts_types import Contact, ContactId, CountryCode, EmailAddress, Personal
from contacts_types import decode, encode

ada = Contact(
    id=ContactId("7"),
    email=Personal(EmailAddress("ada@example.org")),
    country=CountryCode("IT"),
)
send(ada.email)           # an error of types: personal data is no text
send(ada.email.reveal())  # said in so many words
print(ada.email)          # [personal data]
assert decode(Contact, encode(ada)) == ada
```

## What each part of a model becomes

| In the model | In Python |
| --- | --- |
| a class | a frozen dataclass with slots, its values given by name |
| an abstract class | the union of its kinds: `match` and `isinstance` narrow it, and a checker reports a missing case |
| an enumeration, the states of a state machine (`OrderLifecycle`) | a class of texts (`class Speed(str, enum.Enum)`) |
| a [kind of text](kinds-of-text.md), a text format | a `NewType` of `str`: an `EmailAddress` is no `TaxCode` |
| a measure | a `NewType` of `int` for each unit: `Millimetres`, and `MetresWith2Decimals` for a count of hundredths |
| `reference to Customer`, an association with one `Customer` | `customer_id: CustomerId` |
| `optional`, `list of at most 5 …` | `… \| None = None`; `Annotated[tuple[…, ...], MaxLen(5)]`, empty by default |
| `personal data` | `Personal[…]` |
| `decimal`, `moment`, `date` | `Decimal`, a `datetime` in UTC, a `date` |
| `initially …` | the default |
| ranges, lengths, formats | `Annotated[…]` in the words of `annotated-types` |

- **Enumerations are classes, not literals**, because two enumerations that share a
  value are then still two types, and each value keeps its description. A member is
  a `str`, so it compares with one and goes into JSON as one. (`enum.StrEnum` needs
  Python 3.11.)
- **A unit is a type** at the price of one word where a number enters:
  `Box(width=Millimetres(300))`. Arithmetic on it gives an `int`, which has to be
  named again: that is where a unit is lost.
- **A `NewType` checks nothing by itself**: `EmailAddress("nonsense")` is a promise.
  The object that holds it checks it.
- A word of Python gets a `_` (`class_`, `None_`), and its own name in JSON.

## Personal data

A `Personal[EmailAddress]` holds a value and is not one. It has no methods of a text,
cannot be joined to one, and `json.dumps` refuses it. `reveal()` gives the value.

What a type checker sees, and what it does not:

| Written | Type checker | What is shown |
| --- | --- | --- |
| `send(ada.email)`, `"to " + ada.email`, `", ".join([ada.email])` | an error | |
| `logger.info("to %s", ada.email)`, `print(ada.email)`, `f"{ada.email}"` | **nothing**: a logger and an f-string take any object | `[personal data]` |
| `repr(ada)`, a traceback that shows it, a list of them | nothing | `Personal(...)` |
| `logger.info(ada.email.reveal())` | **nothing** | **the value** |
| `logger.info(encode(ada))` | **nothing** | **the value**: JSON is how an object is sent and stored |

So a value that was not revealed does not leak, whoever prints it; once revealed, or
written as JSON, it is a text like any other. Look for `reveal(` and `encode(` in a
review.

**A secret is refused** (`, secret`). It may never be given back, and is stored only as
a hash; an object made of values gives back each of them, and its JSON would have to
hold the secret or lose it. Leave it to the service that hashes it
([the other targets](language.md#personal-data-and-secrets)).

## What an object checks

Making an object checks each value (its type, range, length and format, the size of a
list), all at once, then the rules of the model that read nothing but the object:

```text
InvalidValueError: Contact.country must have at most 2 characters; Contact.country
must be written as CountryCode
```

A rule that is **not** checked is never left for you to find out. The docstring of the
class names it with the reason, and so does `UNCHECKED_RULES`:

```python
UNCHECKED_RULES: dict[str, str] = {
    "Order.withinCredit": "reads other objects",
}
```

| Reason | Why |
| --- | --- |
| `reads other objects` | the rule follows an association, and the object holds only an identifier |
| `reads a value that may be absent` | unless the rule asks first, as in `the due is absent or the due is after the booked` |
| `is not translated yet` | divisions, powers, functions, quantifiers beyond `for each … of the …` and `there is …` on a list of values, conversions of units, texts made from texts |
| `relates the object to another` | a rule with parameters |

Decimals are computed exactly: nothing is rounded in a rule. The conditions of events
are not in the types: an object of these types is data, not a state machine.

No message repeats a value.

## JSON

`encode(object)` writes JSON and `decode(CLASS, text)` reads it, or raises a
`DecodeError` that says where and what was expected. `to_data` and `from_data` do the
same with dictionaries. Unknown keys, a key given twice and numbers in the place of
texts are refused. For a union, `decode(Wrapping, text)` finds the kind; its result has
no type of its own for a checker (`Any`), so give the variable one.

The shape is that of the HTTP services ([`rust-axum`](services.md)): names in snake
case, a decimal as a text, a moment as `2026-12-24T09:30:00Z`, the kind of an object
under `kind`, `null` for what is absent, the `id` of an object that is not part of
another, its state, and the identifiers of the objects it is linked to.

The generators do not agree on everything yet. Where the MCP servers differ:

| | `rust-axum`, `python-types` | `python-mcp` |
| --- | --- | --- |
| a decimal | a text, `"1.5"` | a number, `1.5` |
| `measure in metres with 2 decimals` | a count, `240` | the number in the unit, `2.4` |
| an attribute called `class` | `class` | `class_` |
| the owner of an object (`belongs to`) | `depot_id` | `depot` |
| the state, the `id` | given | not given |

And a list of objects contained in another is nested here and in MCP servers, while
`rust-axum` stores the parts in a table of their own and leaves them out of the answer.

## Validators

The types are plain dataclasses, with what holds of each value said in
`annotated-types`. No adapter is needed:

- **pydantic**: `TypeAdapter(Contact)` validates, writes the same JSON and gives a JSON
  Schema with the bounds. The object still checks its own formats and rules. An error of
  pydantic repeats what it was given, personal data included. A model of pydantic that
  holds the object says otherwise with `ConfigDict(hide_input_in_errors=True)`;
  `TypeAdapter` takes no such setting for a dataclass. `decode` never repeats a value.
- **Hypothesis**: `st.builds(Box)` gives boxes within their bounds. For a kind with a
  format, build it from the format (`st.from_regex(EMAIL_ADDRESS_FORMAT.pattern,
  fullmatch=True)`); for `Personal`, register a strategy.
- **msgspec** reads classes without personal data; `Personal` needs a `dec_hook`.
- **beartype** checks the types and not the bounds, which it does not read.

## Settings

A [profile](targets.md) may say otherwise, under `[types]`:

| Setting | Default | |
| --- | --- | --- |
| `identity` | `true` | `false`: no `id`, and no identifiers of linked objects, for data that is not stored |
| `checks` | `true` | `false`: an object checks nothing when it is made |
| `json` | `"tagged"` | `"canonical"`: the shape of qed's own data |
| `models` | every model | for a profile that generates from its own models |

## qed's own data

qed's types are generated by the same cartridge from qed's own metamodel, with other
settings (`profiles/self.toml`): `generated/self/python/qed_types` holds the IR, as
`generated/self/rust` and `generated/self/lean` do, and `qed gen self --check` keeps
the three equal to the model.

```python
from qed_types import Binary, Model, decode, encode

model = decode(Model, ir_json)  # what `qed parse` prints
assert encode(model) == ir_json  # byte for byte
```

A model is data to read there, right or wrong: nothing is checked when it is made,
since judging it is the gate's work.

## How it is made

The generator is written in qed ([transformations](transformations.md)):

- `model/transformations/data-types.tuml` makes the types from the model, whatever the
  language (`model/self/data-types.tuml`);
- `model/transformations/python-types.tuml` writes them in Python
  (`model/self/python.tuml`);
- `model/grammar/python.print.ebnf` prints them, laid out as `ruff format` does.

Another language needs the second and the third, not the first:
[TypeScript](types-in-typescript.md#how-it-is-made) has them.

`scripts/check-python-types.sh` tests the result: ruff, mypy in strict mode and bandit
on the package as generated; a file of wrong uses in which mypy must report each one,
and no other line; objects, logs and JSON while a program runs, with pydantic; and
every IR JSON of the repository read and written again; and the cases of JSON
(`crates/cartridges/python-types/tests/cases.json`) that Python and TypeScript must read,
write and refuse alike.
