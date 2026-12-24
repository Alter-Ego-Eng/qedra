# Constructions from other controlled languages (2026-12-13)

What qed's `.tuml` could take from five English-like languages: Attempto
Controlled English (ACE), Inform 7, PENG / PENG Light, Gherkin and
AppleScript. Each proposal is checked against qed's hard constraint: **one
reading per sentence**, decided by a non-backtracking parser plus types;
anything else is refused with the reason and the way to say it. Proposals
that step 31 of the [roadmap](../roadmap/31-natural-language.md)
already plans are marked **(31)**; the rest are new.

Examples of proposed syntax are in `text` blocks, not `tuml` blocks: they do
not parse yet, and `crates/model/tests/docs.rs` parses every `tuml` block in
`docs/`.

Layers named below: **parser** (`crates/model/src/tuml`, grammar in
`model/grammar/qed/`), **language model** (`model/self/language.tuml`,
`qed language`, the Lean language gate), **IR** (`model/self/qed.tuml`),
**Lean gate**, **review/paraphrase** (`qed review`, the planned `qed
explain`), **editor** (`qed lsp`, `complete`).

## 1. Attempto Controlled English (ACE)

### Summary

ACE (University of Zurich, Fuchs, Kaljurand, Kuhn) is a subset of English
with a fixed **construction** grammar and a published set of
**interpretation rules**: where English is ambiguous, ACE picks one reading
by rule, and the parser APE reports which reading it chose by paraphrasing
the text back. Texts map to Discourse Representation Structures (DRS), then
to first-order logic or OWL. APE returns structured errors and warnings
(sentence, word, problem, suggestion).

- Construction rules: <https://attempto.ifi.uzh.ch/site/docs/ace_constructionrules.html>
- Interpretation rules: <https://attempto.ifi.uzh.ch/site/docs/ace_interpretationrules.html>
- Documentation index (DRS report, verbaliser): <https://attempto.ifi.uzh.ch/site/docs/>
- APE source (LGPL): <https://github.com/Attempto/APE>
- Kuhn, "A Survey and Classification of Controlled Natural Languages",
  Computational Linguistics 40(1), 2014: <https://aclanthology.org/J14-1005/>

Interpretation rules worth knowing (from the page above): prepositional
phrases attach to the verb, not the noun; a relative clause attaches to the
noun right before it, and coordination inside it repeats the pronoun (`a
card that is valid and that has a code`); `and` binds tighter than `or`,
`, and` looser than `or`; `a` is existential, `every` universal; plurals are
collective by default and `each of` makes them distributive; a pronoun
refers to the most recent accessible agreeing noun phrase; a definite noun
phrase with no antecedent introduces a new object; noun phrases under
negation, `if`, `every` or a modal are not accessible afterwards; an
`of`-phrase after a coordination scopes over all of it.

### Worth adopting

**A1. Distributive `each of` over lists.** Today a list compared with a
number is its count (metonymy, 31). A list compared with a list element's
type is not read at all. Add `each of`:

```text
Rule "readings in range" for a Sampler:
  each of the readings is at most 1000.
```

Reads as `for each reading of the readings, the reading is at most 1000`.
One reading: `each of L` is always distributive and needs a list; a bare
plural is never distributive (it stays the count metonymy, or is refused
with the hint `each of the readings`). Layers: parser, language model
(long form for `qed fmt --canonical`); IR and Lean unchanged.

**A2. Variables in apposition for two elements of one kind.** Pairs (31a)
and joins need two names for elements of the same list. ACE writes `a card
X`; qed can do the same with a capital letter after the element noun:

```text
Rule "roads connect" for a Map:
  for each road A, there is a road B such that the end of A is equal to the start of B.
```

One reading: a variable is one capital letter, declared once by apposition
in a quantifier, scoped to that quantifier; reusing it, or declaring it
where it is already visible, is an error. `its` stays the innermost
quantifier. Inside the scope, `the road` is refused when two road variables
are visible ("say A or B"). Layers: parser, IR (named binders already exist
for quantifiers), Lean unchanged.

**A3. An explicit table of interpretation rules, and a paraphrase that
shows them.** ACE's strength is that its choices are published and
visible. qed already has right-associated subordinates, the innermost-`its`
rule, relative attachment to the nearest noun (31b) and metonymies (31).
Collect them as one numbered list in the guide, each with the rule ID the
review cites, and have `qed explain` (planned in `docs/guide/cli.md`) print
the long form with parentheses and resolved references, in the style of
the APE paraphrase:

