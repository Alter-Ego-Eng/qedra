# Kinds of values qed knows (step 59)

Asked by the maintainer on 2026-12-25, when texts without a maximum became a
warning: qed could know concepts such as names, so that a model need not state a
reasonable maximum length each time, and could still state its own.

**Status: approved by the maintainer on 2026-12-26.** 59a to 59d are built
([guide](../guide/kinds-of-text.md)); 59e waits for step 51.

## The proposal: name the kind, not the numbers

A catalogue of kinds of values, shipped with qed as the units are
(`model/units/units.tuml`), a model of instances read by every part:

```text
A Customer has:
  - name: person name
  - email: email address
  - phone: optional phone number
  - notes: long text
```

`email address` stands for what a careful modeller writes today: `text of at
most 254 characters written as an EmailAddress, personal data`. A kind gives, all
optional: the maximum and minimum length, the format, the mark (`personal
data`), a description, and the names it often goes by.

A model says otherwise where it needs to, by the words it already has:

```text
  - email: email address of at most 100 characters
  - contact: email address, not personal data
```

The kind is expanded before the gate, as measures are: rules, proofs and
generators see a text with a length, a format and a mark, and need no change. The
IR keeps the name of the kind, so that a page or a user interface can use it.

## First kinds

| Kind | Most characters | Format | Mark |
| --- | --- | --- | --- |
| `person name` | 200 | | personal data |
| `email address` | 254 | one `@`, no space | personal data |
| `phone number` | 16 | `+` and up to 15 digits (E.164) | personal data |
| `postal address` | 500 | | personal data |
| `web address` | 2000 | `https://…` | |
| `title` | 200 | | |
| `long text` | 10000 | | |
| `country code`, `currency code`, `language code` | 2, 3, 35 | ISO 3166-1, ISO 4217, BCP 47 | |

## What it must not do

- **Guess from the name of an attribute.** `name: text` does not become a person's
  name in silence: `name` may be a ship's, and two attributes that differ in a
  word would differ in their rules with nothing in the model saying so. qed may
  *suggest* the kind in the warning (`write "email address"`), and a person
  decides.
- **Change under a model.** A length in the catalogue is part of the meaning of
  every model that uses it. A changed one is a new version of the catalogue, a
  breaking entry in the changelog, and a hazard in `qed diff`.
- **Refuse real people.** A name has no format: no check that it has two words, a
  capital, or Latin letters.

## On parameters too

A kind is written wherever a type is: attributes, and the parameters of
operations, events and queries (`Query patients by email with wanted (email
address)`). That also marks a parameter as personal data, which nothing can say
today, and which the tools of an MCP server need (step 58c).

## A default for the plain `text`

The other half of the request. Giving every `text` a maximum in silence would
change what existing models mean, and qed's own metamodels hold texts of any
length. A model may state its own default instead, in one sentence:

```text
A text has at most 200 characters unless it says otherwise.
```

## Steps

- **59a, done.** The catalogue; the kinds as types of attributes and
  parameters; expansion; the documentation of each kind generated from it. A
  kind and a text format turned out to be one thing: a kind is a format that may
  also have a length and a mark, so `TextFormat` grew instead of a second
  metaclass, and the catalogue is written in the language (`An EmailAddress is
  text of …, personal data.`), not as instances. The IR says of each value which
  parts it states itself (`NamedKind`), so that it is printed as written without
  the catalogue, and the gate checks the rest against the kind (R.Kind).
- **59b, done.** Suggestions: the warning `Gen.TextMaximum` names the kind an
  attribute's name points to; `qed fix` never applies it alone.
- **59c, done.** The sentence for a model's own default, applied where neither the
  text, its kind nor its format bounds it.
- **59d, done with 59a.** Kinds of a project's own, declared once and used by its
  models: `A TaxCode is text of exactly 16 characters …, personal data.`
- **59e.** Kinds in generated forms and interfaces (step 51): the right keyboard
  and field for a phone number.
