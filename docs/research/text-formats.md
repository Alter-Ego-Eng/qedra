# Text formats: what a text may contain (2026-12-24)

A model could say how long a text is (`text of at most 80 characters`) but not
what it may contain. Engineering tools exposed as services need more: a
workspace path, a run id such as `H-01`, a steel grade such as `S355` are
strings with a shape, and a security layer refuses the others before they
reach a file system, a shell or a query. This note records the design of
text formats in qed's language.

## What is needed

1. Bounds on texts on both sides: a minimum, a maximum, or an exact length.
2. A shape: a pattern the whole text must match.
3. Bounds on lists on both sides: `list of at least 1 and at most 20`.
4. Every target enforces the same thing: a pydantic `Field`, a request
   validator, a database `CHECK`, or a refusal that says why.

## Candidates for the shape

| Option | For | Against |
| --- | --- | --- |
| A regular expression literal, `matching "[A-Z]-[0-9]{2}"` | short, known to developers, copied verbatim | unreadable for most readers; dialects differ (POSIX, ECMA, Python, Rust); easy to write something one engine refuses |
| A pattern in words, declared once by name | readable, reviewable, one definition for many attributes and parameters, the generator writes each dialect | a small grammar to define and print |
| Character classes only (`letters and digits`) | trivial | cannot say `H-01` or a path |

qed's models are read by people who are not developers, and every construct
has one canonical spelling. The words win, if they stay a regular language
that every target can decide in linear time. They do: the words below are
the regular expressions without back references, look-around, anchors or
laziness, which is the subset that RE2, Rust's `regex`, PostgreSQL's ARE,
Python's `re` and ECMAScript all decide with the same meaning.

## The language

A format is declared once, by name, and referred to by attributes and
parameters:

```
A RunId is text written as an uppercase letter then "-" then 2 digits.
> A run of the solver: its series letter and a number.

A Grade is text written as an uppercase letter then 3 digits.

A WorkspacePath is text written as 1 to 64 letters or digits or characters of "_-." then any number of ("/" then 1 to 64 letters or digits or characters of "_-.").
```

```
- run: text of exactly 4 characters written as a RunId
- path: text of at least 1 and at most 255 characters written as a WorkspacePath
```

A pattern is a sequence of parts joined by `then`; each part is

- a text in quotes, matched as written: `"H-"`;
- characters of the kinds `digit`, `letter`, `uppercase letter`,
  `lowercase letter` and `character` (any character but a line break), or
  among the characters of a text (`character of "_-."`), joined by `or`;
- a group in parentheses: parts joined by `then`, or alternatives joined by
  `or`, never both (as `and` and `or` in conditions); characters come last
  among the alternatives, since `or` after characters adds a kind: so the
  next word always decides, and the grammar stays LR(1) without conflicts;

with how many times it comes before it:

| Words | Times | Regular expression |
| --- | --- | --- |
| `a digit`, `"H-"`, `(…)` | once | `[0-9]` |
| `an optional digit` | 0 or 1 | `[0-9]?` |
| `any number of digits` | 0 or more | `[0-9]*` |
| `one or more digits` | 1 or more | `[0-9]+` |
| `3 digits` | exactly 3 | `[0-9]{3}` |
| `1 to 3 digits` | 1 to 3 | `[0-9]{1,3}` |
| `at least 2 digits` | 2 or more | `[0-9]{2,}` |
| `at most 3 digits` | 0 to 3 | `[0-9]{0,3}` |

Letters are the 26 letters of the Latin alphabet, in either case, and digits
`0` to `9`, the same on every target: no locale or Unicode tables decide
what a format accepts. A format matches the whole text.

## Lengths

`text of at least 3 characters`, `text of at least 3 and at most 40
characters`, `text of exactly 64 characters`. Equal bounds are written with
`exactly`, and `at least 3 and at most 3` is refused with that hint, so that
each length has one spelling. Lists take the same words: `list of at least
2 integer`, `list of at least 1 and at most 20 Tag`, `list of exactly 3
integer`; `list of at least 1` is `one or more`.

## What the gate checks

- A pattern is well formed: a text in quotes and a list of characters are
  not empty, a repetition is at least once at most and never fewer than
  zero, a group has two parts or alternatives or more (rule `S.Format`).
- A format is used only on a text and named by its declaration; the
  shortest and the longest text a pattern matches are computed (the longest
  may be unbounded), and a pattern that no text within the stated lengths
  can match is refused: `exactly 4 characters` with a pattern of at least 5
  (rule `R.Format`). Deciding whether *some* text of a given length matches
  is cheap only through those two numbers: a pattern whose lengths have gaps
  (`"ab" or "abcd"` with `exactly 3 characters`) is not refused, which is
  sound but incomplete.
- A minimum length is at least 1 and not above the maximum (`R.TextBounds`);
  a list parameter's minimum is at least 1 and not above its maximum
  (`R.ListMinimum`).

## What the generators do

Each target receives the pattern in its own dialect from one function
(`qed_cartridge_api::pattern`): characters escaped where they are special,
classes as bracket expressions (`[A-Za-z0-9_.-]`), groups as `(?:…)`, which
all five engines read alike.

| Target | Lengths | Format | Lists |
| --- | --- | --- | --- |
| `python-mcp` | `Field(min_length=, max_length=)`; `contract.py` checks again | `Field(pattern=)`, `re.fullmatch` in `contract.py` | `Field(min_length=)` on the list |
| `rust-axum` | checked in the request validation | `regex::Regex`, anchored | checked in the request validation |
| `sql-postgres` | `CHECK (char_length(c) >= n)` | `CHECK (c ~ '^(?:…)$')` | — |
| fixed-size targets | refused | refused, with the reason | refused |

## References

- Russ Cox, *Regular Expression Matching Can Be Simple And Fast*, 2007,
  <https://swtch.com/~rsc/regexp/regexp1.html>: why back references are
  excluded (linear-time matching by automata).
- RE2 syntax, <https://github.com/google/re2/wiki/Syntax>.
- PostgreSQL, *POSIX Regular Expressions* (ARE),
  <https://www.postgresql.org/docs/current/functions-matching.html>.
- JSON Schema, *Regular Expressions*,
  <https://json-schema.org/understanding-json-schema/reference/regular_expressions>.
- Pydantic, *Fields: string constraints*,
  <https://docs.pydantic.dev/latest/concepts/fields/#string-constraints>.