```text
for each place, its name is reachable from the home …
  = for each place P of the places, (the name of P) is reachable from (the home of the Map) …
```

Layers: review/paraphrase, language model (each rule listed with its long
form), editor (hover).

**A4. Warnings that name the choice.** APE warns when it made a choice the
writer may not have meant. qed's tolerant reading already reports
rewrites. Add hints (not errors) where a closed-list interpretation fired:
`hint: "the pump is Running" read as "the state of the Life of the pump is
Running" (metonymy M.State)`. Layer: parser diagnostics, `qed rules`.

### Avoid

- **Silent defaults that differ from plain English:** collective plurals by
  default, `a` in a condition as existential, an `, and` that changes
  precedence by a comma. Readers do not see a comma's precedence. qed keeps
  refusing mixed `and`/`or` without parentheses.
- **A definite phrase with no antecedent introducing a new object** (`the
  bank`). qed's article rule (31) makes it an error with the hint `a`/`an`.
- **Recency-based pronoun resolution.** It depends on the distance between
  words and breaks when a sentence is edited. qed's `its` is structural
  (innermost quantifier), which survives patches. Do not add `it`, `he`,
  `they`.
- **`of` scoping over a coordination** (`the name of the a and the b`):
  refuse it, and suggest repeating `the name of`.
- **An open content lexicon** (any noun, any verb). qed's words come from
  the model's own declarations; that closed vocabulary is what keeps
  completion exact.

## 2. Inform 7

### Summary

Inform 7 (Graham Nelson) writes interactive fiction as English assertions:
kinds (`A fruit is a kind of thing.`), properties (`A door can be open or
closed. A door is usually closed.`), relations with author-defined verbs,
adjectives defined by conditions, descriptions used as values (`the number
of open doors`), rulebooks, `Instead of` rules, tables, and `Understand`
lines for player input.

- *Writing with Inform*, e.g. §6.4 Defining new adjectives:
  <https://ganelson.github.io/inform-website/book/WI_6_4.html>; §13.9
  Defining new assertion verbs:
  <https://ganelson.github.io/inform-website/book/WI_13_9.html>; chapters
  16 (tables), 17 (Understanding), 19 (rulebooks) in the same book.
- Source (Artistic License 2.0): <https://github.com/ganelson/inform>

### Worth adopting

**I1. Adjectives defined by a condition.** `Definition: a supporter is
occupied if something is on it.` In qed, a named true/false derived value
read as an adjective:

```text
A Tank is full if the level is equal to the capacity.
> Nothing more can be poured in.

Rule "full tanks are closed" for a Tank:
  if the tank is full, the valve is Closed.
```

One reading: the adjective is a lower-case word declared once per class;
the language gate checks it is no attribute, derived value, enumeration
value or state name of that class (states and values are capitalised, so
case already separates them); `is full` after a noun of that class is the
only place it is read. `is not full` is its negation. Inform's `rather
than` (`empty rather than non-empty`) declares an antonym: adopt it only
if both words are declared, never by prefix. Layers: parser, IR (a derived
value of type boolean plus an adjective name), language model; Lean reuses
derived values (`E.DerivedOrder`, `E.DerivedType`).

**I2. Descriptions as values: counting and choosing with adjectives and
relative clauses.** `the number of open doors`. With I1 and 31b:

```text
Rule "at most two pumps running" for a Station:
  the number of pumps of the pumps that are Running is at most 2.
Rule "some tank has room" for a Plant:
  the number of full tanks of the tanks is less than the number of the tanks.
```

One reading: a pre-noun adjective must be a declared adjective of the
list's element class; the relative clause attaches to the nearest noun
(31b); `the number of` takes one list phrase. Gives OCL's
`select(...)->size()`. Layers: parser, IR (count over a filtered list:
existing quantifier filter), Lean (a filtered `List.length`).

**I3. Associations read as verbs.** `The verb to sport means the wearing
relation.` qed associations already have verb-like names (`Association
Places`). Let the declaration give the verb, then use it in conditions:

```text
Association Places, read "a Customer places an Order":
  - customer: Customer
  - orders: list of Order

