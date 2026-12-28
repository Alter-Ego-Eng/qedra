# Printers from grammars (step 54)

Asked by the maintainer on 2026-12-19: could generative grammars replace at
least part of the hand-written printers, and should they? The aim is to
push more of each cartridge into model transformations and platform models,
written in declarative standards that can be validated, instead of
imperative code.

## Where printers stand

The cartridges hold about 15,000 lines of Rust. Much of the deciding has
already moved out of them:

- what each target refuses, and what the self cartridge refuses: `Refuse`
  declarations in transformations;
- reserved words, storage types and spelling: the target models
  (`model/targets/`);
- data structures, procedures and the bounded view: transformations into
  the metamodels `structure.tuml`, `procedure.tuml` and `bounded.tuml`.

What is left in Rust is mostly syntax: which keyword goes where, how lists
are separated, how a declaration is laid out. Nothing checks that syntax.
A printer that writes a C declaration the C grammar does not accept is
found only when the C compiler reads the output, after the fact, and only
for the models that were tried.

## The answer: yes, for syntax; no, for layout and decisions

**Could they?** Yes. Grammars that print as well as parse are well
established:

- **SDF3** (Spoofax) writes a language once as templates, and derives
  both the parser and the pretty-printer from it.
- **Xtext**'s serializer prints a model back through the grammar that
  parses it, and refuses a model that no derivation of the grammar can
  print.
- **OMG MOFM2T** (MOF Model to Text, and Acceleo, which implements it) is
  the standard for templates from a metamodel to text.
- **Wadler-style pretty-printing** (a document algebra of groups,
  nesting and line breaks) separates what is printed from how it is laid
  out, deterministically.

**Should they?** Yes, for the part of a printer that is syntax, because
it turns a property qed hopes for into one it can check:

1. **Output in the language by construction.** If every printed file is a
   derivation of the target's grammar, a syntax error in generated code
   becomes a refusal at generation time, with the model element, instead
   of a compiler error later.
2. **Validated, not reviewed.** The mapping from a platform model's classes
   to grammar rules is a model too. The gate can check it like a
   transformation: every class is mapped, every attribute read has the
   type the rule expects, every rule used exists. That is the kind of
   check Englib already runs on qed's own grammar (ambiguity, LL(1)
   conflicts, unreachable rules).
3. **One grammar, both directions.** The grammar a printer follows is the
   grammar a lifter parses with (translation, step 20; reverse
   engineering; `qed lift`). Today these are separate code, and they can
   drift apart.
4. **Cartridges become data.** A cartridge becomes three models: a target
   model, a grammar and a mapping. External cartridges (step 50) can then
   be added without code, and checked before they run.

**What stays outside the grammar:**

- **Layout, decided on 2026-12-20.** Grammars say nothing about line
  breaks, indentation or comment placement, and that is where most of a
  printer's effort goes. Where a formatter exists as a library, pinned in
  `Cargo.lock` with the rest of qed, it does the layout: the grammar
  printer writes plain layout and the formatter makes it idiomatic.
  Candidates are `prettyplease` for Rust and Topiary (formatting from a
  tree-sitter grammar and query files) for other languages. Formatters run
  as installed binaries (rustfmt, ruff, clang-format) stay out of
  generation, as decided on 2026-12-07: their output changes with their
  version, so the same model could generate different bytes on two
  machines. They remain checks in CI (the output is already what the
  official formatter writes). Where no library formatter exists
  (SystemVerilog, WIT, Lean, YAML), a small deterministic layout per
  target remains, as now.
- **Traces after formatting.** `qed trace` and `qed lift` map line spans of
  generated files to model elements, and a formatter moves lines. Traces
  are therefore computed from the formatted text, by matching the tokens
  each element printed, not the lines.
- **Comments and annotations** placed by meaning: ACSL contracts,
  SystemVerilog assertions. Those come from the procedure's checks and
  stay a transformation's output, not the grammar's.
- **Decisions.** None should remain in printers. Any that do move to
  transformations first, as the refusals did.

## Plan

- **54a. Grammars as models, and the tools around them (decided on
  2026-12-20).** A metamodel of grammars: rules, sequences,
  choices, repetitions, literals, references to rules and to lexical
  classes, and the separators between list elements. qed's own exported
  grammar (`qed grammar`) is its first instance, so the checks Englib runs
  become rules of this model, decided by the gate: no unreachable rule, no
  rule left undefined, and, later, LL(1) or LR(1) where a grammar claims
  it.

  *Done on 2026-12-20, the checking form:* `model/self/grammars.tuml`
  holds a grammar in plain BNF (start, terminals, productions, and the
  uses of rules that reachability follows), the form Englib reads. `qed
  grammar KIND --format bnf` writes qed's four grammars in it, each option,
  repetition and nested choice a helper rule named after its rule. Its
  rules, generated into Lean, are the grammar gate
  (`lean/Qed/GrammarGate.lean`, catalogue entries `G.*`): the start is a
  rule, every symbol is defined, no name is both a terminal and a rule, the
  uses are the productions', every rule is reachable. `qed grammar KIND
  --check` runs it, then computes in Rust the rules that derive no text
  and the LL(1) conflicts: 22 rules of the model grammar, 24 of the patch
  grammar, 3 of the target grammar, 11 of the transformation grammar. All
  four pass the gate, in CI.

  *Done on 2026-12-20, the printing form:* `PrintingGrammar` in the same
  model (words, classes of words, references, sequences, choices, optional
  parts, repetitions), read from and written as ISO EBNF by `qed grammar
  FILE.ebnf`. qed's own grammars reach the BNF form through it, with the
  same bytes as before, and their EBNF export is its printer. The first
  printing grammar is Alf's, `model/grammar/alf.ebnf` (step 54c): it
  passes the gate, with one choice that needs two words (a member that
  starts with a name is a property or an operation). The conversion to
  BNF stays in Rust: written as a transformation, it would need fresh
  names for helper rules and recursion over positions in a term, which the
  transformation language does not have yet. Separators of lists are
  written in the grammar (`item { "," item }`); the mapping of 54b says
  which list fills a repetition.

  Each tool has one role:

  | Use | Tool |
  | --- | --- |
  | The printing grammar of a target | qed's own grammar model, small and unambiguous for printing; may be started by importing an ANTLR (`.g4`) or tree-sitter grammar and cutting it down, never used as it is |
  | Layout | a formatter library pinned in `Cargo.lock` (`prettyplease`, Topiary); otherwise a small deterministic layout per target |
  | Lifting existing code into models | tree-sitter grammars; grammars-v4 through a parser generator where tree-sitter has none |
  | Checking generated output (54e) | tree-sitter or grammars-v4, independent of qed's own grammar |

  ANTLR and its G4 format are for parsing: ANTLR writes no printers, and
  G4 grammars carry parser actions, semantic predicates and rules that
  accept more than the language. Its Rust target is unofficial; tree-sitter
  is the Rust-side equivalent, with grammars for almost every language.
  Public grammars (grammars-v4, tree-sitter's) serve as references and
  independent checks; qed's own grammars stay its own.

  **Which formatter, decided on 2026-12-20** (the maintainer left the
  choice to the implementer, to change when a better fit appears). The
  criterion: generated code is a fixed point of the formatter its users
  run. A user who runs `cargo fmt`, `ruff format` or `clang-format` over a
  project must see no change in generated files; otherwise their formatter
  rewrites them, their CI's format check fails, and `qed lift` reads the
  formatter's changes as hand edits to lift back into the model.
  - **Rust: qed's own layout, not `prettyplease`.** Users run rustfmt.
    `prettyplease` writes a style close to rustfmt's but not the same, so
    its output would be rewritten by `cargo fmt`. rustfmt itself is no
    stable library, and running the installed one breaks determinism. So
    the rules copied from rustfmt (`cartridge-api/src/rust_layout.rs`) stay,
    checked against the real rustfmt on every model in CI. To revisit if
    rustfmt becomes a library, or if the copied rules grow beyond what the
    tests keep honest.
  - **Other languages:** the formatter the language's users run, as a
    pinned library when one exists. Otherwise the output must be what that
    formatter writes, checked in CI as for Rust. Topiary is the default for
    languages with no dominant formatter, since its layout is data (query
    files) that qed can keep with the target model.
- **54b. Printing as a mapping, checked.** *Done on 2026-12-20:*
  assignments in the grammar, in the manner of Xtext (`name=NAME`,
  `members+=member`, `abstract?="abstract"`, `#Kind`, `returns Class`),
  rather than a separate mapping file: one file is the grammar and the
  mapping, and the same declarations will read text back (54e, 54g). The
  printer is generic (`grammar/unparse.rs`), its layout plain (a line per
  statement and member, blocks indented). `--metamodel` checks the mapping
  in Rust; moving the check into the Lean gate, like the grammar's, is
  next. `model/grammar/alf.print.ebnf` prints the Alf metamodel; the test
  prints a model and reads the text back with `alf.ebnf`, a separate
  grammar of the same language. The plan as first written: A transformation from a
  platform metamodel to derivations of a grammar: each class to a rule,
  each attribute to a position in it, lists to repetitions with their
  separators. The gate checks that every class is mapped and that every
  derivation the mapping can produce is one the grammar accepts. A
  deterministic unparser, the same for every target, turns a derivation
  into a layout document and then into text.
