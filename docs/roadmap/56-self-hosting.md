# Self-hosting completed (step 56)

Asked by the maintainer on 2026-12-21: what is needed for qed to build
qed. The aim, stated on 2026-12-07, is that each version of qed is built
from its models by the previous version, and that the result is a fixed
point.

## Where it stands (2026-12-21)

Measured in lines, by `find … | wc -l`:

| What | Lines | Made how |
| --- | ---: | --- |
| `generated/self/` (IR types, Rust and Lean) | 16,900 | generated from `model/self/*.tuml` (3,600 lines), a fixed point (step 4) |
| `model/transformations/` (procedures, lowering, structure, self, Alf) | 1,400 | qed's own behaviour, written in qed and run by `qed-transform` |
| Hand-written Rust (`crates/*/src`) | 85,600 | |
| Hand-written Lean (`lean/Qed`, `Main.lean`) | 11,900 | |

So qed's data is self-hosted, and so are several of its transformations:
- the procedures (step 21);
- the lowering to platforms (step 34);
- the structure of the self cartridge (8e);
- the Alf export (54c).

Its catalogues are models too:
- rules (`diagnostics.tuml`);
- words of the language (`language.tuml`);
- targets, units and verbs;
- the change loop (`process.tuml`).

Most of its *behaviour* is still hand-written Rust. The largest parts:

| Part | Lines | Path to the model |
| --- | ---: | --- |
| Parser, resolver, printer, patches of `.tuml` (`crates/model/src/tuml`) | 17,900 | 56a, 56b |
| Lifting and translation (`crates/lift`, `crates/translate`) | 15,900 | 56c |
| Cartridge printers (`crates/cartridges/*`, `cartridge-api`) | 21,300 | step 54, then 56c |
| Command line, MCP, LSP (`crates/harness`) | 7,400 | 56d |
| Interpreters (`crates/sim`, `crates/transform`) | 4,800 | 56e |
| The Lean gate | 11,900 | 56f (its kernel stays hand-written) |

## What "self-hosted" means here

The end state is not "no hand-written code". qed's action language
deliberately has no general loops, mutable variables or unbounded
recursion (step 35), and that boundedness is what makes models checkable.
Parsers, interpreters and the Lean kernel need more than that. So:

1. **Every component is either generated from a model or a port with a
   model contract** (step 18b). A port is hand-written code behind a typed
   interface whose operations the model states by what they take, give and
   refuse. It is checked at the port and by back-to-back tests.
2. **The trusted base shrinks and is named.** It is the Lean kernel and
   checkers (the trust anchor; generated proofs are checked by it, never
   trusted), and the printers' runtime; the transformation engine left it
   for the ports (56e). It is
   listed in a model, with its size tracked.
3. **Bootstrapped by the previous version.** Stage N-1 (the pinned `qed`
   of the last release) generates stage N's generated code from stage N's
   models. Stage N regenerates the same bytes from the same models, as
   compilers check stage 2 against stage 3.

## Steps

