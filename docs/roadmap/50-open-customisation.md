# Open to customisation: cartridges outside qed (step 50)

Asked by the maintainer on 2026-12-18.

A team should be able to add its own generator without forking qed. It
should write it in its own repository, in the language it likes, and keep
it as trustworthy as the cartridges built into qed. Command cartridges
(step 49, [Command cartridges](../guide/commands.md)) already give the
boundary: JSON in, files out, two runs compared byte for byte. This step
makes that boundary stable, documented and easy to start from. It also
lets a team describe its generator in the controlled language, not only
in code.

## Order of work

1. **A stable protocol.** `qed.command.v1` gets a JSON Schema for its input
   and its output (`docs/reference/command.v1.schema.json`), a
   compatibility policy (fields are only added within a version), and a
   conformance test any program can run (`qed command-test PROFILE`):
   - malformed output, unsafe paths and nondeterminism are reported with
     the rule broken, as the gate reports a model's problems;
   - a refusal names its model element, so it shows in the editor like a
     gate diagnostic.
2. **Profiles that travel.** `program` paths resolve from the profile's
   directory (`{profile_dir}`), so a committed profile runs wherever qed
   is run from. A profile can live in the team's repository
   (`qed gen --profile-file PATH`). The program is pinned by version and
   hash, and qed refuses it when they differ.
3. **What the program reads, chosen.** The raw IR is a lot to read. A
   profile asks for a *view* instead: the bounded view (`qed view`), the
   procedures of each event (step 21), the lowered platform model, or the
   instances alone. Each view has a schema, so the program reads only what
   it needs, in qed's names.
4. **Starter kits.** `qed new-cartridge NAME --lang rust|python|typescript`
   writes a small working cartridge: it reads the input, prints one file,
   has a test that runs it through the conformance test, and has a CI
   workflow. The Rust kit depends on `qed-cartridge-api` from crates.io, so
   a Rust cartridge can share `Emitter`, the naming rules and the target
   models (`targets.rs`) with the built-in ones.
5. **The generator described in the controlled language.** A cartridge
   states in a `.tuml` model what it needs and gives:
   - the profile settings it reads;
   - the model constructs it supports, so qed refuses the others before
     running it, with the same diagnostics as built-in refusals;
   - its target conventions, as target models (`model/targets/`):
     reserved words, storage types, naming.
   The Lean target gate checks these models as it checks qed's own. The
   program keeps the printing; the model keeps everything a reviewer reads.
6. **Registration in a library.** A Rust program can also embed qed and
   register its cartridges at run time (a `Registry` passed to the
   harness), for teams that want one binary.