- **54c. The Alf export first.** *Started on 2026-12-20:* `qed export
  --alf` exports the structure of a model (enumerations, classes, active
  when they have a state machine, attributes, associations), made by
  `model/transformations/alf.tuml` and printed by
  `model/grammar/alf.print.ebnf`; every domain model's Alf reads back with
  `model/grammar/alf.ebnf`. Initial values too (Alf's real literals were
  added to its metamodel and grammars; a negative value is a negation,
  `-18`). Operations of the library
  too: activities whose body returns the value of the first case that
  holds, bridges as stubs (`activity median(…) : Integer[0..1];`). Next: then the behaviour of active classes (open question: qed's state
  machines as `accept` statements in a loop that Alf writes and qed's
  language does not). The plan as first written: `qed export --alf` (step 42k) is the first
  printer written this way: the metamodel exists (`model/self/alf.tuml`),
  the grammar is small and standard, and no hand-written printer exists to
  compare with. The grammar is our own EBNF of Alf's syntax, written from
  the specification, never copied from it. An Alf engine parsing the output
  is the independent check.

  **Gaps to fill before 54c is done** (kept up to date as they are found;
  each is refused today with the element it is on, never written wrong):
  - ~~*Negative values.*~~ Done on 2026-12-21: Alf has no negative
    literals, so `-18` is a negation of 18. The transformation language
    gained `negative X` and mappings with a condition (`Make a Unary from
    an IntLit and a Model when the value of the int lit is less than 0:`,
    as ATL's filters and QVT's `when`); initial values, numbers in bodies,
    the bounds of event parameters and the value of an empty list below 0
    are all written so, and their four refusals are gone.
  - *Units.* Alf has no units: a measure exports as `Integer` or `Real`
    and its unit is lost. Keep it, at least as a documentation comment, or
    as a stereotype if the export gains profiles.
  - *Ranges and rules.* Attribute ranges, rules and preferences have no
    Alf form; OCL already carries them (`qed export --ocl`). Write them as
    Alf constraints or point to the OCL export.
  - ~~*Negative numbers in expressions.*~~ Done on 2026-12-21, with
    negative values.
  - ~~*Operations of a class.*~~ Done on 2026-12-20: a mapping with no
    items (`Make a ThisExpression from an AttrRef.`) makes Alf's `this`;
    they are members of their class, reading `this.rate`.
  - *Cases that refuse.* Alf returns no value (`null`, with a result
    `[0..1]`); Alf's grammar and metamodel have no `null` yet.
  - *Expressions with no Alf mapping yet.* Done: literals, names,
    `this.x`, operators, conditionals, calls, `the number of` (`->size()`),
    `the first of`/`the last of`, `is present`/`is absent`, navigation
    (`a.b`), association ends (`this.customer`), sums and extremes
    (`->reduce IntegerFunctions::'+'`, 0 or the empty value when the list
    is), quantifiers (`->exists`, `->forAll`). Left, refused by the engine
    with where they are ("no mapping makes an Expression from a Spell"):
    texts (`Spell`, `Length`, `contains`), `Accumulate`, `Repeat`,
    `Parts`, the other association counts and conversions. Map them one at
    a time, with a model that uses each; `crates/harness/tests/alf_export.rs`
    counts the domain models and fixtures that export (all 7 and 11 of 16
    on 2026-12-20; 9 once queries were exported), a ratchet.
  - *State machines.* Done (see `docs/reference/fuml-alf.md`). Left:
    timed transitions (`after`); several calls that may refuse in one
    transition (the guard needs a conjunction over a list, which the
    transformation language cannot fold yet); the decimal ranges of event
    parameters (kept in counts of the resolution: scale them); event
    parameter ranges below 0 (negation).
  - *Postconditions* (`afterwards`) are not written: proved by the gate,
    they never refuse an event; Alf has no place for them, OCL has.
  - ~~*Queries.*~~ Done on 2026-12-21: a query of a class's list is an
    operation of the class returning a sequence (`: Integer[0..*]`,
    `this.readings->select reading (…)`); a finder is an activity
    selecting from the class extent (`Order.allInstances()->select order
    (order.largeOrdersCondition(minimum))`), its condition an operation of
    the selected class, since qed's condition names that object's
    attributes as `this` does; a projection is `->collect`, and answers
    given once are gathered by a `for` into a local sequence. Gaps left,
    each refused with its reason, and the fixtures they hold back:
    - *sorted queries* (`ordered by the stock, highest first`): Alf's
      sequences have no sort without a library. Either a `for` inserting
      each answer in place (stable, as qed's order is: equal keys keep
      their order), or a call of a library activity declared as a stub.
      `bom`.
    - *queries reachable through an end* (`each Part reachable through the
      components`): a closure, each object once even round a circle. A
      worklist: a local sequence of objects to visit and one of objects
      seen, a `while` over the first (the metamodel's `while` is today only
      the loop of an active class's behaviour). `bom`.
    - *sums over an association in a condition* (`the sum, for each
      delivery of the deliveries, of the weight of the delivery`, a
      LinkedSum): `this.deliveries.weight` reduced by `'+'`, as sums over
      a list are. `deliveries`.
    - *a finder's variable* is the class name in lower case (`order`), and
      a list query's the model's element name: a parameter of the same
      name would hide it. The transformation should choose another name
      then (`order2`), or the gate should refuse the clash.
    The ratchet of `crates/harness/tests/alf_export.rs` was lowered to 9
    fixtures on 2026-12-21: these queries were left out before, not
    exported.
  - ~~*Readability.*~~ Done on 2026-12-20: the printing grammar has
    Alf's precedence layers, each choosing its operators, so a binary is
    in parentheses only where it stands in a tighter layer (`&&` and `||`
    chain without them); a transition with one write writes it directly.
    Left: locals for several writes even when no value reads another's
    attribute (deciding that needs the attributes an expression reads),
    and `->exists reading(…)` printed without a space before the
    parenthesis (spaced since 2026-12-21).
  - *Folds.* Several gaps above need a value folded over a list (a
    conjunction, a nesting); the transformation language maps lists
    element by element only. Decide between a fold in the language and
    Alf's sequence expressions (`Boolean[]{…}->forAll b (b)`).
- **54d. Back to back with a hand-written printer.** WIT
  (`wasm-component`) and SQL DDL (`sql-postgres`) next: small grammars,
  with printers already there. The grammar printer must write the same
  bytes on every fixture before the Rust printer is removed. Then the
  procedure printers (C, `no_std` Rust, SystemVerilog), which share
  `procedure.tuml`, so one mapping per language serves every model.
  - ~~*SQL.*~~ Done on 2026-12-21. `model/self/sql.tuml` is the part of
    SQL qed writes; `model/transformations/sql.tuml` makes it from the
    platform model, and `model/grammar/sql.print.ebnf` prints it. The
    cartridge's Rust printer is gone. The test
    `crates/cartridges/sql-postgres/tests/back_to_back.rs` keeps it as an
    oracle: the same bytes on all 40 schemas of the domain models and
    fixtures that lower (local and cloud), and on a list of enumeration
    values, with every construct of the grammar compared at least once.
    Left in Rust: `condition()`, the `WHERE` clause of a finder, which the
    `rust-axum` cartridge embeds in its queries; it prints expressions,
    so it waits for an expression metamodel of SQL.
  - ~~*Layout as data.*~~ Done on 2026-12-21: layout marks in the
    printing grammar, ISO EBNF's special sequences (`? newline ?`, `?
    indent ?`, `? dedent ?`, `? glue ?`), a kind of term of
    `model/self/grammars.tuml` (session `self-grammars-layout`). A
    grammar with marks is laid out by them alone; Alf's keeps the
    default rules. Classes of words for SQL (`SQL_NAME`, `SQL_STRING`,
    `SQL_COMMENT`) are named in the printer for now; they belong with the
    target models (`model/targets/`), where reserved words and quoting
    already are.
  - ~~*WIT.*~~ Done on 2026-12-21. `model/self/wit.tuml` is the part of
    WIT qed writes, `model/grammar/wit.print.ebnf` prints it (blocks
    indented by four: `? indentation 4 ?`, a property of the printing
    grammar, session `self-grammars-indentation`; documentation comments
    as the word class `WIT_DOC`, the description's own lines, which were
    never wrapped). The interface is built in Rust
    (`crates/cartridges/wasm-component/src/interface.rs`): its decisions
    come from the bounded view the component shares with the `no_std`
    core, which no transformation computes yet. The printer it replaced
    is the oracle of `src/by_hand.rs`: the same bytes on the 5 models the
    component accepts, every construct compared. Left in Rust: the
    `wit-bindgen` wrapper (`src/lib.rs` of the component), Rust code.
  - *The procedure printers* (C, SystemVerilog, `no_std` Rust; measured
    on 2026-12-21: about 6,500 lines of Rust). Unlike SQL and WIT, they
    print code, not a document: types and casts, local scopes, helper
    functions written on the side with their ACSL contracts, explicit
    parentheses (MISRA C). Planned in slices, each back to back with the
    printer it replaces, kept as the oracle until the slice is whole:
    1. ~~*C expressions.*~~ Done on 2026-12-21: `model/self/c.tuml`
       (expressions, parentheses as nodes), `model/grammar/c.print.ebnf`;
       `expressions.rs` builds the tree (`cexpr`) with the decisions it
       made, and `expr` prints it, so callers still receive text. The
       generated C and SystemVerilog of every model that generates (11
       outputs) are the same bytes as the pinned binary's before the
       change, and the committed `pump` output is the lasting check.
       The helper calls of `rounds` and `accumulate` are atoms of text
       until slice 2.
    2. *C statements and functions*, in three parts:
       - ~~2a, the helper functions~~ (done on 2026-12-21: the sum, the
         largest and smallest values, `exists` and `for each`, values
         computed in rounds, sums over a list). `c.tuml` gains functions,
         statements and ACSL annotations (session `self-c-functions`);
         each helper is a tree printed by the grammar, and the 58 C and
         SystemVerilog outputs of every model, fixture and session are
         the same bytes as before, every kind of helper among them (the
         rounds helper that reads a field checked on a model made for it).
       - ~~2b, the event functions, the rules and `init`~~ (done on
         2026-12-21, with the calls of library operations and bridges):
         `if` with its `else if` and `else` alternatives (statements
         themselves: the self cartridge refuses classes that contain each
         other), declarations without a value, expression statements, and
         a condition broken before its `&&` when the line would pass 100
         characters, the one decision of width C makes (session
         `self-c-statements`). Again the same bytes on the 58 outputs,
         every construct among them (a list passed to a larger parameter
         checked on a model made for it).
       - ~~2b', the library functions and the queries~~ (done on
         2026-12-21): functions gain their documentation comment, written
         by the word class `C_DOC` (session `self-c-documentation`). The
         source file is now printed from trees, except the ACSL predicate
         of each class. Same bytes on the 58 outputs; a refusing library
         operation, an unused parameter and a `*/` in a description
         checked on a model made for them.
       - ~~2b'', the files~~ (done on 2026-12-21): a C file is a tree
         (session `self-c-files`): its banner (word class `C_COMMENT`),
         include guard and includes, then enumerations, structures,
         prototypes, definitions after their notes and ACSL predicates.
         Both the header and the source are printed whole by the grammar;
         the helpers are kept as trees until the file is printed. Same
         bytes on the 58 outputs and on the three models made for
         slices 2a to 2b'. Left as text: each ACSL clause and the body of
         each predicate (2c).
       - ~~2c, ACSL's clauses as expressions~~ (done on 2026-12-21):
         a clause is its kind and its terms, ACSL's `==>`, `<==>`,
         `\forall` and ranges join C's expressions, and chained
         comparisons need no node of their own, parentheses being written
         nodes (session `self-c-acsl`). The conjuncts of each class's
         predicate are trees too; only the predicate's layout (one
         conjunct a line, six spaces in) is still joined in Rust. Same
         bytes on the 58 outputs and the three models made for the
         slices.
    3. *SystemVerilog*, the same way; its layout is plain (no width).
       - ~~3a, expressions~~ (done on 2026-12-21):
         `model/self/system-verilog.tuml` (expressions, size casts
         `13'(x)`, parentheses as nodes) and
         `model/grammar/system-verilog.print.ebnf`; the 25 SystemVerilog
         outputs of every model, fixture and session are the same bytes.
       - ~~3b, the package and the modules~~ (done on 2026-12-21): ports,
         declarations, `always_comb` with `case`, `always_ff`, immediate
         and concurrent assertions, the formal properties between
         `` `ifdef FORMAL `` and `` `endif ``, which start at the left
         margin whatever the indentation (the layout mark `? flush ?`,
         session `self-grammars-flush`); metamodel extended by the session
         `self-sv-modules`. The SystemVerilog of every model, fixture and
         session is the same bytes; no SystemVerilog is written as text
         any more.
    4. *`no_std` Rust* last: rustfmt breaks lines by width
       (`cartridge-api/src/rust_layout.rs`), which layout marks cannot
       say. It needs width-aware layout in the printer: groups that are
       written on one line when they fit, else broken (Oppen, Wadler),
       with rustfmt's widths, checked against rustfmt in CI as today.
       Design (2026-12-21), in three slices:
       - ~~4a, the items, whose layout is fixed~~ (done on 2026-12-21):
         the source file with its banner, inner documentation and
         attributes, `enum` and `struct` with their attributes and
         documentation, `impl` blocks and the functions whose signatures
         fit (`new`, the getters, `commit`, `fit`). A Rust metamodel
         (`model/self/rust.tuml`) and `model/grammar/rust.print.ebnf`;
         bodies, events, queries, rules and the list type stay text from
         `rust_layout.rs`, carried as words of several lines (the item
         `Verbatim`), as C carried them before slice 1. The 33 `no_std`
         outputs are the same bytes.
       - ~~4b, the marks that measure~~ (done on 2026-12-21; session
         `self-grammars-width`; tested on calls and conditions, used by no
         grammar yet). rustfmt's decisions are of two
         kinds, and each becomes a mark: *a group fits or breaks*
         (`? group W ?` … `? end ?`, with `? line ?` a space when the
         group is on one line and a new indented line when it breaks;
         `W` is the construct's own width: 60 for call arguments and
         chains, 50 for `if … else` on one line, 100 for the line) and
         *the first layout that fits* (`? first ?` … `? or ?` …
         `? end ?`, the alternatives tried in order: the last argument of
         a call overflowing its parentheses, then one argument per line).
         A group measures what follows it to the end of its line, as
         rustfmt's shapes do. Checked first against `rust_layout.rs` on
         every expression the cartridges write, then against rustfmt.
       - 4c, statements and expressions of `no_std` Rust as instances of
         the metamodel, printed with these marks; `rust_layout.rs` is
         removed when the outputs are the same bytes. Finding
         (2026-12-21): groups and `? fits ?` say rustfmt's width rules
         (calls, chains, `if … else` on one line, one operand per line),
         but four rules of the port depend on the text already written
         and not only on its width: an operand snuggled onto the previous
         line to avoid an orphan, a lone argument broken exactly once
         placed whole, a short root taking the next links of a chain, and
         one-line pairs refused after a prefix wider than a tab. Split:
         ~~4c'~~ (events, `rules_hold` and queries done on 2026-12-21,
         sessions `self-rust-statements` and `self-rust-chains`:
         signatures, assignments, `push` and `if` conditions laid out by
         `? fits ?`, method chains by `? group 60 ?`; the 33 outputs and
         variants with long names the same bytes; the trait `Library` and
         the bounded `List` type with its generic `impl` blocks followed,
         sessions `self-rust-traits` and `self-rust-generics`; then the
         helper functions, the library functions and the calls of
         operations, session `self-rust-loops`: nothing in the cartridge
         is written as text any more but expressions), the statements (`let`, `if` chains, `match`, `return`,
         blocks) from the grammar, with expressions still laid out by
         `rust_layout.rs` at the column the statement gives them; 4c'',
         the four rules as marks or as derived attributes, decided by how
         often each changes an output. Counted on 2026-12-21 by switching
         each off in turn over the 86 embedded and local outputs (377
         Rust files): the snuggled operand and the lone argument broken
         once change nothing; the short root taking its field changes 2
         lines and the one-line pairs after a wide prefix 9 places in 6
         files, all in `rust-axum` and none in `rust-no-std`. So the
         order is: one-line pairs (a mark testing the column, `? within
         N ?`), then the short root (a chain starting at the margin), and
         the other two stay in the port, tested against rustfmt by
         `crates/cartridge-api/tests/rust_layout.rs`, until a model
         reaches them.
         *4c'', for `no_std` Rust, done on 2026-12-27* (session
         `self-rust-expressions`): expressions are nodes of
         `rust.tuml` (names, integers grouped by three, operators,
         intervals, calls, methods, closures, chains, structures), and
         no text is laid out outside the grammar. A `let` or an
         assignment is on one line when it fits, a chain longer than 60
         is broken in its place, another value goes to the next line. A
         new mark, `? align ?` (session `self-grammars-align`), lines up
         the notes of a structure's fields. The rest of rustfmt's
         rules wait for `rust-axum` (below).
    5. *From `procedure.tuml` by transformations.* Once each language
       prints from its metamodel, the Rust that builds each instance
       becomes a transformation from the procedure model, one per
       language: what the step promised (one mapping per language for
       every model). The decisions that need computation (the type
       holding a range, helper names made once) are derived attributes
       or stay in Rust behind a contract (step 56).
       - 5a, the C header's enumerations (started on 2026-12-21):
         `model/transformations/c-header.tuml`, from the bounded view, the
         model and the C target to C's metamodel, makes the banner, the
         include guard, the model's description, the status codes, the
         model's enumerations and the states of each state machine; the
         cartridge adds each class's structure and prototypes after its
         states. The transformation language gained what this needed:
         the constant case (`ITEM_COUNT`, session
         `self-transformation-constant-case`; written in Rust until the
         operation language has `the uppercase of`), `a new line` and `a
         blank line`, and lists of texts (`the texts "a" and "b"`,
         session `self-transformation-texts`). The 33 embedded outputs
         are the same bytes. Then the structures: the storage type of
         each value, its alignment rank, its escaped name and the
         documentation of its range are derived attributes of the bounded
         view's `Value`, read from the C target; members are ordered by
         rank, model order within a rank, the state last. The same bytes
         again, also on variants with a reserved word as a name, a list
         of enumeration values and a list of 70000 values. Then the
         prototypes of `init` and `rules_hold`, with the status codes as
         derived attributes (a single value where a list is made is now
         a list of one). Then the prototypes of events, with the procedures
         as a fourth input (the results an event can have: out of range,
         not allowed, refused) and new terms: the words of a name, a text
         indented line by line, the concatenation of a list of texts
         (sessions `self-transformation-words` and
         `self-transformation-concatenation`); texts among lists joined by
         `followed by` are one element. The same bytes, also with
         parameters named like a local (`status_arg`) or a C keyword
         (`register_`). Then the prototypes of queries (a join in
         parentheses is one element of a list). Then the declarations of
         the bridges with their ACSL contracts (`\valid_read`, bounds,
         `assigns`), made by labelled mappings to C's expressions: the
         whole header is now made by the transformation, the same bytes
         on every model and variant (also a bound at the smallest 32-bit
         integer). Next, 5b: the source, whose bodies need the procedures'
         values as C expressions (casts to storage types, MISRA
         parentheses), then SystemVerilog and `no_std` Rust.
         5b starts with the rules: the procedures carry each class's rules
         as values, rewritten for the target like the branches (session
         `self-procedure-rules`), and the C, SystemVerilog and `no_std`
         Rust cartridges read them there instead of lowering the model's
         rules each; the same bytes on every output of the three. The Lean
         procedure gate makes the rules too, and refuses a wrong one.
         Then instances (`an Atom with text "self"`, session
         `self-transformation-instances`): a fixed node of the target written
         in place, so the C source's many fixed ACSL and C nodes need no
         labelled mapping each; the bridges' contracts went from 19
         mappings to one, the same bytes.
         Then the source joins the header in one transformation, renamed
         `model/transformations/c-embedded.tuml`: a run may start from a
         labelled mapping (`Make a File, the source, from …`; `qed
         transform --entry source`), so header and source share their
         derived attributes. The source's banner, includes and every
         class's `init` (contract, lists emptied by bounded loops, initial
         values, the initial state, the rules checked) are made there; a
         class test needs no condition (`there is a Loop within the value
         of the rule`), and reads a class in each object's own metamodel
         (`Repeat` is both qed's and the procedures'). Same bytes on every
         model and variant (negative and smallest initial values, lists of
         booleans and of enumeration values). Then `rules_hold` and its
         ACSL predicate, for every class whose rules read no list in a
         loop: the procedures' values become C expressions by derived
         attributes (`the c of a Binary`, `the c operand of …` with
         MISRA's parentheses, `x + 0` written `x`), the ranges are checked
         value by value, a list's in a counted loop whose invariant repeats
         the checks before it (`the part of the values … before the
         value`). The predicate's body became expressions, one conjunct a
         line (session `self-c-predicate-conjuncts`; its lines now indented
         by four spaces, otherwise the same bytes everywhere). Then the
         rules on lists: their helper functions (a sum, a largest or
         smallest, `exists` and `for_each`) are made there too, one for
         each distinct key of a loop (its fold, list, element and
         condition, as a made C node, since input objects compare by
         identity), numbered among the class's quantifiers; the cartridge
         adds them to the class's helpers, which the events reuse. Same
         bytes on every model and variant (a variant has every kind, an
         element named like a local or a C keyword, and a helper shared
         by a rule and an event). Then sums over lists and values computed
         in rounds in rules: their intervals (each summed value, the sum;
         the start, the variable, where the rounds stop) are found once by
         the target's rewrite and carried by the procedures (session
         `self-procedure-intervals`), which the C cartridge now reads too
         instead of computing them; the transformation writes the loop
         invariants from them. Every class's rules are now made by the
         transformation but those with a loop inside another. The
         layout of an event's branch condition, joined to the state's test
         on one line when it fits, is now the printer's choice (a `Joined`
         of the C metamodel, session `self-c-joined`, `? fits ?` in
         `c.print.ebnf`), not a width the cartridge measures. Then the
         events that call no operation and loop over no list: their
         contracts (the values left unchanged one a line, a `Continuation`;
         the postconditions), the arguments checked (a `Disjunction`;
         session `self-c-disjunction`), the branches tried on a copy and
         the copy kept if the rules hold. A name in an event is an argument
         unless a loop around it names it; a derived attribute may name the
         metamodel of its class (`The names of a Value of Procedure`,
         session `self-transformation-derived-model`). Then the events
         that loop over lists: their loops join the class's helper
         functions, numbered and shared with the rules', and a quantifier
         is given the arguments of the event it reads; the transformation
         writes all the events of a class or none, so their helpers stay
         in order. Then sums over lists and values computed in rounds in
         events: their helper functions name the transition, and take the
         arguments of the event they read (a sum requires each within its
         range); those a postcondition's contract reads come first. A
         postcondition restating a sum of an earlier branch's condition
         calls that branch's helper (the cartridge used to write a copy
         named after the later transition). Sums and values computed in
         rounds inside a loop's condition take the loop's element, as a
         loop inside another does; a loop whose condition does not read
         its element declares none (the cartridge declared it, unused).
         Then the operations events call: lists copied to
         arrays of the parameter's size, a refusal refusing the event, a
         bridge's result checked against its contract; parameters and
         arguments are paired by `for each … and each …` (session
         `self-transformation-paired`). All 233 events of the models
         and variants compared are now made by the transformation.
         Then the queries: procedures carry them (`selections`, session
         `self-procedure-selections`, checked by the Lean gate), their
         conditions rewritten for the target, and the transformation
         writes their functions, with `minus` new in the transformation
         language (session `self-transformation-difference`); all 9
         queries compared are made by it. Then the library functions:
         procedures carry the bodies of the operations defined by cases
         (`computations`, session `self-procedure-computations`, checked
         by the Lean gate), and the transformation writes their functions
         when their cases read integers, truths and enumerations; all 11
         compared are made by it. A query whose condition loops over a list
         is made too, its helper function given the query's arguments and
         the list's element. Loops inside loops are made too, each with its
         function, the inner one first, given the elements of the loops
         around it (loops are told apart by their shape, without the names
         of the functions inside). Sums and rounds in a query's condition
         are made too, named after the query, given its arguments, its
         element and the elements of loops around them. Then a loop, sum
         or rounds inside a sum or rounds (2026-12-22): each has its
         function, given the element of the sum around it (the cartridge
         refused them: it counted the names bound inside as the sum's own,
         and never wrote such a quantifier as a loop). With that, the
         transformation writes every rule, event, query and library
         function the cartridge writes; the cartridge's printer stays as
         its oracle (`hand_written`), compared byte for byte on every
         model of the repository (`tests/generate.rs`), until it is
         retired. Library operations over lists are not a gap of the
         transformation: the language does not let an operation's cases
         read a list parameter yet (a change to the language and the
         gate). A lesson for the transformation language: the first
         definition that applies is taken, so a definition for a general
         class must follow those for its subclasses; the check now refuses
         a definition hidden by an earlier one.
       - ~~C's printer retired~~ (2026-12-25). Before it went, the
         cartridge ran both on every model it was given, with the printer
         also asked whether it refused: across every model, fixture and
         session of the repository, every ```` ```tuml ```` example of the
         documentation and every model the workspace's tests generate
         (128 distinct outputs), the bytes were the same, the printer never
         refused a model the transformation wrote, and the printer's
         fallback for library operations the transformation does not
         write was never taken (it is now a refusal). The transformation
         is the cartridge's only path: the crate checks the C names and runs
         it (`src/lib.rs`, 284 lines, from 3,225 in seven files; 3,149 lines
         removed with the tests' oracle calls). As SQL and WIT keep their
         printers as oracles in a test, C keeps what its printer wrote:
         `tests/back_to_back.txt`, a digest of each model's text, header
         and source (66 distinct models), which `tests/back_to_back.rs`
         compares the transformation with (`QED_BLESS=1` records a
         deliberate change). `qed gen embedded`, release builds, callgrind
         instructions before and after (the same output): `pump` 641.4M to
         627.0M, `sampler` 521.1M to 506.0M, `probe` 463.5M to 454.1M,
         and the fixtures `rounds`, `basket`, `pool` 2 to 3% fewer, the
         procedures and the bounded view now computed once for both
         files instead of once for each and once more for the printer.
       - *SystemVerilog*, the same path (2026-12-25, first slice): the
         package. `model/transformations/verilog.tuml`, from the bounded
         view, the model and the SystemVerilog target to SystemVerilog's
         metamodel (already a self model with its printing grammar, slice
         3), makes the banner, the statuses as the target names them, the
         model's enumerations, and the states and events of each class with
         a state machine, each type as wide as its values need (the number of
         powers of two below their number). The Rust
         that built it is its oracle (`hand_written`), the same bytes
         on every model of the repository and of the documentation the
         cartridge accepts. Second slice (2026-12-25): the
         banner and the ports of each module, a list unrolled into one
         register per position with `the numbers from 0 to N` (a list like
         any other), its note `the first line of` a description; the
         transformation makes a `Design`, the package and its modules, and
         the Rust adds what is inside them. Third slice (2026-12-25): the
         declarations of the next values and the clocked registers with
         their reset. Fourth slice (2026-12-25): the
         expressions (`now`, on the registers, and `later`, on the next
         values, as derived attributes of the procedures' values), with
         them the block of the next values, which keeps the registers when
         a range or a rule would break, and the properties. Fifth slice
         (2026-12-25): the events' `case`, the queries and the formal
         section, so the transformation makes every file whole. A query on
         a list says for each position whether it is selected
         (`Selection.positions`, made by the rewrite that unrolls lists,
         session `self-procedure-positions`). Sixth slice
         (2026-12-25): what a circuit cannot hold is refused by `Refuse`
         sentences, every element at once where the builder stopped at the
         first, with the same elements and reasons; then the builder,
         which agreed on every model of the repository and of the
         documentation and on a model of edge cases
         (`model/fixtures/hardware/edges.tuml`), was retired for digests
         of what it wrote (`tests/back_to_back.txt`). The cartridge is
         240 lines of Rust from 1,900: it gives the transformation its
         views and checks that no name is used twice. Cost, in
         instructions of a whole `qed gen`: the engine now keeps each
         derived attribute and what lies within an object, and the
         printers read what it made without converting it to Rust types
         and back: the C of `pump` 355M (796M that morning), `hardware`
         257M on `pump` (233M) and 544M on `sampler` (392M): the price of
         a transformation over unrolled lists, a fraction of a second.
       - ~~*`no_std` Rust*~~, the same path (2026-12-27):
         `model/transformations/rust-no-std.tuml` makes the whole source of
         the crate, from the bounded view, the procedures, the model and the
         Rust target. Unlike C's, the decisions the Rust printer took on its
         own texts became questions about values: which names a function may
         not hide, whether it reads the object (then `this`, not `self`,
         names it in the function and in the functions it calls), which two
         values share a function, how functions are numbered (by a shape
         without the names of the functions inside). One decision is of
         width and stays: a choice whose call would pass 60 characters is a
         function of its own, so the transformation measures the text it
         would have (`the length of`). Back to back with the printer on
         the 122 models of the repository and the documentation it accepts, a
         model of edge cases, and the 5,080 crates the workspace's tests
         generate (581 distinct): the same bytes. Then the printer went for
         a record (`tests/back_to_back.txt`). What the comparison did not
         show, compiling the edge cases did: three kinds of model whose crate
         had never compiled, and three lints of clippy (changelog).
         A table of 25 cases found the engine's bound: 64 attributes within
         one another, which C had passed too, at 40; it is 256 now.
         Cost, in instructions of a whole `qed gen` (callgrind, release):
         `embedded` 323M to 376M on `pump` and 270M to 322M on `sampler`;
         `wasm`, which generates no C, 86M to 160M and 73M to 142M. Of the
         74M more, half is reading the transformation at each start, a
         third running it, the rest printing. It was 416M and 176M before the
         engine kept the names it writes (a reserved word is asked of every
         name, 50 times) and the lexer allocated a word once; C and
         SystemVerilog gained too.
       - *What the transformations share* (2026-12-27, session
         `self-transformation-using`). Before, 41 definitions were written in two
         files or three, 13 of them by C and SystemVerilog, and `no_std` Rust
         reads 43 that C has. `using BoundedReading` in the first sentence of
         a transformation now reads another's definitions as its own: 48
         definitions, 126 lines. The 13 copies went from SystemVerilog's, and
         Rust's, which would have had its own of some 40, has none. It took 77 lines of Rust and a
         phrase of the grammar, and the next fixed-size target starts with
         them. It is a use, not an inheritance: the two read the same
         metamodels in the same order, one's own definition stands instead,
         and nothing is overridden from below. Left: 19 definitions
         shared by the Python and the TypeScript types, whose
         transformations read different metamodels (TypeScript the
         profile too), so a use must first allow a subset of them, once it
         can show that no class name changes its meaning.
         `each Call within the rule` came with it: every object of a
         class inside a value. C lists the loops and the fields of a value
         with a definition for each kind (28 definitions); Rust asks.
    6. *What `rust-axum` needs* (looked at on 2026-12-27, from
       `rust_layout.rs`, its 377 files counted in slice 4, and what the edge
       cases of `no_std` Rust show: four lines rustfmt would lay out
       otherwise, as the printer before did). In the metamodel: chains of one operator as a
       list of operands, since rustfmt puts each on its own line, those of `&&`
       inside `||` one step further in (nested pairs, as now, cannot say
       which break together); `if … else` and `match` as expressions, blocks,
       `.await`, macros, texts, `use` lists, modules, private items,
       attributes on fields and variants with values. In the grammar: call
       arguments one per line beyond 60 columns, the last one, a closure or
       a structure, opened on the call's line (`? fits ?` alternatives in
       this order), `if … else` on one line within 50. In the marks: the
       two rules that read what is already written, the one-line pairs
       after a wide prefix (`? within N ?`, a test of the column) and the
       short root of a chain that takes its first link. Then the
       expressions of a service as a transformation from the
       procedures, as here: its values are decimals, texts and optional ones too
       (`cartridge-api/src/rust.rs`, some 950 lines), and its library of loops is
       iterators, not functions.
- **54f. Grammar checks in qed's own checks.** Every grammar qed owns (the
  model and patch grammars that `qed grammar` exports, and each printing
  grammar of 54a) is checked on every change:
  - no rule left undefined, none unreachable from the start, none useless
    (deriving no text);
  - the conventions written in the grammar hold: each choice is decided by
    the next word (LL(1)) where the grammar says so; the places that need
    more lookahead are listed, with the reason (today two: `no two … have
    the same A and the same B`, and parenthesised values in conditions);
  - no ambiguity: LL(1) implies it where it holds; elsewhere a search for
    two parse trees of one text, and an LR(1) check when Englib has one;
  - the exported grammar and the parser agree: every model and patch of
    the repository is accepted by both (as `scripts/check-grammar.py`
    already does with Lark).
  How, as agreed with Englib on 2026-12-20:
  - **qed finds, Englib proves.** qed desugars each grammar from its own
    grammar model to plain BNF (`?`, `*`, `+` and groups become helper
    rules), keeping the mapping so that a conflict or a witness is reported
    in qed's terms, with the rule and the example. It computes nullable,
    FIRST and FOLLOW sets and the LL(1) table in Rust, and writes them as an
    Englib certificate. The certificate is checked, not trusted: the
    checker verifies that the sets are closed and that the table covers
    every lookahead.
  - **Two certificate kinds** (Englib 0.9.2): `cfg-ll1`, which with a
    proved theorem (`Englib.Grammar.LL1.unambiguous`) shows the grammar
    unambiguous; and `cfg-ambiguous`, a text and two leftmost derivations,
    for a witness qed finds. A grammar that is not LL(1) may still be
    unambiguous, and finding no witness proves nothing: qed says so,
    and never reports a search as a proof.
  - **Where each applies.** The model grammar is not LL(1) as a whole
    today: on 2026-12-19 Englib found 164 conflicts, 132 of them inside
    values, the rest the two places that need more lookahead. So qed
    certifies the sublanguages that are LL(1) and lists the others with a
    search for witnesses only, until an LR(1) kind exists. Reducing the
    conflicts inside values (left-factoring, as for conditions) is part of
    this step.
  - **Not covered by either kind:** the lexer (which words are reserved,
    where a name ends) and unused rules. qed checks unused rules itself
    until Englib has a kind for them; the lexer stays qed's own check.
  - **The checker.** `englib-check`, pinned at exactly 0.9.2 (older
    programs refuse the grammar kinds; new kinds come with new releases).
    The program comes inside a per-platform crate fetched by Cargo and
    checked against its SHA-256, so offline builds work through `cargo
    vendor`; on other platforms, `ENGLIB_CHECK` names a program from the
    release archive, or the container image is used. CI installs it; a
    local check without it says the proofs were skipped, and still runs
    qed's own checks. Englib's Lean sources are never vendored or built in
    qed's CI.
  - **Status (2026-12-23).** `qed grammar --check` computes the LL(1)
    conflicts of every grammar; for those qed reads text with (models,
    patches, targets, transformations, Alf) each must be listed with its
    reason in `model/grammar/lookahead.tuml`, a model of instances. One
    not listed, or listed and no longer a conflict, fails the check (in
    CI, and in `cargo test` for qed's own four). The plain BNF is
    left-factored as it is made (alternatives sharing their first words
    joined, a rule whose alternatives begin like another alternative copied
    in first; the same language, the readable EBNF unchanged): the 70
    conflicts became 51, none left in the target grammar, listed in 14
    groups. What remains is not a shared opening: lists followed by their
    own first word, phrases nested in phrases with the same continuation,
    values that are recursive, and the two places known to need more
    lookahead. `qed grammar NAME --certificates DIR` writes the Englib
    certificates, and CI proves them with the checker of Englib 0.9.3
    (pinned by its SHA-256): `cfg-useful` for every grammar (Englib now
    has the kind, so unused rules are proved, not only checked by qed),
    `cfg-ll1` for the grammars of targets, SQL and WIT. For a grammar
    that is not LL(1), qed builds its LALR(1) automaton and writes
    `cfg-lr1` when it has no conflict. Its first run found an ambiguity
    in the model grammar: `set the x to the result of f` derived both as
    a call and as a value (the parser took the call, as a comment of the
    grammar said). A call is now written with `or refuse` only, a call
    that does not refuse being a value, and the two share one rule for
    `the result of`: the same language, with one derivation, and the
    model grammar's LALR(1) conflicts went from 36 to 19 (patches from 42
    to 19). The plain BNF now carries what follows a list into the list
    when the list is used once (`h = ε | x h` followed by `β` becomes
    `h' = β | x h'`, then left-factored; through rules used once, as the
    states then the transitions of a state machine): the same language,
    the end of the list decided by the next word. The conflicts showed a
    second ambiguity: `- the house stands on the plot`, the name and the
    verb both written `name`, had a derivation for each split of the
    words; it is now one run of words, which the declared verbs split
    (as `relative` already was). Model grammar: 7 LALR(1) conflicts left
    (patch 9), of four kinds, each decided by the second or third word
    and none an ambiguity: `to the power of` beside `add … to the`, a
    comma after `one of A, B` beside `, then`, `and the same` beside a
    condition's `and`, `is a Pump` beside a comparison. The
    transformation grammar's 25 include real ambiguities: a value that
    ends with a value or a condition (`each x of L such that the a is B`,
    `the a of X`) followed by `minus`, `before`, `sorted by` or `such
    that`, which may belong to the inner or the outer value; the parser
    takes the inner. That choice is now written into the plain BNF
    (2026-12-23), with no change to the language: the groups of words
    that may go on with a value are listed as `Suffix` entries of
    `lookahead.tuml`, and the BNF drops empty parts and refines each rule
    by the words that may follow it, so that a value followed by a word
    of a group never ends where it could have gone on with that group.
    The transformation grammar is then LALR(1) with no conflict (5055
    states), so every text has one derivation, the parser's; `qed grammar
    transformation --check` says so, and writes a `cfg-lr1` certificate, which CI proves once a released `englib-check` knows the kind (0.9.3 does not). A
    test reads every transformation of the repository with the automaton.
    One canonical print changed: a value that ends with a `from` list is
    put in parentheses before a comma (`for each x of (a Y from the z),
    …`), as only `, and` continues the list. The model grammar's 7
    conflicts (patch 9, Alf 1) needed two or three words, not a change of
    language: `--check` and `--certificates` now rewrite these grammars in
    plain BNF so that one word decides (`grammar::push`: the words after a
    rule copied into its end, optional parts written in place where needed,
    each rewrite kept only if it removes conflicts), with no conflict left
    (model 1192 productions and 3677 states, patch 1309 and 3991). A test
    reads every model and patch of the repository with the rewritten
    automata. With this, every grammar qed reads text with is shown
    unambiguous; Englib's checker from its main branch accepts the four
    `cfg-lr1` certificates (released `englib-check` 0.9.3 does not know the
    kind yet). Since 2026-12-24 CI pins Englib 0.9.4, which does: the
    `cfg-lr1` certificates are proved in every run. Next: `cfg-ambiguous`
    witnesses for printing grammars.
- **54e. Round trip.** Every generated file is parsed back with the
  target's grammar. In CI it is also parsed with an independent grammar
  where one exists (antlr/grammars-v4, tree-sitter), so a mistake in our
  own grammar cannot hide a mistake in the output.
- **54g. Parsers generated from the same grammar, so lifting and printing
  cannot drift (added on 2026-12-20).** Today a language is written by one
  piece of code and read by another: `.tuml` is printed by `qed fmt` and
  read by the hand-written parser, and checked against the exported grammar
  only by tests (`scripts/check-grammar.py`); generated code is printed by
  the cartridges, and `qed lift` reads edits back by searching for model
  changes whose regeneration reproduces them (step 18c). Once a grammar and
  a mapping print a language (54b), the same pair reads it:
  - **The parser is generated Rust code, not a grammar interpreted at run
    time.** The self cartridge writes a recursive-descent parser from the
    grammar model: one function per rule, choices decided by the LL(1)
    table of 54f, places that need more lookahead written out as the
    grammar lists them. Nothing is loaded when qed starts, and it is a
    fixed point like the rest of `generated/self/`. Speed is the condition,
    not the goal: today's parser reads qed's largest model in about 1 ms,
    and the generated one replaces it only if it is as fast (compared by
    instruction counts, not wall-clock time) and gives the same IR on every
    model and fixture.
  - **Diagnostics stay.** The hand-written parser says what it expected
    and proposes a fix (`insert "of"`). The expected words come from the
    FIRST sets; the fixes and hints become annotations of the grammar
    model, so they are data the gate can check, not code beside the
    parser.
  - **Lifting as the inverse of printing.** An edited generated file is
    parsed with the printing grammar into a derivation, and the mapping of
    54b is read backwards to the model elements and attributes that
    printed each part. The lift then knows which element an edit changed
    instead of searching for it, and refuses, with the rule and the
    element, an edit that no attribute of the model can print. The laws of
    18c stay checks: printing the lifted model gives the edited file back.
  - **Order.** qed's own language first, after 54f (the parser follows
    the LL(1) sublanguages and the two listed exceptions), with the
    hand-written parser kept back to back until every model and fixture
    reads the same, as `oracle.rs` is kept for the lowering. Generated
    code next, target by target as each moves to 54b; the search of 18c
    remains for targets still printed by hand.

## Standards and their place

| Standard | Use |
| --- | --- |
| ISO/IEC 14977 EBNF | how grammars are written and exported (as `qed grammar` already does) |
| ANTLR G4, tree-sitter grammars | parsing: lifting and the round trip; imported only as a starting point for a printing grammar |
| OMG MOFM2T | the vocabulary of model-to-text mappings; qed writes mappings in its own language, as it does transformations (QVT's role) |
| OMG Alf 1.1 | the first target printed from a grammar (54c) |

## Order

54a and 54f first: qed's own grammars are already exported and already
checked by hand through Englib, so checking them on every change protects
the language before any printer depends on grammars. Then 54b and 54c
(Alf), 54d, 54e, and 54g, first for qed's own language, then for each
target printed from a grammar.

## Open questions

- **Layout without a formatter library.** For targets with none, layout
  rules could be part of the grammar model (SDF3's templates carry layout)
  or a separate model per target, as Topiary's query files are.
- **Ambiguous grammars.** A grammar used for printing only needs every
  derivation to print one way; parsing needs every text to read one way.
  Targets whose official grammar is ambiguous (C's typedef names) need a
  printing grammar that is a subset, proved to read back the same.
- **How much is gained** is measured, not assumed: lines of Rust removed,
  refusals moved from compile time to generation time, and the time to
  add a target, compared on the benchmark (step 47).

## Related

- Step 34 (lowering written in qed); step 42k (Alf); step 50 (open
  customisation); step 52 (frontends, crates).
- [`docs/research/transformations.md`](../research/transformations.md),
  section "Printers only print": the rule this step makes checkable.
