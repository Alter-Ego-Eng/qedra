# qed's languages as grammar models

The grammar of models (`.tuml`), patches (`.tpatch`) and transformations, one
module per file, in the EBNF that `qed grammar` reads and writes (the printing
grammars of `model/self/grammars.tuml`, step 54a). This is the normative
grammar: `crates/model/src/grammar/modules.rs` reads these files, and every
export (`qed grammar model|patch|transformation --format ebnf|gbnf|lark|bnf`),
check and certificate comes from them (step 56).

A module names the rules of other modules it refers to before its first rule,
`? uses value, factor ?`: its joins. `qed grammar NAME --check` refuses a
reference to another module's rule that is not among them. Two parts are
written out from Rust tables, so that each has one source:
`? accepted phrases ?` (the phrases read as a canonical comparison,
`tuml::fix::TOLERATED`) and `? time units ?` (`tuml::names::UNITS`). The heads
of patches, their operations (whose names come from the model a patch
changes) and target models are still written in Rust
(`crates/model/src/grammar/modules/`).

The parser (`crates/model/src/tuml/syntax`) is hand-written and follows the
same modules (roadmap step 56b: parsers from these grammars).

## Lexical rules

| Terminal | Is | Used for |
| --- | --- | --- |
| `UPPER` | `[A-Z][A-Za-z0-9]*` | names of classes, enumeration values, states, state machines, associations |
| `LOWER` | `[a-z][a-z0-9]*`, not a word of the language | the words of attribute, parameter and event names |
| `NUMBER` | `[0-9]+ ("." [0-9]+)?` | a `.` is part of a number only when a digit follows |
| `STRING` | `'"' { char \| '\"' \| '\\' } '"'` | texts |
| `DESCLINE` | a line whose first non-space character is `>` | descriptions: free Markdown, kept verbatim |

- Whitespace and line breaks only separate tokens. Markdown presentation is
  layout too: `#` to `######` and a space at the start of a line, `*` and a
  space at the start of a line (the same as `-`), and `*`, `**`, `***`, `_`,
  `__`, `` ` `` around whole words, balanced on one line. Markers inside a
  word are errors.
- A name is one or more `LOWER` words (`item count`), lowerCamelCase in the IR
  (`itemCount`); it ends before `followed by`. The words a name may not use
  are the language's own: `qed language` lists them
  (`model/self/language.tuml`).
- In a transformation, a name ends at a word of the transformation
  language (`STOP` in `crates/model/src/tuml/transformation.rs`: `with`,
  `by`, `first`, `distinct` and others), except that `by` is part of a
  name when `of` follows it (`the satisfied by of the requirement`): after
  `followed by`, `identified by` and `sorted by` comes a value, which never
  starts with `of`.
- In a formula (step 57), a function's name and its `(` are one token
  (`min(`), and a run of superscript digits, after an optional `⁻`, is one
  exponent (`²`, `⁻¹`); `-` is a minus sign on the line of the value before
  it, and the start of an item otherwise.
