# Grammar (EBNF)

The normative grammar is the grammar model of qed's languages,
[`model/grammar/qed/`](../../model/grammar/qed/README.md): one EBNF file per
module, with its lexical rules in the README. It is the contract for LLMs
(constrained decoding) and for people; `qed grammar model --format ebnf`
writes the whole grammar.

- The parser (`crates/model/src/tuml/syntax.rs`) has one function per production.
- It is LL with a single bounded scan: a `(` followed, after its matching `)`, by
  `is`, `plus`, `minus` or `times` starts a value; otherwise it groups a condition.
  After a type name, `is defined` (two words) starts an element defined in code.
- Context-sensitive checks (unknown names, plural `references`, one initial state)
  produce errors with a line and a column, never a different parse.

## Patches

Patches (`.tpatch`, see the [patch guide](../guide/patches.md)) reuse the
declarations of the model language; `qed grammar patch --format ebnf` writes
their grammar (its head and operations are still built in Rust, since they
name the model a patch changes). The head and operations are also read by a
parser compiled from their printing grammar (below, step 56b).

A text of the patch language is a patch or a refusal:

```tpatch
This cannot be done, because:
> The model says nothing of a battery.
```

`This cannot be done [to NAME {and NAME}], because:`, then the reason on `>`
lines, which is not blank ([Saying no](../guide/patches.md#saying-no)). It
is the class `Refusal` of `model/self/patches.tuml`, printed and read by
`model/grammar/refusal.print.ebnf`; in the exports it is an alternative of the
first rule, so that a constrained LLM can still say no.

## Exports for constrained decoding

`qed grammar model|patch --format ebnf|gbnf|lark` prints the grammar from a
single definition, written as modules: one EBNF file each in
`model/grammar/qed/` (step 56; read by `crates/model/src/grammar/modules.rs`),
except the heads and operations of patches and target models, still in Rust
(`crates/model/src/grammar/modules/`):

| Module | Rules for |
| --- | --- |
| `model`, `patch` | the head of a model, or of a patch (Rust) |
| `declarations` | what a model is made of: uses, libraries, queries, requirements, bridges, text formats and their patterns |
| `classes` | classes and enumerations with their attributes |
| `types` | ranges, measures with units, multiplicities and list sizes, text lengths, `written as`, times (`moment`, `date`) |
| `instances` | derived values, instances, preferences |
| `machines` | rules and state machines |
| `associations` | associations, readings, verbs, relative clauses |
| `conditions` | comparisons (`is before`, `is after` for times), `and`/`or` lists, quantifiers |
| `values` | arithmetic in words, positions, conditional values, names |
| `formulas` | values in mathematical notation (`·`, `/`, `²`, `√(…)`, `|…|`), joined at `value` and `factor` |
| `operations` | what a patch adds, replaces, changes and removes (Rust: it names the model's elements) |
| `transformation` | model transformations (a grammar of its own) |

Each module names the rules of other modules it refers to, its joins: the
only places where a change to one module can change how another reads.
`qed grammar model|patch --check` lists the modules and fails on a
reference to another module's rule that is not among the module's joins
(`modules: 10 (model 1, declarations 18, …), joined at 57 rules`). The
parser follows the same parts (`crates/model/src/tuml/syntax/conditions.rs`,
`values.rs` and `formulas.rs` for conditions, values and formulas).

- **GBNF** for llama.cpp and XGrammar (token masking on open-weights models).
- **Lark** for llguidance, and for Lark's own Earley parser and hosted CFG
  decoding.
- **EBNF** for prompts ("grammar prompting") and people.

The exports describe the canonical form, without Markdown decoration: a
constrained LLM has one right output. The parser also accepts the decoration
described in [the model language](../guide/language.md#markdown).

GBNF and Lark write out what the EBNF leaves to the lexer:

- **Spaces.** A word needs a space or a new line before it (`sp` in GBNF, `WS`
  in Lark), except at the start and after an opening bracket or an operator of
  a formula, where the rules end in `-open` (`_open`). Punctuation and text in
  quotes may have one. So `theorder` is refused, which the parser would read as
  one word.
- **Names.** The words of a name (`LOWER`) are none of the words that end one
  (`the`, `is`, `to`, `set`, …), spelled out letter by letter, since no engine
  reads "any word but these". The words of a declared verb (`VERB_WORD`) have
  their own, shorter list: `stands on` is a verb.
- **Descriptions** start a line, and text in quotes ends on its line.

The parser stays normative; the exports prevent malformed output. They allow
some texts it refuses: they do not express its context rules (the bounded `(`
scan, plural `references`), and read any words as the name of a kind of text,
`optional` with no type after it included; whether names exist is said only
with a vocabulary, and only for what a patch removes or replaces. They refuse
on purpose three things it reads: a word with no space after a comma, a colon
or a dash, a lower-case word with a capital inside, and a replaced state
machine without its states, which cannot be applied.

**In the engines.** `scripts/check-grammar-engines.py` loads the exports in
llama.cpp, llguidance and XGrammar, at the versions of
`scripts/engines-tools.txt`, and feeds each engine's matcher texts byte by
byte, with a vocabulary of the 256 bytes: no LLM takes part. Every engine must
accept every patch of the repository that qed reads, with the general grammar
and with the names of the model it changes, and refuse a list of wrong ones;
on patches broken at random, all engines must say the same, and none may refuse
what qed reads. It prints how many texts the grammar allows and qed refuses, by
reason. On 2026-12-27, of 1,043 patches with a word dropped, doubled, exchanged
or replaced, or their end cut off, qed read 146 and the grammar allowed 190, 45 of
which qed refused; of 199 with a space dropped, 4. In most, the grammar reads as
the name of a kind of text words that are none. The grammar of models is loaded
too, and must accept every model of the repository.

What a grammar costs an engine depends on how many ways it reads a text, not
on its size (`--measure`; CPU time for each token of a patch of 125 tokens, with a
vocabulary of 23,000 words and word pieces, on a shared machine: other runs
took up to twice as much or a third less, so read them as sizes):

| Engine | Load, no names | Load, a 52 KB model's names | Next token, median | mean | worst |
| --- | --- | --- | --- | --- | --- |
| llama.cpp 0.3.38 (Python package) | 2 ms | 2 ms | 17 ms | 44 ms | 400 ms |
| llguidance 1.11.0 | 22 ms | 43 ms | 0.1 ms | 0.1 ms | 0.6 ms |
| XGrammar 0.2.9 | 267 ms | 319 ms | 0.2 ms | 27 ms | 199 ms |

The first export let the spaces between words be left out: `ordernumber` was a
name in 2^10 ways, and llama.cpp tries every way for each word of its
vocabulary. The same patch then took it 622 ms a token on average and 7.3 s for
the worst, against 31 ms and 0.4 s measured under the same load (XGrammar: 85 ms
against 28).

### Free text first

`qed grammar patch --format gbnf|lark --free-text` exports the grammar of a
whole answer: any number of lines of free text, the line `Answer to qed:`,
then the patch or the refusal as above. No line of the free text can be the
delimiter: the exported pattern leaves its characters one by one, without
lookahead, which some engines lack. So the grammar's delimiter is the first
line that is `Answer to qed:`, with spaces around it or not, and that is the
line `qed change` looks for: both come from
`crates/model/src/tuml/reply.rs`, and a test compares them on every short
line. In Lark, the free text and the delimiter are one terminal,
`FREE_TEXT`. A blank reason (`>` alone) passes the exports and is refused by
the parser.

**Plain BNF, checked.** `--format bnf` writes the grammar as a model of
`model/self/grammars.tuml` (step 54a), in JSON: each option, repetition
and nested choice becomes a helper rule named after its rule
(`condition.2`), quoted words and punctuation and the lexer's classes
(`UPPER`, `NUMBER`) are the terminals. `--check` runs the Lean grammar
gate on it (every symbol defined, every rule reachable, no name both a
terminal and a rule), then qed's own analysis: rules that derive no text,
and the rules whose choice the next word does not decide. Today the model
grammar has 22 such rules, most inside values; step 54f reduces them and
has Englib certify the rest.

**Printing grammars.** The same model has a printing form
(`PrintingGrammar`): rules made of words, classes of words (names in
capitals, `UPPER`), references to rules, sequences, choices, optional
parts and repetitions, read from and written as ISO EBNF (ISO/IEC 14977).
qed's own grammars go through it to reach plain BNF, and `qed grammar
FILE.ebnf [--format ebnf|bnf] [--check]` does the same for a grammar file,
such as the grammar a printer follows (step 54b): sequences may be written
with `,` as ISO does or with spaces, words in double or single quotes.

**Printing from a grammar (step 54b).** A printing grammar also says how
a metamodel maps to it, in the manner of Xtext: `rule returns Class = …
;` names the class a rule prints; `name=NAME` writes an attribute's
value, `members+=member` the next item of a list, `abstract?="abstract"`
a word when a truth value is true; `#Kind` at the start of an alternative
chooses the kind of an abstract class, or the value of an enumeration, it
prints (`kind=#ClassUnit` for an attribute's value). One printer, the same
for every target (`crates/model/src/grammar/unparse.rs`), walks the
grammar with an object: a choice prints its first alternative that fits,
an optional part prints when it fits, a repetition while it takes items.
A repetition gives items back, one at a time, while what follows it does
not fit, so `items+=x { "," items+=x } "and" items+=x` writes `a, b and
c`. An object is printed whole: a rule that leaves items of a list it
takes from does not fit, and `items+=END`, which prints nothing, fits only
where no item is left, so an alternative that would end a list early is
refused at once. `x=ABSENT` prints nothing and fits an attribute with no
value.
`qed grammar FILE.ebnf --check --metamodel MODEL.tuml` checks the mapping:
every rule prints a class or enumeration of the metamodel, every
assignment names one of its attributes with the operator its type calls
for (`+=` for a list, `?=` for a truth value), and every kind or value has
an alternative (a warning otherwise). `model/grammar/alf.print.ebnf` prints
the Alf metamodel; what it writes reads back with Alf's own grammar,
`model/grammar/alf.ebnf`.

A printing grammar decides where parentheses go the way a parsing grammar
does: by layers of precedence. In `alf.print.ebnf`, `and_expression
returns Expression = #Binary left=and_expression operator=and_operator
right=and_expression | equality ;` prints a conjunction, and anything
else falls through to the tighter layers; the tightest, `primary`, ends
with `"(" expression ")"`, so a looser binary standing where a tighter
one is needed is printed in parentheses there and only there. Rules such
as `and_operator returns BinaryOperator = #ConditionalAnd "&&" ;` choose
a layer's operators; the printer checks such a choice before printing
the rest of an alternative, and the mapping check counts the values all
the rules of an enumeration print together.

**Layout as data (step 54d).** A printing grammar may say its own
layout with ISO EBNF's special sequences, which mean nothing to a parser
and are left out of the grammar's checking form: `? newline ?` ends a
line (two leave an empty one), `? indent ?` and `? dedent ?` move the
lines after by two spaces, `? glue ?` writes the words on either side
with no space between them, and `? flush ?` starts the next line at the
left margin whatever its indentation (SystemVerilog's `` `ifdef FORMAL ``
inside an indented block). `? align ?` starts what follows it at one
column in lines that follow one another: the notes after the fields of a
structure, as rustfmt writes them. A grammar with any mark is laid out by its
marks alone: one space between two words of a line unless they are
glued, never a space at the end of a line; a word of several lines writes
each line after the first at the margin, an empty line without one. The step of an indentation is
two spaces, or as many as `? indentation 4 ?` before the first rule says
(WIT's grammar, `model/grammar/wit.print.ebnf`, indents by four).

Two kinds of marks measure, against the longest line (`? width 100 ?`
before the first rule; 100 when absent). A *group*, `? group ?` … `? end ?`
or `? group 60 ?` … `? end ?`, is written on one line when it fits its own
width (60 here) and what follows it on its line fits the longest line;
else it is broken at its own `? line ?` marks, each a new line where it
would have been a space (Oppen's and Wadler's groups). An alternative that
starts with `? fits ?` is taken only when its layout fits: every line
within the longest, and every group in it on one line; else the printer
tries the next alternative that can print the value, the last taken
whatever its width. Together they say rustfmt's decisions (call
arguments on one line within 60 columns, else one per line):

```text
args = ? fits ? ? group 60 ? [ a+=expression { ? glue ? "," a+=expression } ] ? end ?
     | ? indent ? ? newline ? { a+=expression ? glue ? "," ? newline ? } ? dedent ? ;
``` A grammar without marks, such
as `alf.print.ebnf`, keeps the printer's default rules (a line after `{`,
`;` and `}`, blocks indented). `model/grammar/sql.print.ebnf` prints
SQL's metamodel (`model/self/sql.tuml`) for the `sql-postgres`
cartridge, a column per line inside its table's parentheses:

```text
create_table returns CreateTable =
    "CREATE" "TABLE" name=SQL_NAME "(" ? newline ? ? indent ?
    { columns+=column_definition ? glue ? "," ? newline ? }
    key=primary_key ? newline ? ? dedent ?
    ")" ? glue ? ";" ? newline ? ;
```

Classes of words say how a value is spelled: `NAME` as Alf writes names
(quoted when not a plain identifier), `STRING` in double quotes with
backslash escapes, `DOCUMENTATION` as a `/** … */` comment, `WIT_DOC` as
`///` before each line (alone on an empty line), `C_DOC` as C's
documentation comment (`/**`, ` * ` before each line, ` */`; a `*/` in the
text written `*\/`), `C_COMMENT` the same with `/*`, `SQL_NAME` and
`SQL_STRING` as SQL's delimited identifiers and string literals (a quote
inside doubled), `SQL_COMMENT` as `--` lines, `SV_COMMENT` and `RUST_COMMENT` as
`//` before each line (alone on an empty line), `RUST_DOC` as `///` and
`RUST_INNER_DOC` as `//!` the same way, `RUST_INT` as an integer whose digits
are grouped by three from six on (`240_000`), `RUST_STRING` and `RUST_RAW` as a literal in quotes and a raw one (`r#"…"#`),
`PYTHON_STRING` as a Python literal,
`PYTHON_PATTERN` as a raw one when the text has no quote (a regular expression),
`PYTHON_DOC` as a docstring, `PYTHON_MODULE_DOC` as a module's, and `PYTHON_PARTS` as a long text in several
literals, one a line, both broken by the layout where their lines are full
(from the margin they are written at, to the grammar's `? width N ?`); `TYPESCRIPT_STRING`,
`TYPESCRIPT_DOC` and `TYPESCRIPT_MEMBER_DOC` the same of TypeScript, wrapped to 80,
`CAMEL_NAME` a name in snake case as JavaScript writes it (`checkAll`); any other
class (`WORD`, `NATURAL`) writes the value as it is.

**Reading from a printing grammar (step 56b).** The grammar that prints
patches, `model/grammar/patch.print.ebnf`, also reads them: the self
cartridge compiles it into a parser (`generated/self/rust/patch_parser.rs`)
that reads a patch's head and operations into the metamodel of
`model/self/patches.tuml`, as the printer writes them (or, for `qed
apply`, straight into the syntax the model's patching applies). The
transformation grammar is compiled the same way
(`generated/self/rust/transformation_parser.rs`). Read, a grammar
means:

- questions and answers (step 55, `question.print.ebnf` and
  `answer.print.ebnf`) are read so too, by `tuml::syntax::asking`: `TUML_CLASS`
  and `TUML_INSTANCE` are a name with a capital letter, `TUML_A_CLASS` one
  after its article, `TUML_NAME` lowercase words, `TUML_VALUE` a value, and
  `TUML_CONDITION` a condition, left to the model's parser; a choice there
  looks at the next four words at most (`Is it true that`, `Is it true of`),
  and says what it expected where the words stop fitting;
- a word or punctuation is read as it is; a layout mark is spacing (as
  the hand-written parser, which reads tokens whatever the lines);
- a class of words is a part of the model language, read by the model's
  own parser from the same tokens, so its errors and positions are that
  parser's. Its value is the text as written, a span of the patch (a word
  of several lines without the margin of its first line on the others, as
  the printer writes it); a description is its text. The classes:
  `TUML_MODEL` (a model name), `TUML_VERSION`, `TUML_DESCRIPTION`,
  `TUML_ELEMENT` (a class, enumeration or association), `TUML_OPERATION`,
  `TUML_QUERY`, `TUML_REQUIREMENT` (in quotes), `TUML_DECLARATION`,
  `TUML_MACHINE` (`state machine Lifecycle for an Order`), `TUML_INSTANCE`,
  `TUML_TYPE` (`an Order`), and the items removed from each,
  `TUML_MACHINE_ITEM`, `TUML_SLOT`, `TUML_TYPE_ITEM`. Printed, each is
  written as it is;
- `what="operation"`, a word assigned, is written for that value only,
  and read as it;
- `x=ABSENT` and `x+=END` read nothing, nor does a class the reader
  knows as a test (`TUML_OWN_VARIABLE` in transformations): it only says
  when to print;
- a flag of one word (`many?="are"`) or of several (`refuses?=( "or"
  "refuses" )`) is read as those words, and is true when read;
- a name of several words (`TUML_LOWER`, `TUML_NAME` in models) ends at
  a word of the language, before the phrases the grammar lists before its
  first rule (`? names end before "followed" "by", "in" TUML_UNIT, "that"
  ?`; after its first word), and where the next words, two at most, begin
  what its rule reads after it, its follow: `of` and an article after the
  name of a derived value (`The excess of a Pump`), `for` and an article
  after the name of an operation (`Operation fill for a Tank`). The
  grammar refuses a name followed by another name, which could not end;
- `? expected a class name ?`, before a part, is what an error calls the
  part when the next word does not begin it (`expected a class name
  starting with a capital letter, found "pump"`). As the last alternative
  of a choice, it is what the choice says it expected when no other
  alternative begins (`| ? expected "has:" or "." ?`). It is never
  printed, and the grammar's checking form leaves it out;
- a rule named before the first rule as `? parsed term, condition ?` is
  left to the language's own parser: a reference to it reads what that
  parser reads there, as a class of words does, and its body only
  prints. Transformations leave their values and conditions to it
  (`model/grammar/transformation.print.ebnf`), since printed, a
  condition begins with a value whose end only the words after it
  tell;
- alternatives that begin with the same terms read them once (`models+=…
  { "," models+=… }` in both alternatives of a list), then are decided by
  the next words, tried in the grammar's order: as few as tell them
  apart, and at most two (five for models, whose kinds of declarations
  take that many: `A Viewer is an actor`). A class of one word, such as
  `TUML_UPPER`, is tested past the next word too. When none is
  there, the last alternative that begins with a class of words, or that
  may read nothing, is read and its class says what it expected; with
  none, the choice says which words it expected (`expected "Add:",
  "Replace:", "Change:", "Use", "Move" or "Remove"`, words glued by `?
  glue ?` written together);
- in models, alternatives that no number of words tells apart, but whose
  rules begin with the same terms, read those once and are decided after
  them (`A TaxCode, also called FiscalCode, is text …`, a kind of text,
  and `A Customer, also called Client, has: …`, a class);
- an optional part is read, and a repetition repeated, when the next word
  begins it, or when the next two do where what follows it may begin
  alike (`{ "-" ends+=end_line } { "-" readings+=reading_line }`); a
  repetition at the end of the first rule repeats until the end of the
  text;
- punctuation is read as a token, a word as a word;
- an object read in the first rule (an operation) recovers after an
  error when the parser recovers: the error is kept and reading resumes
  at the next line that begins with a word the object begins with (in a
  model, at the next word at the start of a line);
  When a repetition of the first rule chooses between several objects (`{
  derived+=derived | refusals+=refusal | mappings+=mapping | ? expected …
  ? }`), they come in any order when read, and reading resumes at the words
  any of them begins with;
- in models and transformations, an item of a list, a `-` and then the
  object it adds (`"-" attributes+=attribute_line`), recovers by itself:
  reading resumes at the next `-` at the same column, or at the next
  declaration. In models, a word left out before an article (`Rule "positive" a
  Pump:`) is reported, and the rest read as if it were there.

Each language has its reader: patches the model parser's
(`tuml::syntax::reading`), transformations the transformation parser's
(`tuml::transformation::reading`, whose classes are `WORD`, `NATURAL`,
`TUML_WORDS`, `TUML_A_CLASS` and `TUML_DESCRIPTION`), models their own
(`tuml::syntax::model_reading`; its classes and how each is tested are
the tables of `tuml::syntax::model_words`, and the grammar's first
comment says what each reads).
The model's printing grammar, `model/grammar/tuml.print.ebnf`, is
compiled into `generated/self/rust/model_parser.rs`: it decides and reads
every declaration, straight into the syntax tree the resolver reads.
Types, bounds, patterns, values and conditions, whose alternatives no few
words tell apart, are left to the model's parser (`? parsed … ?`). The
parsers of patches (2026-12-25), models and transformations (2026-12-26)
are the ones qed uses; the hand-written readings they replaced are kept in
the tests only (`tuml::syntax::by_hand`,
`tuml::transformation::by_hand`), as their oracle.

No decision is ever undone. `qed grammar FILE --check --metamodel MODEL`
checks a grammar that uses these classes, or leaves rules to a parser,
for reading too: every class has a reader, the words it may look at
decide every choice (alternatives that begin with the same words, or
with one class of several words, are refused), no optional part or repetition may read nothing,
and every rule named `? parsed ?` exists. The rules left to the parser,
and those only they reach, are not read, so not checked.

**Reading a format of one's own (step 50).** qed's languages have parsers
compiled from their grammars. A grammar kept outside qed is read by an
interpreter (the crate `qedra-records`: `qed read`, `qed edit`, [the
guide](../guide/own-cartridge.md#reading-a-file)), which means the same by the
same marks, with these differences:

- its words are the text's own, not qed's tokens: a word of the grammar is
  there when the text has it and, if it ends with a letter, a digit or `_`,
  no other follows; of a word and a class, or two classes, the longest is
  read, and the word when they are as long;
- before the first rule stand the classes of words (`? class TAG written as "#"
  then one or more digits ?`, a [text format](../guide/text-formats.md)), the
  comments (`? comment from "/*" to "*/" ?`, `? comment from "//" ?`), the class
  that names a record and refers to one (`? identifiers TAG ?`) and the references that
  carry a change (`? changes follow Product.parts ?`). They are the attributes
  `classes`, `comments`, `identifiers` and `carriers` of `PrintingGrammar`
  (`model/self/grammars.tuml`). Printed, a word of such a class is one of its
  pattern, or the value is refused;
- `ENCLOSED` reads from a bracket to the one that closes it, past texts in
  quotes and comments, as it is written;
- `STEP_STRING` is a text of a STEP file (ISO 10303-21): `''` is a quote, `\\` a backslash,
  `\X2\…\X0\`, `\X4\…\X0\`, `\X\…` and `\S\…` other characters; an escape that is not well formed, or of
  a page of characters other than Latin 1, is kept as it is written;
- a record of the first rule's lists that its alternative does not read is read by the last one, when that
  holds a part `ENCLOSED`: it is kept as it is written, and told;
- a choice looks at up to six words, a list at one; what they do not decide,
  what two classes could both read, a word read and not kept, and a rule that
  begins with itself are refused before any text is read.

**Vocabulary-aware grammars.** `--vocabulary MODEL.tuml` specialises the patch
grammar to one model: the header must be `Patch for <model>, version <n>.`, and
every removal and replacement target is a choice among the model's own
elements: types, attributes per class, rules, states and transitions per state
machine, enumeration values. Names introduced by `Add:` stay free.

**Conformance.** CI parses every model, patch and documentation example with
the Lark export and checks that malformed and out-of-vocabulary inputs are
rejected (`scripts/check-grammar.py`), and patches in the engines that
constrain an LLM ([above](#exports-for-constrained-decoding)).

**JSON Schema.** For services that take no grammar, `qed grammar patch --format
json-schema` prints the schema of [a patch as JSON](../guide/patches.md#a-patch-as-json).
It comes from the metamodel of patches (`model/self/patches.tuml`: its classes,
multiplicities and descriptions), from the words that the printing grammar
`model/grammar/patch.print.ebnf` gives an attribute (`operation`, `query` or
`requirement`), and with `--vocabulary` from the names in the patch grammar's removal rules. The
printing grammar turns such JSON into the text of the patch. CI writes every
patch of the repository as JSON, validates it with the
[`jsonschema`](https://python-jsonschema.readthedocs.io/) package, and reads the same patch
back (`scripts/check-patch-json.py`).
