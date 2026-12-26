# Kinds of text

An email address has at most 254 characters, one `@`, and is about a person. A
careful modeller writes that each time; a **kind of text** says it once, and an
attribute or a parameter names the kind where its type goes:

```tuml
Model Contacts, version 1.

A TaxCode, also called FiscalCode, is text of exactly 16 characters, personal data.
> The code the tax office knows a person by.

A Customer has:
  - name: person name
  - email: email address
  - office email: optional email address of at most 100 characters, not personal data
  - tax code: tax code
  - notes: long text

Query customers by code with wanted (tax code):
  each Customer such that the tax code is equal to the wanted.
```

qed ships the kinds in the [catalogue](../reference/kinds-of-text.md), among them
`person name`, `email address`, `phone number`, `postal address`, `password`,
`web address`, `title`, `long text`, `country code` and `currency code`. A model
names them without declaring anything.

## Saying otherwise

A kind is a default. What a value says for itself, after the kind, replaces what
the kind says, and the rest stays:

| Written | Holds |
| --- | --- |
| `email address` | at most 254 characters, the format of an address, personal data |
| `email address of at most 100 characters` | at most 100, the rest as the kind says |
| `email address written as a CompanyEmail` | another format |
| `email address, not personal data` | no mark: the address of an office, not of a person |

## A kind of your own

`A NAME is text`, then at least one of a length, a pattern (`written as …`, see
[Text formats](text-formats.md)) and a mark (`, personal data` or `, secret`).
Its name is written in capitals where it is declared, and in lowercase words
where it is used: `A TaxCode is text …`, `- code: tax code`.

A model that declares a kind with the name of a shipped one uses its own:
`A PersonName is text of at most 40 characters.` changes `person name` in that
model, and in the models that use it.

## The texts that say nothing

A model may state, once, the most characters of the texts that say nothing
themselves:

```tuml
Model Notes, version 1.

A text has at most 200 characters unless it says otherwise.

A Note has:
  - line: text
  - body: text of at most 9000 characters
  - author email: email address
```

`line` holds 200 characters at most, and so does a plain `text` parameter. A
text with a length of its own, by its kind or by a format that bounds it, keeps
it. Nothing has a maximum unless the model says so: without this sentence, a
plain `text` has none, and generating for a target that takes texts from outside
warns (`Gen.TextMaximum`). The sentence is about the model it is in, not about
the models it uses. A patch adds it with `Add:` and changes it with `Replace:`.

## What qed does not do

- **It does not guess.** `name: text` stays a plain text: `name` may be a ship's.
- **It hides nothing.** The documentation page (`qed render`) lists each kind a
  model names with all it says, and the IR holds it, marked as shipped.
- **It does not judge names.** A `person name` has a length and no format: no
  check that it has two words, a capital or Latin letters.

The length, the format and the mark reach the gate, the proofs and the
generators as if the model had written them. The gate checks that they are the
kind's wherever the value does not state its own (`R.Kind`), so that a mistake
in reading a kind cannot pass unseen.

A shipped kind is part of the meaning of every model that names it: a change to
one is a breaking entry of the changelog.