- **56a. qed's languages printed from grammars.** The model, patch and
  transformation languages printed by grammar mappings (54b) from their
  metamodels, back to back with the hand-written printers until they agree
  byte for byte on every model, patch, session and docs example. Then the
  hand-written printers go. This needs the printing grammar to keep
  written spans (no reliance on canonical wording) where tools edit by
  source position.
  **First part done (2026-12-24): qed's grammar is a model.** The rules
  of the model and transformation languages, and the declarations patches
  share with models, are eleven grammar modules in `model/grammar/qed/`,
  EBNF that `qed grammar` reads (`PrintingGrammar`, with a module's joins
  as `uses`, self session `self-grammar-uses`); the Rust modules are gone
  and `model/grammar/tuml.ebnf`, a hand-kept copy, with them. Two parts
  come from Rust tables so as to keep one source (`? accepted phrases ?`,
  `? time units ?`). Every export, check and certificate is byte for byte
  as before. A patch's head and operations, which name the model a patch
  changes, and target models stay in Rust.
  **Second part under way (2026-12-24): the model language printed from
  a grammar.** `model/self/sentences.tuml` is the language as it is
  printed (sessions `self-sentences`, `self-sentences-classes`); the
  transformation `model/transformations/tuml.tuml` makes those sentences
  from the IR and `model/grammar/tuml.print.ebnf` prints them
  (`qed_transform::tuml`). It writes the head of a model, its code
  elements, enumerations, classes with their attributes, and
  associations, and is byte for byte the canonical printer on every
  model of the repository and of the documentation; a test keeps the two
  printers equal. Initial values, derived attributes and rules followed
  (session `self-sentences-values`): their expressions are the IR's own,
  copied into the sentences, which use the Expressions package, and
  printed by grammar rules in layers (values: `plus`, then `times`, then
  factors; conditions: chains of `and` or `or`, quantifiers in
  parentheses before a connector). Names, numbers and texts are word
  classes; two choices are a word class each: a number is written with
  its unit only when the factor is 1, and a part of `are distinct` names
  its path innermost first. 278 of the 286 values of the repository's and
  documentation's models print byte for byte; formulas, characters of a
  text and rules with parameters are refused by name. The change loop now
  reads the models a patch's `Use` adds, as `qed apply` does. Then every
  other declaration (sessions `self-sentences-machines`,
  `self-sentences-rest`): operations with their cases, state machines
  with their states and transitions, queries, requirements (each element
  that meets one named as the requirement names it, worked out in the
  transformation), preferences and instances, whose written values are
  the IR's own (the sentences use the Instances package). A list written
  `A, B and C` keeps its last item apart, since a repetition of the
  printing grammar takes all it can. On the corpus: 36 of 37 state
  machines, 25 of 29 operations, 23 queries, 18 requirements, 6
  preferences and 239 instances print byte for byte; what is refused holds
  a formula. Then formulas, in their own layers (sums, products, signed
  values, powers, atoms, with superscript exponents and `√(…)`, `|…|`,
  `⌊…⌋`, `⌈…⌉` as word classes and literals), characters of a text, rules
  with parameters (session `self-sentences-rule-params`), and the summary
  and structure levels of `qed context`, made by cutting the model down
  before it is printed. **The generated printer now covers the whole
  language**: nothing is refused, and every model of the repository and
  the documentation prints byte for byte as the hand-written printer at
  all three levels. Interpreted, it is about 17 times slower than the
  hand-written printer (25M instructions to print `qed.tuml`, against
  1.4M), so before the switch the printer is compiled (decision of
  2026-12-24): the self cartridge compiles the printing grammar into Rust
  functions over the sentences' own types (`generated/self/rust/printer.rs`,
  `crates/cartridges/self/src/printer.rs`, made by `qed gen self` with
  the Sentences metamodel), which print every model of the corpus as the
  interpreter does at 2.4M instructions instead of 8.4M; then the
  transformation (`generated/self/rust/sentences_of.rs`,
  `crates/cartridges/self/src/transformation.rs`): the interpreter's
  values over the metamodels' own types (an object of the input a
  reference into it, an object made the target's own value), each
  attribute read a `match` written once, variables Rust variables,
  mappings and derived attributes functions, the choice of a mapping and
  the joins of the interpreter (`qed_model::transformed`). It makes the
  same sentences as the interpreter on every model of the corpus, and the
  whole printer, compiled, takes 3.8M instructions on `qed.tuml`, against
  25M interpreted and 1.5M for the hand-written printer. Since then
  every model qed prints (`qed fmt`, `qed apply`, the editor) is printed
  this way (`qed_model::tuml::printed`); the hand-written printer stays
  as a second opinion, kept equal by the corpus test. Conditions and
  values printed alone (a rule's or a guard's condition, for reviews,
  diagrams and generators) come from the rules `condition` and `value`
  of the same grammar, compiled as functions of their own, and so do an
  attribute's type, an association's end, a transition's label, a query
  and an instance: each made alone by its mapping (the transformation
  compiles one function per mapping of one source, outside any model)
  and printed by a rule of its own (`attribute_type`, `end_text`,
  `transition_label`, `query_text`). The inventory of elements (each
  element as one sentence, for review diffs and the editor) and the
  items of requirements follow: each declaration made by its mapping
  within the model (`Within`, the mappings of any number of sources run
  on parts of one input, its objects found by id) and printed by its
  rule. Every public printing function of qed now runs from the models,
  each kept equal to the hand-written printer by the tests. Then the
  hand-written printer (some 2,000 lines of Rust) was deleted
  (2026-12-24): the tests now keep the compiled printer equal to the
  interpreted one, the canonical files fixed, and every part printed
  alone written as in the print of its model. **Third part under way
  (2026-12-24): transformations printed from a grammar.**
  `model/grammar/transformation.print.ebnf` reads a transformation's IR
  directly (no sentences model: the IR is close to what is written) and
  prints every transformation of the repository and of the documentation
  byte for byte as the hand-written printer
  (`crates/model/tests/transformation_print.rs`), interpreted for now.
  Where the hand-written printer decided parentheses with recursive
  predicates, the grammar has layers: a value that ends with a `from`
  list is `open`, a value before a comma `closed`. Printing grammars
  gained what this needed (`a, b and c` by repetitions that give items
  back, objects printed whole, `items+=END`, `x=ABSENT`). The compiled
  printer learnt the same (a cursor's high bit marks a list taken from),
  the self cartridge compiles the grammar
  (`generated/self/rust/transformation_printer.rs`), and the hand-written
  transformation printer (527 lines) was deleted the same day: every test
  that held a transformation's canonical text now checks the compiled
  printer. Then patches (2026-12-24): `model/self/patches.tuml` (self
  session `self-patches`) is a patch as it is written, its declarations
  already printed by the model's grammar, and
  `model/grammar/patch.print.ebnf`, compiled by the self cartridge
  (`patch_printer.rs`), writes its head and operations. The three tools
  that wrote patches by hand (`qed lift`'s round trip, the OCL import,
  the fixes of preferences) build one and print it. With this, every
  text qed writes in its own languages comes from a grammar; reading a
  patch (its head and operations) is still the hand-written parser's,
  which is 56b. The transformation language gained what
  the printer needs: the article of a name (`the article of`, `the
  capital article of`; self session `self-naming-article`), a count
  written as a decimal (`the decimal of ... with decimals ...`; session
  `self-decimal-term`), and `with` ends a name. The printer lives with
  the engine, which depends on the model crate; for it to replace the
  hand-written one, the engine moves into the model crate or the
  printer's callers move to the engine.
- **56b. Parsers from the same grammars.** Rust parsers generated from the
  grammar models (step 54, "the same grammar parses"), qed's own language
  first. They are kept back to back with the hand-written parser on every
  file and on error positions and messages, and adopted only if they are as
  fast and give the same diagnostics. Name resolution follows as a
  transformation from the syntax metamodel to the IR, as lowering did in
  step 34, with the Rust resolver as the oracle.
  **First part done (2026-12-24): patches read from their printing
  grammar.** The self cartridge compiles `model/grammar/patch.print.ebnf`
  into a parser as well as a printer (`generated/self/rust/patch_parser.rs`,
  `crates/cartridges/self/src/parser.rs`): one function per rule, which
  reads a patch's head and operations into the Patches metamodel, each
  declaration, name and item as the text written (a span, by position).
  How a printing grammar is read is `qed_model::grammar::reading`: words
  as they are, layout marks as spacing, alternatives that begin alike
  read once (the `a, b and c` lists), then decided by the next two words
  at most, never undone; the grammar check refuses what this cannot
  decide. What the grammar does not say, where a part of the model
  language ends, is said by classes of words (`TUML_DECLARATION`,
  `TUML_MODEL`, `TUML_MACHINE_ITEM`, …) that the model's own parser reads
  from the same tokens (`tuml::syntax::reading`), so their extents,
  positions and errors are its own; printed, they are written as they
  are. A word assigned (`what="operation"`) is new in printing grammars.
  Back to back with the hand-written `parse_patch`
  (`crates/model/tests/patch_read.rs`) on the 141 patches of the
  repository (files, session rounds, documentation examples, patches in
  Rust sources) and 61 malformed or unusual ones: the same patch, every
  position included, every declaration read again alone the same, the
  patch printed from the texts read the same, and the same errors
  (position, message and what was expected), with no difference. It is
  not adopted yet: reading every patch of the repository ten times takes
  297.8M instructions by hand (callgrind, release, less finding the
  files), 300.7M compiled without the texts (+1%, as `tuml::apply` would
  read), 317.3M with them (+6.5%). The parts both share (the lexer, the
  declarations) are the same code; what remains is the Patches object
  the compiled parser builds and then turns into the patch the model's
  patching applies, and the texts. The hand-written parser kept reading
  patches for `apply`, error recovery and completion, with the test
  holding the two equal.
  **Second part done (2026-12-25): the compiled patch parser adopted,
  transformations read from their grammar.** The compiled parser reads
  straight into the syntax the patching applies: the reader makes the
  parts of each object (`Made`), values go to slots (`Slot`), and the
  Patches metamodel is made only when the texts are asked for.
  Punctuation is read as tokens, and the first word of a declaration a
  test found starting is not tried again. Reading every patch of the
  repository ten times: 493.3M instructions by hand, 483.7M compiled
  (-2.0%; callgrind, release, less finding the files; measured locally,
  as the workhorse has no valgrind). So `qed apply`, error recovery and
  completion read patches with it (`tuml::syntax::parse_patch`,
  `parse_patch_recovering`, `expected_at_end`); the objects of the first
  rule recover after an error, resuming at the words the grammar's
  operations begin with (now `Change:` and `Use` too). The hand-written
  reader of the head and operations (175 lines; `syntax.rs` went from 848
  to 674) left production code for the
  tests (`tuml::syntax::by_hand`): the oracle of the back-to-back test,
  which now also compares recovery and what is tried at the end of every
  line. Transformations: `transformation.print.ebnf` is compiled into
  `generated/self/rust/transformation_parser.rs`, which reads the head,
  derived attributes, refusals, mappings, sources and items
  (`tuml::transformation::reading`). Its values and conditions cannot be
  read within two words (a condition begins with a value whose end only
  the words after it tell, conditions reach themselves before a word, a
  parenthesis opens a value or a group of conditions, which only its
  `otherwise` tells), so the grammar leaves them to the transformation
  parser: `? parsed term, condition, primary ?` (a new attribute of
  `PrintingGrammar`, self session `self-grammars-parsed`). Reading also
  gained classes that only test (`TUML_OWN_VARIABLE`) and flags of one
  word (`many?="are"`). Back to back
  (`crates/model/tests/transformation_read.rs`) on the 23
  transformations of the repository: the same; on 48 malformed ones, 10
  known differences (messages where the hand-written parser says more,
  a label it tells by two words, parts out of the grammar's order, which
  it accepts). Not adopted: not the same diagnostics, and 0.27% more
  instructions (1,427.1M by hand, 1,430.9M compiled). Open for 56b:
  models, whose rules are layered and need the grammar to say where
  names end (`followed by`, `in` and a unit, `that`); a reading grammar
  of the transformation's values; recovery for transformations.
  Models (2026-12-25): `tuml.print.ebnf` is compiled into
  `generated/self/rust/model_parser.rs`, which reads a model's head,
  decides each declaration and reads classes with their attributes,
  derived values, rules, operations and instances
  (`tuml::syntax::model_reading`, objects made into the syntax tree the
  resolver reads). Types, values, conditions, cases, state machines,
  associations, queries, requirements and preferences are left to the
  model parser (`? parsed … ?`, 16 rules). Where a name of several words
  ends is data of the grammar: the phrases before which every name ends
  after its first word, `? names end before "followed" "by", "in"
  TUML_UNIT, "that" ?` (a new attribute of `PrintingGrammar`, `name
  ends`, self session `self-grammars-name-ends`), and the name's follow,
  which the self cartridge computes from the grammar (two atoms of what
  its rule reads next: `of` and an article after a derived value's
  name, `for` and an article after an operation's); a word of the
  language or punctuation ends it anyway. Reading also gained classes of
  one word tested past the next word (`A Pump, also called …` against
  `A Pump has`), flags of several words (`refuses?=( "or" "refuses" )`)
  and the phrases a decision expected past its first word. The grammar
  was restructured for reading without changing its print (the head's
  `uses` list, a class's kind and body, an operation's body, a slot's
  values as rules of their own). Back to back
  (`crates/model/tests/model_read.rs`): the same syntax, positions
  included, and the same IR on all 392 models of the repository, sessions
  and documentation examples; on 67 malformed ones, 15 known
  differences: 9 of recovery (the hand-written parser resumes at the
  next attribute of a class, or reads a rule on as if its `for` were
  there, the compiled one at the next declaration), 5 of messages
  (where the hand-written parser explains, or names one of the grammar's
  two choices) and 1 of where a name ends (`The double of Pump`: the
  grammar ends a derived value's name before `of` and an article, the
  hand-written parser at any `of`). Not adopted: not the same
  diagnostics, and 8.9% more instructions (934.6M by hand, 1,018.0M
  compiled, reading the 30 self models, 7,239 lines, ten times;
  callgrind, release, less reading the files): the objects the compiled
  reader hands over, their boxing and the lookups of their attributes,
  as lexing and the model parser's own rules are shared.
  **Third part done (2026-12-26): the compiled model reader adopted,
  every declaration read from the grammar.** `tuml::parse`, recovery,
  completion and the declarations inside patches use
  `generated/self/rust/model_parser.rs`.
  - *Errors.* What the reader says it expected is data of the grammar, a
    new term of printing grammars (`? expected a class name ?`,
    `Expectation`, self session `self-grammars-expected`): before a part
    its name in an error, as the last alternative what the choice says.
    An item of a list (`"-" attributes+=attribute_line`) recovers at the
    next one: as attributes, transitions and the items of requirements
    did, now also values, states, cases, ends, slots and holders. A word
    left out before an article is reported and read on, wherever the
    grammar has one (`for`, `of`), where the hand-written reader did so
    for rules and requirements.
  - *Declarations.* All sixteen are in the grammar. Kinds are told apart by at
    most five words (`A Viewer is an actor`), the least that does, each
    a word of the grammar or one word of a class; what none tells apart
    but begins alike is read once and then decided (`, also called …, is
    text` and `…, has`). Repetitions that what follows may begin alike
    are decided by two words. Left to the model parser are types,
    bounds, patterns, values and conditions (18 rules), and an element
    that meets a requirement. The sentences of rights and preferences hold their
    whole lists (session `self-sentences-whole-lists`), so the grammar
    writes and reads `a, b and c` as in patches.
  - *Cost.* Objects are read into typed parts and made into the syntax
    tree. What the parser tried at a word is noted without making a text
    of it, which both readers paid for. Reading the 30 self models ten
    times (callgrind, release, less finding the files): 545.3M
    instructions compiled, 545.5M for the hand-written reader with the
    same notes, 978.6M for the one qed used before.
  - *Oracle.* The hand-written reading (1,490 lines) is in
    `syntax/by_hand`, for the tests: the same syntax and IR on every
    model of the repository, sessions and documentation; on 82,030
    models broken in one word, no error worse, by a rule the test states
    (the same place or further, all that is named, all that is offered),
    with the differences where the compiled reader is better listed with
    their reasons; the same words offered at every other word.

  - *Measure* (`qed architecture`, with step 58's Python types merged in):
    generated or written in qed 29% to 30%, hand-written 60% to 59%;
    `crates/model` 35,008 to 32,416 hand-written lines, 734 of them the
    oracle of patches, now counted with the tests as this one's is
    (`by_hand`).

  **Fourth part done (2026-12-26): the compiled transformation reader
  adopted.** `tuml::transformation::parse` is
  `generated/self/rust/transformation_parser.rs`; values and conditions stay
  with the transformation parser (`? parsed term, condition, primary ?`), as
  those of models do.
  - *Errors* are the grammar's (`? expected … ?`), the parts of a
    transformation come in any order as before (a repetition of a choice,
    printed in the canonical order), and reading resumes after an error at the
    next item of a mapping or the next part, new for transformations: `qed
    check`, `parse` and `fmt` report every error.
  - *Oracle.* The hand-written reading (200 lines) is in
    `transformation/by_hand`, for the tests: the same on every
    transformation of the repository; on 104,068 of their parts broken in
    one word, no error worse by the rule of models (the same place and all
    that is named, or further), 744 messages that say more.
  - *Cost.* Reading the 28 transformations of the repository ten times
    (callgrind, release, less finding the files): 1,472.1M instructions
    compiled, 1,472.7M by hand, 2,274.6M for the reader qed used before: the
    parser both share no longer copies each word it looks at.

  Open for 56b: types and bounds, whose errors explain more than a
  grammar says; values and conditions, which no few words decide; name
  resolution as a transformation.
- **56c. Cartridges as transformations and grammars.** Step 54 moves the
  printers' syntax into grammars. What remains in Rust (choosing what to
  print) moves into transformations to platform models, as procedures did
  in step 21. The same is done for the lifters, read through the inverse
  of the printing mappings (step 54, lifting).
  **Progress (2026-12-25):** the `c-embedded` cartridge is a
  transformation and a grammar: `c-embedded.tuml` makes the whole header
  and source, `c.print.ebnf` prints them, and the hand-written printer
  (3,149 lines) is retired after a back-to-back run on every model of the
  repository, the documentation and the tests; what it wrote is recorded
  for the test that replaces it (step 54d). The `verilog` cartridge's
  package is made by `verilog.tuml`, back to back with its Rust builder;
  its modules are next (they need ranges of integers in the
  transformation language). Measure (`qed architecture`): the C
  cartridge 3,193 to 284 lines, `model/transformations` 3,007 to 3,090;
  27% to 28% generated or written in qed, 3% ports, 8% trusted, 61%
  hand-written.
  **Python, first cartridge (2026-12-26):** `python-mcp` is two
  transformations and the printing grammar of Python that `python-types`
  brought. `tool-server.tuml` makes a `ToolServer`
  (`model/self/tool-server.tuml`: tools, the contracts of their values, the
  objects they hold), whatever its language, with its refusals;
  `python-mcp.tuml` makes the modules of the package from it. The Python
  metamodel grew functions with typed parameters, blocks, tuples, lists and
  long texts, all laid out by the grammar at the profile's width. The
  transformation language grew three phrases only (`the single line of`,
  `the sentence case of`, `the phrase of`). Back to back with the printer
  they replaced, then retired it for a record of what it wrote. Left in the
  crate, and why: whether a name of the profile is a Python name (a
  transformation reads no text letter by letter); a class that holds itself
  (following it has no end); the regular expression of a pattern;
  `pyproject.toml`.
  Measure: the crate 1,959 to 383 hand-written lines, with 495 of
  transformations and 285 lines of fixed Python in templates; with the
  library of step 60 merged in, 32% generated or written in qed, 58%
  hand-written.
  **Firestore stores (2026-12-27):** every file of `python-firestore` is
  made by a transformation. `model/self/document-store.tuml` is a store of
  documents whatever its language: collections, the contract of each field,
  queries as filters, orders, lookups and branches, rights.
  `python-firestore.tuml` writes the six modules of the package from it, and
  `firestore.tuml` the security rules and the indexes, which name nothing of
  Python (`model/self/firestore.tuml`, `firestore.print.ebnf`). The contract
  of a value is a package both kinds of servers share
  (`model/self/contracts.tuml`). Compared with the printers they replaced in
  one process on 1,429 stores, then retired them for a record. The
  transformation language needed nothing new; the grammar of Python gained
  sets, open dictionaries, raw texts, expressions that never break, and items
  that give way to others.
  Measure (`qed architecture`): the crate 5,535 to 3,125 hand-written
  lines of Rust, besides 887 lines of fixed Python in templates (443 were
  already apart); 30% to 32% generated or written in
  qed, 54% to 53% hand-written. `qed gen firestore` costs 168 million
  instructions on the Observatory where it cost 36 (callgrind, release
  build), 217 where it cost 39 on the Workspaces. It was 299 and 508 at
  first: the printer wrote every object again for each layout of what holds
  it, and so on inside. What remains is the printing itself, and reading the
  transformation at each start.
  Left in the crate: the reading of a model as a store (keys, references and
  their patterns, conditions as filters, copies, branches, where a right is
  held) with its refusals, and `pyproject.toml`. Next: that reading as a
  transformation `document-store.tuml` from the model, the profile and the
  target, as `tool-server.tuml` is; the profile's `[firestore]` settings must
  enter `model/self/profile.tuml` first, and the mapping of an attribute to a
  `ContractValue` is worth sharing between the two transformations, which the
  language cannot do yet.
  **`no_std` Rust (2026-12-27):** `rust-no-std.tuml` makes the crate's
  source and `rust.print.ebnf` prints it (step 54d, 5); what it shares with
  C and SystemVerilog is in `bounded-reading.tuml`, which the three use: the
  transformation language can now use another transformation. Measure
  (`qed architecture`): the crate 2,958 to 265 hand-written lines,
  `model/transformations` 5,759 to 6,621, the engine 2,397 to 2,548; 31% to
  32% generated or written in qed, 55% to 54% hand-written. Left in the
  crate: the names used twice (a refusal of the transformation could say it,
  as C's and SystemVerilog's could: one of each file's names), `Cargo.toml`,
  whose language has no metamodel here (as `pyproject.toml`), and what
  `wasm-component` asks of the core: its types and its refusals, until its own
  wrapper is a transformation. Next: `rust-axum`, with what step 54d (6)
  lists.
  **`rust-axum`, sized on 2026-12-28:** the generator is 4,051 lines of Rust (`domain` 979, `query` 970, `api` 652, `lib` 465,
  `store` 354, `secrets` 232, `nested` 186, `layout` 112, `formats` 101) that write the service by `format!` of
  strings, plus 14 hand-written templates; 9 files of every service come from it. It is not one feature but a sequence, each
  step to leave every committed output (`generated/local`, `generated/cloud`, the 377 files of slice 4) byte for byte as it is: (1) the
  Rust metamodel and its grammar grow as 54d (6) lists (chains of one operator as a list, `if … else` and `match` as
  expressions, blocks, `.await`, macros, texts, `use` lists, modules, private items, attributes with values), each
  checked on the `no_std` crates before `rust-axum` uses it; (2) what the engine does that the transformation language
  cannot (the regular expression of a format, `rust::string`, widths) is made a term or an operation of the language;
  (3) then the files from the smallest, `error.rs` and `secret.rs`, to `model.rs`, `store.rs` and `api.rs`. `formats.rs` looks
  the smallest and is not: it builds regular expressions with `cartridge-api/src/pattern.rs`, which comes after (2).
  **Firestore, reading as a transformation, first part (2026-12-29):**
  the profile's `[firestore]` settings are in the profile metamodel
  (`model/self/profile.tuml`), and `model/transformations/document-store.tuml`
  makes the header of the store (package, database, context, who reads,
  claim, roles, copy limit) from the model, the profile and the target. The
  cartridge splices what it makes into the store the Rust reading builds,
  and the recorded Python of every store (1,429) is unchanged. The
  collections, fields, queries and rights follow, each moved into the same
  transformation when the record says it writes the same bytes.
  **Second part (2027-01-02):** the collections with their keys, fields,
  references and owners, the objects inside documents, and the 28 reasons
  a model has no store are in `document-store.tuml`; the queries and the
  rights, still in Rust, read the store it makes, so the Rust reading
  (`documents.rs`, `embedded.rs` and most of `lib.rs`) is gone. Compared on
  2,256 models and profiles, each alone: the 1,541 stores are the same
  bytes, and the 715 refused are still refused, now with every reason at
  once where the Rust stopped at the first. Measure: the crate 3,184 to
  2,041 lines of Rust. Left in Rust besides the queries and the rights:
  whether a name is one Python or Firestore can write, and a class that
  holds itself.
  **Third part (2027-01-02):** the queries: their filters, order and pages,
  the document beside each answer, the values copied from other documents,
  the several queries whose answers are merged, and the reasons a query has
  no Firestore form (`queries.rs`, `fanout.rs` and `marks.rs` are gone). A
  model made for it (`tests/stores/asked.tuml`) asks what Firestore cannot
  answer, one query for a reason, since the repository's own models reached
  few of them. Compared on 2,420 models and profiles, each query of that
  model alone too: the 1,589 stores are the same bytes, the 831 refused
  still refused. `StoreQuery.distinct` is now `unique`: a transformation
  cannot set an attribute named by a word of its language.
  **Done for Firestore (2027-01-02):** the actors, who holds them and their
  rights (`rights.rs` is gone): the crate reads no model any more but for
  the spelling of names, a class inside itself and the patterns, and is
  529 lines of Rust where it was 3,184. Two mistakes of the Rust went with
  it: a profile that lets clients read was told to add roles where the
  model has rights, which forbid them; and a literal in the condition of
  who holds an actor lost the decimals of its field (`1.5` was compared as
  150). Next: `rust-axum`, whose printing grammar has to grow first.
  **`rust-axum`, the order changed (2027-01-02):** `error.rs`, `main.rs`, `db.rs`, `limits.rs`, `page.rs`, `auth.rs` and
  `date.rs` are templates with at most a few lines filled in: no model decides what they say, and writing them as trees of
  expressions would make them longer and no safer. They stay templates, as the fixed parts of a Firestore store did. What a
  model decides is in `store.rs` (354 lines of generator), `api.rs` (652), `query.rs` (970) and `model.rs` (`domain`, 2,292
  with its parts), and in the functions of `secret.rs`. The platform model already has the tables, columns and operations,
  so no metamodel of a service is needed between it and the Rust.
  **The tables are done (2027-01-02):** `rust-store.tuml` makes the storage module, and leaves the places of its imports,
  of the lookups by a reference and of the queries, which the crate still writes. Rust gained constants of text, `match`,
  `if` as a value, `.await` and arrays. Found on the way: no test had ever checked that the services are rustfmt-clean,
  since `rustfmt --check` succeeds on what it reads from standard input whatever it finds. 280 distinct files of the 294
  services were not; the tests now compare what rustfmt writes, and the layout agrees with it on 400 random expressions.
  Next: the lookups and the queries, with example models for secrets and paged queries first (four services each), then
  `api.rs` and `model.rs`; and a clear reason where a class is defined in another model, which now says `no Class has the
  id "Enum"`.
- **56d. Commands as a model.** The commands, their arguments, help texts,
  MCP tools and their schemas generated from a model of the command line
  (`model/self/commands.tuml`). Today `main.rs`, `docs/guide/cli.md` and
  `mcp.rs` each restate them by hand.
  **Done (2026-12-24):** `model/self/commands.tuml` (self session
  `self-commands`), a model of instances: 53 forms of commands with their
  words, synopsis, summary and reference text, 17 arguments and 70 flags
  (kind of value, choices, default, repeatable), shared between forms, and
  the 10 MCP tools with 25 parameters and the command each runs. The self
  cartridge generates its types; `qed help`, `tools/list`, the table of
  `docs/guide/cli.md` and the agents' table of tools come from it (`qed
  commands --docs FILE [--check]`, in CI's verify job), and the
  hand-written usage (197 lines) and tool list (95 lines) are gone. The
  parsing of arguments stays hand-written; tests keep it equal to the
  model both ways, and the tools are listed as before, byte for byte.
  Writing the model brought to light flags the help never named (`qed
  conform --learn`, `--extra`, `--machine`; `qed grammar --certificates`,
  `--metamodel`; `qed trace --coverage`), one it named that nothing read
  (`qed lift --lang`), a summary of `qed gen` printed under `qed
  command-test`, and two tools missing from the agents' table (`lift`,
  `conform`). The harness keeps its contract with the model (session
  `self-architecture-commands`). The measure after this step: 27%
  generated or written in qed, 1% ports, 9% trusted base, 63%
  hand-written (`qed architecture`, 2026-12-24).
- **56e. Interpreters as ports.** The simulator, the transformation engine
  and the procedure interpreter stay hand-written. Their semantics are
  stated in the model and proved in Lean (`Qed.Refinement`), and each runs
  back to back with the Lean evaluator. They become declared ports with
  contracts, so the hand-written part is explicit and small.
  **Done (2026-12-24):** the contracts are a self model,
  `model/self/interpreters.tuml` (self session `self-interpreters`). A
  bridge states its contract by ranged parameters; an interpreter takes a
  model and an object, which no range describes, so the port mechanism of
  18b is extended: a call is an object of the contract model (a `Firing`
  for the simulator and the procedure interpreter, a `Run` for the engine),
  with what it takes and gives as attributes, and the rules of its class
  are the preconditions, postconditions and bounds (ten for a firing, six
  for a run). The self cartridge generates them as Rust checks
  (`qed_model::interpreters`) and Lean propositions; `qed_sim::port`
  checks every call of `Sim::fire` and `Sim::perform` in debug builds
  (`Sim::fire_checked` in any), and `qed_transform::port` every run of the
  engine in every build. The `Firing` record is also the input of the Lean
  semantics: `qed-check --interpret` runs each call as
  `Qed.Refinement.fire` and `perform` state them (`lean/Qed/Interpret.lean`),
  and `crates/sim/tests/lean.rs` compares them with the ports, step by step,
  on the tests derived from every model of the repository: 30 classes,
  24,072 steps run by the machine and as many by procedures, the same
  outcome, object and transition as Lean at every one. The comparison
  found the Lean semantics wrong where the ports were right: it read both
  sides of `and` and `or`, so a rule guarded by `the number of the
  readings is equal to 0 or …` failed on an empty list, and it had no
  meaning for values computed in rounds and sums over lists; both are in
  `Qed.Refinement` now, the refinement proof unchanged in shape. The engine has
  no Lean semantics; the contract names the oracle of each transformation
  of `model/transformations/` (Lean's procedure gate, the Rust lowering,
  the self fixed point, the compiled transformation, the replaced SQL
  printer, the C back to back with the simulator, the Alf printing tests),
  and a test fails on a transformation that names none. The architecture
  model marks the interpreter's files of `crates/sim` and the engine as
  ports with their contract (session `self-architecture-interpreters`), the
  rest of `crates/sim` (conformance drivers, learning, derived tests) as
  hand-written. The measure went from 26% generated or in qed, 1% ports,
  10% trusted and 63% hand-written to 27%, 3%, 8% and 62% (ports 841 to
  4,880 lines, the trusted base 15,055 to 13,157).
- **56f. More of the gate generated.** Structural rules are already
  generated from `diagnostics.tuml` (step 27). Extend that to the range,
  unit and list rules where a rule can be stated in the model language;
  the kernel and the soundness proofs stay hand-written. **Progress
  (2026-12-25):** `R.RangeEmpty` and `R.ListMinimum` are rules of
  `types.tuml`, `R.RangeType`, `R.RangeBound` and `R.Length` operations
  of it (`numeric`, `bounds`, `measures`; session `self-gate-range-rules`),
  generated for the gate in place of the hand-written propositions, which
  are deleted. Back to back, the gate gives identical diagnostics on every
  gate fixture and every model of `model/` (126 outputs, 280 diagnostics;
  new fixture `broken-range-rules`). Measure (`qed architecture`): the
  gate 12,730 to 12,720 hand-written lines, generated 31,218 to 31,322,
  models 13,869 to 13,901; the parts are unchanged. Open: unit rules
  (`U.*`, unit inference through expressions), `R.TextBounds` (a text
  site, which the metamodel has no class for) and the decimal interval of
  effects (no decimals in the model language's operations yet). Looked
  at on 2026-12-26: whether a pattern is well formed (`S.Format`) would be
  an operation of `types.tuml` that walks the pattern, but for "two parts
  or more": the model language counts the lists of the object itself, not
  of a part of a parameter (`the number of the parts of the p`). That
  count comes first.
  **What the gate proves (2026-12-26).** An audit of every rule the Lean
  gates report. Before: 148 rules, one theorem per family; no theorem named
  a rule, none covered a model accepted with warnings or the checks made
  before calls are expanded, and several said nothing: decimals had no value
  in the semantics (so theorems about them were true of nothing), and the
  procedure gate and the kind tests compared expressions by an equality
  opaque to proofs. The new theorems, and the back-to-back proofs of the
  evaluators, found thirteen faults, seven of them wrong models accepted
  (`changes/unreleased/fixed/2026-12-26-gate-*.md`). Now: 149 rules, each
  with its theorem and its proof status in the catalogue (21 exact, 91
  sound, 1 without false alarms, 30 by definition, 6 true findings),
  compared with the Lean environment by `scripts/check-proofs.sh`; one
  theorem for a whole run (`Qed.Proofs.run_sound`); the meanings of
  expressions on ranges, on objects and on instances proved to agree
  (`Qed.Agreement`); every step of an accepted model's machines keeps the
  ranges, the lengths and the rules (`Qed.Safety`). Two rules more are
  generated from the metamodel (an attribute is set once, names everywhere).
  The proofs are read again by `leanchecker` and by nanoda, a checker in
  Rust; both come with the Lean 4.36.0 toolchain (`leanexport`,
  `nanoda_bin`), read our proofs, and cost under a minute together.
  Left: the 30 rules proved by definition (instances, units, queries,
  owners, actors, synonyms, preferences, marks) want a statement written
  apart from the check; overflow is not checked in postconditions and in
  queries; that `L.CallType` looks at every call is tested, not proved;
  the JSON reader and printer are outside the theorems, as `partial`
  functions; walks over expressions (`readsLinks`, `refs`, `callsIn`) are
  written by hand, exhaustively, where the metamodel could generate them.
- **56g. The bootstrap in CI.** A job that builds stage N with the pinned
  stage N-1 and checks:
  - `qed gen self` and every self transformation reproduce `generated/`
    byte for byte with both stages;
  - the two stages give identical outputs on every domain model and
    profile.
  
  It also reports the self-hosting measure: generated lines against
  hand-written lines per crate, and the trusted base's size. Releases
  publish both numbers. **Done (2026-12-24):** `scripts/bootstrap.sh`, the
  `bootstrap` job of CI. Stage N-1 is the parent commit, since the only
  release (0.1.0) cannot read today's models: it generates
  `generated/self` from this commit's models, qed is built on that, and
  must reproduce every committed output (`scripts/check-generated.sh`,
  shared with the verify job). The measure is in the verify job's
  summary (`qed architecture --format markdown`).
- **56h. qed's architecture as a model.** qed's own crates lifted at the
  structure level (already possible: `qed lift --tuml` reads qed's Rust in
  0.1 s), kept as `model/self/architecture.tuml`. Each crate is marked as
  generated, a port, or the trusted base, and CI checks the code against
  the model, so the measure of 56g comes from the model. **Done
  (2026-12-24):** `model/self/architecture.tuml` (self session
  `self-architecture`), a model of instances: 37 parts (crates, the Lean
  gate's files, qed's model directories, and a port inside a crate), each
  generated, model, port, trusted or hand-written, with its models, the
  crates it uses and its next step; `qed architecture --check` fails on a
  source file that belongs to no part, a missing path or model, and a
  crate whose dependencies differ. Ports count apart (the maintainer's
  choice): first measure, 22% generated or in qed, 1% ports, 10% trusted,
  67% hand-written.
  **A ratchet (2026-12-29):** the measure is kept in
  `model/self/architecture.measure` and CI compares each run with it
  (`qed architecture --check --baseline`, the job summary shows the change
  of each making): the trusted base may not grow, and what is generated or
  written in qed may not fall by more than a point of the whole. A change
  that has to (a feature written by hand, a new trusted check) writes the
  file again with `--bless`, which says so in the diff for review.

- **56i, qed's tests.** Asked on 2026-12-28: qed generates its own tests as far as it can, ideally all of them: the
  part that comes from its models' requirements, rules and contracts, and the rest said as tests in the
  model, in its controlled language. Planned as parts 65g to 65i of [step 65](65-tests-from-requirements.md);
  the measure above gains a line, the tests.

## Order and dependencies

- 56g and 56h come first: they are cheap, and they make progress visible.
- 56d is small and removes a real duplication.
- 56a and 56b follow the Alf plan (54c, 54d), since they need printing
  grammars that keep written spans.
- 56c follows step 54.
- 56e and 56f run alongside.

## Open questions

- Is a port with a contract and a back-to-back test enough to count as
  self-hosted, or should the measure count only generated code? Decided
  (2026-12-24): ports are counted on their own line.
- Does the transformation engine need to be written in qed, through a
  stage-0 interpreter, or does it stay in the trusted base like the Lean
  kernel? Decided (2026-12-24, step 56e): neither. The engine is a port,
  outside the trusted base, and stays hand-written. It is not written in
  qed, because an interpreter needs the unbounded recursion the action
  language leaves out on purpose, and a stage-0 interpreter would only move
  the same trust to another hand-written program. It need not be trusted,
  because nothing it gives is believed unchecked: every run is checked
  against its contract, and what each transformation gives is checked by
  an oracle, the strongest a proof (the Lean procedure gate, sound by
  `Qed.Procedures.sound`, with `Qed.Refinement.refines`). The trusted base
  is the Lean gate, its semantics and its proofs, checked by Lean's
  kernel.