Rule "big customers" for a Customer:
  the number of orders that the customer places is at most 50.
```

One reading: the verb's forms (`places`, `place`, `is placed by`, `are
placed by`) are listed in the declaration, not inflected by a heuristic;
the language gate checks no two associations share a form and no form is a
word of the language. The subject and object are decided by the end types;
an association between a class and itself must use the passive or the
role name (refused otherwise: "both ends are Roads; say `the start of`").
Layers: parser, IR (verb forms on the association), language model.

**I4. Two-valued properties as adjectives.** `A door can be open or
closed.` qed has booleans and enumerations; a boolean named by both
adjectives reads better than `the locked is equal to true`:

```text
A Door has:
  - open or closed, initially closed
```

Then `the door is open`, `set the door to closed`. One reading: both words
declared together; they are exclusive by construction (an IR boolean). No
`usually`: an initial value is a value, not a default that other sentences
may override. Layers: parser, IR (boolean with two labels), generators
(field name from the first word).

**I5. Tables of constants.** Inform tables hold data that rules look up.
Embedded models need calibration tables:

```text
Table of limits:
  | mode    | maximum rate |
  | Normal  | 400          |
  | Bolus   | 900          |

Rule "rate within the mode's limit" for a Pump:
  the rate is at most the maximum rate of the row of limits whose mode is the mode.