7. **Cartridges written in qed, kept outside it** (2026-12-27). What a built-in cartridge is made of
   since step 56c (a metamodel of the target, a transformation, a printing grammar, a target model) can live
   in another repository, closed or open, and be named by a profile. qed reads them when it
   generates, checks them as its own (the gate of transformations, the grammar gate, the mapping of the
   grammar to the metamodel), and runs them with the engine and the printer it has. Nothing is
   compiled or linked into qed, and nothing of qed is copied. A library of such parts (a
   metamodel of a format, a grammar that reads it) can be shared by several cartridges.

   Where a plug-in enters, by what it is:

   | What | Enters | Why there |
   | --- | --- | --- |
   | models, transformations, grammars, target models | when generating, read by qed | they are data: checked, deterministic, the same on every platform, no toolchain |
   | code that computes files (geometry, a solver's format) | when generating, a command cartridge | any language, its own process, pinned and run twice |
   | code the generated program calls (a store, a check, a view in the browser) | when that program is built, behind a typed boundary the model declares | the compiler and the generated checks hold both sides to it |
   | Rust in one binary with qed | when compiling, the `Registry` (6) | only for who ships one program |

   The first use of it is IFC, the exchange format of building models (2026-12-27): the entities that
   an edit needs as a metamodel, the text format (STEP Part 21) as a grammar, reading, and edits applied to
   the original file, all else byte for byte as it was. It is open source, a package beside qed and not a
   part of its core: whoever does not build buildings never loads it.

   **Packages of their own** (2026-12-27). What is useful without qed, or only to some of its users, is a package
   that qed never depends on, checked in CI: the view in 3D (npm, on three.js alone; step 51e); the reader and
   editor of exchange files described by a grammar (a crate, and the libraries for Python and Node.js; STEP
   Part 21 serves mechanical engineering as well as buildings); IFC on top of it, mostly data. Their names
   are `qedra-scene`, `qedra-records` and `qedra-ifc` (confirmed by the maintainer on 2026-12-28); the view has its
   own version, the crates that of the release. A package
   given to somebody gets a new version at every build, published or not: a lock file elsewhere holds its digest. They stay in this
   repository while their interfaces move, and may leave it when these have held for a release or two.

   Loading native libraries into qed at run time is left out: no boundary, no determinism, one build for
   each platform.

## Templates: a judgement

Should cartridges print through a template engine (minijinja, Tera,
Askama, Handlebars)? Templates help when the output is mostly fixed text
with holes in it: configuration files, boilerplate and documentation. They
hurt where qed's guarantees live:
- logic moves into templates, out of reach of the type checker and the
  tests;
- whitespace and indentation become hard to keep rustfmt- or
  clang-format-clean, which the fixed point needs;
- a template can read any field, so the input a generator depends on is no
  longer stated anywhere;
- a typo in a variable name shows up when the template runs, not when it is
  written.

Decision: qed's own cartridges stay hand-written printers in Rust, as
step 8e and step 38 decided. For cartridges outside qed, templates are
offered as one option of the starter kits, with these guards:
- minijinja (pure Rust, small, sandboxed), with no access to the
  environment, the clock or the file system beyond the cartridge's own
  templates;
- iteration only over the view's lists, which are already in a
  deterministic order;
- each template declares the view it reads. `qed command-test` checks
  every variable a template uses against that view's schema, so a misspelt
  field is caught before generation;
- the output still goes through the formatter of its language and through
  the two-run comparison.

A template-driven cartridge is then a set of template files plus a profile
entry, and needs no code at all. qed runs it in process through the same
protocol. Whether this is worth its cost is measured on the first external
cartridges: lines written, mistakes caught, time to the first file.

## Documentation

- A guide, "Writing a cartridge": the protocol, the views, the kits, the
  templates, the refusals, determinism and pinning.
- A reference page per view schema, generated like the IR schemas.
- An example repository outside qed, built in CI against qed's latest
  release.

## Progress

- 2026-12-18: planned. Command cartridges (the boundary) exist since step 49.
- 2026-12-24: items 1 and 2 done, except the refusal shown in the editor
  and the program's version. Decisions:
  - Two schemas, one per direction (`command-input.v1.schema.json`,
    `command-output.v1.schema.json`), rather than one file with both:
    each validates one message on its own, without a `oneOf` to pick the
    direction. They are written by `qed schema --dir` like the others,
    from `qed_model::canonical`, and refer to the IR and profile schemas
    by `$id`. The checker of the output (`crates/harness/src/command.rs`)
    is hand-written, with no JSON Schema dependency; a test keeps its keys
    equal to the schema's.
  - Compatibility: within `qed.command.v1` fields are only added. Readers
    ignore what they do not know; `qed command-test` warns of unknown
    output fields (`command.unknown-field`), since a typo there would
    otherwise pass unseen.
  - Program paths: a `{profile_dir}` placeholder, not relative paths
    resolved against the profile. It keeps every existing profile
    meaning what it meant (`["python3", "tools/plates.py"]` still runs from
    the current directory) and keeps `python3` found on `PATH`. The
    placeholder is replaced only when running; the input shows the program
    as written, so it is the same on every machine.
  - Pinning: `sha256` of a file, `pinned` naming it (by default
    `program[0]`, which must then be a path: hashing an interpreter's name
    would pin nothing). SHA-256 is computed by a few lines in
    `crates/harness/src/sha256.rs`, checked against the FIPS vectors,
    rather than a new dependency. `sha256` and `pinned` are not part of
    the profile model (`model/self/profile.tuml`), so the program does not
    see them; adding them there is a metamodel change left for later.
    Pinning by version (a `--version` the program answers) is left open:
    the hash already decides.
  - `qed command-test` always runs twice, whatever `rerun` says, builds
    the input as `qed gen` does (the gate included), and reports every
    problem with a rule `command.*`, where it is in the output
    (`files[2].path`) and a message; refusals are errors
    (`command.refusal`), and one that names no name or id of the input
    model is reported too (`command.refusal-element`). These rules are
    not yet in the catalogue of diagnostics (`model/self/diagnostics.tuml`,
    `qed rules`), nor shown in the editor: both are left open.
- 2026-12-24: a built-in cartridge customised from outside: `python-mcp`
  (profile `mcp`, [MCP servers](../guide/mcp.md)) serves a model's library
  operations as the tools of a Python MCP server, and calls a wrapper
  module the team writes around every tool (its envelope, limits and
  dispatch stay outside qed); per-tool bindings and options are profile
  settings (`[mcp]`), which cartridges now receive (`Input.settings`).
  Open: descriptions of parameters and the read-only or writer effect of an
  operation in the language (in the profile meanwhile), the `[mcp]` section
  in the profile metamodel, path types, values sent in another unit of the
  same dimension, operations with a body as tools, and per-tool options.
- 2026-12-24: `python-mcp` settings for a deployment with many tools: a
  context factory per tool call (`[mcp] context`), given to the library as
  one keyword (`context_keyword`) and to the wrapper as `call.context`;
  tool sets (`[mcp.sets]`) and gateway routing (`worker_tools`), generated
  as data in `routing.py`; and an optional result (`optional_result`):
  `None` is "not found", not a refusal, and `T | None` in the signature.
  Decisions: the context is a keyword, not a library class built per
  request, so library functions stay plain and the wrapper sees the same
  object; the factory receives the `Tool`. Open: optional results in the
  language (`gives … or nothing`, a metamodel and gate change), tools that
  take no context, and these settings in the profile metamodel.
- 2026-12-27: item 7 done ([guide](../guide/own-cartridge.md)), with the
  reader and editor of exchange files as a package of its own
  (`crates/records`, `qedra-records`). Example:
  `examples/exchange`, run in CI from a copy away from the repository.
  Decisions:
  - A cartridge is a table of the profile, `[outside.NAME]`, in the metamodel
    of profiles: metamodels, target, settings, data, steps, files, copies.
    Every part is named; none is found by looking through a directory. An
    outside project's profile is the one file that says what it needs.
  - Steps rather than one transformation: a second one reads what the
    first made, as `python-mcp` does. One transformation using the mappings of another
    (a library of parts) is left to the step that brings it to the language.
  - Printing is interpreted, as built-in cartridges already do (only qed's own
    language and patches have compiled printers).
  - A mark (`personal data`, `secret`) that the profile does not say is protected
    refuses the model, as in a built-in cartridge.
  - Reading at run time shares the decisions of the compiled parsers
    (`grammar::reading`), over words of the text instead of qed's tokens. The
    classes of words are text formats, matched by an automaton, so that two that
    share a word are found before any text is read.
  - The first rule's lists hold the records: each is passed over and noted (its
    place, identifier, class and references), and made into an instance when
    asked for. Memory is the text and an index.
  - An edit prints a record anew, takes from it only the values that change, puts
    these in place of the old, and reads the result: when it is not the record
    meant, the smallest choice of the grammar around the value is tried,
    then the whole record. So no rule of the grammar has to say how it is edited.
  - qed's core does not depend on the package: `qedra-core` takes it as the
    feature `records`, which the command and the bindings ask for, and
    `scripts/check-exchange.sh` checks it.
  - The shape of the edits is Rust and the guide, not a model: its values are of
    whatever metamodel the file has, which the language cannot say.

  Open: adding records between others that a word separates (`, `); a
  class of words with escapes of its own; files in another encoding than UTF-8; a
  format whose line ends matter; views and starter kits (items 3 and 4) for
  this kind; refusals inside the outside parts shown in the editor.
