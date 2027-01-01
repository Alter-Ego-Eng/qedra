# Changelog

All notable changes to qed. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

New entries are fragments, one file each in `changes/unreleased/<section>/`
(`scripts/changelog.py --print` shows this section with them; they are
joined here at release).

## [0.4.0] - 2027-01-01

### Added
- **IFC (`qedra-ifc`):** `MoveWall` with `stretchOnly` moves only the stretch of a wall that borders the room it goes towards: the wall is cut where the stretch begins and ends (at the far face of a wall that stands across there), the stretch moves as a wall of its own with the walls at its ends following, and the wall in line with it stays at a step; where the stretch moves by more than the wall is thick and no wall across closes the gap, a piece of the wall in line, as long as the wall is thick, is made wider to meet it. Tested on a flat and on a row of three rooms (`tests/files/row-2x3.ifc`) and judged with IfcOpenShell.
- **Self-hosting:** the self-hosting measure is kept in `model/self/architecture.measure` and CI compares each run with it (`qed architecture --baseline`, `--bless`): the trusted base may not grow, and what is generated or written in qed may not fall by more than a point of the whole.
- **IFC (`qedra-ifc`):** moving a stretch of a wall now also handles a room drawn as a rectangle (drawn as the polygon it is, with the corners of the notch), a room under a clip such as a sloped roof (its outline is moved in the extrusion below the clip; its volumes are told, not changed), and a window or door near the cut (the closing piece is as long as the wall is free of holes, at least 100 mm).
- **Testing:** the code coverage of qed's Rust workspace is measured per crate in CI (`cargo llvm-cov`, `scripts/coverage.py`), with the files that no test reaches, and kept by a floor in `model/self/coverage.measure` that a crate may not fall below (step 65j, first part).
- **Testing:** the structure lift is tested on a small program of each language it reads (Rust, TypeScript, Go, Java, C, C++): its concepts, visibility, dependencies and tests, where the Rust workspace's coverage showed it at 7% (step 65j).
- **Testing:** `qed guard` (generated code, models, exempt folders, the other places an edited file is named) and `qed agent-files` (written, found fresh, found stale) are tested through the command.
- **Testing:** the `coverage` job also runs the gates that only run qed (`scripts/check-qed-gates.sh`: formats, grammars, generated documents, the architecture baseline) on the instrumented `qed`, so the commands they call count as reached (`crates/harness` 65.9% to 71.4%).
- **Testing:** the `coverage` job also runs the proofs of agreement (CBMC, Yosys, z3) on the instrumented `qed`: the code that compares the generated C and SystemVerilog with the model is counted as reached (`crates/sim/src/agreement` was 0% to the unit tests, 95% with the proofs).
- **Testing:** `qed read` and `qed edit` are tested through the command on the example of examples/exchange: the recorded JSON, file and report, a record read alone, positions, an edit of nothing, a record still referred to that stays, and the checks of the flags.
- **IFC:** a window or door hole drawn as several bodies that are one box (the same rectangle extruded from one plane each way, as ArchiCAD draws it) is changed as one box: each body takes the change; bodies that are not one box are still refused.
- **Testing:** `qed lift DIR` is tested in each of its forms (graph, outline, problems as text and JSON, models, ranking, impact, and its refusals) on a small codebase of Python, Rust and C.
- **`qed plan`:** for a profile that generates a service, the plan says of each route what a client written before the change meets: what it sends that may be refused, what it reads that is not as before, routes that are gone or at another address (`routes`, and `Clients written before` in its lists). [Guide](docs/guide/plan.md#clients-written-before).
- **`qed plan`:** the plan says what becomes of each stored element (lost, without a value, to be converted, perhaps not allowed, renamed, new or kept), as data (`stored`) and in its lists (`Stored data`). [Guide](docs/guide/plan.md#stored-data).
- **IFC:** a refusal that is a question (how to treat a drawing that a type shares) carries its answers as data: `choices`, a list of `{field, values}`, in Rust (`Refused::choices`) and in Python (`qedra_ifc.Refused.choices`, a list of `Choice`), so that whoever asks does not read them from the sentence.
- **Testing:** `qed trace` is tested through the command on the pump and its generated C: a line traced to the model, the coverage of traced lines, findings read from standard input, a folder as canonical JSON, and its refusals.
- **Web applications:** an `AnswerView` shows what an operation answers about the version on the screen, such as results computed for it: it asks again while they are waited for, never shows those of another version, and has tables whose values may be inside others (before, after, difference) and whose rows select their element. [Guide](docs/guide/web-applications.md#results-of-a-version).
- **Web applications:** elements can be coloured by a number of the results of a version, or by one divided by another (`AnswerColour`): the page says what each colour stands for and which elements have no value, and gives every drawing the same colours. A column of results says how many `decimals` its numbers are shown with. [Guide](docs/guide/web-applications.md#results-of-a-version).
- **Web applications:** a column or a colour of results may have a `condition`, a value beside it, or else of the row, that is true or false, so that the zero of a room nobody heats is neither shown nor coloured as the best one; `closing` names lists of text shown folded after the tables.
- **Web applications:** when the service answers something that is not in its contract, the page shows a line to copy and pass on, with the operation and the place in the answer, never a value. A page in another language needs one more text, `report`. [Guide](docs/guide/web-applications.md#the-service).
- **Web applications:** an `AnswerView` with a `button` asks its operation only when somebody presses it, after the values it `asks` for, and `file` offers the file whose address is in the answer, at the service itself.
- **Roadmap and paper:** a plan for the years to come: steps 66 to 90 in four periods, each ended by measures to read before going on (`docs/roadmap/long-term-plan.md`), with the research it rests on (`docs/research/field-2026.md`). The paper draft now describes qed as it is, places it against spec-driven development and verified code written by LLMs, reports the deterministic results, and states its limits.
- **OpenAPI:** `qed lift --openapi` reads an `allOf` as one class with the values of each of its parts (a value said in two parts is not chosen between), and a value that is something or null takes its description from the something.
- **`qed plan`:** the migration of a PostgreSQL database, and the way back, with what going back does not restore and what a person must decide. It is one transaction that stops rather than lose, cut or make up a value (step 64c).
- **`qed plan`:** for a profile that generates C for a device, a plan says for each class whether what older firmware saved of it can still be read: a field that moves, a type that widens, a value or a state that gets another number (step 64b).
- **Web applications:** a `SettingsForm` holds values kept beside the document for all its versions. Only what somebody changed is sent, an emptied value is taken back, somebody else's change in between is not overwritten, and the answers about the version are asked for again. An optional true or false is a choice of three: yes, no, or not said. Whoever may only read sees each value with its description, and so its unit.

### Changed
- **`qed plan`:** the JSON of a plan says more (`docs/reference/plan.v1.schema.json`). A plan kept with 0.3.1 is refused by `qed apply`, as one of any other version of qed is: make it again.
- Docs: the table of what qed covers of IFML was compared with the metamodel chapters of the specification: rows for the load event, the set-context event, context variables, viewpoints, positions and BPMN activities added; "time event" is a kind of system event; IFML has no ordering construct.
- Docs: the GitHub recipes (`qed-plan`, `qed-may`) were run once on GitHub; they need the repository's Actions policy to allow `pull_request_target` and run only from the default branch.
- **Self-hosting:** the header and roles of a Firestore store are read from the profile by a transformation (`model/transformations/document-store.tuml`), the first part of moving the reading of the model out of the `python-firestore` cartridge (step 56c); the Python it writes is unchanged.
- **Self-hosting:** the profile's `[firestore]` settings are part of the profile metamodel (`model/self/profile.tuml`: `FirestoreSettings`, its classes and roles), as `[mcp]` is, so that a transformation can read them (step 56c).

### Fixed
- **IFC (`qedra-ifc`):** `SplitWall` left a hole that moved to the new part with a placement that nothing used, and what stood in the hole (a window or door) still hung from it, in the old part; found in a published file where a wall has a window and a door. The placement now moves with all that is in it.
- **IFC (`qedra-ifc`):** `MoveWall` with `stretchOnly` takes as the stretch the border that `toward` and `awayFrom` share when both are named, and no longer changes a room that is not named when a room runs along the whole wall: a room whose side runs past the stretch gets corners added to its polyline outline, so that only the part along the stretch moves (refused for a room drawn as a rectangle).
- **Testing:** the coverage job counts the unit tests inside crates again: the version of `cargo-llvm-cov` it used did not find the test programs where Cargo 1.100 puts them. The floor is what it measures now (`crates/lift` 89%, `crates/review` 94%).
- **Reviews and plans** warn that stored data may not fit where an attribute gets a range it did not have, a text format, or a greater minimum length. Only a range that was there and got narrower was found before.
- **Lifting OpenAPI, web applications:** a decimal with a least and a greatest value is lifted as `from 0.1 to 5` (it was refused as a fault of the lift), and a page reads numbers that a service writes with an exponent (`1.1e-13`).
- **IFC:** a stretch of a wall moved by itself is cut where the room's side ends, and the wall across that stands there stays with its foot: no two rooms touch after the move that did not touch before (a long room beside two small ones, moved 200 mm toward either, gets 20.46 and 20.32 m2). Before, the stretch took the foot of the wall across with it.
- **Web applications:** a table wider than its panel is moved in its own place, where it made the whole page wider than a phone. A table of results leaves out columns without any value, and the choice of colours what no element has a value of; colours can be chosen while the page still asks for the rest of an answer.
- **Lean target:** nineteen more reserved words of Lean, such as `given`, `while` and `requires`, are escaped in generated modules; a model that used one of them for a name could give a module that Lean refused.
- **Web applications:** a decimal in the body of a request whose address holds a value of it is sent to a service with its own JSON as a number, not as a text.
- **Web applications:** a list that a service with its own JSON sends as `null` is read as an empty one, as one that is left out was already.

## [0.3.1] - 2026-12-28

### Added
- Web applications have a **search** over the elements of a list: `ElementSearch`, with `searched` values on the `ElementList`. Words typed in a box leave out the elements that lack one, with capitals and accents not told apart, in tables, outlines and the drawings that take the elements hidden alike; the box says how many match. The example house planner has one, followed in a browser ([guide](docs/guide/web-applications.md#search)).
- IFC: `SplitWall` cuts a wall in two across its length: the part at the start keeps the wall's identity, the rest is a new wall of the same type, material, properties and place, and each window and door goes with its hole to the part it stands in; refused where a hole is cut or a part would be shorter than 100 mm (`components/ifc`).

### Fixed
- Docs: the GitHub recipes (`qed-plan`, `qed-may`) need the Actions policy of the repository to allow `pull_request_target`, and run only from the default branch; tried once on GitHub, where they stopped at startup for lack of that policy.

## [0.3.0] - 2026-12-28

### Added
- **The C and the circuit do the same, proved** (step 62c): `qed agree DIR... --model MODEL` proves
  that the generated C (read by CBMC) and the generated SystemVerilog (read by Yosys) do what the
  model says, from any object it allows and any arguments, and so the same as each other after
  any number of events; a difference is shown as a case. The meaning of an event is written as SMT-LIB
  straight from the procedures, and is run back to back with the interpreter. It reads no contract, so it
  finds mistakes of a printer that the proof of one target alone accepts
  ([guide](docs/guide/agreement.md), [results](docs/benchmarks/proofs.md)). `scripts/check-agreement.sh` in
  CI, `qed-bench agreement`, `scripts/install-cbmc.sh`.
- Cartridges written in qed and kept outside it ([guide](docs/guide/own-cartridge.md), roadmap step 50): a
  profile names metamodels, transformations, printing grammars, a target model and texts to copy
  (`[outside.NAME]`), and `qed gen`, `qed check --profile-file` and the library run them like a built-in
  cartridge, with nothing compiled. Every part is checked first, and a problem is told at its line in the
  project's own file. `qed cartridge-test` runs one twice and names the parts nothing uses.
  `qed read` reads a data file by the grammar that prints it into instances of its metamodel, and
  `qed edit` changes, copies, adds and removes records with every other byte left as it is, records of
  types nobody described included; it refuses to remove one still referred to, and lists the records a
  change may have made wrong. The library has them as `read_data`, `read_records` and `edit_data`.
  Example: `examples/exchange`, run in CI by `scripts/check-exchange.sh`.
- **States inside other states, and entry and exit actions** (roadmap step 42a, first part,
  [guide](docs/guide/language.md#states-inside-other-states),
  [exact meaning](docs/reference/state-machines.md)): `inside Running: Priming (initial), Delivering`,
  `entering Running, set …`, `leaving Running, set …`; transitions that do not leave their source
  (`Running stays`, `Running stays and moves to Priming`) and that follow when it is finished (`when
  finished, Running becomes Idle`). The meaning is OMG's (PSSM): the innermost transition first, states
  left from the inside out and entered from the outside in. Every target gets it, as one flat machine
  made before the gate; the gate judges both machines (five new rules, `SM.Nested` to `SM.Entered`) and
  proves that they do the same. 14 of the 15 cases of OMG's test suite that qed can write run as
  published, of 104 ([score](docs/benchmarks/results/pssm.md)).
- `qed plan MODEL PATCH…` says what a change will do before it is made ([guide](docs/guide/plan.md),
  roadmap step 64a): a summary in a few sentences that qed writes itself, the most serious first, then
  the changes and their hazards, every generated file that differs, the approvals that are missing, the
  requirements, tests and proofs to verify again, and what qed does not know. As text, Markdown or JSON, of
  patches or of a new state of the model. A plan kept with `--out` is applied by `qed apply PLAN`, models and
  generated files, exactly as it was read, or refused with what has changed since. Agents have the tool
  `plan`, and a recipe puts the plan on a pull request without running anything of it. The hazards of
  `qed diff` for programs say what may come of them by a word (`consequence`, with `property`, `old` and
  `new`).
- **A view in three dimensions for web pages** (step 51e): `components/scene`, a package of its own
  (`npm install qedra-scene`) that needs three.js and nothing of qed. It draws layers of
  meshes, segments, points and labels with the elements they belong to, and offers picking, groups shown,
  hidden and faded, sections with filled cuts, scales of colours, measures, pins, viewpoints and
  pictures, by mouse, fingers and keys. Its inputs, events and commands are a model with generated types, and
  it mounts behind the boundary of a generated application ([guide](docs/guide/scene.md)).
  `scripts/check-scene.sh` tests it in Node.js and in a browser, in CI.
- A transformation can use another ([guide](docs/guide/transformations.md#using-another-transformation)):
  `Transformation CEmbedded, version 1, from … to C using BoundedReading.` reads the other's derived
  attributes and mappings as its own, and one without a target only defines attributes. What the C, the
  `no_std` Rust and the SystemVerilog of a model read alike is written once, in
  `model/transformations/bounded-reading.tuml`. New in transformations too: `each Call within the rule`
  (every object of a class inside a value), `the length of` a text, `the pascal case of` a name; and in
  printing grammars `? align ?`, which lines up what follows it.
- `qed gen web` writes an interactive [web application](docs/guide/web-applications.md) (roadmap step 51): screens
  over a versioned document that people change by a closed set of typed commands. The application is a
  model of instances of `Application`, which qed brings, with [IFML's names](docs/reference/ifml.md); the flow between
  its screens is a state machine the gate checks. Tables, outlines, details, a form for each command with
  its ranges and units, commands in words, history and undo share one selection; a newer version of
  somebody else is noticed and never overwritten; refusals are shown at their field. A view component of the
  team's own (a plan, a map, a scene) is declared by three classes and checked while it runs. Static files in strict
  TypeScript with React, a strict content security policy, light and dark, usable with the keyboard.
  - `qed lift --openapi FILE --operations NAME...` lifts named operations of a service described by OpenAPI
  3.1, and types of a JSON Schema, into a model that such an application uses; what a model cannot say is refused or
  listed with its place.
- Who may change what ([guide](docs/guide/ownership.md), roadmap steps 61f and 63d): a project says in a
  model, `owners.tuml`, who answers for which part of its models and what a change needs: one
  approval, two, or a person's, by kind of change. `qed may` says whether a change is accepted, or
  whose approval it lacks and why; `qed propose` and `qed approve` keep who and why beside it, for
  exactly that change. `qed apply` warns or refuses, `qed change` ends with a patch that waits (exit
  status 4), agents have the tool `may`, and a recipe for GitHub reads its reviews. Without a policy
  nothing changes.
- **Web applications** ask services as services are: operations that only read (`reading: true`, a `GET`), values
  in a path and in a query, versions compared and not counted, roles team by team, a change answered by a receipt, and
  what is still being made asked for again; `qed lift --openapi` lifts such operations. A screen can be one large view
  with panels that fold (`middle`), elements are listed by one or more groupings, only the commands that fit what is
  selected are shown, elements with one name are told apart by their `differences`, and a `Wording` replaces what a name
  says badly and says how a value is written; dates and numbers follow the reader's browser. The view in three dimensions is mounted in the
  example, with its worker started under trusted types (`host.worker`) and layers that follow the inputs
  (`sceneComponent`); what it fits is now in the middle of the view. In a model written before: `group: "floor"` of an `ElementList` is now an `ElementGrouping`
  under `groupings`, which an `OutlineList` names too.
- **Edits of a building in its own IFC file** (step 50): `components/ifc`, a package beside qed
  (`pip install qedra-ifc`, `cargo install qedra-ifc`) for Python and the command line, on IFC2X3, IFC4 and IFC4X3. It
  renames a space or says its use, makes a window or a door wider, higher or lower with
  its hole, changes a door's swing, and moves a wall between two rooms, with the floors and ceilings that end at it; every byte it does not name
  stays, what depends on the change or touches the place that changed and could not follow is listed, and what cannot be made exactly
  is refused in words ([guide](docs/guide/ifc.md)). The format is a metamodel and grammars
  read by `qedra-records`; the edits are judged by IfcOpenShell on made and on published files
  ([results](docs/benchmarks/ifc.md)).

### Changed
- The `rust-no-std` cartridge is a transformation and a printing grammar (steps 54d and 56c):
  `model/transformations/rust-no-std.tuml` makes the crate's source, with Rust's expressions,
  statements and items as a metamodel, and `model/grammar/rust.print.ebnf` lays it out as rustfmt
  does. The output is the same, byte for byte, on every model of the repository, of the documentation and of the
  tests; the Rust that wrote it (2,958 lines, now 265) is retired for a record of what it wrote.
- `qed read`, `qed edit`, `read_data` and `edit_data` take files that nobody checked: a record that does not fit
  the rule of its kind is kept as it is written, told as a warning and never edited, where the
  grammar has an alternative that keeps records so; two records with one number are told, and neither is
  chosen. Both made the whole file unread before. New class of words `STEP_STRING`, for the texts of
  STEP files with their escapes ([guide](docs/guide/own-cartridge.md#files-of-others)).
- The sentences of changes and hazards, in `qed diff`, the review pages and the library, are written by a printing
  grammar from facts (`model/self/telling.tuml`, `model/grammar/telling.print.ebnf`, roadmap step 64e), word for
  word as before. States inside others are read as they are: renaming or removing a state that holds others is no hazard to stored
  objects, an event that a state around takes over is not told as lost, and requirements are concerned by what a
  state does on entering and leaving.
- **Breaking, when you upgrade from 0.2:** the canonical IR (JSON) has new fields in state machines (`parent`, `innerInitial`,
  `entry`, `exit`, `stays`, `completion`), so IR files written by an older qed no longer read: write them again from the
  models. Models and patches read as before. Generate embedded C again if an attribute's range goes past 65535 or a timed
  transition waits more than 32 seconds (see Fixed). Clones that ran `qed setup git` should run it once more.

### Fixed
- `qed change --command`: a command that answers without reading the whole request no longer ends the run now and then with a broken pipe, and one that writes a long answer before it reads no longer hangs.
- `qed conform` on C whose model uses a word of C as a name (an attribute `register`, a list
  `signed`): its driver now uses the generated member's name, `register_`; it did not compile.
- `qed setup git` where `qed` is not on `PATH`: Git took the driver it could not run for a conflict and left our version in the file without a mark, so what the other side had written could be lost unseen. Git is now told where qed is, and merges by lines, with its marks, if it is not found. Run `qed setup git` again in clones that have it.
- A rule or an attribute without an initial value, added with its class, no longer warns that stored objects
  may break it or need a value: there are none yet.
- A table written as a choice of 40 cases, or a sum of 40 values, was refused by the embedded C and the hardware
  as "a cycle": a transformation stopped at 64 attributes computed within one another. It stops at 256.
- `no_std` Rust: a sum over a list of 32-bit integers no longer converts each to `i32`, two negations
  are written as none, and of two cases that begin with a negated interval or truth the other comes
  first: clippy's pedantic lints, which the crate promises to pass, refused them. A choice inside a
  longer one, and a sum inside a sum that needs the object, are given the function's own arguments
  instead of `self`, which did not compile; so are the methods a list needs when only a query's
  condition has a quantifier.
- `qed apply` of a patch that uses one more model, and removes the declarations that this one has already, is
  applied: it was refused with "is already declared by", though `qed change` took it.
- `qed fmt`, and everything that prints a model, no longer loses values of an instance's list when
  the last one is equal to an earlier one: `- events: "start", "proceed" and "proceed"` was printed
  as `"start" and "proceed"`.
- A model with a requirement that names an attribute, for a class that is a kind of a class of another model, is printed again: `qed diff`, `qed review`, `qed context` and `qed fmt --canonical` ended with "no Class has the id".
- **Embedded C, safety:** `rules_hold` did not see some damaged values. An attribute kept in `uint32_t` (a range from 0 up that ends above 65535, and the time in state of a timed transition above 32 seconds) was cast to `int32_t` before it was compared, so 2147483648 or more was negative and passed for a value below the highest. Such bounds are now compared without a sign. Values up to 16 bits, and the generated Rust and SystemVerilog, never had this. Generate the C again if a model has such attributes; `qed agree` finds it, and proves models with timed transitions now.

## [0.2.1] - 2026-12-27

### Added
- Free text before a constrained patch (roadmap step 63b): `qed grammar patch
  --format gbnf|lark --free-text` exports free text, then the line `Answer to
  qed:`, then one patch or refusal. `qed change` looks for the same line, and its
  prompts ask for that form.
- `scripts/check-grammar-engines.py` (CI job `engines`) loads the exported patch grammars in llama.cpp, llguidance and XGrammar at pinned versions, with no LLM: each accepts every patch of the repository, with and without a model's names, refuses broken ones, reads answers that say no and free text before the answer, and says the same as the others on patches broken at random; what the grammar allows and qed's parser refuses is counted by reason, and `--measure` prints what a grammar costs an engine.
- `qed grammar patch --format json-schema`: a patch as JSON, for LLM services that hold an answer to a JSON Schema and take no grammar. The operations are data, the declarations sentences of the language; an answer may also say why there is no patch. `qed apply`, `qed change`, the MCP tools and the library read it wherever they take a patch, by printing it as text, and report problems by their place in the JSON. `qed patch` prints a patch in either form, and the request `qed change` gives a command has the `schema`.
- An answer that says no (roadmap step 63b): asked for a patch, an LLM or a
  person may answer `This cannot be done, because:` with the reason on `>`
  lines, and the elements concerned if any (`This cannot be done to Pump,
  because:`). `qed change` ends there with exit status 3, the reason in its
  output and its transcript, and the model unchanged; `qed apply` says what it
  is, with `refusal` in its JSON. The exported patch grammars allow it.

### Changed
- `qed change` no longer takes the first of several patches in an answer: two
  patches, or a patch and a refusal, are an invalid round that says where the
  second begins.

### Fixed
- Correcting a line that reads in no way gives up after 100 tries. A line with many phrases to correct could keep `qed apply --fix`, `qed change` and the library busy for half a minute.
- The exported grammars work in the engines that constrain what an LLM writes (step 63a): llguidance refused `version 1.` with the Lark export (it never goes back from the start of a fraction), so a number is now a rule; both exports need a space between two words (`theorder` was allowed, and llama.cpp and XGrammar tried every way to cut a name: up to twenty times slower for each token of one patch), leave out of names the words no name can hold (`the end of the day`), start a description on a line of its own, and end text in quotes on its line. The grammar of conditions has the list of another object after a quantifier (`for each slot of the values of the start, …`), which the parser read and the grammar did not say.
- The OCL export writes every change that a transition makes to a list (`self.items = Sequence{}->append(a)->append(b)`), and the import reads them back; only the first was written, and the others were lost.

## [0.2.0] - 2026-12-27

### Added
- A conformance statement for fUML and Alf (`docs/reference/fuml-alf.md`): each construct covered, partly covered, planned or outside by design, with an example checked by the gate; the Alf abstract syntax as a self model (`model/self/alf.tuml`, generated in Rust and Lean); roadmap step 54, printers from grammars.
- The self cartridge lowers state machines with a transformation written in qed (`model/transformations/self.tuml`, from Qed to Qed). Transformations copy input objects when the input and output share a metamodel, take an id for a reference, and have `the camel case of …` (the operation `camel` of `model/self/naming.tuml`).
- Models read each element of a list with the next (`for each slot and the next slot of the slots, …`), the words of a text (`for each word w of the motto, …`, `there is a word w of … such that …`) and the values an object collects (`the code is one of the codes of the products of the source`); rules take parameters (`Rule "…" for an Order with source (Catalogue):`, generated only for qed's own models), and an identifier compares with a text. The language and trace gates are now decided entirely by rules of `language.tuml` and `trace.tuml` (`L.Canonical`, `X.Order`, `X.Model`, `X.Element`), with a broken-trace fixture.
- The self cartridge's mapping from metamodels to data structures (choices, records, unions of kinds, fields with their kind of value and form) is a transformation written in qed (`model/transformations/structure.tuml`, to the new metamodel `model/self/structure.tuml`); the cartridge prints its result in Rust and Lean, with the generated code unchanged.
- Target models state how their language writes the types of values (`Values are written:`: truth values, integers, decimals, text, identifiers, and optional values, lists and values of their own kind with `{}` for the type held), checked by the target gate (rule `T.Values`); the self cartridge writes qed's own Rust and Lean types from the Rust and Lean target models instead of hard-coding them.
- `qed export --alf` writes the library's operations as Alf activities: parameters, result (`[0..1]` when the operation may refuse), and a body that returns the value of the first case whose condition holds; a bridge is a stub. Operations of a class and cases that refuse are refused with their element for now (the gaps are listed in roadmap step 54c). The grammar printer writes `Integer[0..1]` as one word and indents documentation comments of several lines; the mapping check accepts a rule that prints a kind of the attribute's type.
- `qed export --alf` writes operations of a class as its members, reading attributes as `this.x`. Transformations may make a class with no attributes by a mapping with no items, ending with a period (`Make a ThisExpression from an AttrRef.`), and a class's superclass is now exported as a list, as Alf's metamodel holds it.
- `qed export --alf` writes initial values (`= 0`, `= false`, `= 2.5`, `= "main"`, `= Alarm::None`) and types a measure with decimals as `Real`; Alf's real literals are in its metamodel and grammars. A negative initial value is refused, with its attribute, until the transformation language can negate. The transformation printer's "no mapping makes …" message chooses "a" or "an" by sound.
- `qed export --alf` now exports every domain model: association ends as links (`this.customer`), sums and extremes as Alf reductions (`->reduce IntegerFunctions::'+'`, with qed's value for an empty list), quantifiers as `->exists` and `->forAll`, and the result of a call that may refuse as an optional local (`let x : Integer[0..1] = …`). The grammar printer quotes names that are not plain identifiers, part by part (`IntegerFunctions::'+'`), and the reader reads them.
- `qed export --alf` writes state machines as the classifier behaviour of active classes: the states as an enumeration, the current state as an attribute, each event as a reception, and a loop accepting events in which the first transition whose source and guard hold fires, its values computed before they are written; a call that may refuse guards the writes, and entering a final state leaves the loop. Operation bodies are one `if … else if … else`; `the number of`, `the first of`/`the last of`, `is present` and navigation are exported. Alf's metamodel holds if and accept statements as clauses and has a while statement. What cannot be written yet is refused with its element; the tests count the models that export, a ratchet.
- `qed export --alf MODEL.tuml` (steps 42k, 54c): the model's structure in OMG's Alf (enumerations, classes, active classes, attributes with types and multiplicities, associations), made by a transformation written in qed (`model/transformations/alf.tuml`) and printed by the printing grammar `model/grammar/alf.print.ebnf`; every domain model's Alf reads back with Alf's grammar in the tests.
- Grammars as models (step 54a): `model/self/grammars.tuml` holds a grammar in plain BNF, `qed grammar KIND --format bnf` writes qed's four grammars in it, and `qed grammar KIND --check` runs the new Lean grammar gate on them (every symbol defined, every rule reachable, no name both a terminal and a rule; catalogue entries `G.*`, proved sound), then reports rules that derive no text and the choices the next word does not decide (LL(1) conflicts). CI checks all four grammars.
- `qed ir lower MODEL` prints the model as the gate, the generators and the interpreter read it (measures with decimals in counts of their resolution; derived values, calls, conversions and timed transitions expanded), as canonical JSON, from `.tuml` or IR JSON, so that tools read the lowered values instead of reimplementing the lowering (asked by ink).
- A number may be written with its unit (`the floor is at least the pupils times 1.8 square metres`, `at least 9 square metres`): it has that unit for the unit gate, a count times it is a measure, and beside a measure with decimals it is placed at its resolution, inside a product too (`floor >= pupils * 180` in hundredths). Kept in the IR as a conversion of the number by one; generated code reads the number alone (asked by ink).
- Printing from a grammar (step 54b): a printing grammar maps a metamodel in the manner of Xtext (`returns Class`, `name=NAME`, `members+=member`, `abstract?="abstract"`, `#Kind`), one generic printer writes any object of the metamodel from it, and `qed grammar FILE.ebnf --check --metamodel MODEL.tuml` checks the mapping (attributes, operators, types, kinds left unprinted). `model/grammar/alf.print.ebnf` prints the Alf metamodel; the Alf it writes reads back with `model/grammar/alf.ebnf`. Alf's metamodel now has an operation's result type and `nonunique` properties, and parameters are `in`, `out` or `inout`.
- Printing grammars (step 54a): `model/self/grammars.tuml` also holds a grammar in its printing form, read from and written as ISO EBNF; `qed grammar FILE.ebnf [--format ebnf|bnf] [--check]` reads, rewrites or checks a grammar file like qed's own, and `model/grammar/alf.ebnf`, the grammar of the Alf that qed is to write (step 54c), passes the grammar gate in CI.
- The self cartridge generates rules of an abstract class and of its kinds, in Rust and Lean: attributes an abstract class gives its kinds are read through accessors, and a rule of a kind holds for the other kinds; Alf's metamodel uses them.
- `qed export --alf` writes queries (step 54c): a query of a class's list is an operation of the class returning a sequence (`this.readings->select reading (reading > floor)`), a finder an activity selecting from the class extent (`Order.allInstances()->select order (…)`), with `->collect` for a projection and a `for` gathering answers given once; sorted queries and queries reachable through an association end are refused with their reason. The Alf metamodel's operations may return a sequence and its local names hold one (session `self-alf-queries`), Alf's readback grammar takes `[]` on a local name, the grammar printer spaces `->select x (…)` and keeps `Integer[]{…}` on its line, and the transformation language reads an attribute named `distinct` (`the distinct of the query`).
- Printing grammars can lay text out by width (step 54d, slice 4b): `? group N ?` … `? end ?` is written on one line when it fits its width and the line, else broken at its `? line ?` marks, and an alternative starting with `? fits ?` is taken only when its layout fits; `? width N ?` sets the longest line (100 by default). These are what rustfmt's layout needs, for printing `no_std` Rust from its grammar.
- `qed transform --entry LABEL` and `qed_transform::run_entry` start a transformation from its mapping labelled `the LABEL`, so one transformation makes several outputs sharing its derived attributes; `there is a Loop within V` needs no `such that` (step 54d, slice 5b).
- Transformations make a small object of the target in place, its fields in its class's order: `a Binary with operator "Equal", left (an Atom with text "self") and right (an Atom with text "\\null")`, instead of a labelled mapping for each fixed node; `qed check` says which fields are missing or out of order (step 54d, slice 5b).
- Transformations can write names in constant case (`the constant case of`, `flowRate` to `FLOW_RATE`), line breaks (`a new line`, `a blank line`), lists of texts (`the texts "<stdbool.h>" and "<stdint.h>"`), the words of a name (`startInfusion` to `start infusion`), a text indented line by line (`indented by 2`) and the concatenation of a list of texts; texts among lists joined by `followed by` are one element.
- Model transformations: a mapping may hold only when a condition holds of its sources (`Make a Unary from an IntLit and a Model when the value of the int lit is less than 0:`, as ATL's filters and QVT's `when` clauses), and `negative X` negates an integer read from a source. The Alf export uses both to write negative numbers, initial values, event parameter bounds and empty-list values as negations (`= -18`, `value < -40`) instead of refusing them; the grammar printer glues a negating `-` to its operand.
- Patches change values of instances that exist with `Change:` (the values listed replace those written, the others are kept) and remove values with `Remove from Courtyard:`; `qed diff` reads each changed value of an instance as one sentence, and `qed apply --dry-run --format json` also gives the patched model's canonical IR as `model`.
- A derived attribute of a transformation may name the metamodel of its class (`The names of a Value of Procedure are …`) when an earlier source has a class of that name, as a mapping's source and a refusal can (step 54d).
- Procedures carry the intervals a target's rewrite finds for sums over lists (each summed value, the sum) and values computed in rounds (the start, the variable, where the rounds stop); the embedded C reads them for its loop invariants instead of computing them (step 54d, slice 5b).
- A transformation whose definition of a derived value is hidden by an earlier one for the same class or a class above it is refused, with both named: the first definition that applies is taken, so the later one would never be used.
- Transformations subtract integers: `the capacity of the value minus 1` (step 54d).
- The embedded C transformation writes loops, sums and rounds inside a sum or rounds, each with its own helper function, and now writes every rule, event, query and library function of embedded C; the cartridge's hand-written printer is kept as its oracle and compared byte for byte on every model of the repository.
- Transformations walk two lists side by side: `for each parameter of the params of the operation and each argument of the arguments of the call, ...` names the elements at the same position, as far as the shorter list goes (step 54d).
- Transformations name the elements of a list before one of them, `the part of the values of the class before the value`, and read an object's attribute named `last` or `first` with `the last of the item` (`before` now ends a name) (step 54d, slice 5b).
- The embedded C transformation writes sums and values computed in rounds inside the condition of a quantifier: their helper functions take the quantifier's element, as a quantifier inside another does.
- The embedded C transformation writes queries whose condition sums over a list or computes a value in rounds: their helper functions are named after the query and take its arguments and element.
- The IR has formulas (step 57): `Formula`, the functions of `Apply` (square root, absolute value, minimum, maximum, exponential, logarithm, trigonometry, floor, ceiling) and the operators `Div` and `Pow`. The Lean gate types them (a quotient and the transcendental functions are decimals, floor and ceiling integers), checks their units (a quotient divides units, a square root halves them), and the gate, the generators and the interpreter read whole powers, `abs`, `min` and `max` as products and choices; SQL writes every function, the other targets refuse what needs decimals until step 48.
- Values may be written as formulas (step 57): `the torque · the speed`, `|the target − the speed|`, `the speed²`, `√(the area)`, `⌊the total / 4⌋`, `min(the a, the b)`, with the usual precedence, in the `formulas` grammar module joined at `value`. `qed fmt` prints the Unicode notation and rewrites ASCII (`-`, `×`, `^2`, `sqrt(`, `abs(`); words and formulas are not mixed in one value. The gate checks the type, units and ranges of floors and ceilings of a whole number by a literal, with Lean proofs.
- `qed grammar NAME --certificates DIR` writes a grammar's Englib certificates: `cfg-useful` (every production used) and, for a grammar whose every choice the next word decides, `cfg-ll1` (unambiguous). CI proves them with Englib 0.9.3's checker: every grammar free of useless rules, the target, SQL and WIT grammars unambiguous.
- `qed grammar --check` fails when a grammar qed reads text with (models, patches, targets, transformations, Alf) has a choice the next word does not decide that `model/grammar/lookahead.tuml` does not list with its reason, or lists a choice the next word now decides.
- Every grammar qed reads text with is shown unambiguous: the model, patch and Alf grammars, which need two or three words to decide in a few places, are rewritten in plain BNF so that one word decides (the same language), and `qed grammar NAME --check` builds their LALR(1) automaton, which has no conflict; `--certificates` writes their `cfg-lr1` certificates (step 54f).
- Roadmap step 57: mathematical expressions in the controlled language (specifications, implementation hints, key concepts), with a modular grammar and parser.
- qed's architecture as a model (`model/self/architecture.tuml`, step 56h) and `qed architecture [--check] [--format text|markdown]`: how much of qed is generated or written in qed, a port, the trusted base or hand-written, per part; `--check` fails when a source file belongs to no part, a path or model is missing, or a crate's dependencies differ from the model. CI writes the measure into the job summary, and a `bootstrap` job (step 56g, `scripts/bootstrap.sh`) builds qed from the qed of the parent commit and checks that it reproduces every committed output (`scripts/check-generated.sh`).
- Cartridges outside qed (step 50, first part): the command protocol `qed.command.v1` has a JSON Schema per direction (`docs/reference/command-input.v1.schema.json`, `command-output.v1.schema.json`, written by `qed schema --dir`) and a compatibility rule (fields are only added within a version); `qed gen --profile-file PATH` runs a profile kept in another repository, `{profile_dir}` in a command's `program` stands for the profile's directory, and `sha256` (with `pinned`) pins the program, which qed refuses to run when its hash differs; `qed command-test` runs a command cartridge twice and reports every rule of the protocol it breaks (pin, run, schema, paths, refusals naming no model element, determinism), as text or JSON.
- The command line as a model (step 56d): `model/self/commands.tuml` holds every command of `qed` (words, synopsis, arguments and flags with the kind of their values, choices, defaults and repetition, summary and reference text) and every tool of `qed mcp` (description, parameter schemas, the command it runs). `qed help`, the MCP `tools/list`, the table of `docs/guide/cli.md` and the agents' table of tools are made from it; `qed commands [--format text|json|markdown] [--docs FILE [--check]]` prints them or rewrites the documents. Tests keep the hand-written argument parsing equal to the model, and the tools are listed as before. The help now names `qed conform --learn`, `--extra`, `--machine`, `qed grammar --certificates`, `--metamodel` and `qed trace --coverage`, drops `qed lift --lang` (never read), and puts the `--check` of `qed gen` under `qed gen`; the agents' table lists the `lift` and `conform` tools.
- Printing grammars compiled to Rust (step 56a): the self cartridge compiles `model/grammar/tuml.print.ebnf` into one Rust function per rule over the sentences' own types (`generated/self/rust/printer.rs`, made by `qed gen self`), which writes the same tokens as the interpreter on every model of the repository and the documentation, in about a third of the instructions.
- Transformations compiled to Rust (step 56a): the self cartridge compiles `model/transformations/tuml.tuml` into Rust over the IR's and the sentences' own types (`generated/self/rust/sentences_of.rs`, made by `qed gen self`, run time in `qed_model::transformed`), with the interpreter's values, choice of mappings and joins; it makes the same sentences as the interpreter on every model of the repository and the documentation. With the compiled printing grammar, a model prints in about a sixth of the work of the interpreted printer.
- Times in the language: `moment` (an instant in UTC; ISO 8601 with a `Z` in the canonical JSON and on the wire) and `date` (a day of the calendar, `YYYY-MM-DD`), compared with `is before` and `is after` (IR operators `Earlier` and `Later`) and ordered in queries. The metamodel gains them through sessions `self-date-time`, `self-date-time-ops`, `self-date-time-sql`, `self-date-time-target` and `self-date-time-language`; the gate types the comparisons (two times of the same kind) and orders by times. python-firestore stores a moment as a timestamp (a `datetime` in UTC) and a date as its ISO text; python-mcp takes pydantic `datetime` and `date`; rust-axum uses `chrono` (`DateTime<Utc>`, `NaiveDate`; the dependency only when used); sql-postgres writes `timestamptz` and `date`; fixed-size targets, the Alf export and metamodels refuse times with the reason. Guide: `docs/guide/times.md`; design note: `docs/research/date-time.md`.
- Design tokens lifted into a model (step 51, first part): `qed lift --tokens FILE.json` reads W3C DTCG token files (groups, inherited types, aliases, `light`, `dark` and `high-contrast` theme groups or `--theme NAME=FILE` files) into a model of instances of the design classes (`model/fixtures/design.tuml`), and checks that aliases resolve without cycles, values (colours above all) are valid, and the text and background pairs declared under `$extensions` / `org.qedra.contrast` reach the WCAG 2.2 contrast ratio in every theme, each problem with the token's path, its rule (`DT.*`) and a fix; the gate re-checks each pair's ratio (`I.Rule`). See `docs/guide/design-tokens.md`.
- python-firestore enforces text formats: every write checks the fewest characters (`has fewer than 3 characters`), the format with `re.fullmatch` on the shared pattern (`is not written as RunId`) and the fewest values of a list; a key written as a format takes the format's pattern when the profile gives no `key_pattern` (paths check it too), and a `key_pattern` other than the format's is refused. The Observatory fixture uses a format as a key, minimum lengths and a list minimum.
- Interpreters as ports (step 56e): the simulator, the procedure interpreter and the transformation engine have their contracts in a self model, `model/self/interpreters.tuml` (session `self-interpreters`), where a call is an object (`Firing`, `Run`) and the rules of its class are the preconditions, postconditions and bounds. The self cartridge generates them as Rust checks (`qed_model::interpreters`) and Lean propositions; `qed_sim::port` checks every `Sim::fire` and `Sim::perform` in debug builds (`Sim::fire_checked` in any), and `qed_transform::port` every run of the engine. `qed-check --interpret CALLS.json` runs the same calls as `Qed.Refinement.fire` and `perform`, and `crates/sim/tests/lean.rs` keeps the ports back to back with it on every model of the repository. The architecture model marks them as ports and takes the engine out of the trusted base (session `self-architecture-interpreters`); the rest of `crates/sim` (conformance drivers, learning, derived tests, now in `suite.rs`) stays hand-written.
- MCP servers (`python-mcp`) for deployments: a context factory named in the profile (`[mcp] context = "module:function"`) is called once per tool call, before the wrapper and the library, and what it gives (the caller's workspace) goes to the library as a keyword (`context_keyword`) and to the wrapper as `call.context`; named tool sets (`[mcp.sets]`, `server_of(set)`, `python -m PACKAGE SET`) and the tools a gateway forwards to a worker (`worker_tools`) are generated as data in `routing.py`, which imports nothing; and a tool's result may be absent (`optional_result`): the library's `None` is then "not found", a result distinct from a refusal, typed `T | None` (`docs/guide/mcp.md`; `scripts/check-mcp.sh` checks the contract and routing with plain python3).
- Patches read from their printing grammar (step 56b): the self cartridge compiles `model/grammar/patch.print.ebnf` into a parser (`generated/self/rust/patch_parser.rs`) that reads a patch's head and operations into the Patches metamodel, each declaration, name and item as the text written (a span, by position), the declarations themselves read by the model's own parser from the same tokens. Choices are decided by the next two words at most, never undone (`qed_model::grammar::reading`); `qed grammar FILE --check --metamodel MODEL` checks it, with classes of words that name parts of the model language (`TUML_DECLARATION`, `TUML_MODEL`, …). Printing grammars gain a word assigned (`what="operation"`), written for that value only. A test keeps it back to back with the hand-written parser on every patch of the repository and on malformed ones: what they read, positions included, and their errors. Not used by `qed apply` yet: it takes about 1% more instructions than the hand-written parser.
- The model language printed from a grammar (step 56a, under way): the sentence metamodel `model/self/sentences.tuml`, the transformation `model/transformations/tuml.tuml` and the printing grammar `model/grammar/tuml.print.ebnf` print every declaration of a model (head, code elements, enumerations, operations, classes with their attributes and initial values, derived attributes, rules, state machines, associations, queries, requirements, preferences and instances; expressions and formulas printed from the IR by grammar rules in layers of precedence), at the three levels of `qed context`, byte for byte as the canonical printer on every model of the repository and the documentation. Transformations gained `the article of`, `the capital article of` and `the decimal of ... with decimals ...`, `with` ends a name, and `by` is part of a name when `of` follows it.
- A Python Firestore store cartridge (`python-firestore`, profile `firestore`): each class of a model becomes a collection and each class composed in another its subcollection (`projects/{project}/revisions/{revision}`), with typed repositories on the official `google-cloud-firestore` client (create, get, list, update, delete), documents keyed by the model's identifier or a natural key the profile names (with a pattern) or by generated ids; every write is checked against the model's types and bounds before the call and runs in a transaction (immutable classes are create-only, updates carry an update-time or version token, deletes are refused while a document has parts or is referred to); the model's queries become repository methods and `firestore.indexes.json`, with values read through an association copied into the queried documents and kept in step on writes; the database of each call comes from a context function the profile names (one named database per team), and `firestore.rules` from roles, or denies every client (`docs/guide/firestore.md`, `scripts/check-firestore.sh`, the example `model/fixtures/observatory.tuml`, an emulator-only conformance suite).
- A Python MCP server cartridge (`python-mcp`, profile `mcp`): each operation of a library in the model becomes a tool of a server on the official `mcp` SDK, with the ranges, units, lengths and list sizes of its parameters in the input schema and a one-line description of each built from its contract; the server calls the Python library the profile names within the contract (arguments checked before the call, a refusal an input error, a result outside the contract an error of the library), and calls a wrapper module the profile names around every tool, with options added to every tool for it, so that envelopes and limits stay the team's (`docs/guide/mcp.md`, `scripts/check-mcp.sh`, the example `model/fixtures/calculator.tuml`). Cartridges now receive the profile file (`Input.settings`).
- Text formats, fewest characters and fewest values: `A RunId is text written as an uppercase letter then "-" then 2 digits.` declares a readable regular pattern once by name; attributes and parameters write `text of at least 3 and at most 40 characters`, `text of exactly 64 characters`, `text written as a RunId`, and lists `list of at least 1 and at most 20`. The metamodel gains `TextFormat` and `Pattern` (sessions `self-text-formats`, `self-text-formats-ir`, `self-sentences-formats`, `self-diagnostics-formats`, `self-sql-formats`); the gate checks them (`S.Format`, `R.Format`, `R.TextBounds`, `R.ListMinimum`); python-mcp emits pydantic `min_length` and `pattern` with `re.fullmatch` in the contract, rust-axum checks requests with `regex`, sql-postgres writes `char_length`, `cardinality` and `~` checks, and fixed-size targets refuse list minimums with the reason. Guide: `docs/guide/text-formats.md`.
- Transformations printed from a grammar (step 56a): `model/grammar/transformation.print.ebnf` writes a transformation from its IR byte for byte as the canonical printer does, on every transformation of the repository and of the documentation, with the parentheses decided by layers (a value that ends with a `from` list is open, and closed before a comma). Printing grammars gain lists written `a, b and c` (a repetition gives items back to what follows it), objects printed whole (a rule that leaves items of a list does not fit), `items+=END` where a list must end, and `x=ABSENT` for an attribute with no value.
- Actors and rights (step 36, first increment): `A Viewer is an actor, held by:` with holders (`the user of a PersonalSpace`, memberships `the user of each member of the members of a Team such that …`, `every caller`; none: the caller's credentials), actor generalization (`An Editor is an actor and a kind of Viewer.`), and rights (`An Editor may create, change and delete a Project of its team.`, `A User may query the visible projects with the caller as the wanted.`). New `actors` and `rights` of the metamodel, the gate's rules `SActor`, `SHolder` and `SRight`, the model grammar and both readers. The Firestore store enforces them: every repository method takes `caller` (an identity, or `access.SERVER` for the server itself; a missing one is refused), checked against memberships in Firestore inside the write's transaction, `DeniedError` when refused, lists filtered; a change that may move a right is checked before and after, and copying a document's values asks for the right to read it. Rust services and MCP servers refuse a model with rights until they check them (docs/research/roles.md).
- Contained objects and objects of several kinds: a kind test (`the elevation is a ListedElevation`) with narrowing, so that an attribute of one kind is read only where the kind is known (E.KindTest, E.KindRead), and S.Containment (no cycle of required containment); a contained object is a `jsonb` column in PostgreSQL, a nested struct and a `kind`-tagged enum in Rust services, a checked map (tagged for kinds, queried by dotted paths) in Firestore, a pydantic model and a discriminated union in MCP servers, `compose` in Alf and `oclIsKindOf` in OCL; fixed-size targets refuse it (`a contained object`). Design: `docs/research/contained-objects-and-unions.md`.
- An attribute may hold who created the object: `- author: text of at most 128 characters, the caller who creates it`. The Firestore store writes the caller, refuses another name and any change, and has the server name who it acts for. Rust services and MCP servers refuse a model with one until they know their callers. New rule S.Creator.
- Ranges on plain decimals and excluded bounds: `decimal from 0 to 1.5`, `decimal greater than 0 and at most 1`, `at least 0 and less than 0.2`, `greater than 0 and less than 1` (one spelling per pair of bounds; `at least … and at most …` is refused for `from … to …`). The IR's `Range` gains `decimals`, `minExcluded` and `maxExcluded` (sessions `self-decimal-ranges`, `self-diagnostics-decimal-ranges`, `self-sentences-decimal-ranges`, `self-sql-ranges`). The gate compares decimals exactly, checks decimal effects by an interval with open or closed ends (R.EffectRange), refuses an integer range that excludes a bound or has decimals (new rule R.RangeBound, with the whole range as the fix) and an empty range that excludes a bound (R.RangeEmpty). python-firestore and python-mcp check the bounds (pydantic `gt`/`lt` for excluded ones), rust-axum checks them with exact `Decimal` bounds, sql-postgres writes a `CHECK` for every ranged integer and decimal column (`ALL` for arrays), the OCL export writes `>` and `<`, the Alf export refuses them; fixed-size targets keep refusing decimals. Guide: `docs/guide/measures.md` (Ranges of decimals); design note: `docs/research/decimal-ranges.md`.
- Generated Kubernetes manifests and container files are scanned on every change (Checkov, offline).
- Generated C passes gcc's static analyzer and the address and undefined-behaviour sanitizers, and generated `no_std` Rust passes lints that leave no way to panic, on every change. Accepted findings are listed with their reasons in `scripts/accepted-findings.tsv`.
- Objects that belong to exactly one of two owners: `A Load belongs to a Floor or a Wall and has:` is UML's `{xor}` constraint between the two associations to the owners (S.Owners: two distinct classes, each related by one association whose end at the owner is optional; I.Owner: every instance is linked to exactly one owner); PostgreSQL checks `num_nonnulls(floor_id, wall_id) = 1`, Rust services refuse a write without exactly one owner, Firestore refuses it on create and update and lists the objects of one owner (`of_floor`), MCP servers validate it with pydantic, the OCL export writes the invariant, the Alf export and fixed-size targets refuse it. Design: `docs/research/exclusive-owners.md`.
- python-firestore: `[firestore] line_length` (88 to 320, default 88) lays the generated package out for `ruff format` at that width, and writes it into `pyproject.toml`; the fixed parts are written so that ruff's layout holds at every width from 88.
- Firestore stores protect values marked as `personal data`: an object printed leaves them out, no error quotes a value (nor a document id), and they are refused as a document's key and as the order of pages.
- Transformations take `the first line of` a text, for notes that have one line. An added attribute named as a phrase of the language (`the words of a Range`) is refused, since it could never be read.
- A test holds every generated service to SQL statements fixed when it is compiled: values are only ever parameters.
- Firestore queries merged from several: a finder whose condition is `… or …`, or quantifies over the list of a referenced document (`the user of the space is equal to the wanted or (there is a member of the members of the team such that the user of the member is equal to the wanted)`), runs each branch on its own (a lookup of the referenced documents, or of the list's elements across every parent with their parents' paths, then `in` filters in chunks of 30), merges the answers by path and sorts them in memory; `firestore.indexes.json` declares the collection-group override the lookup needs, and the guide gives the reads. Services refuse such a quantifier with the reason. The Workspaces fixture (`model/fixtures/workspaces.tuml`, profile file `model/fixtures/workspaces.firestore.toml`) is generated and tested against the emulator.
- Models read from their printing grammar (step 56b): the self cartridge compiles `model/grammar/tuml.print.ebnf` into `generated/self/rust/model_parser.rs`, which reads a model's head, classes and their attributes, derived values, rules, operations and instances, and leaves types, values, conditions and the other declarations to the model parser. Where a name of several words ends is stated by the grammar, `? names end before "followed" "by", "in" TUML_UNIT, "that" ?` (a new attribute of `PrintingGrammar`), with each name's follow computed from the grammar. A test keeps it back to back with the hand-written parser, which still reads models: the same syntax and IR on every model of the repository, with the known differences in errors listed.
- Transformations count: `the numbers from 0 to (the capacity of the list minus 1)` is the list of whole numbers from one to another, so a loop can make something for each position of a list. At most 65,536.
- Queries with an object as a parameter, compared with an end (`Query team projects with wanted (Team): each Project such that the team is equal to the wanted, ordered by the updated, highest first.`): services take the object's id in the query string and compare it with the end's foreign key in SQL (`IS NOT NULL AND … = $1`, served by the key's index), Firestore takes its document's path, checked against the paths of its collection, and filters the reference field, with the composite index the ordering needs in `firestore.indexes.json`; `is not equal to` an end that may be absent is refused by Firestore, whose `!=` leaves out documents without it.
- Decimal ranges with one bound: `decimal at least 0`, `greater than 0`, `at most 100`, `less than 1` (a utilisation at least 0 and unbounded above). The IR's `Range` gains `unbounded` (the side without a bound, `RangeSide`; session `self-one-sided-ranges`), the SQL metamodel's range checks optional bounds (`self-sql-one-sided-ranges`), the catalogue says it (`self-diagnostics-one-sided-ranges`). The gate checks initial values, instances and effects against the bound there is (decimal intervals with ends beyond every number), and refuses one bound on an integer or a measure (R.RangeBound: fixed-size targets need both). python-mcp (pydantic `ge`/`gt`/`le`/`lt` alone), python-firestore, rust-axum and sql-postgres (`CHECK ("utilisation" >= 0)`) check the single bound; the OCL export writes one comparison and the import reads it; the Alf export refuses such an event parameter. Guide: `docs/guide/measures.md` (Ranges with one bound); design note: `docs/research/decimal-ranges.md`.
- Queries in pages: `…, ordered by the finished, highest first, in pages of at most 50`. The Firestore store gives a `Page` (`items`, `after`), with a cursor of the order's value and the path, so equal values are neither skipped nor repeated; queries merged from several read a page of each instead of every answer, and the indexes they need are declared. New rule Q.Page. Rust services refuse them for now.
- Queries that give an object beside each answer: `each use of the uses with its run such that …, ordered by the finished of the run, highest first`. The Firestore store gives rows with both documents, read in two round trips. New rule Q.With.
- Values can be marked: `- email: text of at most 254 characters, personal data` and `- access code: text of at most 64 characters, secret`. The gate refuses a model that reads or gives a secret; generators refuse a model whose marks they do not protect yet. Rust services keep personal data out of logs and errors; `qed render` lists the marked values and `qed diff` reports a mark removed as a hazard.
- Checks whose tool is missing fail in CI instead of being skipped (`QED_REQUIRE_TOOLS=1`, `scripts/lib-tools.sh`), and CI runs the checks of the MCP server and pinned Python tools: ruff with its security rules, `mypy --strict` and bandit, on every generated Python package (step 58a).
- A right on a part may go through the whole it is in, however many levels up: `A Viewer may read a Comment of its team.` is the team of the project whose revision the comment is on. The Firestore store reads the whole once per call or list, and refuses to generate a right no caller could have. A right on a query may name an end of the object the query is asked about: `A Viewer may query the recent revisions of its team.` A caller writes the text that names a holder (`the author of a Comment`) in their own name only.
- Rust services and the PostgreSQL schema support values marked `secret`: each is stored only as an Argon2id hash in a table of its own, is in no answer, and has an operation that checks a guess, with five wrong ones before a wait of fifteen minutes. The platform model has the operation kind `Check` and the list of hashed secrets of its database.
- Generated Rust services carry the exact versions of their libraries (`versions.lock`), and their containers are built with them; before, each build took the newest of the day. The list is audited for known vulnerabilities in CI, as are the libraries of qed.
- Generated Rust services forbid `unsafe` code and pass lints that leave no way to panic, on every change.
- A warning, `Gen.TextMaximum`, for each text a caller sends that has no maximum length, in `qed check --profile` and `qed gen` for targets that take texts from outside. The code is generated all the same.
- Transformations read from their printing grammar (step 56b): the self cartridge compiles `model/grammar/transformation.print.ebnf` into `generated/self/rust/transformation_parser.rs`, which reads a transformation's head, derived attributes, refusals, mappings, sources and items, and leaves its values and conditions to the transformation parser. Printing grammars can say so before their first rule, `? parsed term, condition ?` (a new attribute of `PrintingGrammar`); reading also knows classes that only test (`TUML_OWN_VARIABLE`) and flags of one word (`many?="are"`). A test keeps it back to back with the hand-written parser, which still reads transformations: the same on every transformation of the repository, with the known differences in errors listed.
- A theorem about running objects (`Qed.Safety.accepted_safe`): every transition an accepted model takes from a valid state ends in a valid state, with every range, length and rule kept.
- The contracts of the generated C and the assertions of the generated SystemVerilog say what each event does: which transition is taken, the state and every value it leaves, everything else unchanged, and when the event is refused. Before, a wrong value or a wrong state could be proved (roadmap step 62a). Sums, quantifiers and library operations are stated as ACSL logic functions; what no contract states is named in a comment.
- qed as a Rust library (step 60a): the crate `qedra-core` holds what the commands do, on named texts in memory, and the `qed` command is its client. `Library` offers the operations `parse`, `fmt`, `check`, `check_all`, `apply`, `review`, `ir_lower`, `lower`, `generate`, `render` and `context` with problems as values, a time limit, limits on size and nesting, and panics as failures. A result says which gate answered; without a gate it says `NotChecked`, never `Passes`. See [qed as a library](docs/guide/library.md).
- Embedded Rust and WebAssembly components take personal data: an object that holds some prints as its type alone (`Wearer { .. }`).
- `evaluate`, in the library, in the Python package and as `qed evaluate MODEL FACTS.json`: the rules and preferences of a checked model on facts a program supplies. Each holds, fails (with the value measured, its bound, the unit and how far it is) or is undecided (with the unknown values it depends on). See [Rules on facts](docs/guide/evaluate.md).
- `qed-bench proofs` makes every small mistake of a fixed list in the generated C and SystemVerilog, leaves the contracts as the model gives them, and counts the mistakes the proofs find, those only the derived tests find, and those nobody finds; a mistake that changes nothing is proved to change nothing (roadmap step 62b). CI tries a sample on every change, the workflow `proofs` all of them each week.
- `qed-check --version` prints the version of the Lean gate.
- Printing grammars say what their compiled reader expects (step 56b): `? expected a class name ?` before a part is what an error calls it, and as the last alternative of a choice what is said when no other begins. It is a new term of the grammar metamodel (`Expectation`), never printed and left out of the grammar's checking form.
- Kinds of text: `- email: email address` is a text of at most 254 characters, in the form of an address, marked as personal data. qed ships `person name`, `email address`, `phone number`, `postal address`, `password`, `web address`, `title`, `long text` and codes of countries, currencies and languages; a model declares its own (`A TaxCode is text of exactly 16 characters, personal data.`) and overrides any part where it uses one (`email address of at most 100 characters, not personal data`). The warning for a text without a maximum suggests the kind a name points to. The gate checks what a kind gave (`R.Kind`). See [Kinds of text](docs/guide/kinds-of-text.md).
- The interface of the library is a model, `model/self/library.tuml`. The self cartridge generates from it the types of the results, the trait of the operations, their reference and the Python binding, through `model/transformations/interface.tuml` and one printing grammar for each file (`model/grammar/library.*.print.ebnf`): another language needs a grammar and a runtime, not another description.
- MCP servers take personal data: an error says which argument is wrong and why, never what it was, objects print without their marked values, and descriptions say what is personal data.
- `qed merge BASE OURS THEIRS` merges two changes of one model by element and property, following renames, in the words of whoever wrote each part, and runs the gate. What has two answers is a conflict, as data and in sentences with the base and both sides (`M.Property`, `M.Removed`, `M.Name`, `M.Order`); a rule that only both changes break is told with the smallest set of changes found that breaks it (`M.Together`); what merges and deserves a look is a warning (`M.Surprising`). Also an operation of the library, `merge`. `qed setup git`, when asked, makes it Git's merge driver for models, and keeps generated files out of merges. A patch that says what it was written against is applied by the same merge.
- [qed as a library for Node.js](docs/guide/library.md#javascript-and-typescript), `qedra`, in TypeScript and with the gate inside: the operations of the Python package as promises, on named texts, with the same results, limits and errors; an `AbortSignal` stops a call. Generated from the model of the library, and held to the command byte for byte on the cases every binding shares.
- A Rust service answers a query asked with personal data as a `POST` with its parameters in the body, never in the address, which servers and proxies log.
- Parameters can be personal data: `Query patients by email with wanted (text of at most 254 characters, personal data)`. Generators that do not protect personal data refuse them, as they refuse such attributes.
- Each rule of the gate says how it is proved, in the catalogue, in `qed rules` and in the reference: exact, sound, by definition, or a true finding. `scripts/check-proofs.sh` compares that with the Lean theorems and has two independent checkers read every proof again.
- Transformations write prose inside other text: `the single line of ...` (line breaks and runs of spaces one space each), `the sentence case of ...` (its first letter capital) and `the phrase of ...` (a sentence as a part of another: its first letter in lowercase, without its last period).
- A Python package `qedra` (step 60b), in `bindings/python`: `qedra.Workspace` on named texts, results and the IR as the types generated from their models, one wheel for Python 3.10 and later with the Lean gate inside. `bindings/cases.json` holds the cases on which every binding gives what the command prints, byte for byte.
- `qed gen types` writes the [types of a model's data in Python](docs/guide/types.md): a frozen dataclass for each class, a union for each abstract class, and a type of its own for each kind of text, unit and identifier, so that mypy refuses an email address where a tax code is asked. Personal data is not a text and does not print. An object checks its values and the rules it can evaluate when it is made, and names the rules it does not. pydantic reads the types without an adapter. The settings are in `[types]` of a profile; secrets are refused.
- qed's IR has types in Python, generated from its own metamodel (`generated/self/python/qed_types`): `decode(Model, text)` and `encode(model)` keep its canonical JSON byte for byte, and `match` narrows the kinds of an expression.
- Rust services answer queries in pages (`in pages of at most 50`): `{"items", "next"}`, going on with `after` from the value and the id of the last object, so none is skipped or repeated.
- `qed ask MODEL "QUESTION"` answers a question about a model in the language of the model, without an LLM: which objects meet a condition or break a rule, which rules read an attribute and which transitions set it, where a name is used, what refuses an event, who may do what, and what happens when an event arrives. Answers quote the model's own sentences with their lines, never show personal data and refuse to read secrets; an almost right question is corrected and said again. As text or JSON (`--format json`, `answer.v1.schema.json`), and as the `ask` tool of `qed mcp` ([Questions](docs/guide/questions.md)).
- `qed apply MODEL PATCH PATCH…` applies every patch that holds with the others and tells the rest, with the patches each does not hold with; `qed rebase MODEL PATCH` writes a patch for the model as it is now, or says why it cannot. Each conflict of `qed merge` lists what can be taken that passes the gate, and `--take ELEMENT=ours|theirs|wider` takes it.
- A model may state the most characters of the texts that say nothing themselves: `A text has at most 200 characters unless it says otherwise.`
- `qed gen types` writes the [types of a model's data in TypeScript](docs/guide/types-in-typescript.md) too (cartridge `typescript-types`): an interface for each class with a function that makes, checks and freezes its objects, a union told apart by `kind` for each abstract class, a branded type for each kind of text, unit and identifier. Personal data is not a `string` and shows as `[personal data]` in templates, `console.log` and `JSON.stringify`; decimals are exact; an integer whose range a `number` cannot hold is a `bigint`; `decode` reads what `JSON.parse` would round. No dependencies. A profile that wants one language names its cartridge.
  - qed's IR and the results of its library have types in TypeScript (`generated/self/typescript`), which keep its canonical JSON byte for byte.
- Questions about a model (`ask`), several patches at once (`apply_all`) and a patch rewritten for the model of today (`rebase`) are operations of the library, in Rust, Python and JavaScript. Agents can send several patches at once with the MCP tool `apply_all`: one that the gate refuses is told, and holds up no other.
- `qedra` on PyPI and on npm: `.github/workflows/packages.yml` builds a wheel for each of five platforms (Linux and macOS on x86-64 and arm64, Windows on x86-64) and one npm package for all, tests each on its platform against the command, and publishes them on a tag, without a stored token ([how](docs/packaging.md#publishing-the-libraries-for-python-and-nodejs)). Each carries the notices of what it holds compiled.
- The gate warns of a rule that makes an optional value required (`R.Required`): `level: optional integer`, and a rule `the level is at least 3`, which no object without a level meets, so that services refuse to create one. The warning is a true finding, proved.
- The library says what changes in a model: `diff` compares it with a second text and `diff_patch` with what a patch makes of it, in Rust, Python and JavaScript. Each change is data: its element as it was and as it is, renames and moves found, its hazards, whether only words for people change, and each thing said otherwise by itself: what is bounded, the relation, the value and its unit on both sides, and whether fewer or more values pass. A program can say `the tread must be at least 30 centimetres, it was 28` without reading a sentence. `qed diff` is a client of the same function.

### Changed
- The service (`rust-axum`), `no_std` Rust and WebAssembly cartridges write the types of values from the Rust and WIT target models (`Values are written:`) instead of hard-coding them; their output is unchanged on every model.
- The exported grammars state the convention that keeps conditions deterministic: a quantified clause (`for each …,`, `there is … such that …`) is only ever the last item of an and/or list, so each condition has one parse tree; `qed grammar` leaves out rules its start symbol never reaches (a patch has no model header).
- The platform gate is decided entirely by rules of `model/self/psm.tuml`: routes are distinct, foreign keys join what exists, settings name declared secrets, credentials are never written, and services start within the scaling bounds are now rules, with the same diagnostics as before.
- What the self cartridge does not generate (nested unions, records containing themselves, rules and queries of unions, orderings by optional values or decimals, process transitions with lists, calls or times) is refused by `Refuse` declarations of `model/transformations/self.tuml` instead of Rust; `qed check --profile` reports every refusal of a transformation a cartridge runs.
- The target gate (`T.Fact`, `T.Values`), three checks of the language gate (`L.Grammars`, `L.Types`, `L.Values`) and the trace gate's `X.Lines` are decided by rules of the self models; generated rules translate sums over lists and comparisons of two optional values. A broken-language fixture checks the language gate's diagnostics.
- Crates are published with crates.io's trusted publishing: the release job exchanges its GitHub identity for short-lived tokens, renewed every 20 minutes and revoked when done, instead of a stored `CARGO_REGISTRY_TOKEN`.
- The self cartridge walks unions (`children`, rules over parts) and orders Lean declarations from the structure the transformation makes, not from the classes.
- The Alf export reads as Alf is written: parentheses only where precedence needs them (`valid && this.therapy == Therapy::Running && this.remaining > 100`, `(… ? 0 : …) + value`), from precedence layers in the printing grammar, and a transition with one write writes it directly (`this.rate = newRate;`). The grammar printer checks a value an alternative chooses before printing it, and the mapping check counts what all the rules printing a class or enumeration cover together.
- Roadmap step 54a decides the tools around printing grammars: layout by formatter libraries pinned with qed (`prettyplease`, Topiary), traces computed after formatting, tree-sitter and grammars-v4 for parsing and checking generated output, ANTLR grammars imported only as a starting point.
- The full WordNet/VerbNet word table is off by default, even when installed: qed reads it only when `QED_LEXICON` names its directory, and `scripts/install-tools.sh` no longer fetches it (`scripts/fetch-lexicon.sh` does, on demand). What verb hints use most is compiled in instead, about 70 KB searched in place (`crates/model/data/verbs.tsv`, built by `scripts/build-verbs.py` with both sources' notices): the verbs that take an object (VerbNet) and irregular verb forms (Open English WordNet), so `for each space bought by the house` gets the reading to declare without the table.
- The ACSL contracts and loop annotations of the `c-embedded` cartridge are built as expressions of C's metamodel, no longer as text (step 54d, slice 2c): a clause is its kind and its terms, with ACSL's `==>`, `<==>`, `\forall` and ranges (session `self-c-acsl`); the generated C of every model, fixture and session is unchanged, byte for byte.
- The `c-embedded` cartridge prints its rules, `init` and event functions, with the calls of library operations and bridges, from the C printing grammar (step 54d, slice 2b): C's metamodel gains `else if` and `else`, declarations without a value, expression statements and conditions broken before `&&` (session `self-c-statements`); the generated C of every model, fixture and session is unchanged, byte for byte.
- The `c-embedded` cartridge prints its expressions from a printing grammar (step 54d, slice 1): each is built as an instance of C's metamodel (`model/self/c.tuml`, new: expressions, parentheses as nodes, as MISRA C wants them) and printed by `model/grammar/c.print.ebnf`; the generated C of every model is unchanged, byte for byte. CI checks the C grammar and its mapping.
- The `c-embedded` cartridge prints its header and source files whole from the C printing grammar (step 54d, slice 2b''): a C file is a tree of C's metamodel (session `self-c-files`), with its banner (new word class `C_COMMENT`), include guard and includes, enumerations, structures, prototypes, definitions and ACSL predicates; the generated C of every model, fixture and session is unchanged, byte for byte. A query whose description has an empty line no longer leaves a trailing space in its documentation comment.
- The embedded C header is made by a transformation written in qed (`model/transformations/c-embedded.tuml`) from the bounded view, the model, the C target and the procedures, and printed by the C printing grammar (step 54d, slice 5): banner, include guard, status codes, enumerations, structures (members ordered by alignment from the target's storage types), the prototypes of `init`, `rules_hold`, the events and the queries, and the declarations of the operations the integrator provides with their ACSL contracts. The same transformation makes the source's banner, includes and every class's `init` function (step 54d, slice 5b). The generated C is unchanged, byte for byte.
- The `c-embedded` cartridge prints its helper functions (sums, largest and smallest values, `exists` and `for each`, values computed in rounds) from the C printing grammar (step 54d, slice 2a): C's metamodel gains functions, statements and ACSL annotations (session `self-c-functions`); the generated C of every model, fixture and session is unchanged, byte for byte.
- The `c-embedded` cartridge prints its library operations and queries from the C printing grammar (step 54d, slice 2b'): C functions gain their documentation comment, written by the new word class `C_DOC` (session `self-c-documentation`); the generated C of every model, fixture and session is unchanged, byte for byte.
- The procedures of a model (`qed view MODEL --target T --procedures`) carry each class's rules as values, rewritten for the target like the branches; the C, SystemVerilog and `no_std` Rust cartridges read them there instead of lowering the rules each (step 54d, slice 5b). The generated code is unchanged.
- The `rust-no-std` cartridge prints its helper functions (values computed in rounds, chosen by conditions, summed over a list), its library functions and its calls of operations from the grammar too, with bounded `for` loops in Rust's metamodel: only expressions are still laid out as text. The generated Rust is unchanged, byte for byte.
- The `rust-no-std` cartridge prints its `lib.rs` from the printing grammar `model/grammar/rust.print.ebnf` (step 54d, slice 4a): the file, its documentation and attributes, enumerations, the state structure, `impl` blocks and the functions whose layout is fixed are instances of Rust's metamodel (`model/self/rust.tuml`, new); bodies laid out by width stay text for now. Printing grammars gain the word classes `RUST_COMMENT`, `RUST_DOC` and `RUST_INNER_DOC`, and an empty line inside a word of several lines no longer takes the margin. The generated Rust of every model, fixture and session is unchanged, byte for byte.
- The `rust-no-std` cartridge prints the trait `Library` and the bounded `List` type (its methods, generic `impl` blocks with `where` bounds, `PartialEq` and `Eq`) from the grammar, as instances of Rust's metamodel (step 54d, slice 4c'). The generated Rust is unchanged, byte for byte.
- The `rust-no-std` cartridge prints its queries from the grammar too: the method chain a query returns is a group of rustfmt's chain width (`? group 60 ?`), on one line or one link per line. The generated Rust is unchanged.
- The `rust-no-std` cartridge prints its events and `rules_hold` as statements of Rust's metamodel (step 54d, slice 4c'): signatures, assignments, `push` calls and `if` chains, laid out by the printing grammar's `? fits ?` alternatives where rustfmt decides by width (parameters one per line, a value on the next line, one `&&` operand per line), the grammar's first use of the marks that measure. The generated Rust of every model, fixture and session is unchanged, byte for byte.
- The `sql-postgres` cartridge prints its schema from a printing grammar (step 54d): `model/transformations/sql.tuml` makes the schema from the platform model as an instance of SQL's metamodel (`model/self/sql.tuml`, new), and `model/grammar/sql.print.ebnf` prints it, the same bytes as the Rust printer it replaces on every model that lowers (`tests/back_to_back.rs` keeps that printer as an oracle). Printing grammars may now write their layout as ISO EBNF special sequences (`? newline ?`, `? indent ?`, `? dedent ?`, `? glue ?`), a new kind of term of `model/self/grammars.tuml` (session `self-grammars-layout`); CI checks the SQL grammar and its mapping.
- The `verilog` cartridge prints its expressions from a printing grammar (step 54d, slice 3a): each is built as an instance of SystemVerilog's metamodel (`model/self/system-verilog.tuml`, new) and printed by `model/grammar/system-verilog.print.ebnf`; the generated SystemVerilog of every model, fixture and session is unchanged, byte for byte. CI checks the grammar and its mapping.
- The `verilog` cartridge prints its package and modules whole from the printing grammar `model/grammar/system-verilog.print.ebnf` (step 54d, slice 3b): ports, declarations, `always` blocks, `case`, immediate and concurrent assertions and compiler directives are instances of SystemVerilog's metamodel, and printing grammars gain the layout mark `? flush ?` (a line at the left margin) and the word class `SV_COMMENT`. The generated SystemVerilog of every model, fixture and session is unchanged, byte for byte.
- In a transformation, a single value where a list is made is a list of one, as in a derived attribute written with `are` (it was an error).
- The `wasm-component` cartridge prints its WIT interface from a printing grammar (step 54d): the interface is built as an instance of WIT's metamodel (`model/self/wit.tuml`, new) and printed by `model/grammar/wit.print.ebnf`, the same bytes as the Rust printer it replaces, which the crate's tests keep as an oracle. A printing grammar may set the step of its indentation (`? indentation 4 ?`, session `self-grammars-indentation`), and `WIT_DOC` writes `///` documentation; CI checks the WIT grammar and its mapping.
- The SystemVerilog proofs use a pinned z3 release build (5.4.1, checked by SHA-256, installed by the new `scripts/install-z3.sh` in CI and by `scripts/install-tools.sh`), never Ubuntu's z3 4.8, which was slow and ran out of memory on the base case.
- `model/transformations/c-embedded.tuml` writes the embedded C functions of the events, with the operations they call (with the helper functions of their loops, sums over lists and values computed in rounds, given the arguments of the event they read), with their ACSL contracts and postconditions; the C metamodel gains a `Disjunction` and a `Continuation` (sessions `self-c-disjunction`); the output is unchanged (step 54d, slice 5b).
- The C printer decides whether an event's branch condition stays on the line of its `if` or continues on the next (`Joined` in the C metamodel, `? fits ?` in `model/grammar/c.print.ebnf`), instead of the embedded C cartridge measuring the printed text; the output is unchanged (step 54d).
- The embedded C's `rules_hold` functions and their ACSL predicates are made by `model/transformations/c-embedded.tuml` with the helper functions their loops call (sums, extremes, quantifiers, sums over lists, values computed in rounds), for every class without a loop inside another in its rules; a predicate's conjuncts are now C expressions of the C metamodel, indented by four spaces (step 54d, slice 5b).
- Procedures carry the bodies of the operations defined by cases (`computations`), lowered and rewritten for the target and checked by the Lean procedure gate; the embedded C transformation writes the library functions from them (step 54d).
- Procedures carry the queries on lists of a model (`selections`), their conditions lowered and rewritten for the target and checked by the Lean procedure gate; the embedded C transformation writes the query functions from them, with the helper functions of the loops in their conditions, the same bytes as before (step 54d).
- The transformation printer writes a `there is … such that` condition of several parts in parentheses, so that a later part cannot be read as part of it.
- Faster generation and tests in debug builds: the model crate and the transformation interpreter are optimised in the `dev` profile, the interpreter looks classes up by name instead of searching, and the lexer finds accepted phrases by their first word. Generating the pump's embedded C takes 0.3 s of CPU instead of 1.6 s, the lens-law tests 959 s instead of 3563 s, and the local suite about half its CPU time.
- The grammars in plain BNF (`qed grammar NAME --format bnf`) are left-factored: alternatives that begin with the same words are joined, so the choices the next word does not decide in qed's grammars went from 70 to 51 (none left in the target grammar). The language and the exported EBNF are unchanged.
- The model and patch grammars are written as modules, one file each (declarations, classes, types, instances, machines, associations, conditions, values, and the heads and operations of patches), and each names the rules of other modules it refers to; `qed grammar model|patch --check` lists the modules and fails on a reference that is not among a module's joins. The parser's expressions are split the same way (conditions, values). Every exported grammar is unchanged (step 57).
- CI pins Englib 0.9.4, whose checker knows `cfg-lr1`: the LR(1) certificates of the model, patch and Alf grammars are proved in every run, no longer only reported.
- Transformations run faster: the engine indexes classes by id and the attributes of each class with its superclasses' once per run, walks the input once for all its refusals, and hashes names with FNV; the printing grammar remembers which kinds a rule can start with and tries a layout on a copy of the current line only. The model printed from the grammar (step 56a) takes about a third fewer instructions.
- Firestore stores (`python-firestore`) after a first downstream model: queries over a composed list or a collection group read values copied from referenced documents as finders do (`the code of the hypothesis of the use`), kept in step in the same transaction; the errors are `InvalidError`, `NotFoundError`, `ConflictError`, `RefusedError` and `DeniedError` (ruff N818); the generated Python is in `ruff format` layout with the profile's context module imported as first-party code; the path functions check key patterns as writes do; composite indexes only for queries that need one; texts name collections as the profile does. `qed check --profile-file PATH` (and the MCP `check` tool's `profile_files`) adds the refusals of a profile kept anywhere, as `qed gen --profile-file`.
- The grammar of qed's languages is a model (step 56): eleven EBNF modules in `model/grammar/qed/`, each naming its joins with `? uses … ?` (a new `uses` attribute of printing grammars), replace the grammar rules written in Rust and the hand-kept `model/grammar/tuml.ebnf`; every export, check and certificate is unchanged. The lexical rules are in `model/grammar/qed/README.md`.
- qed prints models from models (step 56a): `qed fmt`, `qed apply`, the editor and every other caller of the printer now run the transformation `tuml.tuml` and the printing grammar `tuml.print.ebnf`, compiled to Rust, instead of the hand-written printer, which stays only as a second opinion in the tests. So do the parts printed alone (conditions, values, attribute types, association ends, transition labels, queries, instances, the items of requirements, and the inventory of elements that review diffs and the editor read), each made by its mapping and printed by a rule of the same grammar. The output is unchanged.
- Patches that qed writes (step 56a), in `qed lift`, the OCL import and the fixes of preferences, are printed by the printing grammar `model/grammar/patch.print.ebnf` from the patch metamodel `model/self/patches.tuml`, compiled by the self cartridge; a patch for a model that uses others is now headed `Patch for Shop, version 2.` as patches are written.
- Generated Rust services log a database error with its code, table and constraint; before, only `db error`.
- Transformations run faster: an attribute they add is computed once for each object. `qed gen embedded` takes half the instructions on the pump model.
- Step 56f: the gate's rules of ranges, lengths and list sizes are generated from `model/self/types.tuml` (session `self-gate-range-rules`): `R.RangeEmpty` and `R.ListMinimum` as rules, `R.RangeType`, `R.RangeBound` and `R.Length` as operations (`numeric`, `bounds`, `measures`). The hand-written propositions are deleted; the diagnostics are identical, back to back, on every gate fixture and model (new fixture `broken-range-rules`). Guide: `docs/guide/self-hosting.md`.
- Generated Rust services with dates or moments use `jiff` instead of `chrono`, which is no longer maintained. A date is still read as `2026-12-24` only. A moment must still give its offset; it may now leave out the seconds, or name its time zone after the offset (`2026-12-24T10:00:00+01:00[Europe/Rome]`).
- **Security:** the Kubernetes manifests give a service its secrets as files instead of environment variables, fix the user it runs as, and always ask the registry for the image. The names and keys of the Secrets to create are the same. The local database is PostgreSQL 17.12, from 17.2.
- **Breaking for clients of generated Rust services:** the list of a class (`GET /api/customers`) is given in pages of at most 100, as `{"items": […], "next": "…"}` instead of an array; go on with `?after=` and the `next` of the page before.
- Generated MCP servers are in `ruff format` layout and clean under its rules, as Firestore stores are, at the profile's `[mcp] line_length` (88 by default); their `pyproject.toml` names the library, wrapper and context modules as first party. `ContractBroken` is named `ContractBrokenError`; the first name still works.
- Patches are read by the parser compiled from their printing grammar (step 56b): `qed apply`, error recovery and completion use `generated/self/rust/patch_parser.rs`, which reads straight into the syntax the model's patching applies and takes 2% fewer instructions than the hand-written reader, now kept for the tests only as the oracle of the back-to-back test (which also compares recovery and completion). After an error in an operation, reading resumes at a line that begins with any word an operation begins with, `Change:` and `Use` included.
- Development builds keep line numbers in backtraces and no other debug information: the `qed` binary and the build folder are much smaller.
- The `verilog` cartridge's package (`<model>_pkg.sv`: the statuses, the model's enumerations, the states and events of each class) is made by the transformation `model/transformations/verilog.tuml` and printed by `model/grammar/system-verilog.print.ebnf` (step 54d); the Rust that built it is kept as its oracle, byte for byte on every model of the repository and of the documentation. The generated SystemVerilog is unchanged.
- The SystemVerilog modules are made whole by the transformation `model/transformations/verilog.tuml`; the output is the same.
- `qed gen hardware` and `qed check --profiles hardware` report every element a circuit cannot hold at once, not only the first.
- **Breaking for some models with instances:** the gate reads a comparison with an optional value that is absent as the guide says and generated code does: it does not hold, `is not equal to` included. `the kind is not equal to Choice` held for an object without a kind, only for the gate's check of the objects a model writes; write `the kind is absent or the kind is not equal to Choice`. Orders (`is at least`) with an absent value, which the gate could not evaluate there (`I.Unevaluated`), now do not hold either.
- The gate evaluates decimals exactly on instances, and also tests of kinds, text tests and `no two … have the same …`: a rule or a preference with one is now decided (`I.Rule`) where it was a warning before (`I.Unevaluated`).
- Models are read by the parser compiled from their printing grammar (step 56b): `tuml::parse`, `qed check`, `qed fmt`, error recovery, completion and the declarations of patches use `generated/self/rust/model_parser.rs`, which reads every declaration straight into the syntax tree; types, values and conditions stay with the model parser. After an error, reading now resumes at the next item of every list (values, states, cases, ends, slots and holders as well as attributes and transitions), and a `for` or `of` left out before an article is reported and read on. An association one of whose ends does not read, and a name declared with the wrong first letter (`- Rate: integer`), are reported once, without every use of the names they hide. Errors name every choice (`expected "has:" or "."`), and completion offers `for` after the name of an operation. The hand-written reader is kept for the tests only, as the oracle of a back-to-back test on every model of the repository and on some 80,000 broken ones.
- The `python-mcp` cartridge is written in qed (step 56c): `model/transformations/tool-server.tuml` makes the server of a library's operations, whatever its language (`model/self/tool-server.tuml`), with what is refused, `model/transformations/python-mcp.tuml` writes it in Python, and `model/grammar/python.print.ebnf` prints it, at the profile's line length. The packages are the same, byte for byte; every problem of a model or a profile is reported at once where the cartridge stopped at the first. Printing grammars break Python's docstrings and long texts at the margin and the width they are written at (`PYTHON_DOC`, `PYTHON_PARTS`), and print functions with typed parameters, tuples, lists and dictionaries as `ruff format` does. The crate's Rust goes from 1,959 lines to 383.
- Reading a model takes 44% fewer instructions (callgrind, qed's own models): what the parser tried at each word, for error messages and completion, is noted without making a text of it, and words of the language are told from names by their first letter and length.
- Transformations are read by the parser compiled from their printing grammar (step 56b): `model/grammar/transformation.print.ebnf` says what each error expects (`? expected … ?`), and an error no longer hides the others: `qed check`, `qed parse` and `qed fmt` read on at the next item of a mapping, or at the next derived attribute, refusal or mapping, and report every error. A mapping whose comma is followed by no label is told that `the` and a label are missing. Reading a transformation takes 35% fewer instructions than before. The hand-written reading is kept in the tests only, as the oracle: the same on every transformation of the repository, and no error worse on each of their parts broken in one word.
- Files printed from a grammar are written with less work: an object that several layouts of what holds it write is written once, and a layout tried on one line stops where the line does. `qed gen mcp` on the Calculator takes 228 million instructions where it took 576 million.
- Every file of the `python-firestore` cartridge is written in qed (step 56c): the cartridge describes the store of a model whatever its language (`model/self/document-store.tuml`), `model/transformations/python-firestore.tuml` writes the package, `model/transformations/firestore.tuml` the security rules and the indexes, and `model/grammar/python.print.ebnf` and `firestore.print.ebnf` print them. The stores are the same, byte for byte, and so are the refusals. The contract of a value is shared with the servers of tools (`model/self/contracts.tuml`), and the printing grammar of Python gains sets, open dictionaries, raw texts, expressions kept on one line and items that give way to others when they do not fit.

### Removed
- The hand-written printer of models (`crates/model/src/tuml/print*`, some 2,000 lines): every model and every part of one is printed from the transformation `tuml.tuml` and the printing grammar `tuml.print.ebnf`, compiled to Rust (step 56a). The output is unchanged.
- The hand-written printer of transformations (step 56a): `qed fmt` and every other printing of a transformation now runs the printing grammar `model/grammar/transformation.print.ebnf`, compiled to Rust by the self cartridge, which prints every transformation of the repository and of the documentation as written.
- The hand-written C printer of the `c-embedded` cartridge (`events.rs`, `expressions.rs`, `folds.rs`, `header.rs`, `library.rs`, `syntax.rs`, some 3,000 lines of Rust): the header and the source are made by the transformation `model/transformations/c-embedded.tuml` alone and printed by `model/grammar/c.print.ebnf` (step 54d). Before it went, it was compared byte for byte with the transformation on every model of the repository, of the documentation and of the workspace's tests (128 outputs, no difference); what it wrote is recorded in `crates/cartridges/c-embedded/tests/back_to_back.txt`, which a test compares the transformation with. The generated C is unchanged.

### Fixed
- The exported patch grammar (`qed grammar patch`) accepts preferences in `Add:` and `Replace:`, as the patch parser does; the grammar and the guide state that the condition after `for each …,` or `such that` runs to the end of the condition around it, and that `set … to the result of …` is always a call (found by a grammar ambiguity check).
- Publishing the crates resumes where it stopped and waits out crates.io's limit on new crates (`scripts/publish-crates.py`); a tag `vX.Y.Z-crates.N` finishes a release's publishing without rebuilding its archives.
- `qed check` and every command that gives hints no longer parse the 6.5 MB word table on each run: senses, hypernyms and antonyms are found by binary search in its sorted text, so a check without the gate's work takes about 10 ms instead of 170 ms.
- Reading OCL back keeps a rule's own wording when its invariant is exactly what the export wrote: a conversion (`the width in millimetres`) or a number with its unit, which OCL writes as a product by a factor, no longer comes back as `times 10`.
- A sum or difference of numbers with units beside a measure with decimals (`at least 6 square metres plus the pupils times 1.8 square metres`) has each number placed at the resolution, instead of one only, which the unit gate refused (reported by ink).
- `there is a Repeat within …` in a transformation found no object when another source metamodel also has a class `Repeat`; the class is now read in each object's own metamodel.
- The description of the transformation metamodel (`model/self/transformation.tuml`), which the patch adding mapping conditions had replaced with its own note, is restored (session `self-transformation-description`).
- `qed fmt` writes a backslash or a quote in a transformation's text escaped (`"\\valid"`); it wrote them bare, and the formatted file no longer read.
- `qed fmt` keeps the parentheses around a list chosen by a condition when more values follow it in a transformation (`(a Member from each value … such that the rank of the value is equal to 3) followed by …`); without them the condition read the next value as its own.
- Embedded C: two quantifiers of the same kind one inside the other (`there is ... such that there is ...`) gave their functions the same name, so the outer one was lost and the C did not compile; the inner function is now numbered first.
- Embedded C: a sum or rounds with a loop, sum or rounds inside is generated instead of refused ("unknown parameter"), a quantifier inside a sum is written as a loop, and a sum whose value does not read its element no longer declares it.
- Embedded C: an operation parameter named `result` or `gives` clashed with the generated code's own names (a library function redeclared it, a refusing operation's header declared `result` twice, a list copied at a call took the result's name); such parameters, in headers too, are now named with `_arg` like the others.
- Embedded C: a postcondition that restates an earlier branch's sum calls that branch's helper function instead of a copy named after the later transition, and the transformation now writes such events too (every event of the models and variants compared).
- Embedded C: a quantifier whose condition does not read its element no longer declares it (an unused variable: a compiler warning and dead code under MISRA C:2012 rule 2.2).
- `qed conform` reads all the output of a long test suite (up to twice what the model prints) instead of cutting it at 16 MiB, which reported a model with many queries as not conforming; a program that prints without end is stopped with an error that says so.
- Embedded C: the contract of a library operation's function named a parameter `sum`, `found` or another name the generated code uses as its signature does not (`sum_arg`), which Frama-C refused.
- A number written with its unit as a case of a value chosen by a condition (`(20 square metres if …, otherwise 28 square metres)`) is placed at the decimals of the measure it is compared with, or chosen beside, as when written alone, instead of being refused as a mismatched unit (asked by ink).
- A patch with a syntax error to a model that uses others no longer also reports every class of the used models as unknown.
- The embedded C transformation: three conditions written as `there is … or there is …` read the later cases inside the first one's condition (the printer had dropped their parentheses); they are written with explicit parentheses again. No output changed.
- `qed fmt` on a transformation keeps the parentheses around a `there is … such that …` inside `and` or `or` when its condition would otherwise take the parts after it or mix the two words; it wrote text that no longer parsed (step 54d).
- The exported model grammar was ambiguous: `set the x to the result of f` derived both as a call and as a value. A call is now written with `or refuse` only (a call that does not refuse is a value) and both share one rule for `the result of`: the same language, with one derivation. `qed grammar NAME --certificates` also writes `cfg-lr1` for a grammar whose LALR(1) automaton has no conflict, and lists the conflicts otherwise.
- The exported model grammar had two derivations of an association's reading (`- the house stands on the plot`), one for each split between the name and the verb; it now reads one run of words, which the model's declared verbs split. Lists followed by a line that begins with the same word (the states then the transitions of a state machine, the ends then the readings of an association) no longer need a second word to be read: the plain BNF carries what follows into the list. LALR(1) conflicts of the model grammar: 19 to 7.
- no_std Rust: a sum or rounds with a loop or a sum inside is generated instead of refused ("a parameter outside an event"), its function given the object for the lists it reads; the names a sum's function declares no longer hide an argument of the event (an argument `value` was read as the list's element); an element a condition or sum does not read is not bound, and a comparison with `true` or `false` is written as the value or its negation.
- The transformation grammar is unambiguous: words that go on with a value (`such that`, `sorted by`, `before`, `minus`, `followed by`, `and`, `, and`) belong to the innermost value, as the parser already read them, and the plain BNF now says so (`Suffix` groups in `model/grammar/lookahead.tuml`). `qed grammar transformation --check` builds its LALR(1) automaton, which has no conflict and writes a `cfg-lr1` certificate for Englib (CI proves it once a released checker knows the kind); a value that ends with a `from` list is printed in parentheses before a comma (step 54f).
- `qed change` reads the models a patch's `Use` adds, as `qed apply` does; a patch that used a new package passed `qed apply` but was refused by the change loop.
- The self cartridge gives a recursive list of a union its `Inhabited` instance (`nil`) before deriving the union's, so a union whose only kind holds lists of itself (`PatternPhrase`) builds in Lean; CI downloads the Lean installer with retries, so a failed download stops the step.
- The Lean semantics of events (`Qed.Refinement`) read both sides of `and` and `or`, so a rule guarded by `the number of the readings is equal to 0 or the last of the readings …` failed on an empty list where the simulator and the generated C (`||`) hold it; `and` and `or` now read their right side only when needed, and values computed in rounds and sums over lists have a meaning there (they had none). Found by running the simulator back to back with Lean (step 56e); the refinement proof is unchanged in shape.
- The default plural of a name ending in "sis" or "xis" now ends in "ses" or "xes" (`hypothesis` to `hypotheses`, `axis` to `axes`), in collections, tables and readings generated from class names (self session `self-naming-plural-sis`).
- **Security:** services with `tls = true` refuse a database connection without TLS; before, one that was offered in clear was accepted.
- The fixed range check of generated Firestore stores fits one line at 88 columns, so the package is in ruff's layout at every `line_length` (it was wrapped at 88 when the profile asked for 100).
- The generated Firestore store passes ruff's default rules with `E`, `W`, `I`, `N`, `UP`, `B`, `SIM`, `C4`, `PIE` and `RET` (a nested `if` in `check_key` flagged by `SIM102` is one condition), and its `pyproject.toml` names the profile's context module as first-party code for import sorting.
- python-firestore: a text with a format and no stated length gets the lengths the format fixes; a reference's path pattern holds each key's pattern, so a malformed reference is refused before the transaction; sets of roles and one-line docstrings are in ruff's layout; `@firestore.transactional` passes `mypy --strict`.
- `qed fmt` keeps the parentheses around a quantifier over an association end (and over consecutive items or the words of a text) between connectors, so the gate reads its print as written; a reading whose subject is a list end prints with its subject and verb in the singular (`the door opens onto the halls`, never `the doors opens onto the halls`). Reported by ink.
- **Security:** the Lean gate refuses a model with a part it does not know, and `qed` refuses a gate too old to do so. A `qed-check` older than `qed` passed over new parts of a model without a word: a right, a range or an owner pair it could not know was reported as checked.
- The gate knows the length of a text read from another object (`set the destination to the code of the country of the customer`): R.TextLength no longer refuses one that fits.
- The generated MCP server passes `mypy --strict` with the `mcp` package installed: its table of functions has a type.
- Answers of merged Firestore queries whose documents lie in several collections are ordered by path as Firestore compares paths, part by part.
- **Security:** services with OpenID Connect refuse a token that names no issuer or no audience, or is not valid yet; before, the claims were checked only when present. The issuer must be reached over `https`, answer within ten seconds, and give its own name as `OIDC_ISSUER` does.
- **Security:** a description could end the docstring it is written in and run as code in the Python packages generated for Firestore and MCP, when the model came from someone else or from an LLM. Descriptions are escaped now; packages generated from trusted models are not affected, and regenerating is enough otherwise.
- **Security:** a request to a generated Rust service has limits: a body of at most 1 MiB, an answer within 30 seconds, and 25 for each statement of the database, waiting for locks included; before, a request could wait without end.
- **Security:** a text in the condition of a query could end the Rust raw string around its SQL (`"#`) and be compiled as Rust in generated services, when the model came from someone else or from an LLM. Raw strings take as many `#` as their text needs. A test now runs every generator on hostile descriptions and quoted texts.
- **Security:** arithmetic on an integer without a range no longer wraps around in a release build of a generated service: the request fails and nothing is stored.
- `qed conform` also calls the generated C's `…_rules_hold` on objects one value away from those the events reach: events never break a rule, so a rule missing from that function was found by no test (found by a deliberate fault, roadmap step 62b).
- A long or deep sentence no longer ends `qed`, stops its printer or keeps it busy for ever: a rule of more than about 500 conditions overflowed the stack of the command (and of `qed mcp` and `qed lsp`, which stopped), one of 100 could not be printed (`a condition must be a comparison`), and values nested about 200 deep never finished printing. Sentences are read and printed up to 1,000 operators and parentheses, and a deeper one is refused with its place (`tuml::NESTING`).
- A model whose derived values and calls, written out, would take more memory than a machine has (each derived value twice the one before it) is refused with a message, instead of ending `qed` when memory ran out.
- Rust services: an event called `read`, `create`, `list`, `update` or `delete` gave a service that did not compile, since its handler had the name of the one every object has. The handler of an event is now `sensor_on_read`; addresses and operations keep their names.
- The gate reads decimals as decimals in every rule. A value outside a decimal range was accepted when passed to an operation, given by one or added to a list; a false postcondition on decimals was accepted as proved; two transitions both possible for a decimal were not reported (`greater than 0` beside `less than 1`); a fix of a preference was compared with the digits of a decimal range. The proofs said nothing of it: decimals had no value in their semantics.
- The gate refuses a transition that sets an attribute twice (the generated code kept the last value, a postcondition was proved with the first), that clears a list which always holds a value without filling it (`R.ListEmptied`), or that adds to a list a text longer than its elements may be.
- `S.Identifier` checks the names of models, operations, queries, derived values, actors, instances and every parameter, and `S.UniqueId` the ids of operations, queries and derived values: the gate, asked directly, accepted a name such as `width; int x`.
- `R.Overflow` looks inside roundings, powers of two, texts, arguments of calls and conditions on the elements of another object's list.
- `qed gen` writes nothing when one of the profile's generators refuses the model; the files of the generators before it were written.
- With `--format json`, `qed check` prints one object of the contract also where it printed none, several or a sentence: for a transformation, for a directory with models that do not read, for a used model that does not read, and for a target model or a transformation with a syntax error. `qed parse` and `qed apply` do the same for texts that cannot be used, and `qed apply` for a patch that moves declarations. `qed check DIR --format markdown` no longer says that the model passes when one does not read.
- Printing grammars: a layout chosen inside another (`? fits ?`) counts what follows the outer one on its line, so a line no longer passes the width.
- A Python MCP server generated without a wrapper passes `mypy --strict`: each tool returns its result with its type.
- A patch no longer undoes silently what someone else has changed since it was written: `qed apply --record` writes into it what it was written against (`Written against:`), `--base FILE` gives the model as its author had read it, `qed mcp` remembers what the agent read, and `qed change` looks at the model again before writing it. What has changed is a conflict, with the element as it was read, as it is now and as the patch writes it (rules `M.*`, `conflicts` in the JSON contract and the library); a `Replace:` of several parts that says nothing gets the warning `M.Unrecorded`.
- `qed export --ocl` writes an operation without constraints as a comment: it wrote a `context` with nothing in it, which is no OCL and `qed import --ocl` refused.
- A text format declared by a used model can be named by the models that use it: the gate refused it as undeclared. Changes to text formats show in `qed diff`, and a patch may remove one under the patch grammar.
- The generated Python types refuse a JSON number of more than 4300 digits, written out or as a power of ten: `1e999999999` was accepted for a decimal and written back as a billion digits.
- `python-firestore` refuses a model without classes, with the reason; it wrote a package Python cannot import.
- The guide of transformations says what `the first of` and `the last of` an empty list do: they are errors, not nothing.
- On Windows, `qed check DIR` and moves to another model name files with `/`, as on the other platforms and as the library does (`./shop.tuml`, not `.\shop.tuml`).
- `qed diff` and the review page said nothing of a change of a right, an actor, a preference or the reading of an association; they do now, and a change of a right is a safety hazard. A test holds every property of the metamodel that differs to be told.
  - `qed diff` finds renames as `qed merge` does: a class or an enumeration that is renamed is one change, no longer one removed and another added, and what mentions a renamed element in another class is folded under it.
  - `qed diff --patch` with a patch that says what it was written against keeps what others have changed since, as `qed apply` does; before, the review showed their changes undone. A model or a patch that does not read is an object of the JSON contract with `--format json`.

## [0.1.0] - 2026-12-19

### Added

- Step 29a: `qed apply` and `qed change` keep what was written. Declarations
  a patch does not change keep their text; added and replaced declarations
  keep the patch's text; the result is read back and must mean the patched
  model (otherwise the canonical print is written).
- Step 29e (first part): compact comparisons `is between A and B`, `is one
  of A, B`, and their negations, read as the comparisons they stand for and
  kept as written; `qed fmt` keeps a declaration written with them,
  normalising its spacing. Exported grammars and the EBNF have them.
- Step 32a: models that use models. `uses Catalog` brings the types of the
  model `Catalog` (found by name in the same directory) and of what it uses
  into scope, for `qed parse`, `fmt --canonical`, `check` (the gate reads the
  model composed with them) and `gen`. Models in a cycle of uses are read
  together, in passes. Rules of a used class stay in its model. The self
  cartridge imports, re-exports (Rust) and exports (Lean) the packages a
  metamodel holds by value. Roadmap: step 32, modularity.
- Tools never rely on the canonical wording or order of a model: `qed
  apply`, `qed change`, moves, review pages (reworded declarations) and
  `qed fmt` cut a model text at the lines its declarations were parsed on
  and pair them by what they declare. A patch no longer reorders a model
  whose declarations are not in canonical order, nor changes its blank
  lines; a move pastes declarations as written.
- `Move A, B and C to M.` patches (step 32b): classes, enumerations and
  associations move to another model of the directory, created when new;
  the model then uses it, what stays is named by forward declaration, and
  `qed apply` writes both models only if they declare the same elements as
  before and pass the gate. The metamodel was split with it into
  `types.tuml` (types, ranges, parameters) and `machines.tuml` (state
  machines), generated as `types.rs`/`Types.lean` and
  `machines.rs`/`Machines.lean`; `qed.tuml` goes from 409 to 254 lines.
  Generated Lean modules export the rules of the packages they import.
- Step 32b, first package: the expressions of the IR move from
  `model/self/qed.tuml` to `model/self/expressions.tuml` (generated
  `expressions.rs` and `Expressions.lean`, re-exported by `ir.rs` and
  `IR.lean`; review page `model/review/expressions.md`). The move was made
  as text, checked to give the same IR: patches change one model at a time.
  `qed apply`, `qed change`, `qed diff` and `qed fmt` read a model with the
  models it uses, and the gate checks it composed with them.
- Forward declarations: `An Attribute is defined in Qed.` names a type of
  another model, by reference only, so two models need not use each other
  in a cycle (`CodeElement.model` in the IR; the gate accepts references to
  such types; the loader checks the type exists when both are read).
- Step 31a: `no two LIST [such that …] have the same KEY [and the same …]`
  (a new IR kind, `Distinct`, typed by the Lean gate, rendered as
  `List.Pairwise` in generated Lean and `isUnique`-style `forAll` in OCL).
  `SM.Deterministic` is now generated from the rule "transitions are
  deterministic" of `model/self/qed.tuml`, with the same diagnostics. `have`
  is reserved. Roadmap: step 31 (more natural language under one reading,
  with lists and ranges of values, 31c, and the proposals of a survey of
  ACE, Inform 7, PENG, Gherkin and AppleScript, 31d,
  `docs/research/controlled-languages.md`).
- Step 29e (third part): `is positive`, `is empty` (a list without
  elements, a text without characters) and their negations.
- Step 29e (second part): quantifiers may leave out their list (`for each
  place, …`, `there is a road such that …`: the one list of the element's
  class, otherwise an error listing them), `there is no … such that …`, and
  `its NAME` (the element of the innermost quantifier, else the object).
  `its` is no longer rewritten by fixes. Fixed: `the length of the road`
  read as a number of characters when the road has an attribute `length`,
  so its canonical print did not read back.
- Step 29d: canonical form as an option. `qed fmt` keeps accepted phrases
  and normalises the layout; `qed fmt --canonical` writes canonical
  phrases, and `qed fmt --check --canonical` (used by qed's own CI) requires
  them.
- Step 29c: accepted phrases. Twenty phrases of the tolerated table (`is
  greater than or equal to`, `does not exceed`, `is different from`,
  `equals`, …) read as their canonical phrase wherever they stand and are
  kept as written (`Tolerance.accepted` in the language model; `equals` and
  `exceeds` are reserved). `qed check` and the language server give a hint,
  with a quick fix, where the canonical phrase is shorter. The language gate
  checks that an accepted phrase reaches the language in one step
  (`L.Accepted`). Fixes now stop once a line reads.
- Step 29b: meaning-based reviews. `qed diff`, `qed apply --review` and
  `qed change --review` list declarations worded differently but meaning the
  same as **Meaning unchanged**; `--json` has them as `reworded`.
- Text tests: `the code starts with a capital letter`, `… starts with a
  lowercase letter`, `… has only letters and digits` (IR `TextTest`;
  `starts` and `has` are now reserved words): ASCII letters and digits,
  defined once in `QedRules` and evaluated by the gate. Fixed-size targets
  refuse them (`Construct::Text`); services and OCL do not have them yet.
  `S.Identifier` comes from eleven rules of `qed.tuml`, one per kind of
  named element: fourteen gate checks from rules.
- Reachability: `the id of the state is reachable from the initial through
  the transitions from the source to the target` (IR `Reachable`; `through`
  is now a reserved word). The Lean library `QedRules` (hand-written, core
  only) defines `Reaches` and decides it by a search proved sound and
  complete. `SM.Reachable` comes from the rule "every state is reachable" of
  `qed.tuml`, and the gate's hand-written closure is replaced by that search
  (also for `SM.Stuck` and `SM.Progress`): thirteen gate checks from rules.
  OCL export and the generators refuse reachability with the reason.
- Quantifiers over a list of another object: `for each end of the ends of
  the association, …`, `there is a state of the states of the machine such
  that …` (IR `ElementsOf`; OCL `a.ends->forAll(e | …)`). Typed by the Lean
  gate, unknown to its evaluation; services refuse them for now. The self
  cartridge makes a rule's leading quantifiers arguments of its proposition,
  so `S.AssociationEnd` (the rule "association ends name classes", on the
  model's root) still reports each end: twelve gate checks from rules.
- Optional values in conditions: `the nickname is absent`, `the age is
  present`; a comparison that reads an optional value holds only when it is
  present (IR `Presence`; OCL `->isEmpty()` / `->notEmpty()`). The gate
  evaluates them (a new object's optional value without an initial value is
  absent). With them, `S.Multiplicity`, `S.Superclass` and `P.Column` come
  from rules of qed's metamodels: eleven checks in all.
- More gate checks come from rules of qed's metamodels (28c): `SM.Initial`
  and `S.AssociationEnds` (`qed.tuml`), `P.Auth`, `P.Tls`, `P.PrimaryKey`
  and `P.Replicas` (`psm.tuml`, the platform gate); eight in all. Generated
  propositions read enumeration values. `R.InitialRule` leaves a list
  declared `one or more` undecided instead of empty in a new object (a
  `there is` rule over it no longer fails); qed's metamodels declare
  `states`, `ends` and `columns` so.
- Rules of qed's metamodel generate the gate's propositions (28b): the self
  cartridge turns each rule of `model/self/*.tuml` into a decidable Lean
  proposition over the generated structures (per element for `for each`
  rules). `SM.Endpoints` and `SM.FinalNoExit` now check the rules "transition
  ends are states" and "no exit from a final state" of `qed.tuml`; the gate
  fixtures and the gate benchmark give identical results. A reference
  (`reference to State`) reads as the identifier of the object it names, and
  is not followed.
- Navigation down through containment (28a): `the source of the transition`,
  `the milliseconds of the delay of the transition`, on elements named in
  quantifiers over lists of objects and on attributes of a class type
  (`Member` in the IR). Typed by the Lean gate (the attribute of the object's
  class or a superclass); its value is unknown to the range analysis. OCL
  writes and reads it as `t.source`. Services refuse it until step 28d. The
  roadmap gains step 28 (navigation, moved ahead by the maintainer's
  decision): rules of qed's own metamodels generating the gate's structural
  checks.

- `the largest of the readings`, `the smallest of the readings` (27e) on lists
  of integers with a range; an empty list has the lowest (highest) value of the
  range, stored in the IR (`Extreme.empty`) so that every semantics agrees.
  Proved by the Lean gate's range analysis (`extremeVals_bounds`) and kept by
  the procedure refinement (`Pick`); embedded C as a loop with ACSL contracts,
  no_std Rust as list methods, SystemVerilog as a tournament of comparisons
  (n², not 2ⁿ), services with `iter().max()`; OCL `->max()`/`->min()`. The
  sampler gains a `peak`, the largest reading of the window last checked.

- Time in state machines (27c): `- after 30 seconds, Raised becomes Quiet if …`.
  Durations in milliseconds, seconds, minutes or hours (at most 100 hours),
  printed in the largest exact unit; the transition keeps its identifier
  (`Alarm.Lifecycle[Raised->Quiet after 30 seconds]`). Lowered before the gate
  and the generators (`qed_model::time`, `qed_model::lowering`) into a
  `time in state` counter and a `time passes with elapsed` event, the shortest
  applicable delay first; embedded C, no_std Rust, SystemVerilog and
  WebAssembly get it as one more event, services refuse it. The Lean gate
  refuses an unlowered timed transition (`SM.Timed`) and proves a new
  exclusivity pattern, `… and not (A or B)` against a condition containing
  `A`'s parts (the first applicable transition), so the lowered rivals need no
  warning. Generated Rust writes literals of six digits or more grouped
  (`240_000`), as clippy asks.

- Tolerant reading (roadmap 27d): common phrasings of the language's own
  (`equals`, `is greater than or equal to`, `must be`, `does not exceed`,
  `its level`, a missing `is` before a comparison) are rewritten to the
  canonical sentence by automatic fixes (`qed fix`, `qed apply --fix`, the
  MCP `apply` tool, `qed change`), each rewrite reported. The grammar stays
  strict: a rewrite is kept only when the line then reads and its names
  resolve; text in quotes is never rewritten. The table is part of the
  language model (`Language.tolerances`), checked by two new rules of the
  Lean language gate (`L.Tolerated`, `L.Canonical`), and listed in the guide.
- Fixed: a syntax repair could be applied automatically while giving the
  line another meaning (`the level at most 90` became `the level at most
  contains 90`, `level at most` naming nothing). A single repair is now
  automatic only when the names on its line also resolve.
- Derived values (roadmap 27b): `The room of a Tank is the capacity minus the
  level.`, read like an attribute (`the room`) and never set. The IR keeps
  each use (`DerivedRef`), so models print back as written; the gate, the
  generators, the interpreter and the MDA lowering read the expanded model
  (`qed_model::derived::expand`, mirrored in Lean by `Qed.Derived.expand`), so
  every gate rule and proof applies through the uses. New gate rules
  `E.DerivedOrder` (a derived value uses only the ones written before it) and
  `E.DerivedType`. Patches add, replace and remove them (`- the room`); OCL
  export and import use `derive:`. Errors name the cause: a value used before
  it is written, or an attempt to set one.
- Fixed: generated no_std Rust of a model with a state of a few bytes failed
  `clippy::pedantic` (`trivially_copy_pass_by_ref` on `commit`).
- Conditional values: `(5 if the amount is less than 5, 2 if the amount is
  less than 15, otherwise 0)`, written in parentheses, the first case whose
  condition holds giving the value. The gate types them and narrows each
  case by its condition, so a saturating effect (`(the level minus the amount
  if the level is at least 20, otherwise 0)`) is shown to stay in range
  (proved with the rest of the gate). Generated as `?:` in C and
  SystemVerilog, `core::hint::select_unpredictable` in Rust (new idiom
  `choices as selections` of the Rust target model; generated Rust then needs
  Rust 1.88), `CASE WHEN` in SQL; OCL `if … then …
  else … endif` is exported and imported as one. Roadmap step 27.
- Self-hosting: the catalogue of rules, `model/self/diagnostics.tuml` (91
  rules, one enumeration per gate). The Lean gates name rules through it, so
  a misspelled rule no longer compiles; `qed rules` prints it and rewrites the
  tables of `docs/reference/diagnostics.md` (`--docs FILE [--check]`, in CI);
  Rust code matches catalogue values (`ModelRule::from_code`). The `self`
  cartridge generates, for every enumeration, its values, names and
  descriptions in Rust and Lean. The requirement rules are now `RQ.Name`,
  `RQ.Unique`, `RQ.Element`, `RQ.Order` and `RQ.Unmet` (the target gate
  already had `T.Unique`).
- Requirements as model elements (roadmap step 26, [Requirements and
  traceability](docs/guide/requirements.md)): `Requirement "SRS-1 …" for a
  Pump, refining "SYS-1 …":` with its words as description and the elements
  that meet it; patches add, replace (`Replace:`) and remove (`Remove
  requirement "…".`) them, and a patch that removes an element a requirement
  names is refused. Lean gate rules `RQ.Element`, `RQ.Order`, `RQ.Unique`,
  `RQ.Name` (proved sound) and the warning `RQ.Unmet`. The documentation page
  has a section per requirement and a traceability table; the review page
  lists the requirements to check again; `qed trace` names the requirements
  a line of generated code meets; `qed conform` reports, per requirement,
  the transitions its tests fired. The infusion pump gains two system and
  four software requirements (IEC 62304 style); generated code is unchanged.
- Fixed: transitions imported from OCL had identifiers built from full state
  identifiers.
- `qed fix` corrects a misspelled event parameter where it is declared when
  the other spelling is the one used; requirement items recover one by one
  and get spelling corrections. Fault benchmark re-recorded on the pump with
  requirements: `qed fix` restores 100% at every number of faults.
- The gate checks calls of library operations in values before expanding them itself: `L.Call` (an earlier operation with a body that never refuses, one value per parameter, only where the gate follows calls) and `L.CallPre` (every argument within its parameter's range and length, conditions of conditional values counted; `Qed.Calls.pre_sound`). `qed ir expand` and `qed-check --expand` print both sides' expansions, compared by the IR agreement script.
- Values call library operations: `the result of OPERATION with (…)` in a rule, a guard, a derived value or another operation's body, for an operation written before that never refuses; the model lowering expands each call into the operation's cases, so the gate proves the caller's ranges on them (step 35d). The Lean IR keeps decidable equality on expressions through a mutual list (`ExprList`) emitted by the self cartridge.
- Steps 34e and 34g: the lowering to a platform is written in qed
  (`model/transformations/lowering.tuml`) and agrees with the Rust lowering on
  every model of the repository and both service profiles, refusals included,
  and on seeded faults. Transformations refuse inputs (`Refuse a CLASS [of M]
  [at ELEMENT] if CONDITION: REASON.`, checked on the inputs and on the
  output, every refusal reported), and gain `the last of`, `the number of`,
  `for each X of L, VALUE`, `X is a CLASS`, the inputs named by their class
  everywhere, and numbers written as texts where texts are stored.
- Operations of a class, `Operation spare for a Pool gives …:`, whose bodies read the attributes of the class's objects; only that class's rules, transitions, derived values and operations call them (checked by the parser and by the gate, `L.Call`), and every target that takes library calls takes them.
- Patches create models: a patch for a model file that does not exist starts
  from the empty model its header names (the file must be named after the
  model), and `>` lines after a patch's header set or replace the model's
  description. The patch grammar and EBNF have the description.
- Step 34a: target profiles as a model. `model/self/profile.tuml` (created by
  a patch) generates `qed_model::profile` and the Lean `QedSelf.Profile`;
  `qed profile NAME` prints `profiles/NAME.toml` as canonical JSON with its
  defaults filled in, the second input the lowering transformation will
  read; its schema is published (`docs/reference/profile.v1.schema.json`).
  CI now builds every generated Lean module, imported or not.
- Operations that call themselves (`Operation remainder with n (…) gives …, decreasing the n:`, step 35b): the gate proves that the named parameter decreases at every self-call (`L.Measure`, by linear arithmetic, `measure_sound`), types every argument (`L.CallType`), and proves the contract by induction (calls known by their contract: `Env.call`, `Fits.result`). Such operations are not expanded: services generate a Rust function for each, the simulator runs them, and fixed-size targets refuse them (`Refused: a recursive operation`, required by the target gate). In a transition, a call as the whole new value is written in parentheses, `set the X to (the result of …)`. A false `is equal to` now narrows an interval at its ends (`the n is equal to 0` false leaves 1 to 100).
- Roadmap steps 36 (use cases, actors as roles with inherited rights,
  authorization per operation checked by the platform gate) and 37 (declared
  synonyms, and natural-language hints that propose rewrites in the language,
  never a second parser).
- Roadmap step 38: instances of a model in JSON, YAML, XML, CSV and TOML, schemas generated from classes, serialisation stereotypes, and DevOps descriptors (pipelines, Helm, Terraform, `pyproject.toml`, `pom.xml`) as qed metamodels.
- Embedded C and no_std Rust compute values computed in rounds: C with a static function holding one bounded loop, its ACSL contract requiring the start's interval and its loop invariant the interval the variable stays in (`qed_cartridge_api::intervals`, the gate's round-by-round run on the printer's facts); no_std Rust with a function of its own, rustfmt- and clippy-pedantic-clean. The embedded checks and Frama-C run on `model/fixtures/rounds.tuml`, with behaviour tests.
- Step 32c: the IR's JSON Schema in one file per package of the metamodel
  (`docs/reference/ir/{qed,expressions,types,machines}.v1.schema.json`),
  joined by `$ref` across files under a root `ir.v1.schema.json` of seven
  lines; `qed schema --dir DIR [--check]` writes or checks every published
  schema. The self cartridge lists the types each package declares
  (`DECLARED`). `qed schema` still prints the IR in one file. The platform
  model, target models and bounded views are one package each.
- Sums over a list, `(the sum, for each item of the items, of VALUE)`, in rules, guards and effects: the gate bounds them by the number of elements times the value's interval (proved sound in Lean), and services, embedded C (contract proved by Frama-C WP) and no_std Rust generate them.
- Step 34f: transformations sort (`each … of … sorted by …`), choose among
  mappings of one class by label (`Make a Secret, the token, from a
  Settings:`, `a Secret, the token, from the settings`), name sources of one
  class (`a Kind (the child) and a Kind (the parent)`), group values in
  parentheses, read the fields of objects already made, and pass every input
  to an entry mapping that has a source for each.
- Steps 34b to 34d: the transformation language joins texts and lists
  (`"/api/" followed by …`), applies the platform's naming conventions
  (`the snake case of`, `the kebab case of`, `the plural of`, shared with the
  Rust lowering in `qed_model::naming`), chooses values by conditions
  (`(A if C, otherwise B)`), and lets derived attributes use themselves (the
  chain of a class's ancestors), stopping a cycle after 64 levels. The
  transformation metamodel, the exported grammars and the EBNF have them.
- Values computed in rounds (step 35c): `(starting at the n, the x becomes the x minus 7 until the x is less than 7, at most 150 times)`. The gate follows the rounds interval by interval (`roundsBound`, proved sound), so it proves the result's range and that the stated rounds suffice; the step and the condition are overflow sites. Services compute it with a bounded loop; fixed-size targets refuse it (`Refused: a value computed in rounds`). `becomes` and `until` are now reserved words.
- `the first of the readings` and `the last of the readings`: the ends of a list of values. The gate accepts them only where a condition shows the list is not empty (new rule R.ListEnd, proved sound) and reports any it does not follow. Services, embedded C (proved by Frama-C) and `no_std` Rust generate them, without a read outside the list; the simulator and OCL (`->first()`, `->last()`) read them. The temperature probe records its drift across a window with them.
- Queries of qed's own models are generated: a Rust method of the class and a Lean function with a theorem saying which elements it gives (proved by `simp`). The first, `list attributes` of `qed.tuml`, names the lists of a class for the resolver; a Lean theorem proves it gives the attributes the gate takes for lists, and a test compares it with the gate on every model and fixture.
- Operations of a class may call themselves with a decreasing measure (`Operation weeks for a Calendar with n (…) gives …, decreasing the n:`), proved by the gate as library operations are; services generate them as methods of the class (`self.weeks(n - 1)`), fixed-size targets refuse them like other recursion.
- Operations may decrease an object: a case tests its kind (`if the n is a Leaf`) and reads that kind's attributes, `the parts of the n` are the objects it holds, and the gate checks that every call is on a part. qed's own walk `uses` is now written this way in the metamodel and generated as Rust and as structurally recursive Lean.
- `ordered by the total, highest first` after a query: its answers in the order of an integer, decimal or text attribute (a list's elements by themselves), equal keys in the order the query has without it, texts by their bytes on every target. The gate checks the key (new rule Q.Order, proved sound). Services order in SQL (`ORDER BY "total" DESC, "id"`, texts `COLLATE "C"`) and sort the elements of a list; OCL exports `sortedBy`. Fixed-size targets refuse it, with the reason.
- qed's processes as state machines: the change loop is the state machine `Progress` of a `Change` in `model/self/process.tuml`, generated into Rust and Lean, and `qed change` fires its events, so the round limit is the model's condition (`--rounds` is now from 1 to 20). Lean theorems proved from the generated functions: a proposal counts one round and never passes the limit, and an accepted or abandoned run moves no more. The self cartridge generates state machines of self models: the states as an enumeration, the current one as an attribute, and a method or function per event.
- qed's own requirements: three system requirements and five software requirements in its self models (`QED-SYS-1 a change ends`, `QED-SYS-2 well-formed models`, `QED-SYS-3 sound state machines`), each naming the rules, operations, queries, states and transitions that meet it. The Lean theorems and Rust tests that back them cite them by label, and a test checks that every software requirement is cited and every citation is written.
- Queries that follow an association of a class with itself again and again, `Query parts below for a Part: each Part reachable through the components.`: every object reached in one or more steps, each once, so links that go round in a circle end. The gate checks the association (`Q.Through`); services answer with a recursive SQL query (`GET /api/parts/{id}/queries/parts-below`), checked end to end against PostgreSQL by `scripts/e2e-queries.sh`; the OCL export writes `closure`; fixed-size targets refuse them.
- Roadmap step 41: concurrency safety stated in the model (immutables, idempotence, locks, semaphores, split and join, atomic groups) through UML profiles, which also organise the stereotypes of steps 38 and 39.
- Roadmap step 43: engineering concepts (caching, contracts, resilience, asynchrony, sanitisation, memory, data structures, security, privacy and more) as profiles in the controlled language, with safe defaults and global or local configuration.
- Roadmap step 40: refactorings at model level that keep behaviour, an anti-patch for every patch, and an anti-migration for every migration of stored state.
- Roadmap step 39: services exposed by stereotypes on classes, operations, events and queries (REST, web sockets, MCP, gRPC, GraphQL, messages), each protocol a cartridge, and authentication required in the model (second factor, hardware key, service credentials), mapped by the profile.
- Roadmap step 42: the UML and OMG standards qed still lacks (full state machines, user interfaces as state charts with IFML, SysML v2, XMI and ReqIF, activities with BPMN and DMN, interactions, RAAML and SACM, SBVR, KDM, MARTE), in order of value.
- The self cartridge generates the rules of qed's metamodels as Rust checks as well as Lean propositions (`StateMachine::every_state_is_reachable`, …); a test runs both on every IR fixture and they agree.
- Texts made from texts: `A followed by B`, `the character I of X`, `the characters I to J of X`, `the lowercase of X`, `starts with a digit`, and `(the concatenation, for each character c at position i of X, of VALUE)`. The gate types them and proves their length bounds; the self cartridge generates them in Rust and Lean; services, fixed-size targets and OCL refuse them for now.
- `… are distinct`: no value occurs twice across lists collected through objects and joined by `followed by` (`the ids of the enums followed by the ids of the literals of the enums are distinct`); the gate checks S.UniqueId, T.Unique (statuses and reserved words) and T.Spelling through rules written this way (step 28c).
- Roadmap steps 44 (complex queries and a default natural order), 45 (natural keys, constraints and indexes, with proposed improvements) and 46 (fixes for reported vulnerabilities).
- Roadmap 29g: names written between backticks may contain the language's reserved words, quoted only when needed in the canonical form, so a new reserved word becomes a rewrite by `qed fmt` instead of a parse error; multi-line texts in fences of three backticks; descriptions keep `>` lines of Markdown, rendered on review pages, with names in backticks checked against the model.
- The self cartridge generates queries with parameters (a value outside the range gives no answer) and orderings (a stable sort, with a Lean proof that the answers are in order for an integer key), and events with parameters. A list of objects can be ordered by an attribute of its elements. New self queries `attributes named`, `secrets by name`, `settings by name` and `replicated components` replace hand-written lookups and sorts.
- The slides as one HTML page (`docs/pitch/index.html`), readable on a phone and navigable on a wide screen, published at <https://alter-ego-eng.github.io/qedra/pitch/>; `scripts/check-pitch.py` checks in CI that it has the slides of the PDF, in order.
- Slides about qed for a technical audience (`docs/pitch/qed-pitch.tex`), built on every push to `main` and published with the documentation at <https://alter-ego-eng.github.io/qedra/pitch/qed-pitch.pdf>.
- Roadmap step 47: performance analysis from the model, the generated code, query plans and measurements on an infrastructure, with fixes proposed as patches (keyed maps, query rewrites, indexes, proved equivalent algorithms).
- The objects of an end holding a list are read in rules, guards and effects: `the number of the orders`, `for each order of the orders, …`, `there is an order of the orders such that …` (step 28d). The gate types them; services load the list by its foreign key and check such a rule again when one of the objects is added, changed, moved or deleted. The shop limits each customer's orders.
- Following an association in rules, guards and effects: `the customer` and `the blocked of the customer` read the object at an end holding one object, chained as `the code of the country of the customer` (IR `Linked`, `LinkedFrom`); the gate types them; generators refuse them for now (step 28d).
- An end of an association that may be empty (`assignee: optional Person`) is read as an optional value: `the assignee is present`, and a comparison that reads it holds only when it is there (step 28d). Services refuse it for now, as they refuse optional values.
- The gate evaluates other objects (step 28d): its semantics is over a population, so a number read from another object lies within that attribute's range, narrowed by conditions. `set the quota to the order limit of the customer` is accepted when the ranges fit, and otherwise refused with the condition to add (`if the order limit of the customer is at most 50`), where before it was refused as a number without a range.
- `2 to the power of N`: an integer whose range the gate derives from the exponent's; qed's own rule for T.TypeRange is written with it and decides that check (step 28c). Services and fixed-size targets refuse it for now, with a reason naming the construct.
- Rules, postconditions and finders may read another object through an association (step 28d): services check such a rule when its object is written and again when the other object changes, finders read it by a SQL subquery, and the gate proves postconditions knowing an event changes only its own object. The shop's orders stay within their customer's credit limit.
- Services read the objects a guard or an effect follows through associations: the handler loads them by their foreign keys in the event's transaction and passes them to the event (`item.place(&customer)`); the shop's `place` now refuses orders of blocked customers, checked end to end (step 28d).
- Associations read as verbs (step 37d, for step 49): `- the house stands on the parcel` after an association's ends declares a reading; rules, conditions and preferences then write `the parcel that the house stands on`, `the house that contains the space`, `for each space that the house contains, …` and `there is (no) space that the house contains such that …`, resolved to the navigation and quantifiers the gate already checks ([Language](docs/guide/language.md#associations-read-as-verbs)).
- Command cartridges: a profile names programs outside qed under `[commands.NAME]`; `qed gen` sends each the model, with the models it uses and its instances, and the profile as JSON on standard input, and writes the files it answers, text or base64-encoded bytes. A refusal, a failure, a path outside the output, a run past `timeout_seconds` or a second run giving other bytes (`rerun = "on-check"`: only with `--check`) fails the generation ([Command cartridges](docs/guide/commands.md), step 49).
- Measures with decimals (step 49): `measure in metres with 2 decimals from 0.6 to 30`, written and kept as decimals, lowered to whole numbers of the resolution for the gate, the evaluator and the generators (fixed point, no floating point). A value with more decimals than the measure holds is refused where it is written, or by the gate (U.Mismatch, U.Set), also beside measures without decimals (`900.5` beside millimetres) ([Measures](docs/guide/measures.md#decimals)).
- Declared synonyms (step 37a): `A Customer, also called Client or Patron, has:` and `- email, also called mail address: text` give classes and attributes other names, read as the element wherever its name would be; the gate refuses another name that names another element (S.Synonym), and `qed fmt` keeps the names as written ([Language](docs/guide/language.md#other-names)).
- A house domain model (`model/domain/house.tuml`): rooms with uses, areas and levels, openings with orientations, an end that may be empty for openings to the outside, and rules over the rooms of a house; the working case for building design (roadmap step 49).
- Instances (step 38a): objects written in a model, `The House Courtyard has:` with one value per line, in the model of their classes or in one that uses it; checked by the gate (rules I.*: types, ranges, objects, multiplicities, required values, and every rule of the class evaluated on the instance), changed by patches (`Add:`, `Replace:`, `Remove Courtyard.`), and in canonical JSON as the IR package `Instances`. The patch operation `Use House.` adds a used model. Example: `model/domain/home.tuml`. The house model gains partitions, a class between two rooms with its own attributes, linked to them by two associations.
- The JSON contract `qed.v1`: `qed parse`, `qed check` and `qed apply` with `--format json` print one object per run (`format`, `command`, `file`, `passes`, `problems`, and per command `model`, `applied`, `corrections`, `text`), documented in the reference and stable within the version.
- Services answer queries of a list whose condition reads other objects (`the heaviest of the sponsor`, `the number of the deliveries`): the handler loads them and passes them to the class's method.
- Measures with units: `measure in millimetres`, `measure in square metres`, `measure in millilitres per hour`, whole numbers of a unit named from the unit catalogue `model/units/units.tuml` (a model of instances; square, cubic and per composed). The unit is in the IR (`unit` on attributes and parameters), and the gate refuses sums, comparisons, choices and effects across units (U.Mismatch, U.Set), with products of units computed ([Measures](docs/guide/measures.md), steps 48 and 49). The house example states its areas and lengths as measures.
- Services read optional values and ends that may be empty: `is present` and `is absent`, comparisons that hold only when the value or object is there, objects that may be missing loaded as `Option` (and those reached through them), and lists whose objects may have no owner.
- Decimals on the parameters of events and operations (`new width (measure in metres with 2 decimals from 0.6 to 30)`), lowered like attributes, with arguments of calls scaled to their parameter; and exact conversions between units of one quantity (`the width in millimetres`), by a whole factor qed computes and the gate checks (U.Convert); conversions to a coarser unit are refused ([Measures](docs/guide/measures.md#conversions)).
- Preferences (step 49): `Preference "NAME" for a CLASS:` with a weight, an applicability condition, conflicts, a mandatory source and a fix. The gate checks them (P.*) and evaluates them on instances; `qed check` prints a summary and `--format json` lists `evaluations`, with fixes as patches. Catalogues of preferences are models that use the model of their classes ([Preferences](docs/guide/preferences.md)).
- Roadmap step 48: approximate numbers (decimal precision and stated rounding, money with currencies, measures with units and dimensions, uncertainties and tolerances, floating point as a profile choice, fixed point on fixed-size targets).
- Roadmap steps 50, cartridges outside qed made stable and simple (protocol schema, conformance test, views, starter kits, optional sandboxed templates), and 51, design systems lifted into models and coupled with interaction flows to generate accessible, consistent interfaces, and existing interfaces reverse engineered into a coherent design system with their flaws fixed or hinted.
- Roadmap step 49: a design project as a working case (JSON contract, instances, command cartridges, building measures, preferences, declared verbs).
- Services check rules that read two objects of one class (`the origin` and `the border`) or one of the rule's own class (`the sponsor` of a customer); the objects of one class a handler locks are locked in the order of their ids.
- Services check rules that read through several associations (step 28d): `the open of the country of the customer` in a delivery's rule is checked when the delivery is written, and again when the customer moves or the country changes, the handler walking the associations back to the deliveries concerned.
- Services answer `409` with `"error": "busy"` when the database undoes a change that met a concurrent one locking the same objects in the opposite order, so the client can send it again.
- Sums over the objects of an association (step 28d): `(the sum, for each order of the orders, of the total of the order)` adds an integer or decimal value of each object, in rules, guards and conditions, typed and evaluated by the gate and generated for services, which check such a rule again when an object of the list is added, changed or moved. The shop limits the total of each customer's orders to their credit limit, checked end to end. Storing such a sum in an attribute with a range is refused with a hint to compare it in a condition instead.
- Verbs of associations agree in number (`the house that the space lies in` for `the spaces lie in the house`) and read in the passive from the object's side (`for each space that is contained by the house, …`), with regular participles formed by spelling (step 37h) ([Language](docs/guide/language.md#associations-read-as-verbs)).
- `qed conform --learn` learns what hand-written C, Python or Rust does by active automata learning (L*), with the model as the mapper (its ranges and thresholds give the inputs) and as the equivalence oracle; it states the verdict at its real strength (a complete test suite for implementations with at most N states, `--extra K` for more) or gives the shortest word the code answers differently, and `--machine FILE.md` draws the learned machine.
- Readings in the passive accept irregular participles (`the space that is held by the house`) from a list of common verbs written in qed.
- With the word table installed, `qed check` hints at likely duplicates: classes whose names share a WordNet sense and most attributes (`Customer` and `Client`), and attributes of one class with synonymous names and the same type.
- Rewrites for clauses ending in a preposition (`the parcel the house stands on`), `there is a … such that`, other tenses, and a lone preposition read through its only reading (`each space in the house`): 22 of 25 benchmark phrases rewritten to the same model, none wrong.
- Association ends, states and enumeration values may declare other names (`- spaces, also called rooms: list of Space`, `Running (also called Active)`, `Eco (also called Economy)`), read as the element wherever its name is and checked by S.Synonym in their scope.
- A patch may name the class, attribute, state or value it changes by another name the model declares; the element keeps its own name.
- `qed-bench phrases`: how often qed's rewrite of a refused phrase gives back the model's meaning (23 cases: 15 right, 0 wrong).
- A sentence the grammar refuses that names two objects of one association and a form of its verb gets a hint with the clause the language reads (`the parcel on which the house stands` → `the parcel that the house stands on`); with the word table, related verbs are fitted too and new readings are proposed.
- qed's own verb lexicon, `model/lexicon/verbs.tuml`: classes of verbs as models use them and the irregular participles, compiled in, so verb hints and rewrites work without the fetched word data.
- A refused phrase fitted to a reading is offered as a rewrite fix (in reports, JSON and the editor) when the edited model reads on that line; never applied unasked.
- `qed translate` reads more hand-written Rust: `let` bindings, queries (`&self` methods with one value), helpers (`&mut self` methods returning nothing) and `matches!` are read where they are used; a binding read after a field its value reads was assigned is refused rather than misread.
- `qed translate SOURCE.rs`: hand-written Rust in the state idiom (an `enum` of states, `match self.state`, `Result` or `bool` events) is lifted into a model and checked back to back against the Rust, compiled with `rustc` (step 18d).
- The word table of step 37: `scripts/fetch-lexicon.sh` fetches pinned releases of Open English WordNet and VerbNet, checks their checksums and builds a small table with their notices (not committed); with it, a verb that matches no reading is refused with a hint naming the declared verb it may mean (same VerbNet class, a common WordNet sense, not antonyms).

### Fixed
- Conformance on Python keeps the source's standard input and output apart
  from the driver's: a source that printed broke the comparison.
- Conformance on Python imports the source as a registered module: a
  source with a dataclass with string annotations (or
  `from __future__ import annotations`) stopped on import.
- Conformance stops a program under test after 10 s and a compiler after
  60 s, with whatever they started, and reads at most 16 MiB of their
  output; a program that never stopped used to hang `qed conform`.
- `qed conform` on embedded C names the object after its class, not the
  model (a model whose class has another name did not compile).
- `qed translate` on a C file without a header no longer links the source
  twice; conformance on Python writes no bytecode next to the source.
- When several fixes repair a line of a model, the one after which the
  line's names also resolve is applied (`set the level to oNrmal`: `Normal`,
  not `insert "the"`); a lowercase word after `each` is offered the class it
  was meant to be.
- The gate's call checks now follow calls inside sums over a list and values computed in rounds, as they do in other values.
- The gate refuses a class that is a kind of itself (`S.Inheritance`, from the new rule "inheritance has no circles" of `model/self/qed.tuml`); only the parser did, so an IR file with a circle of superclasses passed the gate. The parser now reports the circle at its `is a kind of`, and no longer reports classes that only inherit from a class on a circle.
- Renaming a parameter no longer renames the variable of `the parts of` inside its own condition when both have the same name.
- Generated services stay rustfmt-clean with long query names: a route whose arguments pass 60 characters, and a database call whose chain does, are broken as rustfmt breaks them; a query of every element of a list clones the list.
- The README and the benchmark summary give the current gate-fault result, 37 of 37 repaired in one round (`docs/benchmarks/results/gate.json`), instead of an older 35 of 35.
- Generated Rust for a `no two … have the same K` rule with one key no longer has double parentheses (clippy `double_parens`).
- An association with a misspelt class no longer makes each read of its ends (`the customer`) a second reported problem: those reads are follow-ons of the first.
- Services whose text attribute is initially empty pass Clippy (`unwrap_or_default`).
- A finder whose function name is long is generated rustfmt-clean (the call goes on a line of its own).
- The gate's semantics no longer takes an optional value of another object (`the nickname of the contact is present`) to be absent: like the other object's values, it is unknown to the gate.
- A rule header missing `for` (`Rule "x" an Order:`) is reported and read as if it were there, so the names in its condition are checked in the same report.
- Generated Rust writes `x == false` as `!x` and `x == true` as `x`, as Clippy asks.
- Generated services are rustfmt-clean for every model: expressions are laid out by a port of rustfmt's rules (binary operators, method chains, call arguments, `if` expressions, closures, blocks, the right-hand side of `let`), checked against rustfmt on every fixture and on random expressions. A value computed in rounds on the left of an operator is in parentheses, so it is not read as a statement.
- A model named by a bare file name (`qed apply home.tuml …`, no directory) finds the models it uses in the current directory.
- `qed fix` inserts a required word the parser expected where it tried nothing else (`(the sum, each order of the orders, …)` gets its `for` back); before, such a problem came with no fix.
- A rule that reads the objects at the ends of associations (`there is a space that the house contains such that …`) is no longer refused as broken by a new object (R.InitialRule): links are made after the object, so instances are checked against it instead (I.Rule).
- Resolving an object no longer panics when one of its class's associations lost an end to an earlier problem.
- Generated services are rustfmt-clean for queries with long names or long conditions (attributes and filters laid out as rustfmt does).
- An attribute skipped for a problem of its own (a misspelled type) is still offered as the correction of a misspelling of its name, and reading it through another object (`the use of the room`) is a follow-on problem, not reported again; before, qed could offer another attribute as the fix (found by the fault benchmark on the house model).
- Conformance of hand-written Rust no longer passes an argument its parameter's type cannot hold (it was cast, `-1` becoming 65535 for a `u16`): such an event is not taken, as the model says.

### Changed
- Each branch of a procedure carries what it does as language-independent
  values (step 21c): its condition, writes, list updates, calls and
  postcondition (`Value`, `Write`, `Update`, `Invocation` in
  `model/self/procedure.tuml`), made by the transformation written in qed.
  The C, `no_std` Rust and SystemVerilog cartridges, and the shared Rust
  translator, print values; their output is unchanged byte for byte.
  `qed-sim` runs the branch content on its own evaluator, back to back with
  the machine.
- The transformation engine makes an abstract class by the mapping for the
  source object's kind (`a Value from the guard of the transition`); two
  mappings equally close are an error.
- The embedded C, `no_std` Rust and SystemVerilog cartridges print each event from its
  procedure (step 21b): the arguments checked, the branches in order, the
  refused states, and which parameters are read. These decisions are no
  longer made in each cartridge. They come from the transformation written
  in qed. Generated code is unchanged, byte for byte.
- File ranking (`qed lift --rank`, localisation benchmarks). A capitalised
  word of the text that is a file's stem (`<Rating />`, `[Link]`) adds to
  that file's score by its rarity. Files under examples, docs, demos,
  benchmarks and scripts count half. Tuned on the development split of
  every language, then frozen. Held out, TypeScript's top 5 went from 46%
  to 63%, Java's from 71% to 77%, and no language lost anything
  (`docs/benchmarks/swe-ceiling.md`, third round).
- Step 32f: changes are recorded as fragments, one file each in
  `changes/unreleased/<section>/`, so parallel branches no longer edit the
  same lines of `CHANGELOG.md`; `scripts/changelog.py` checks them (CI),
  prints the joined `[Unreleased]` section and joins them at release. Steps
  28 to 33 of the roadmap have their own pages in `docs/roadmap/`.
- Step 32d (first part): the self cartridge generates `children` and
  `children_mut` for every recursive abstract class of the metamodels
  (`Expr`, procedure `Value`, transformation `Term`); the hand-written walks
  in `qed_model::expr` and `qed_cartridge_api::procedure` now use them, so a
  new kind of expression is walked by every generic pass without editing them.
- `qed lower`, `qed gen` and `qed check --profile` run the lowering written in
  qed (`model/transformations/lowering.tuml`); the Rust lowering is kept as its
  oracle (`qed_mda::oracle`). When the platform cannot hold a model, every
  reason is reported, each at its element, instead of the first only.
- Step 32e: no source file above 1000 lines. The parser, resolver, printer,
  the C, `no_std` Rust and SystemVerilog cartridges, the self cartridge, the
  harness commands, translation, lifting, the simulator, OCL import and the
  Lean range gate are split by concern into modules; nothing else changed
  (generated artifacts are identical byte for byte). CI keeps the limit
  (`scripts/check-file-sizes.py`, exceptions with a ceiling in
  `scripts/file-sizes.allow`).
- no_std Rust writes a long conditional value as a function with an `if` chain, so the crate stays rustfmt-clean when calls expand into nested choices; services and no_std write `x - 0`, `x + 0` and `x * 1` as `x`.
- qed's naming conventions (snake case, plural, kebab case) are written in `model/self/naming.tuml` and generated in Rust and Lean; `qed_model::naming` calls the generated functions, compared with the former hand-written ones on every word of the repository.
- Roadmap step 27 (a more expressive language, and more of qed generated from its own models) is done: its last items were list ends, query orderings, metamodel queries, structural checks from rules, the change loop as a state machine and qed's own requirements.
- The gate's check that a type resolves (S.TypeResolves) runs code generated from `qed.tuml`: an operation `resolves` with a case for each kind of type, proved to decide the gate's specification (`resolves_iff`) and compared with the gate on every fixture in Rust. The self cartridge generates operations and rules that read classes and attributes of the models a metamodel uses.
- qed's walks `calls` (an expression calls an operation), `reads` (it reads a list attribute) and `binds` (it names one of its own variables) are written in the metamodel and generated as Rust and Lean; renaming a parameter asks `binds`, and the self cartridge accepts `identifier` parameters.
- The change loop's state machine decides acceptance: `accept` and `refuse` become one event, `check with errors`, which accepts a patch exactly when the grammar and the gates report no error (proved in `lean/Qed/Process.lean`).
- The language gate decides `L.Unique`, `L.Spelling`, `L.Tolerated` and `L.Accepted` with rules of `model/self/language.tuml`, proved in Lean to imply its specification; diagnostics are unchanged.
- The target gate decides `T.Covers`, `T.Exact`, `T.Outcomes`, `T.Escape`, `T.Refuses`, `T.Emulation`, `T.Overflow`, `T.Idiom` and the uniqueness of type names with fourteen rules of `model/self/target.tuml`, proved in Lean to imply its specification; its diagnostics are unchanged, and a test runs the generated Rust rules on every target model. The self cartridge generates `(the X if the X is present, otherwise D)` as one value.
- The IR's `Model` has a new field `instances` (step 38a), an empty list for a model that writes none: `qed parse` prints `"instances": []`, and readers of qed's IR that refuse unknown fields need regenerating.
- The IR gains `unit` (null for a plain number) on every attribute and parameter, so IR JSON written before needs the field added.
- `qed check --format json` and `qed apply --format json` print an object with the problems under `problems` instead of a bare list; every problem has the same keys, and severities are lower case (`error`, `warning`). `apply --fix --format json` lists its corrections in the object instead of printing lines before it.
- A name that starts with a word of the language (`has court`) is refused with the reason and a suggestion (`"court" rather than "has court"`).
- Generated services report every broken rule of a change at once, those of other objects that read the changed one included (step 28d); before, the first rule that read another object stopped the check.
- Crates are ready for crates.io: the language is the crate `tuml` (with `tuml::parse`, `tuml::print` and `tuml::apply` at its root), the OCL export and the review pages are `tuml-ocl` and `tuml-review`, the rest `qedra-*`; each crate is packaged and built alone in CI (`scripts/vendor-crates.py`, `.github/workflows/crates.yml`) and published on a `v*` tag; the minimum Rust is 1.88, checked in CI.
- The project is published as Qedra: crates are `qedra-*` (the main crate `qedra`), and the VS Code extension, the Claude Code plugin (`/plugin install qedra@qedra`), the Gemini extension and release archives are named `qedra`; the command, the MCP server and library names stay `qed`.

### Added
- The README pitches qed from measured facts, with diagrams of how people,
  LLMs, the model and the code interact, the Lean gate's diagnostics on an
  example, use with or without an LLM, several agents on one codebase,
  translation of existing code and self-hosting. New pages: *How qed
  works* (`docs/overview.md`, with what works today) and *Benchmarks at a
  glance* (`docs/benchmarks/summary.md`); sections on qed as a harness, seeing and
  reviewing the model, and standards and limits; a worked change from
  request to checked C and Rust (`docs/guide/walkthrough.md`), *Extending
  qed* (`docs/guide/extending.md`), and determinism and supply chain
  (`docs/packaging.md`).
- Roadmap step 25: visual model modification, diagram gestures turned into
  patches checked by the gate, layout kept outside the model.
- `qed translate` on Python reads calls made as statements whose value is
  not used, on something other than `self` (`log.debug(...)`, `print(...)`):
  each is an assumption that it does not change the object, checked by
  conformance. Words reserved in models are left out of lifted names
  (`is_alive` is the event `alive`), as recorded choices. States that no
  transition read reaches stay outside the model, with their
  transitions. A refusal with no event left gives the reason of each.
- The `translate-bench` workflow runs the translation benchmark with
  conformance on a disposable GitHub runner: the downloaded code runs as an
  unprivileged user with no network and no secrets.
- A translation benchmark on open-source code (step 20e,
  `docs/benchmarks/translate.md`): a corpus of C and Python files in the
  state idiom chosen by GitHub code search and a syntactic filter, pinned
  to commits, one copy per content, split by hash into development and
  held-out parts (`bench/translate/corpus.json`, `scripts/translate-corpus.py`;
  the code is never committed), and a runner that sorts the outcomes and
  the reasons for refusal (`scripts/translate-bench.py`).
- `qed translate --lift-only` stops after the gate and runs nothing from
  the source.
- `A Light has no attributes.`: a class known by its states alone.
- `qed translate` keeps what it cannot read outside the model and lists it
  in the report, instead of refusing the file: other structures and
  classes, fields that are not plain values or of a type not lifted,
  Python fields set from `__init__`'s parameters or calls, class attributes
  that are not constants, and event functions it cannot read (set aside;
  the model describes the object under its other events). A C object
  without a starting function starts zeroed, in the state of value 0 (an
  assumption). Event results follow most event functions.
- Python to Rust (step 20d): `qed translate SOURCE.py` lifts a Python class
  in the state idiom into a model and a binding, with types and ranges
  proposed from evidence (annotations, the values given and compared,
  `assert`) and listed as assumptions; the tests derived from the model run
  on the Python through the binding (`qed conform --binding`, needs
  `python3`), and on the generated C and `no_std` Rust. `qed conform DIR`
  on a generated Rust crate runs the tests on it (needs `rustc`). A
  Python language model (`model/targets/python.tuml`); the binding
  metamodel describes Python bindings.
- Idiom catalogues (step 20c): target models list their idioms under
  `Idioms:` with their meaning; the target gate checks them (`T.Idiom`).
  The C lifter reads compound assignments and `#define` constants
  (`#define NAME 12`, `(-3)`, `5U`, `0x10`) only as the C model lists them;
  the Rust printer writes iterator quantifiers and sums only as the Rust
  model lists them.
- `qed translate` splits a field the C reuses for unrelated values into
  one attribute per meaning (step 20c): reaching definitions over the state
  machine, joined where the values given share one (booleans are never
  split), named after the state that holds them. The binding states where
  the field holds each attribute (`FieldBinding.states`); conformance
  compares it only there. New example: `model/fixtures/translate/door/`.
- Language models (step 20b): target models state language facts under
  `Language:` (typing, absent values, unsigned and signed overflow, errors,
  each with its evidence) and the other spellings of each type (`"int32_t":
  …, also written "int", "signed"`). The target gate checks them (`T.Fact`,
  `T.Overflow`, `T.Spelling`; `lookup_sound` for lifters). `qed translate`
  reads C's types and overflow from the C language model; its assumptions
  cite it.
- Postconditions over changed lists (step 23b): after `add … to the L`,
  `the number of the L` is one more and `the sum of the L` grows by the
  value; after `clear the L`, both are 0. The gate proves them
  (`Qed.Post.wp_sound`, now an implication from after to before). The
  sampler states the size of its window after each event.
- Embedded C: the note that a postcondition reading a list is left to the
  derived tests is a C comment before the contract, not a `//` line inside
  it (MISRA C:2012 rule 3.1); a cartridge test checks the rule without
  cppcheck.
- `P.Unproved` gets a concrete hint: the condition the postcondition needs
  before the event (`add "and the number of the samples is at most 2"`), or
  the part of the condition that contradicts it. The gate-fault benchmark
  repairs every removed condition of the sampler in one round again, and
  catches and repairs a moved bound that passed before.
- WebAssembly components export the queries of a class's lists as methods
  of its resource (`high-readings: func(floor: s32) -> result<list<u16>,
  refusal>`); the wasmtime host checks the sampler's.
- `qed translate SOURCE.c` (step 20a): hand-written embedded C in the
  switch-on-state idiom is lifted into a model and a binding
  (`model/self/binding.tuml`, crate `qed-translate`), checked by the gate,
  run back to back with the model on the source (`qed conform --binding`)
  and on the C generated from the model; `report.md` lists assumptions and
  results. Guide: `docs/guide/translation.md`.
- The procedure gate (step 21e): the transformation from the bounded view
  to procedures is written a third time, in Lean, and the procedures qed
  makes from every model must equal its result (rule `P.Refines`,
  `qed-check --procedures`, `qed view --procedures --transformed`).
- Traces as one model (step 21e, `model/self/trace.tuml`): `qed trace
  MODEL --dir DIR` gives the spans of lines of every generated file and the
  model element each comes from; `qed trace` and `qed lift` read spans. The
  Lean trace gate checks it (rules `X.Model`, `X.Element`, `X.Lines`,
  `X.Order`; `qed-check --trace`), on every generated directory in CI.
- The bounded-view gate (step 21e): every view qed gives a fixed-size
  target equals the one computed in Lean from the model (rule `B.Faithful`,
  `qed-check --view`, `Qed.ViewGate.sound`).
- A Lean refinement proof (`lean/Qed/Refinement.lean`): the procedure of
  an event does what the model's transitions on it do, for every object,
  argument and outside world (`Qed.Refinement.refines`, `ofView_refines`).
- Rewrites chosen by target models (step 21d): `Emulated:` in target models
  (`Rewrite`, `Emulation` in the target metamodel; Lean rule `T.Emulation`).
  The first, lists unrolled (`qed_cartridge_api::rewrite`), stores a list of
  at most N as N values and a count and rewrites sums, quantifiers,
  additions, rules and queries over the positions; `qed-sim` runs it back to
  back with the model on every model with lists, and catches four kinds of
  wrong unrolling.
- Hardware targets accept bounded lists and queries of lists: one register
  per position and a count; a query is a mask output with its parameters as
  inputs. The sampler is generated for hardware
  (`generated/hardware/sampler/`), with a testbench, synthesis and formal
  proofs in CI.
- Procedure metamodel: `Element`, `Choice` values and `Store`s (made by
  rewrites); transformation language: `nothing`.
- A second rewrite, quantifiers as loops, chosen by the C target: sums and
  quantifiers become `Loop` values stating the names each function takes;
  the C printer only writes them (output unchanged byte for byte).
- Queries (step 24): `Query NAME [for a CLASS] [with PARAMS]:` followed by
  `each Order such that …` (a finder of stored objects), `the [distinct] X
  of each Order` (a projection), or `each reading of the readings such that
  …` (the elements of a list of the class). The gate checks them (`Q.Source`,
  `Q.Type`, `Q.Projection`, with `Qed.Queries.sound`); patches add, replace
  and remove them (`Remove query NAME.`); removing a class removes its
  queries. Services answer finders in SQL (the condition as the `WHERE`
  clause) and queries of lists with Rust iterators, behind
  `GET …/queries/NAME` routes (a new `Query` operation kind in the platform
  model). `no_std` Rust gives iterators, embedded C a function that fills
  the caller's array under an ACSL contract; SystemVerilog and finders on
  fixed-size targets are refused with the reason. `qed export --ocl` writes
  them as operations with a `body`; the review page lists them; `qed diff`
  reports changed queries as hazards. The C conformance tests
  (`qed conform`, `qed-sim`) call every query after every step.
- Postconditions on transitions (step 23): `…, afterwards CONDITION`, reading `the X before the event` for the values before it (OCL's `@pre`). The Lean gate proves each one from the transition's condition, effects and ranges (`Qed.Post`, rules `P.Type`, `P.Unproved`, `P.Unsupported`): linear arithmetic with cancellation, ranges narrowed by the condition, literal comparisons and the condition's parts. The embedded C carries them as ACSL `ensures` (proved by Frama-C), the SystemVerilog as formal assertions on the values a transition leaves, the simulator and derived tests check them after every step, and `qed export --ocl` / `qed import --ocl` exchange them. The pump states that a tick conserves the delivered plus the remaining.
- OCL as qed's semantic reference and exchange format (`docs/guide/ocl.md`): conditions, values and transformation terms are a strict, two-valued subset of OCL 2.4. `qed export --ocl` writes rules, ranges, initial values, events (each a chain of its transitions as one postcondition, with `@pre`) and operation contracts; `qed import --ocl` reads them back as a patch, refusing OCL outside the subset with the line and the reason (new crate `qed-ocl`). Transformation runs now stop where OCL gives `invalid`: `the first of` an empty list, navigation from nothing.
- Model transformations written in qed (step 21, `docs/guide/transformations.md`).
  A controlled natural language for mappings between metamodels
  (`Make a Branch from a Transition:`), with derived attributes, lookups
  by id, comprehensions and containment queries. Its structure is a
  self-hosted metamodel (`model/self/transformation.tuml`). The parser and
  canonical printer are in `qed_model::tuml::transformation`, the
  interpreter in the new crate `qed-transform`. `qed transform`, plus
  `qed check`, `qed fmt` and `qed parse` on transformations.
- The procedure transformation is now written in qed
  (`model/transformations/procedures.tuml`), and it is the one qed runs. It
  gives exactly the procedures of the hand-written Rust oracle on every
  model of the repository. Seven wrong edits of it are each caught.
- The `self` cartridge derives no `DecidableEq` in Lean for nested
  inductive types (a class holding a list or an optional value of itself),
  or for what contains them.
- Procedures (step 21a, `model/self/procedure.tuml`): what each event of a
  bounded class does, independent of the language: arguments checked
  first, branches tried in order, the states where the event is refused.
  `qed view MODEL --target c --procedures` prints them. An interpreter of
  procedures (`qed-sim`) agrees with the model's interpreter at every step
  of the derived tests, on every model of the repository, and wrong
  procedures (refused states, conditions, ranges, targets) are caught.
- VerilogEval census (step 19d, deterministic, `scripts/verilog-eval-census.py`,
  `docs/benchmarks/verilog-eval.md`). Yosys elaborates each reference and
  sorts it by the constructs a qed model would need. 12 of 156 problems are
  in reach today; with combinational outputs, 58; adding bit vectors, 126.
  Those two constructs are the next hardware language step.
- `qed conform DIR --model MODEL` (step 18d, first rungs of the conformance
  ladder). An interpreter of the model's state machines (`crates/sim`)
  derives tests: boundary values of parameters and of the model's
  constants, a breadth-first search, a branch-distance search toward every
  transition not yet fired, and seeded random walks. Integrator's functions
  are test inputs. The tests run back to back on the model and on the
  embedded C, and the command prints the shortest test where they differ.
  Pump, sampler and probe conform and fire every transition. Condition
  mutants are killed: all of them on the pump and the sampler, and all but
  two equivalent ones on the probe.
- The embedded C carries ACSL contracts, proved by Frama-C WP and Alt-Ergo
  (`scripts/check-frama-c.sh`, in CI through the official Frama-C image).
  There is a predicate per class (ranges and arithmetic rules). The rule
  check is proved right, and every event keeps the object valid and leaves
  it unchanged on failure. When every rule is stated, no event ever fails
  its rule check: the gate's proof, redone on the C. There is no overflow,
  unsigned wrap, lossy cast or out-of-bounds access. Loop invariants and
  variants are written for every loop. Library operations carry their
  contracts. Pump, sampler and probe: 1,051 goals, all proved, and a
  self-test that a loosened guard fails.
- `scripts/install-tools.sh`: the tools of the checks (Rust with its
  targets, wasm-tools, elan, cppcheck, Verilator, Yosys, z3, the Arm
  compiler, the Frama-C image), as in CI.
- `qed lift DIR --model MODEL --profile PROFILE`: edits of generated code
  lifted back into a model patch (roadmap step 18c), by the generators
  themselves. Candidate model changes are proposed for each edited region
  (numbers, one off for strict comparisons, names in the model's spelling,
  comparisons, description phrases), and each candidate is regenerated. A
  candidate is accepted only when regeneration reproduces every edit and a
  `Replace:` patch reaches it, then the gate runs. Other places that follow
  from the same elements are reported. Edits with no counterpart are refused
  with their model element. New crate `qed-roundtrip`; the `lift` tool of
  `qed mcp`; the guard hook points to it.
  - The lens laws are tested on every domain model and profile: GetPut, and
    PutGet for 204 single-number and single-name edits, complete or in one
    place.
- `qed lift` reads Go (packages from `go.mod`, receivers, embedded types,
  `TestX` functions), Java (packages, nested types, overloads, `@Test`
  methods) and TypeScript and JavaScript (ES imports and re-exports,
  `require`, workspace packages by their `package.json` name, root paths;
  `describe`/`it`/`test` calls named by their titles; test scripts).
  Retrieval recognises a source path of any language in an issue.
  Multi-SWE-bench held-out: Go reaches 89% of failing tests with 1.9% of
  the suite selected; Java 96%, TypeScript 73% (`benchmarks/swe-ceiling.md`).
- `qed lift DIR --check`: imports of the codebase's own modules that name
  nothing there (`C.Import`), functions declared in a header and defined
  nowhere (`C.Undefined`). C++ reading: stand-alone macro calls (namespace
  macros) no longer swallow what follows, partial specialisations keep
  their name, `A::A::f` is `A::f`; a `.h` with C++ syntax is C++ in a C
  codebase; Fortran headers and CMake build trees are not read.
- `qed check DIR` checks every model under DIR, then the models together
  (the assembly gate, `lean/Qed/AssemblyGate.lean`): `uses` names a model of
  the assembly (`A.Uses`), names are unique (`A.Unique`), a library is not an
  own model (`A.Library`); dependency cycles are reported once per tangle
  with a checked cycle (`A.Cycle`, warning). `qed lift --tuml OUT` then
  `qed check OUT`: the Python standard library in 4 seconds.
- The gate finds incoherent models: a new object that breaks a rule of its
  class (`R.InitialRule`, an error); a rule no value within the ranges
  meets (`R.Never`), a transition whose condition never holds (`SM.Never`),
  a reachable state with no way out that is not final (`SM.Stuck`), a state
  from which no final state is reachable (`SM.Progress`), all warnings proved
  true (`lean/Qed/Gate/Coherence.lean`).
- `qed lift` reads C++: namespaces, classes and members (in the class or
  `A::f` out of it), aliases, templates, googletest, Catch2 and doctest
  tests; a header declaration and its definition share a qualified name.
  C and C++ conditional branches that open one body differently are read as
  alternatives (the last). C arrays with initialisers are concepts.
  `qed-bench swe --lang` takes a list (`c,cpp`), maps googletest names, and
  reports tests that run a program (reached through `main`) apart.
  Multi-SWE-bench C++ held-out: a gold file in the top 5 for 96% of tasks.
- `qed lift` reads Rust and C as well as Python: Cargo packages and targets
  (`[lib]`, `[[bin]]`, `src/bin`), `use` trees, paths in bodies, `impl`
  methods, `#[test]` and macro-written tests, doc comments; C functions,
  types, globals, macros, both branches of `#if`, and one global namespace.
  Tests that can only run a binary depend on its `main`. Build outputs are
  skipped at the root only. `qed-bench swe` reads Multi-SWE-bench rows
  (`--lang rust|c`); `scripts/multi-swe-ceiling.sh`. Held-out results: a
  gold file in the top 5 for 82% of Rust tasks and 69% of C tasks
  (`docs/benchmarks/swe-ceiling.md`).
- The guide shows how an operation defined in code becomes a port, by a
  patch giving it a contract.
- The structure level in the language: `Model Orders, version 1, uses
  Catalog and the library Stripe.` (a model is one module of an assembly of
  loosely coupled models); `A Basket is defined in code.`, `Operation place
  order is defined in code.` (a symbol that is not a name in quotes). A patch
  that adds a class or an operation of the same name makes the element
  precise. Metamodel: `Model.uses`, `Model.libraries`, `Model.declared`,
  `CodeElement`, `CodeKind` (recorded session `self-code`); IR fixtures,
  schema, exported grammar and editor words updated. `qed lift DIR --tuml
  OUT` writes one canonical, gated model per Python module
- `qed lift --rank`: file paths (tracebacks) and qualified names the text
  names, identifiers weighted by rarity; impact through pytest fixtures.
  SWE-bench Verified, held-out split: a gold file first for 49% of tasks
  (was 43%), in the top 5 for 78% (71%), top 10 for 86% (83%).
  `qed-bench swe --split dev|test`. Roadmap step 19 lists Multi-SWE-bench,
  SWE-bench Multilingual, Pro and SWE-rebench, SWE-PolyBench, Loc-Bench,
  Defects4J, VerilogEval, RTLLM and CVDP
- `qed-bench swe` and `scripts/swe-ceiling.sh`: the deterministic ceiling on
  SWE-bench Verified, no LLM. First results on all 500 tasks
  (`docs/benchmarks/swe-ceiling.md`): a gold file in the top 5 for 71% of
  held-out tasks; the impact of the gold patch reaches 77% of the tests that
  must flip, selecting a median 6.8% of the suite; the outline of the gold
  files is a seventh of their tokens
- `qed lift DIR`: the structure level of an existing Python codebase, lifted
  deterministically (declarations only, no LLM): modules, classes, functions,
  attributes and their resolved dependencies, libraries as external concepts;
  `--outline`, `--impact` (concepts and tests a change reaches) and `--rank`
  (files an issue is about, BM25). New crate `qed-lift`; guide page
  "Existing code"
- Design: reverse engineering is deterministic, with precision per concept
  (structure, contract, behaviour, executable), typed ports between generated
  and hand-written code, and concurrent evolution as a merge of patches
  (roadmap step 18, research report); public benchmarks and the deterministic
  ceiling study (step 19, `docs/benchmarks/plan.md`)
- Research: reverse engineering models from existing projects and lifting
  edits of generated code back into the model
  (`docs/research/reverse-engineering.md`, four topic notes); roadmap step 18 and the README's
  mission.
- One pass (step 13, first part): every problem reading a model or a patch
  at once, in source order: all syntax errors (a patch now resumes at the
  next `Add`, `Replace` or `Remove`), each patch operation that does not
  apply, and every name that does not resolve. A declaration, attribute,
  case or transition with a problem is skipped and the rest read; uses of a
  skipped element are not reported again. Before, only the first name
  problem was reported.
- Fixes with applicability (`qed_model::tuml::fix`): a misspelled name is
  compared with the names of the right kind in scope; the nearest is applied
  automatically when it is the only plausible one, otherwise suggested.
  `qed fix MODEL [--patch PATCH] [--dry-run]`, `qed apply --fix`, the MCP
  `apply` tool and the change loop apply them and say so (the transcript
  records `corrected`); `qed check`, `qed apply` and the language server
  show the fixes with each problem.
- Syntax repair (Burke–Fisher): each single-token repair the grammar allows
  at an error is tried and kept if the declaration then parses; exactly one
  is applied automatically. The parser recovers per transition and per
  attribute; names are resolved even where another declaration has a syntax
  error (names in the skipped lines are not reported).
- Visual change review (step 12): the change set finds renames and moves
  (a removed and an added element alike but for the name or the owner) and
  folds the elements that only follow a rename; one sentence per change and
  a badge (`+4 ~1 ⇄1 -1`). The review page puts the sentences first, then one
  merged class diagram (green added, amber changed, blue renamed, red dashed
  removed), with before and after folded. `qed diff --format term`: coloured
  boxes per class with changed words in place (`wdiff` marks without
  colours); `qed diff --patch` reviews a patch without applying it;
  `--format json` gives the change set. Merged state diagrams (removed
  states and transitions kept, transitions marked `+`, `~`, `−`). VS Code:
  **qed: Review the change** (a model since its last commit, or the open
  patch against its model). The documentation book draws Mermaid diagrams
  and shows the refunds review as an example.
- Embedded C: structure members ordered by alignment, widest first (model
  order within a width), so there is no padding between them: the probe's
  state is 18 bytes instead of 20, the sampler's 24 instead of 26, and the
  code is smaller. `scripts/measure-resources.sh` compares the state of the
  generated C and circuit with the least the model needs (bits and bytes),
  with code size, stack and cells (`docs/benchmarks/resources.md`); CI puts
  the table in the job summary. no_std Rust: a list's count is the smallest
  unsigned type that holds the largest list (`u8` here, was `usize`): the
  sampler's state is 24 bytes instead of 28, the probe's 20 instead of 24.
- `qed-bench gate` adds five faults a model can have and still parse:
  comparison reversed, bound moved by one, transition to another state,
  `otherwise` removed, transition removed (88 sites). It also reads parse
  errors (severity `error`), which it ignored. For faults that pass the
  gate it records whether the gate warns and whether a review hazard says
  what changed: all 53 do.
- Review hazards say what changed: a condition with one comparison changed
  is "reversed", "weaker" or "stronger", with both texts (transitions and
  cases of operations, inside quantifiers too); a transition replaced on the
  same event from the same state is "now becomes T instead of S" (it was
  "the event is no longer accepted", which was false).
- `SM.Reachable` gets concrete hints: a state reached only from another
  unreachable state follows from it ("change nothing here"); otherwise the
  one transition whose event is named after the state is named, with its
  target to write.
- `qed fix` repairs a name whose swapped letters make it start in lowercase
  (`lPaced` for `Placed`): it tries the capitalised names of the model within
  two edits and applies the one strictly nearest (two swapped letters count
  as one edit). `qed-bench faults`: every single fault restored; with five
  faults `qed fix` restores 84% → 98%, rounds after it 0.16 → 0.03; no
  wrong fix.
- The parser expects `then` after a comma that follows a transition's target
  or condition, and `initially` after a comma that follows an attribute's
  type (the only words the grammar allows there), so a dropped keyword is
  reported where it belongs and `qed fix` inserts it. `qed-bench faults`:
  dropped keywords restored 53% → 100%; with five faults, shown in the first
  report 85% → 99%, `qed fix` restores 38% → 84%, rounds after `qed fix`
  1.02 → 0.16. No wrong fix.
- `qed trace MODEL [FILE:LINE...]`: the model element a place in generated
  code comes from, and its line in the model; without places, findings of
  gcc, clippy, cppcheck or Verilator read from standard input, each followed
  by `= model: …`. `--coverage` measures the share of code lines traced to
  an element within a class: C 81–100%, SystemVerilog 87%, no_std Rust
  50–87% (its fields and accessors now name their elements).
- no_std Rust: an event keeps its result through `commit(&next)` instead of
  a copy of the state, and each transition sets its state before its
  effects, so transitions that differ only in their target share their code.
  Cortex-M4 code of the sampler 794 → 700 bytes (its C: 668), of the probe
  576 → 524.
- no_std Rust: conditions over a list (`there is`, `for each`, element
  ranges) and sums are plain loops on the list (`any_int`, `all_int`,
  `sum`) instead of iterator adapters, which rustc instantiated once per
  condition: Cortex-M4 code of the sampler 1002 → 794 bytes, of the probe
  672 → 576. The pump's three extra flip-flops are explained: the 3-bit
  `status` output.
- `SM.Exclusive` (a gate warning, proved sound in Lean): two transitions from
  the same state on the same event that may both happen, unless a part of
  each condition excludes the other (opposite comparisons of the same
  calculation, two enumeration values, `there is` against `for each`); a
  transition without a condition rivals any other. The concrete hint adds
  the opposite of a part of the rival's condition. Problems that only follow
  from a range written backwards now say so ("change nothing here") instead
  of proposing a condition no value meets. `qed-bench gate` counts a repair
  only without warnings and reports how many are restored exactly: 34 of 34
  repaired in one round; every error of the benchmark now has a concrete
  hint (backwards ranges 52% → 100%, removed conditions 71% → 100%: a
  calculation without the attribute itself is bounded as a whole).
- The range gate narrows a calculation as a whole: a condition such as
  `if the delivered plus the remaining is at most 5000` bounds that sum where
  the effect uses it (Lean: `known`, `addFact`, proved sound). The concrete
  `R.EffectRange` hint proposes it for a calculation with another attribute.
- Rationale, impact and risk (step 14): reviews name **hazards** first,
  each a sentence with a category (safety, data, interface, behaviour,
  resources) and an icon, found by typed rules per kind of change and
  element, counted, never scored; range changes drawn on a number line.
  `qed diff --impact` (or `--profile P`) generates every profile before and
  after and lists the generated files and lines each changes, and profiles
  that start or stop taking the model. `--because TEXT`: the requester's
  rationale, labelled. `qed diff --format json` is one object: changes,
  hazards, impact, because. Changes are listed most significant first,
  related changes together; changed interface files (WIT, C headers, SQL
  schemas, HTTP API) are named. `qed change --review` puts the request
  first as the labelled rationale.
- The review study: protocol, six tasks whose changes all pass the gate
  (`model/fixtures/study/`, `docs/study/tasks.tsv`), an answer key, and
  `scripts/study-materials.sh`, which writes each task in three conditions
  (text diff, review page, review page with hazards; `QED_HAZARDS=off`)
  and one booklet per Latin-square group.
- The end-to-end check of the generated shop reports its image size,
  memory and request latency (p50/p95/p99) in the CI job summary.
- Speed: the Lean gate decodes and prints JSON with its own module
  (`lean/QedJson.lean`, Lean's core library only) instead of
  `Lean.Data.Json`, and the `self` cartridge generates explicit codecs for
  qed's IR: the gate binary is 6 MB instead of 124 MB and starts in
  milliseconds; `qed check` is 3 to 10 times faster, generation 2.5 to 6
  times (`docs/benchmarks/speed.md`). Canonical JSON unchanged.
  `qed-bench speed`: median time of each qed step per model; CI puts it in
  the job summary.
- Concrete gate hints: for `R.EffectRange` the exact condition that keeps
  the attribute in range (`if the level is at most 80`), for
  `R.RangeEmpty` the bounds in order, for `R.InitialRange` the nearest value
  that fits, computed from the model; also for contracts and event
  parameters. `qed-bench gate`: every site of three gate faults in the
  domain models through the real gate, a literal repairer applying hints as
  written: 34 of 34 repaired in one round with concrete hints, 2 with the
  gate's generic ones (`QED_HINTS=generic`). Reproduced in CI.
- One report of every tool: `qed check MODEL --profile P` (repeatable), the
  MCP `check` tool's `profiles` and `qed change --profile P` add what each
  profile's lowering, platform gate and cartridges refuse (rules
  `Gen.<cartridge>`, `Lower.<profile>`), located in the model, in the same
  report as the gate's. Recorded session `pump-patient`.
- `qed-bench faults`: a fault-injection benchmark without LLM (misspelled
  names and dropped keywords in the example models; an oracle repairer).
  With five faults, rounds fall from 5.0 (first problem only) to 1.44 (all at
  once) and 1.02 after `qed fix`; `qed fix` restores 88% of single-fault
  models and never makes a wrong fix. Results in
  `docs/benchmarks/results/faults.json`, reproduced in CI.
- Library operations (step 11c): an operation with a body of cases
  (`Operation NAME ... gives T:` then `- VALUE if CONDITION`, `- refuses
  if CONDITION`, `- VALUE otherwise`), the first whose condition holds
  deciding. Lean rules `L.Body`, `L.Cover` and `L.Meets`
  (`lean/Qed/Gate/Library.lean`) with the theorem `body_meets`: a body that
  passes the gate meets its contract. The range proofs now also narrow by
  conditions known to be false (`refineFalse`), so each case is proved
  knowing that the cases before it did not apply; body calculations are
  checked for overflow. Embedded C generates a `static` function and no_std
  Rust a private function for each library operation the model calls, with
  no check of the result; the `Library` trait and C declarations list only
  bridges. `qed context` shows bodies only at the full level. New reserved
  word `otherwise`; IR `Operation.cases` and `Case`. no_std Rust writes
  range comparisons with `contains`, as clippy asks. The probe example
  classifies a faulty sensor with library operations.
- Bridges (step 11b): `Operation NAME with P (T) and ... gives T [or refuses].`
  declares an operation of a library by its contract, and a transition calls
  it with `set the X to the result of NAME with (A, B) [or refuse]`. Lean gate
  rules `B.Contract`, `B.Call`, `B.Pre`, `B.Post` and `B.Refusal`
  (`lean/Qed/Gate/Bridges.lean`, with soundness theorems); call arguments are
  also checked for overflow (`R.Overflow`). Patches add, replace and remove
  operations (`Remove operation NAME.`). Embedded C declares one function per
  operation for the integrator; no_std Rust declares a `Library` trait passed
  to the events that call one; both check each result against the contract
  and turn a refusal into the event's refusal. New target construct "a call
  to an operation", refused by SystemVerilog and WIT; services refuse calls
  for now. IR: `Model.operations`, `Transition.calls`, `Parameter.capacity`;
  bounded view: `operations`. Example `model/domain/probe.tuml`, generated
  into `generated/embedded/probe`, with C and Rust behaviour tests.
- Generation of bounded lists and texts (step 11.2). Services: arrays
  (`bigint[]`, `text[]` restricted to an enumeration's values) checked with
  `cardinality`, `varchar(N)`, `Vec`/`String` fields whose sizes, element
  ranges and lengths are checked with the rules, parameters longer than their
  length refused, `add`/`clear` effects; new PSM column fields `maxElements`
  and `maxLength` with the platform rule `P.Column`. Embedded: C stores a list
  as an array and a count, with one static function per sum or quantifier;
  no_std Rust generates a heapless `List<T, N>`; the target construct "a list
  without a maximum" (refused by C and Rust, which now accept bounded lists).
  WebAssembly components return lists as `list<T>`. The bounded view, target
  and platform metamodel changes are the sessions `self-bounded-lists`,
  `self-target-lists`, `self-psm-lists`. New example `model/domain/sampler.tuml`
  with C and Rust behaviour tests. `R.ListFull` now counts every value one
  transition adds.
- Bounded lists and texts in the action language (step 11.1): `list of at
  most N`, `text of at most N characters` (attributes and parameters), `the
  number of the L`, `the sum of the L`, `the length of T`, `T contains U`,
  `there is a X of the L such that …`, `for each X of the L, …`, and the
  effects `add V to the L`, `clear the L`. The metamodel change is recorded as
  the session `model/sessions/self-collections`. The Lean gate gives them a
  semantics (lists in `Env`, sizes in `Fits`) and proves the new rules sound:
  `R.ListFull`, `R.TextLength`, `R.Aggregate`, `R.Length`, `E.UpdateTarget`,
  `E.UpdateType` (`lean/Qed/Gate/Lists.lean`); `R.EffectRange` covers added
  elements.
- qed for coding agents (step 10b): `qed mcp`, an MCP server (tools
  context, grammar, check, apply, review, render, generate, complete; paths
  stay inside the project; instructions sent at start-up); one instructions
  source rendered by `qed agent-files` as a Claude Code skill, `AGENTS.md`
  and `GEMINI.md`; `qed guard`, a hook refusing edits of generated files and
  existing models; a Claude Code plugin and marketplace
  (`/plugin marketplace add Alter-Ego-Eng/qed`), a Gemini CLI extension.
  qed's own repository uses them (`.mcp.json`, `.claude/settings.json`,
  pinned copy via `scripts/pin-qed.sh`).
- Documentation site: `pages` workflow publishing the mdBook to GitHub Pages,
  off until a maintainer enables Pages and sets `QED_PAGES=true`.
- Benchmark harness `qed-bench` (`crates/bench`): runs the change tasks of
  `bench/suite.toml` through `qed change` (recorded patches or any LLM client
  via `--command`), with hidden acceptance checks (elements, events,
  deterministic generation, expected refusals) and per-run metrics; report
  with Wilson intervals. Replay results committed and reproduced in CI;
  `bench` workflow for LLM runs, by hand.
- Packaging: release workflow (archives of `qed` and `qed-check` for Linux,
  macOS and Windows with checksums, smoke-tested; draft release on `v*`
  tags), container image (`Dockerfile`, ghcr.io on tags); `qed` finds the
  gate next to its executable; `qed --help`, `qed --version`. The CLI
  package is now `qed-cli` (crates.io naming scheme).
- Language metamodel `model/self/language.tuml` (generated Rust and Lean
  types): `qed language` computes the words and their roles (opener,
  connector, type word, value) from the grammar; the TextMate grammar and
  the VS Code language settings are generated from it (`--format
  textmate|editor`); the Lean language gate (`--check`, rules `L.Unique`,
  `L.Spelling`, `L.Grammars`, `L.Types`, `L.Values`, proved sound) checks it
  and that the type words are exactly the IR's built-in types. Rust/Lean
  agreement covers it.
- `qed lsp`, a language server (no new dependencies): diagnostics (every
  syntax error as you type, the Lean gate on save), completion from the
  parser's expected sets and the model's names (for patches, of the model
  they name), hover, go to definition, outline, quick fixes (insert the only word allowed;
  nearest name of the right kind; add a new state or attribute). VS Code extension in
  `editors/vscode` (thin client; syntax colouring generated by
  `qed language --format textmate`; "Show the model as a document");
  CI tests it and builds the `.vsix`. Editor guide with Neovim and Helix.
- Roadmap: the action-language evolutions (steps 11 to 11c), each construct
  with its Lean semantics and gate rules: bounded collections and text
  (`for each item of`, `the sum of`, `the number of`, `there is … such
  that`, `the length of`, `contains`; stated maximum sizes, proved like
  ranges); bridges (external operations with typed contracts, bound per
  target to libraries such as serde, checked at every call); library models
  (operations written in the action language, proved against their
  contracts; readers see only the contracts).
- Parser error recovery and expected sets: syntax errors carry what the
  grammar allows at their position (recorded from the parser's own probes at
  the furthest token, so they are exact); the parser resumes at the next
  declaration and `qed check` reports every syntax error at once;
  `tuml::problems` and `tuml::expected_at` (completion at a cursor) for
  editors.
- `model review` workflow: on a pull request that changes a model, one
  comment (updated on each push, also in the job summary) with the review of
  each changed model, sentences and Mermaid diagrams before and after
  (`scripts/review-changes.sh BASE [HEAD]`).
- Formal proofs of the generated SystemVerilog (`scripts/check-formal.sh`,
  in CI): a `` `ifdef FORMAL `` section states, from reset, that ranges, rules
  and enumerated encodings hold, that every narrowing cast is lossless, and
  covers every transition; Yosys and yosys-smtbmc (z3) prove the base case and
  k-induction and reach the covers; a weakened condition must make the proof
  fail (self-test).
- The change loop, `qed change`: a source proposes a patch, the grammar and
  the Lean gate check it, every problem goes back (Markdown report), up to N
  rounds; the model is written only by a patch that passes. Sources: recorded
  patches, any command (JSON on stdin), the Claude Messages API (cached
  prompt, append-only rounds, adaptive thinking, server-side fallback; feature
  `claude`). Transcripts record each round and its tokens; recorded sessions in
  `model/sessions/` replay byte for byte in CI (`scripts/check-sessions.sh`).
- Workspace scaffolding: `qed` command, cartridge API, Lean project, CI.
- Self-hosting seed: IR generated from `model/self/qed.tuml` (Rust, Lean).
- Canonical IR JSON, identical in Rust and Lean; JSON Schema (`qed schema`).
- `.tuml` controlled natural language: deterministic parser, canonical printer,
  error messages with positions (`qed parse`, `qed fmt`).
- `self` cartridge and `qed gen PROFILE [--check]`: qed regenerates its own IR
  (Rust and Lean) from `model/self/qed.tuml`, and CI checks the fixed point.
- Lean verification gate: 15 rules (structure, state machines, expression
  typing), each with a specification, a checker reporting every violation with
  a fix hint, and a soundness proof; `Qed.gate_sound` ties them together.
  `qed check FILE [--json]` runs it. Golden diagnostics in `model/fixtures/gate/`.
- Patches (`.tpatch`) in the model language: `Add:` (merging into existing
  elements), `Replace:`, `Remove`; errors point into the patch and list the
  existing targets. `qed apply MODEL PATCH [--dry-run] [--json]` writes the
  model only if the patch applies and the Lean gate passes.
- `qed grammar model|patch --format ebnf|gbnf|lark [--vocabulary MODEL]`:
  grammars for constrained decoding from one definition; with a vocabulary,
  patch targets are restricted to the model's elements. CI checks the Lark
  export against every model, patch and documentation example.
- Markdown presentation in models and patches is layout for the lexer:
  heading markers, `*` bullets, emphasis and code markers around words.
  Markers inside a word, unbalanced or stray markers are errors with exact
  positions; `qed fmt` removes the decoration.
- Descriptions: free Markdown text on every element (`>` lines), kept
  verbatim and ignored by the gate. `qed fmt` prints them canonically, using
  one-item-per-line states and values when needed. Patches add or replace
  them. The grammar exports describe them, and the `self` cartridge turns
  them into Rust and Lean doc comments, through shared escaping helpers
  (`qed_cartridge_api::doc`).
- `qed context MODEL --detail structure|summary|full`: the model as an LLM
  should see it, with no descriptions, their first sentence, or all of them.
- Cartridges for deployment profiles (`qed gen local|cloud --model MODEL
  [--out DIR]`, gates included): `sql-postgres` (schema with comments from
  descriptions), `rust-axum` (a complete service: domain types, rules and
  life cycles as pure Rust; CRUD and event routes; static-token or OIDC
  authentication; JSON logs; OTLP traces and metrics; schema creation),
  `deploy-compose` (Compose, collector, generated secrets) and `deploy-k8s`
  (Deployment, Service, autoscaler, disruption budget, network policy, TLS
  Ingress). Generated Rust is rustfmt- and clippy-clean; CI builds every
  model's service and runs the shop end to end with Docker Compose.
- `qed_cartridge_api::rust`: Rust names and expression translation shared by
  the `self` and `rust-axum` cartridges (toward qed generating its own crates).
- Platform model: reserved CPU and memory per service replica (profile keys
  `cpu_millicores`, `memory_mebibytes`); OTLP goes over HTTP (port 4318).
- MDA lowering (`qed-mda`, `qed lower MODEL --profile local|cloud`): a domain
  model becomes a platform-specific model (PSM) with tables, columns, keys
  and comments, an API (CRUD plus one operation per state-machine event),
  security, observability, scaling and deployment components. Typed profiles
  reject unknown keys.
- PSM metamodel `model/self/psm.tuml`, generated into Rust and Lean by the
  `self` cartridge, which now generates every model a profile lists. Rust and
  Lean agree on PSM JSON. `qed schema --platform` prints its JSON Schema.
- Lean platform gate: 8 rules (`P.Auth`, `P.SecretValue`, `P.SecretRef`,
  `P.Tls`, `P.Route`, `P.PrimaryKey`, `P.ForeignKey`, `P.Replicas`) with
  `platform_gate_sound`. `qed lower` runs it on every result, and
  `qed check FILE.psm.json` runs it on any PSM. Review page of a PSM
  (`--format markdown`) with an entity-relationship diagram.
- Gate diagnostics carry source locations: `file:line:column` of the element
  in the model, or in the patch that wrote it (`tuml::parse_located`,
  `tuml::apply_located`). `qed check` and `qed apply` take
  `--format text|json|markdown`; the Markdown report quotes the offending
  line (a rule with its condition).
- Review projections (`qed-review` crate), as Markdown pages with Mermaid diagrams:
  - `qed render MODEL`: a documentation page with a class diagram,
    description tooltips, state diagrams and every description;
  - `qed diff OLD NEW [--json]`: a review page listing each changed element
    in the language, with class and state diagrams before and after and the
    changes highlighted;
  - `qed apply --review FILE`: writes the review page of a patch.

  Model text is escaped for Mermaid and Markdown. Committed example pages
  live in `model/review/`, and CI renders every diagram with mermaid-cli.
- Integer ranges and initial values in the language:
  `- rate: integer from 0 to 1200, initially 0`, and ranges on event
  parameters (`with dose (integer from 1 to 100)`). New metamodel element
  `Range`; `Attribute` gains `range` and `initial`, `Parameter` gains `range`
  (IR JSON: new fields, `null` when absent). Grammar exports updated.
- Lean range rules with soundness proofs (`Qed.Gate.Ranges`): `R.RangeType`,
  `R.RangeEmpty`, `R.InitialType`, `R.InitialRange`, `R.EffectRange` (every
  effect keeps a ranged attribute within its range, using the ranges of what
  it reads and the comparisons of the transition's condition) and
  `R.Overflow` (no intermediate result leaves 32-bit integers). They are
  stated over an evaluator of expressions; interval arithmetic, including
  signed multiplication, is proved correct. The gate now has 22 rules.
- `embedded` profile and `c-embedded` cartridge: C11 for microcontrollers,
  written with MISRA C:2012 in mind: fixed-width types chosen from the ranges,
  no heap, status codes, transactional events, traceability comments with
  model ids. Unsafe models (integers without ranges, values without initial
  values, decimals, text, references) are refused with the element at fault.
  Profiles without a `[deployment]` section generate from the checked model
  alone (`generated/<profile>/<model>/<cartridge>/`).
- Example model `model/domain/pump.tuml`: an infusion pump controller, with
  its generated C committed and a hand-written C behaviour test. CI compiles
  it with strict warnings, runs the test and the cppcheck MISRA checker
  (`scripts/check-embedded.sh`).
- The `rust-axum` cartridge honours ranges and initial values: out-of-range
  values break a rule (`422`), out-of-range parameters refuse the event, and
  absent fields of a new object take their initial values.

- `hardware` profile and `verilog` cartridge: synthesisable SystemVerilog
  (a package of enumerations, one module per class) with registers exactly
  as wide as the ranges, one event per clock cycle with range-checked
  parameters, transactional updates with a status output, and ranges and
  rules as SystemVerilog assertions. The pump's RTL is committed; CI lints it
  with Verilator `-Wall`, simulates a hand-written testbench and synthesises
  it with Yosys (`scripts/check-hardware.sh`).
- The bounded view of fixed-size cartridges is generated from
  `model/self/bounded.tuml` (AndroMDA-style metafacade shape, hand-written
  logic); `qed view MODEL --target NAME` prints it (`qed schema --view`), and
  Rust and Lean agree on its JSON. What a target cannot store is stated in its
  target model (`Refused:`), and refusals use that text; the target gate
  requires fixed-width targets to refuse unranged integers and wide ranges
  (`T.Refuses`). Unbounded storage and prefix-and-suffix escapes for the new
  Lean target model, which the `self` cartridge now uses to escape Lean
  keywords (`«class»`): a latent bug the bounded metamodel revealed.
- `wasm-tools` checks of the component: valid, imports nothing, exports
  exactly the generated interface.
- Target models (`model/targets/{c,rust,systemverilog,wit}.tuml`): the
  conventions of each target language in controlled natural language (the
  first type that holds a range, reserved words and their escape, statuses by
  meaning), instances of the new metamodel `model/self/target.tuml`. `qed
  fmt`, `parse`, `check`, `grammar target` and `schema --target` support
  them. The Lean target gate (`T.TypeRange`, `T.Covers`, `T.Exact`,
  `T.Unique`, `T.Escape`, `T.Outcomes`) checks them, with `choose_sound` and
  `choose_total`; every cartridge now reads its tables from them, with
  byte-identical output.
- `rust-no-std` cartridge (in the `embedded` and `wasm` profiles): a
  `#![no_std]`, `#![forbid(unsafe_code)]` crate with private fields of the
  smallest type for each range, `Result<(), Refusal>` events that change
  nothing when refused, `i32` calculations and `TryFrom` conversions that the
  gate proves safe. rustfmt- and `clippy::pedantic`-clean; a hand-written test
  with a 100,000-event random walk; builds for `thumbv7em-none-eabihf`.
- `wasm` profile and `wasm-component` cartridge: a WIT interface generated
  from the model (enums, one resource per class, events returning
  `result<_, refusal>`, model descriptions as documentation) and a `no_std`
  wrapper around the same core. The pump component is about 16 KB and imports
  nothing; CI runs it in a wasmtime host with an empty linker
  (`scripts/check-wasm.sh`).
- `qed_cartridge_api::bounded`: the bounded view of a model shared by the C
  and SystemVerilog cartridges, with the same refusals for both.

### Changed
- Rule names in generated messages are written in the model's words
  (`rule "non negative total"`).
- Gate rule `S.Identifier`: every name in the IR is an identifier (16 rules).
- Research notes on the standards
  (`docs/research/notes/executable_uml_and_standards.md`).
- Metamodel: diagnostics carry an optional `hint` (changed in
  `model/self/qed.tuml` and regenerated by qed itself).
- Paper draft (`docs/paper/qed.tex`, pdflatex) with a bibliography taken from
  the research notes.
- Documentation: user guide, tutorial, reference, research bibliography, paper notes.