```

One reading: the lookup column must be declared unique (checked by the
gate with 31a pairs), the key's type must match, and every enumeration
value must have a row (or the lookup is refused as partial). Layers:
parser, IR (constant table), Lean (decidable lookup), cartridges (C
`const` arrays, Rust `match`, SystemVerilog `case`). Higher cost.

### Avoid

- **Assertions that create things.** In Inform, a typo in `The cat is on
  the mat` creates a `mat`. qed declares every element by a declaration
  sentence; a sentence in a rule never declares anything.
- **`is` as both assertion and condition**, decided by context. qed keeps
  conditions and effects apart (`then`, passive only after `then`, 31).
- **Rule ordering by specificity** (`Instead of` rules ordered by how
  specific their descriptions are). The order is hard to predict and to
  review. qed's rivals and the first-case-wins rule of conditional values
  are explicit; keep any ordering written, never inferred.
- **`usually`/defaults that later sentences override**: one fact in two
  places. Every value has one declaration.
- **Names containing grammar words** (`bread and butter`, `the box with a
  lid`) that Inform must guess about. qed's names are checked against the
  words of the language (`L.Canonical`); keep refusing such names.
- **`Understand` (free input mapped to actions)**: belongs to a
  presentation layer, not the PIM.

## 3. PENG and PENG Light (Rolf Schwitter)

### Summary

PENG (Processable English) is a controlled language parsed incrementally
by a chart parser while the author types. Its **look-ahead editor** shows,
after every word, the categories and words that may come next, including
the anaphoric expressions that may refer back to earlier noun phrases;
after each sentence it shows a **paraphrase** in which resolved references
are made explicit. PENG Light has a bidirectional grammar (the same
grammar parses and generates) and translates to first-order logic; PENG^ASP
targets answer set programming.

- Schwitter, Ljungberg, Hood, "ECOLE: A Look-ahead Editor for a Controlled
  Language", EAMT-CLAW 2003: <https://aclanthology.org/2003.eamt-1.17.pdf>
- Guy, Schwitter, "Architecture of a Web-based Predictive Editor for
  Controlled Natural Language Processing", CNL 2014:
  <https://arxiv.org/abs/1408.0016>
- Schwitter, CLAW 2006 paper:
  <https://aclanthology.org/www.mt-archive.info/CLAW-2006-Schwitter.pdf>
- Not opened (paywalled): "Working for Two: A Bidirectional Grammar for a
  Controlled Natural Language" (AI 2008); White, Schwitter, "An Update on
  PENG Light" (ALTA 2009).

### Worth adopting

**P1. Look-ahead that lists referents, not only words.** qed's `complete`
already lists what the grammar allows (`expected_at`). Extend it so that
where a noun phrase may stand, it lists the phrases in scope: the
quantified elements (`the place`, `its`, variables from A2), the event's
parameters, the class's attributes, derived values and adjectives (I1),
each with its type, filtered by the type the position needs (`is at most`
wants a number). Layers: editor, `complete` (MCP), parser (`expected_at`
returns typed referents).

**P2. Live paraphrase with resolved references.** Show the long form of
the sentence under the cursor as an inlay or hover: `its [= the road's]
length`, `the pump is Running [= the state of Life]`, `R unless C [= C or
R]`. Same text as A3's `qed explain`, so one printer serves both. Layers:
editor (LSP inlay hints, hover), review.

**P3. One grammar, two directions.** PENG Light parses and generates from
one grammar. qed's printer is already the inverse of the parser (`qed fmt`,
the self-hosting fixed point); state the property and test it for every
step-31 construction: parse(print(IR)) = IR and print(parse(text)) = the
canonical text. Layers: language model, tests (property tests over the IR
fixtures).

**P4. Add a word while writing.** The PENG editors let the author add a
content word to the lexicon. In qed, an unknown name in a rule can offer a
quick fix that writes the `Add:` patch for an attribute of the right type
(inferred from the comparison), instead of only a misspelling correction.
Layers: editor, harness (patch generation), gate (the patch is gated as
usual).

### Avoid

- **Most-recent-noun anaphora** (as ACE, above): fragile under edits.
- **Forcing word-by-word menu authoring.** Experts and LLMs write whole
  lines; look-ahead must be a help, not the only way in. qed's parser
  already reports all errors with what was expected.

## 4. Gherkin

### Summary

Gherkin (Cucumber) writes behaviour examples as `Feature`, `Rule`,
`Background`, `Scenario` (or `Example`) with `Given`/`When`/`Then`/`And`/
`But` steps, `Scenario Outline` with `Examples` tables and `<placeholders>`,
data tables and doc strings, tags, and keywords translated into more than
70 languages (`# language: fr` on line 1). Step text is free; it is bound to
code by regular expressions, and duplicate or ambiguous step definitions
are errors at run time.

- Reference: <https://cucumber.io/docs/gherkin/reference/>
- Languages: <https://cucumber.io/docs/gherkin/languages/>
- Grammar and parsers (MIT): <https://github.com/cucumber/gherkin>

### Worth adopting

**G1. Examples as model sentences, checked by the gate.** qed derives
tests from the model (`qed conform`, simulator scenarios), but a person
cannot write an expected behaviour in the model. Add examples whose steps
are model sentences, not free text:

```text
Example "a bolus is refused near empty" for a Pump:
  - given the remaining is 40 and the state is Running
  - when bolus with amount 20
  - then the state is Running and the remaining is 40
> A bolus never empties the reservoir.
```

One reading: `given` is a conjunction of `attribute is value` (and the
state), `when` is one event with literal arguments, `then` is a rule
condition. The Lean gate decides it by running the transition function on
the given values (decidable, no proof search); every target replays it as
a conformance test. An example's object is valid only if the givens
satisfy the class's rules (else refused: "the givens break rule …").
Layers: parser, IR (example), Lean gate (evaluation), conformance and
cartridges (tests), requirements (an example can trace to a requirement).

**G2. Outlines with an Examples table.**

```text
Example "doses within limits" for a Pump:
  - given the remaining is <remaining>
  - when bolus with amount <amount>
  - then the remaining is <after>
  Examples:
  | remaining | amount | after |
  | 100       | 20     | 80    |
  | 40        | 20     | 40    |
```

One reading: placeholders are replaced textually before parsing, each row
is parsed as its own example, every column is used and every placeholder
has a column; a row that does not parse is reported with its row number.
Layers: parser, review (a table diff per row).

**G3. `Background` per class.** Givens shared by every example of a class
(`Background for a Pump: - given the state is Running`), merged before each
example; a given in both is refused, not overridden. Layer: parser.

**G4. `Rule` grouping.** Gherkin's `Rule` groups examples under the
business rule they illustrate. qed has rules and requirements already: let
an example name the rule it illustrates (`illustrating "within limits"`),
and the review show examples next to their rule. Layer: IR (reference),
review.

**G5. Data tables for list values in givens.** `given the readings are:`
followed by `| 10 | 20 | 30 |`, read as a list literal of the attribute's
type and bound. Layer: parser.

### Avoid

- **Free step text bound by regular expressions.** It is where Gherkin's
  ambiguity lives (two definitions match one step; `Given X` and `Then X`
  are the same step). qed steps are model sentences, with one reading by
  construction.
- **`And`/`But` continuing the previous keyword** inside a sentence: `and`
  is already conjunction in qed. Use list items (`- given`, `- then`).
- **Imperative, UI-level steps** (`I click …`). Examples speak about the
  model's states and events only.
- **Translated keywords for the whole language (i18n)**, for now: Gherkin
  translates only keywords and leaves steps free; qed would have to
  translate the full grammar, comparatives and articles included, and keep
  one reading in each. AppleScript tried this and dropped it (below). If
  ever done: one IR, one dialect per file, each dialect a language model
  checked by the same Lean language gate, never mixed in a file.

## 5. AppleScript

### Summary

AppleScript (Apple, 1993) is an English-like scripting language for
inter-application control. Notable constructs: `tell` blocks that set the
target object (and the application's terminology); **object specifiers**
with `whose` filters (`every file whose name ends with ".txt"`), ordinals
and ranges (`the first word`, `the last item`, `items 2 thru 4`, `every
item`), `it`/`its`/`me`; `considering`/`ignoring` (case, white space,
punctuation) around comparisons; many synonyms (`is equal to`, `equals`,
`is`, `=`); and, in early versions, Japanese and French dialects of one
internal representation.

- AppleScript Language Guide: <https://developer.apple.com/library/archive/documentation/AppleScript/Conceptual/AppleScriptLangGuide/introduction/ASLR_intro.html>
  (reference forms, operators, `considering` and `ignoring` are chapters of
  this guide)
- William R. Cook, "AppleScript", HOPL III, 2007 (author's copy):
  <https://www.cs.utexas.edu/~wcook/Drafts/2006/ashopl.pdf>

Cook's own lessons (HOPL paper): "Although the naturalistic syntax is easy
to read, it can make scripts much more difficult to write"; "the syntactic
variations and flexibility did more to confuse programmers than to help
them out"; "AppleScript only appears to be a natural language"; "It is easy
to read AppleScript, but quite hard to write it." Later versions dropped
dialects. Terminology loaded by `tell` changed the lexer's tables inside
the block, which made parsing, and writing, harder.

### Worth adopting

**S1. `whose` filters (31b).** Already planned; AppleScript confirms the
value of `every X whose …` as the most readable filter. Keep it to
attributes of the noun right before.

**S2. Ordinals and index ranges over bounded lists.**

```text
Rule "newest reading is plausible" for a Sampler:
  if the readings is not empty, the last reading of the readings is at most 1000.
Rule "warm-up" for a Sampler:
  each of the readings from the 1st to the 3rd is at least 10.
```

Forms: `the first`/`the last X of L`, `the Nth X of L` (literal ordinal),
`X number N of L` (a computed index), `the Xs of L from the Ath to the Bth`.
One reading: an ordinal applies to the list phrase after `of`, never to a
noun before it; the gate requires the index to be within the list's
current length where it is read, exactly as it proves ranges today (`R.*`
style: `the readings is not empty` before `the last`), so an empty list is
a gate error, not a run-time error. Layers: parser, IR (index and slice
expressions), Lean gate (bounds), cartridges (ring-buffer indexing in C,
SystemVerilog). Valuable for embedded windows.

**S3. Comparison options for texts.** `considering case` becomes a suffix
on the comparison: `the code is equal to "ab12", ignoring case`. One
reading: the option attaches to the one text comparison before the comma
and is refused on numbers; it never spans a block. Layers: parser, IR
(comparison flag), Lean (ASCII case folding), cartridges. Low priority.

**S4. A synonym table with a canonical form.** AppleScript's many synonyms
read well but nobody knows which to write. qed's tolerant reading already
has the remedy: accept a phrase, keep it as written, hint the shorter
canonical one, `qed fmt --canonical` in CI. Keep the table closed and
checked by the language gate (`L.Accepted`); add a synonym only when
people or LLMs actually write it (measured in the fault benchmark).

### Avoid

- **The read-only language.** Readable output, unwritable input. qed's
  remedies, to keep: one canonical spelling printed by `qed fmt`,
  completion and error messages that list what may come next, and the
  rule that LLMs write patches against the grammar. Every new construct in
  this note must come with its completion and its error text.
- **Context-dependent lexing** (`tell` changing the vocabulary). A `for a
  Tank` scope may bind names, never change what a word is.
- **Implicit dereferencing** (a reference that is sometimes the object,
  sometimes its value). In qed a phrase has one type; metonymy is a closed,
  type-decided list.
- **`it`** (the current target, or the element in a `whose` test): use
  `its` (innermost quantifier) only.
- **Dialects.** See G above.
- **Synonyms that differ by one word** (`contains`, `is in`, `is contained
  by`, `comes before`): each is another form to learn; adopt only one.
- **Readability as a safety argument.** Cook: most people run scripts
  without reading them. qed's trust comes from the gate and the review, not
  from the English.

## Cross-cutting lessons

1. **Publish the interpretation rules** (ACE) and **show them back** (ACE
   paraphrase, PENG): A3, P2 and the planned `qed explain` are one feature.
2. **Readability needs writability tools** (AppleScript): every construct
   ships with completion (P1), error text and a canonical form.
3. **Structural, not recency-based, reference**: `its` = innermost
   quantifier; variables (A2) when two elements of one kind are in scope.
4. **Declared vocabulary only**: adjectives (I1), verbs (I3) and table
   columns (I5) are declared in the model and checked by the language gate;
   nothing is inferred from English morphology.
5. **Examples are part of the model** (Gherkin), written in model sentences
   and decided by the gate (G1).

## Prioritised proposals

Value: readability (R) and writability (W), each low/medium/high. Cost:
S (parser only), M (parser + IR + gate), L (also cartridges). Ambiguity
risk after the stated rule.

| # | Proposal | Source | R | W | Cost | Ambiguity risk | Status |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `whose` / `that` relative clauses on lists | AppleScript, ACE | high | high | M | low (nearest noun) | planned **(31b)** |
| 2 | `qed explain` + live paraphrase with resolved references (A3, P2) | ACE, PENG | high | medium | S–M | none (read-only) | partly planned (`qed explain` in cli.md); live paraphrase new |
| 3 | Examples with given/when/then, decided by the gate (G1) | Gherkin | high | high | M–L | low (steps are model sentences) | new |
| 4 | Adjectives defined by a condition (I1) | Inform 7 | high | high | M | low (declared, case-separated) | new |
| 5 | `each of L` distributive (A1) | ACE | medium | high | S | low | new; complements 31 metonymy |
| 6 | Ordinals and index ranges over bounded lists (S2) | AppleScript | medium | high | L | low (bounds proved) | new |
| 7 | Referent look-ahead in completion (P1) | PENG | medium | high | M | none | new |
| 8 | Counting with adjectives/relatives: `the number of full tanks` (I2) | Inform 7 | high | medium | M | low | new; needs 1 and 4 |
| 9 | Variables in apposition `a road A` (A2) | ACE | medium | medium | S–M | low (one capital, scoped) | new; helps 31a pairs |
| 10 | Outlines with Examples tables, Background, data tables (G2, G3, G5) | Gherkin | medium | high | S | low (per-row parse) | new; after 3 |
| 11 | Interpretation hints naming the rule (A4) | ACE (APE) | medium | medium | S | none | new |
| 12 | Associations read as declared verbs (I3) | Inform 7 | high | medium | M | medium (self-associations refused) | new |
| 13 | Two-valued properties `open or closed` (I4) | Inform 7 | medium | medium | M | low | new |
| 14 | Add-a-word quick fix (P4) | PENG | low | medium | S | none | new |
| 15 | Constant tables with keyed lookup (I5) | Inform 7 | medium | medium | L | medium (key uniqueness, totality) | new; needs 31a |
| 16 | Text comparison options `ignoring case` (S3) | AppleScript | low | low | M | low | new, low priority |
| 17 | Translated dialects (i18n) | Gherkin, AppleScript | medium | low | L | high | **not recommended** now |
| — | Pairs, elision, `either/or`, passive effects, modality, contractions, metonymy list | (ACE, Inform, AppleScript confirm) | | | | | planned **(31)** |

Suggested order: finish 31a/31b (1), then 2 and 11 (cheap, make every
later construct reviewable), 5 and 9 (small parser work that 31a needs),
4 and 8, then 3 and 10 (examples, the largest gain for reviewers and for
conformance), then 6, 12, 13, 15. Measure each with the fault benchmark
(first-time acceptance) and the readability study planned in step 31.