- 2026-12-28: IFC, the first package of item 7 ([guide](../guide/ifc.md), [results](../benchmarks/ifc.md)):
  `components/ifc`, `qedra-ifc`, a crate with a command and a package for Python, for
  IFC2X3, IFC4 and IFC4X3. Seven edits: rename a space, say its use, widen a window or a door, raise a
  window's sill or a head, change a door's swing, move a wall between rooms. Decisions:
  - **What is data and what is code.** The format is data (a metamodel of forty kinds of records, a
    grammar of STEP, one of what the versions share, one for each version), and so is the shape of edits and
    report. The edits are Rust: they need products and square roots, and to walk from
    a window to its hole, its wall and that wall's other holes. The geometry is the package's own, some 700 lines: only shapes whose
    size is a number of the file are changed, for which a general library would be the larger risk.
  - **Files of others** in `qedra-records`, for every format: a record that does not fit its rule is kept as it is
    written, told, and not edited; numbers used twice are told, and none is chosen. The
    grammar needs no new mark: its last alternative that keeps a record as it is serves.
  - **What others share is copied before it is changed**, record by record, down the path from the thing
    to the number: a rule that needs to know nothing of the kinds on the path.
  - **Refuse, or say so.** What depends on a change is changed when it follows from it (a quantity, if the
    old one was right), else listed. A drawing with no number for its size asks for a decision
    (`Stretch`, `Leave`) instead of taking one.
  - **Judged by a program that shares no code** (IfcOpenShell), and each edit measured again by the package itself in the
    new file before it is given back.
  - **A binding of its own** for Python rather than operations of qed's library: qed's core must not
    depend on it, and who edits buildings needs no models, no gate and no generators.
  - Nothing of the schema is copied (it is CC BY-ND 4.0): the attributes and their order are those
    the files show, in our own words.

  Open: solids drawn by faces, voids in profiles and arcs, walls of several layers with bodies of their own;
  taking an edit out again when others came after it (the report undoes the last); several data sections and
  signatures of STEP; a name, and a release.
