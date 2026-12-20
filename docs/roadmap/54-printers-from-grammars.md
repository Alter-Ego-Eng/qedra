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
  2026-12-20).** A metamodel `model/self/grammar.tuml`: rules, sequences,
  choices, repetitions, literals, references to rules and to lexical
  classes, and the separators between list elements. qed's own exported
  grammar (`qed grammar`) is its first instance, so the checks Englib runs
  become rules of this model, decided by the gate: no unreachable rule, no
  rule left undefined, and, later, LL(1) or LR(1) where a grammar claims
  it. Each tool has one role:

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

  Open, for the maintainer: generated Rust is rustfmt-clean today, by
  rules copied from rustfmt (`cartridge-api/src/rust_layout.rs`).
  `prettyplease` writes a style close to rustfmt's but not the same, so
  adopting it changes every generated Rust file and the rule that
  generated Rust is rustfmt-clean. The alternative is to keep the copied
  rules for Rust and use formatter libraries only for new targets.
- **54b. Printing as a mapping, checked.** A transformation from a
  platform metamodel to derivations of a grammar: each class to a rule,
  each attribute to a position in it, lists to repetitions with their
  separators. The gate checks that every class is mapped and that every
  derivation the mapping can produce is one the grammar accepts. A
  deterministic unparser, the same for every target, turns a derivation
  into a layout document and then into text.
- **54c. The Alf export first.** `qed export --alf` (step 42k) is the first
  printer written this way: the metamodel exists (`model/self/alf.tuml`),
  the grammar is small and standard, and no hand-written printer exists to
  compare with. The grammar is our own EBNF of Alf's syntax, written from
  the specification, never copied from it. An Alf engine parsing the output
  is the independent check.
- **54d. Back to back with a hand-written printer.** WIT
  (`wasm-component`) and SQL DDL (`sql-postgres`) next: small grammars,
  with printers already there. The grammar printer must write the same
  bytes on every fixture before the Rust printer is removed. Then the
  procedure printers (C, `no_std` Rust, SystemVerilog), which share
  `procedure.tuml`, so one mapping per language serves every model.
- **54e. Round trip.** Every generated file is parsed back with the
  target's grammar. In CI it is also parsed with an independent grammar
  where one exists (antlr/grammars-v4, tree-sitter), so a mistake in our
  own grammar cannot hide a mistake in the output.

## Standards and their place

| Standard | Use |
| --- | --- |
| ISO/IEC 14977 EBNF | how grammars are written and exported (as `qed grammar` already does) |
| ANTLR G4, tree-sitter grammars | parsing: lifting and the round trip; imported only as a starting point for a printing grammar |
| OMG MOFM2T | the vocabulary of model-to-text mappings; qed writes mappings in its own language, as it does transformations (QVT's role) |
| OMG Alf 1.1 | the first target printed from a grammar (54c) |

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
