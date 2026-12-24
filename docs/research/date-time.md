# Times: moments and dates (2026-12-24)

Services record when things happen: a document carries the time it was
created and the time it last changed, a booking a start and an end, an
invoice the day it is due. Until now a model could only write these as
texts, with no check that they are times at all. This note records the
design of times in qed's language.

## What is needed

1. A type for an instant, and one for a day of the calendar: they are
   different things (an instant has a time zone problem, a day has not;
   "the 24th" is a day everywhere, while "09:30" is not an instant).
2. One representation on every target and in the canonical JSON, so that a
   value means the same thing everywhere.
3. Comparisons in conditions and queries, and ordering of query answers.
4. Every target either stores times properly or refuses them with a reason.

Arithmetic on times (durations, "30 days after the start", the current
time) is left for a later step.

## What the standards have

| Language | Time types |
| --- | --- |
| UML 2.5 | none among its primitive types (Boolean, Integer, Real, String, UnlimitedNatural); `TimeExpression` and `TimeEvent` are for behaviour, not values |
| fUML 1.5 | the same primitive types; time only through events |
| Alf 1.1 | the same: no date or time type in the standard model library |
| OCL 2.4 | none |
| SysML v2 | the library `ISO8601DateTime` (`Time::Iso8601DateTime`), a string in ISO 8601 form, and `DateTime` as an attribute of a clock |
| JSON Schema | `"format": "date-time"` (RFC 3339) and `"format": "date"` |
| PostgreSQL | `timestamptz` (an instant, stored in UTC) and `date` |

qed's semantics stay a subset of fUML and Alf: a time is a value that
compares and orders, as SysML v2's ISO 8601 strings do, with nothing else.
An Alf export refuses it (Alf has no type to write it in); an OCL export
writes it as its ISO 8601 `String`, whose order is the order of the times.

## Candidates for the words

| Option | For | Against |
| --- | --- | --- |
| `time` | the everyday word | `measure in seconds` is already "time" (a dimension of units), `time in state` and `time passes` are words of timed transitions; ambiguous between a time of day and an instant |
| `timestamp` | known to developers | a database word, not a business one; one word for what is two (the instant and its record) |
| `date and time` | plain | two words joined by `and`, which joins conditions and list bounds; a prefix (`date`) of another type |
| `instant` | the physicist's and `java.time`'s word | reads as an adjective (`an instant reply`) |
| `moment` | one word, a noun, plainly an instant (`the moment of creation`); no other use in the language | rarer in software |

`moment` for an instant in UTC, and `date` for a day of the calendar: one
word each, one canonical spelling each, both nouns that read in a sentence
(`- created: moment`, `- due: date`). Neither is a reserved word: an
attribute may be called `delivery date`, as one may be called `text`.

## Comparisons

The comparisons of numbers read badly on times (`the end is greater than
the start`). Times get their own words, which read as English does:

```
Rule "a booking ends after it starts" for a Booking:
  the end is after the start.
```

| Written | Means |
| --- | --- |
| `the end is after the start` | strictly later |
| `the start is before the end` | strictly earlier |
| `the day is equal to the wanted`, `is not equal to` | the same time |

`is before` and `is after` take two moments or two dates, never a moment and
a date, a time and a number, or a time and a text; numbers keep `is less
than` and `is greater than`, which in turn do not take times. So each
comparison has one spelling, and the gate's typing rule (`E.*`, the rule of
the expression's place) says which: `"is before" cannot combine moment and
date`. In the IR they are the operators `Earlier` and `Later` (the names
`Before` and `After` are taken: `the X before the event` is an expression).

The grammar stays LR(1): `before` and `after` are new comparison words after
`is`, where only `equal`, `not`, `greater`, `less`, `at`, `present` and the
compact comparisons could come; `the X before the event` follows a value,
never `is`.

"At or before" is `not (the end is after the start)`, or an equality joined
with `or`: no new words for it yet.

## Ordering

`ordered by the created` orders by a moment or a date, earliest first;
`, highest first` puts the latest first. "Latest first" would read better on
times, but the printed form would then depend on the key's type: left open.

## Representation

| Where | Moment | Date |
| --- | --- | --- |
| canonical JSON, wire | ISO 8601 in UTC with a `Z`: `2026-12-24T09:30:00Z` | `2026-12-24` |
| `python-firestore` | a timezone-aware `datetime` in UTC, stored as a Firestore timestamp | a `date`, stored as its ISO 8601 text (whose order is the order of the days) |
| `python-mcp` | a `datetime` (pydantic: `format: date-time`), checked to be in UTC | a `date` (`format: date`) |
| `rust-axum` | `chrono::DateTime<Utc>` | `chrono::NaiveDate` |
| `sql-postgres` | `timestamptz` | `date` |
| fixed-size targets (`c-embedded`, `verilog`, `rust-no-std`, `wasm-component`) | refused: no clock or calendar; count time in a unit (`measure in seconds`) | refused |
| Alf export, metamodels | refused | refused |

A moment in another zone is refused at the boundary rather than converted:
the caller says which instant it means.

For `rust-axum`, `chrono` (with `serde`, and `tokio-postgres`'s
`with-chrono-0_4`) is added to the generated service's `Cargo.toml` only
when the model holds a time, as `regex` is for text formats. A validated
newtype over `String` would have kept the dependency list as it is, but a
text column cannot hold a `timestamptz`, and the service would have parsed
ISO 8601 itself; `chrono` is what `tokio-postgres` binds to the two column
types, and the Rust target model spells the types (`- moments:
"DateTime<Utc>"`, `- dates: "NaiveDate"`), so no cartridge hard-codes them.

## Open

- `initially the moment of creation` and the moment of the last change: an
  expression for "now", which the gate must treat as unknown and every
  target must take from one clock per write.
- Literals of times in models and instances (`initially 2026-01-01`).
- Durations and arithmetic (`30 days after the start`).
- `latest first` in orderings.