- 2026-12-28, later: **what an edit of a building touches is changed with it or told** (item 7). The first user of
  `MoveWall` found that floors, ceilings, beams and stairs beside, on or under the wall were neither. Decisions:
  - **The rule**: whatever touches the place that changed is told, unless it goes on past it and is the same all
    along the way the change went. It is a rule of form alone, needs no list of kinds of things, and keeps
    a slab under the whole house out of every report. How far a body reaches is bounded from outside, for
    twenty more kinds of records than are measured: a thing may be told though nothing is wrong, never
    the other way.
  - **Floors, ceilings and roof plates follow** where they are plain and their edge is at the wall. Geometry finds
    them; the file's relations can only stop them, since they are missing in most files, and wrong in some.
  - **A wall is moved between two rooms.** The whole element moves; so where it borders other rooms or the outside,
    the edit is refused until that is said to be meant (`wholeWall`, `outerWall`).
  - **The judge looks at this from outside**, with IfcOpenShell's meshes and a definition of its own of the same rule (faces
    that do not run along the way of the change). It fails on the program of before.

  Open: **a part of a wall** moved, with a jog where it leaves the rest. It needs: the wall cut in two or three, each
  with an identity (which one keeps the GlobalId?), its holes shared out among them, its quantities, properties,
  type and layers copied or divided; short walls across, to close the jog, made as nobody drew them; the rooms on both
  sides with two more corners each, so rectangles become outlines; and the same corners in every floor and ceiling. Also open: two walls end
  to end taken for one that a moved wall ends at; walls that are no boxes; beams and
  linings that lie along the wall moved with it; whether what rests on something still rests on it.


  *What refusals to lift first* (the first user's judgement, 2026-12-28, not a count on real files): (1) a wall that runs
  past the two rooms (done: `SplitWall` cuts a wall in two, and `MoveWall` with `stretchOnly` moves the stretch beside a room, with one or two cuts and the wall in line left at a step of less than the thickness; a step wider than that is closed by a piece of the wall in line, made wider), usual in the files of architects: split the element where the rooms end, the new part with
  an identifier made as those of copies are, its openings following their side, then move the part, with a
  jog; (2) walls that end in a step or an L where they meet others. Files written by a program that can write them again need neither.