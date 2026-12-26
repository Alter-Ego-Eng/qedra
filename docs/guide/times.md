# Times: moments and dates

When a document was created, when a booking starts, the day an invoice is
due: two built-in types say it, so every target stores and checks a time as
a time, not as a text that happens to look like one.

```tuml
Model Bookings, version 1.

A Room has:
> A room that can be booked.
  - number: identifier
  - opened: date

A Booking has:
> A room booked from a start to an end.
  - code: identifier
  - created: moment
  - start: moment
  - end: moment
  - day: date
  - cancelled: optional moment

Rule "a booking ends after it starts" for a Booking:
  the end is after the start.
> No booking ends before it starts, or when it starts.

Query later bookings with earliest (moment):
  each Booking such that the start is after the earliest, ordered by the start.
> The bookings that start after a moment, the earliest first.

Query day bookings with wanted (date):
  each Booking such that the day is equal to the wanted, ordered by the created, highest first.
> The bookings of a day, the last made first.
```

| Written | Holds | In JSON and on the wire |
| --- | --- | --- |
| `moment` | an instant, in UTC | ISO 8601 with a `Z`: `"2026-12-24T09:30:00Z"` |
| `date` | a day of the calendar, without a time or a zone | `"2026-12-24"` |

Both may be `optional` and in lists, as other values.

## Comparing times

| Written | Holds when |
| --- | --- |
| `the end is after the start` | the end is strictly later |
| `the start is before the end` | the start is strictly earlier |
| `the day is equal to the wanted`, `is not equal to` | the times are the same, or not |
| `ordered by the start` | answers from the earliest; `, highest first` from the latest |

`is before` and `is after` compare two moments or two dates. A moment with a
date, a time with a number or a text, or a time with `is less than` or `is
greater than` is refused by the gate (`E.RuleType`), which names the
comparison and the two types (`"is less than" cannot combine moment and
moment`): numbers and times each have their own comparisons. There is no arithmetic on times yet
(no durations, no "now"): see the [design note](../research/date-time.md).

## What the generators do

| Target | `moment` | `date` |
| --- | --- | --- |
| `python-firestore` | a `datetime` in UTC (`tzinfo=timezone.utc`; any other zone is refused), stored as a Firestore timestamp | a `date`, stored as `"2026-12-24"`, so that it orders and filters as days do |
| `python-mcp` | a pydantic `datetime` (`format: date-time` in the input schema), checked to be in UTC | a pydantic `date` (`format: date`) |
| `python-types` | a `datetime` in UTC; any other zone is refused | a `date`; a `datetime` is refused |
| `typescript-types` | a `Moment`: a text in UTC, to the microsecond; any other zone is refused | a `Day`: a text |
| `rust-axum` | `jiff::Timestamp` | `Date`, of the service's own `src/date.rs`: a day is read as `2026-12-24` and in no other way, so a time sent with it is refused, not dropped |
| `sql-postgres` | `timestamptz` | `date` |
| fixed-size targets (`c-embedded`, `verilog`, `rust-no-std`, `wasm-component`) | refused: no clock or calendar; count time in a unit (`measure in seconds`), set from an event | refused |
| `qed export --alf` | refused: Alf has no type for times | refused |
| `qed export --ocl` | refused: OCL has no type for times | refused |

`rust-axum` adds `jiff` (with `serde`) and the `with-jiff-1` feature of
`tokio-postgres` to the service's `Cargo.toml` only when the model holds a
time; the Rust target model (`model/targets/rust.tuml`) spells the types.
