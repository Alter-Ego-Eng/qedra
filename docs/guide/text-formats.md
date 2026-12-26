# Text formats

A run id such as `H-01`, a workspace path or a grade is not just any text:
it has a shape. A **text format** states the shape once, by name, and
attributes and parameters say they are `written as` it. A text can also
state its fewest characters, and a list its fewest values. The gate checks
the formats, and the generators enforce them where the values arrive: the
Python MCP server, the Firestore store, the Rust service and the PostgreSQL
schema.

```tuml
Model Runs, version 1.

A RunId is text written as an uppercase letter then "-" then 2 digits.
> A run of the bench: `H-01`, `K-42`.

A Path is text written as 1 to 64 letters or digits or characters of "_.-" then any number of ("/" then 1 to 64 letters or digits or characters of "_.-").
> A path in the workspace, relative to its root: `cases/beam/mesh.inp`.

A Grade is text written as ("S235" or "S275" or "S355") then an optional ("JR" or "J0" or "J2").
> A structural steel grade.

A Run has:
> One run of a study.
  - run id: text written as a RunId
  - designation: text of at least 3 and at most 40 characters
  - checksum: text of exactly 64 characters
  - folder: text of at most 200 characters written as a Path
  - grades: list of at least 1 and at most 20 text written as a Grade

State machine Life for a Run:
  - states: Planned (initial), Done (final)
  - on finish with note (text of at least 1 and at most 80 characters), Planned becomes Done
```

## Writing a format

`A NAME is text written as PATTERN.`, then a description. The pattern is
read from left to right, its parts joined by `then`:

| Written | Matches |
| --- | --- |
| `"-"` | the text in quotes, as it is |
| `a digit`, `a letter`, `an uppercase letter`, `a lowercase letter`, `a character` | one character of that kind (a character is anything but a new line) |
| `characters of "_.-"` | one of the characters in quotes |
| `letters or digits or characters of "_.-"` | one character of any of these kinds; the characters in quotes come last |
| `2 digits`, `1 to 64 letters` | exactly so many, or between so many |
| `at least 1 digit`, `at most 3 letters` | so many or more, so many or fewer |
| `one or more digits`, `any number of letters` | one or more, zero or more |
| `an optional "-"` | the part or nothing |
| `("/" then 1 to 64 letters)` | a group of parts, repeated as one |
| `("S235" or "S275")` | one of several alternatives, only in parentheses |

The whole text must match: a format never matches a part of a text. A count
before characters takes the plural (`2 digits`), `a` or `an` the singular. A
group holds parts joined by `then` or alternatives joined by `or`, never
both: put one in parentheses inside the other. Characters come last among
the alternatives of a group, `("-" or a digit)`, since `or` after characters
adds a kind of characters: `(digits or letters)` is one part.

A format is a regular pattern in the strict sense: no back references and no
look-around, so every target checks it in time linear in the length of the
text (`regex` in Rust, RE2-style engines). It is written as a regular
expression by one function, `qed_cartridge_api::pattern`, in the subset that
Python, Rust, PostgreSQL and JSON Schema read alike.

## Lengths and list sizes

| Written | Meaning |
| --- | --- |
| `text of at most 40 characters` | 40 characters or fewer |
| `text of at least 3 characters` | 3 characters or more |
| `text of at least 3 and at most 40 characters` | between 3 and 40 |
| `text of exactly 64 characters` | 64 characters, not `at least 64 and at most 64` |
| `text written as a RunId` | the whole text matches the format |
| `list of at most 8 …` | 8 values or fewer (N at least 2; one value is `optional`) |
| `list of at least 1 and at most 20 …` | between 1 and 20 values |
| `list of exactly 3 …` (parameters) | 3 values |

`one or more` stays the way to write a list of at least one value without a
most, and `optional` a list of at most one: `list of at least 1` and `list
of at most 1` are refused with that hint. A list parameter always states its
most values.

## What the gate checks

| Rule | Refuses |
| --- | --- |
| `S.Format` | a format with an empty group, an empty count (`at most 0`), a range written backwards (`5 to 2`), or a name used twice |
| `R.TextBounds` | fewest characters above the most |
| `R.Format` | `written as` on something that is not a text, a format that is not declared, or a format no text of the stated length can match (its shortest text longer than the most characters, or its longest shorter than the fewest) |
| `R.ListMinimum` | fewest values above the most |

## What the generators do

| Target | Fewest characters | Format | Fewest values |
| --- | --- | --- | --- |
| `python-mcp` | pydantic `min_length`, and the contract | pydantic `pattern`, and `re.fullmatch` in the contract | `min_length` on the list |
| `rust-axum` | checked when the request arrives (422) | a function per format, `regex::Regex` | checked with the size |
| `python-firestore` | checked by every write (`has fewer than 3 characters`) | `re.fullmatch` by every write (`is not written as RunId`); a key's format is its pattern, in paths too | checked by every write |
| `python-types` | `MinLen`, checked when an object is made | a type of its own (`RunId`), and `re.fullmatch` when an object is made | `MinLen` on the list |
| `typescript-types` | `shortest`, checked when an object is made | a type of its own (`RunId`), whose function matches the whole text | `shortest` on the list |
| `sql-postgres` | `CHECK (char_length("c") >= N)` | `CHECK ("c" ~ '^(?:…)$')` | `CHECK (cardinality("c") >= N)` |
| fixed-size targets | refused: they store no texts | refused | refused, with the reason |

PostgreSQL counts repetitions up to 255: a format with a larger count is
refused for `sql-postgres`, with the hint to write `one or more` and bound
the length instead. A list of texts with a format is refused there too,
until the schema checks each value of an array.

A length, a format and a mark that go together are said once as a [kind of
text](kinds-of-text.md); qed ships some, such as `email address`.

The design and its alternatives are in
[research/text-formats.md](../research/text-formats.md).
