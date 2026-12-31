# Design systems and user interfaces (step 51)

Asked by the maintainer on 2026-12-18.

A generated interface should be ergonomic and good to look at, not merely
correct. Teams already state what good looks like in a **design system**:
tokens (colours, type scale, spacing, radii, elevation, motion),
components with their variants and states, layout rules, and accessibility
rules. qed should lift a whole design system into a model, couple it with
the interaction flows of each use case (IFML names, step 42b), and generate
interfaces in current front-end frameworks that follow the system by
construction.

## What the model states

- **A design system metamodel** (`model/self/design.tuml`). A design
  system is written as instances (step 38a):
  - tokens, with types (colour, dimension, font, duration, shadow) and
    aliases;
  - themes: light, dark and high contrast;
  - breakpoints;
  - components, with their parts, variants, sizes and states (hover,
    focus, disabled, error, loading);
  - patterns: forms, lists and tables, navigation, empty and error
    states.
  The W3C Design Tokens Community Group format is the exchange format.
- **Interaction flows** (step 42b). Each use case gets a state chart of
  screens, with IFML's view containers, view components, events, actions
  and navigation flows. Views come from the domain model by default: lists,
  details, and forms whose controls, ranges, lengths and enumerations
  match the services' validation. The model only overrides what differs.
- **The coupling.** A mapping states which component renders which kind of
  view or control: an enumeration with at most five values becomes a
  segmented control, more becomes a select; a measure becomes a number
  field with its unit (step 48); a list of objects becomes a table, or
  cards on narrow screens. The mapping is written once per design system,
  with defaults. A view overrides it by name.

## What the gate checks

What can be decided is checked, not left to taste:
- **Accessibility (WCAG 2.2).**
  - The contrast ratio of every text and background pair a theme
    produces, computed from the tokens.
  - Target sizes, and focus visible in every component state.
  - Every control has a label, and every error message is tied to its
    field.
  - Keyboard reachability follows from the state chart: every flow can
    be completed without a pointer.
- **Consistency.** Every dimension comes from the spacing and type scales.
  No colour is used outside the tokens. Every component state the flows
  can reach is designed: a form that can fail has an error state, and a
  list that can be empty has an empty state.
- **Flows.** Every view is reachable, every flow ends, and every form can
  submit a valid object (step 42b). Destructive actions ask for
  confirmation or can be undone.
- **Layout.** Each breakpoint has a layout. Reading order matches visual
  order. Text with its longest translation and its largest values (from
  lengths and ranges) still fits.

What cannot be decided (aesthetic quality) is helped, not claimed:
- patterns that follow published guidelines: hierarchy, alignment to a
  grid, density;
- screenshots of every screen and state at every breakpoint and theme, in
  the review page, before and after a change;
- visual regression tests in CI;
- a heuristic review of the screenshots (Nielsen's heuristics), recorded as
  hints, never as gate failures.

## Lifting a design system

Lifting starts from what teams already have, read deterministically
(step 18):
- token files (DTCG JSON, Style Dictionary);
- CSS custom properties, and Tailwind configuration;
- component libraries through their stories (Storybook: components,
  arguments, variants);
- exports from design tools (Figma variables and components exported to
  files, never read through an account).

What cannot be read with certainty is kept as marked assumptions for a
person to confirm. Published systems (Material, Fluent, Carbon, GOV.UK,
USWDS) are worth lifting as examples. Only their names and the lifted
models would be committed, under their licences; their documents never
are.

## Reverse engineering an existing interface

Many interfaces were never built from a design system, or have drifted from
the one they had. qed should read an existing interface, find its flaws, and
propose a coherent design system that fixes them. What it finds goes through
the same patches and gate as everything else.

- **Reading the interface.** The running application is explored by a
  browser driven deterministically (Playwright), from its routes, links and
  forms, with the data and accounts the team provides. For each screen and
  state, qed records:
  - the accessibility tree;
  - the computed styles;
  - the layout boxes;
  - screenshots at each breakpoint and theme.
  The source code (CSS, Tailwind classes, component files, stories) is read
  where available (step 18), so each finding points to its code.
  Exploration stays within the hosts and paths the team names.
- **Recovering the system that is there.** Values that occur are
  clustered into candidate tokens:
  - colours, by perceptual distance (OKLCH);
  - font sizes and line heights, fitted to a type scale;
  - spacings, fitted to a base unit;
  - radii and shadows.
  Repeated subtrees with the same structure and styles become components;
  their differences become variants and states. Each screen becomes a view
  in an interaction flow (42b), with the navigation observed between
  screens. Everything recovered is an instance of the design system
  metamodel, marked as lifted, with how sure qed is and where it was seen.
- **Flaws, as diagnostics.** The gate's checks run on the recovered model:
  - contrast failures and missing labels (WCAG 2.2);
  - focus that is lost or invisible;
  - parts that cannot be reached with the keyboard;
  - targets too small;
  - flows that dead-end;
  - states that are never designed (no empty or error state);
  - near-duplicates: 14 greys where 5 would do, 3.5 px where the scale
    says 4, two buttons that differ only by accident.
  Each diagnostic names its screen, element and rule, with a screenshot
  crop. As in step 13, a deterministic fix comes with it, for example
  "use `grey-600`, contrast 4.8:1" or "merge into `Button/secondary`".
- **A coherent design system, proposed.** From the clusters and the fixes,
  qed proposes one design system: tokens snapped to scales, colours
  adjusted to pass contrast in every theme while staying as close as
  possible to the originals, components merged, and missing states added.
  The proposal is a patch through the gate. Its review shows every screen
  before and after, with the accessibility results side by side, and
  people accept or change it piece by piece.
- **Back into the code.** From the accepted system, qed either generates
  the interface (above), or writes the fixes into the existing code as
  diffs: token files, CSS variables, class names and component props. Those
  diffs are checked by re-exploring the application and comparing
  screenshots, as edits are lifted in step 26.
- **Hints, not verdicts, on taste.** Alignment, rhythm, hierarchy and
  density are reported as hints with their measure (for example, "12
  left edges within 3 px of each other on this screen"). They never fail
  the gate.

## What each target gets

Cartridges print the interface from the flows, the views and the design
system:
- a TypeScript front end, with the state charts as XState machines, a
  typed client from the OpenAPI description (step 39), and components from
  the team's library (React, Vue or Svelte; web components for neutrality);
- server-rendered pages from `rust-axum`, with progressive enhancement;
- tokens as CSS custom properties, or as the framework's theme;
- tests: Playwright runs that follow each state chart, accessibility
  checks (axe) on every state, and visual snapshots.

Native mobile and desktop come later, from the same models.

## Order of work

1. The design system metamodel, and tokens lifted from DTCG and CSS, with
   the contrast and scale checks in the gate.
2. Interaction flows per use case (42b), with views derived from classes.
3. The coupling of components to views and controls, and its defaults.
4. A first front-end cartridge with Playwright, axe and screenshot tests;
   screenshots in the review page.
5. Lifting components from Storybook and design-tool exports; a second
   framework.
6. Reverse engineering of existing interfaces: exploration, recovered
   tokens and components, flaws as diagnostics with fixes, a proposed
   coherent design system, and fixes written back into the code.

## A first web application (2026-12-27)

Asked by the maintainer for two projects that build on qed, ink among them. Both need the same
thing first: **screens and flows over a versioned document changed by a closed set of typed
commands**. Somebody selects elements, in a table or in a view of their own; fills in a command;
the server runs it; the new version comes back with what it touched. Around it: who may do what,
jobs with progress, histories with reasons.

- **51a. The application model** (`model/self/application.tuml`, with IFML's names): screens with
  their parts, flows as state machines, what each part shows (queries, documents, results), what
  it does (events of the model, operations of a service), and for whom (actors and rights as the
  model has them).
- **51b. View components from outside.** A component is declared: typed inputs, events and
  commands, and nothing of how it draws. The generated page mounts it; its types are generated for
  whoever writes it; what it sends is checked at run time. A drawing, a map or a scene in 3D
  is such a component, and stays with who wrote it.
- **51c. Services from outside.** Operations of a service described by OpenAPI or JSON Schema, lifted
  into the model as contracts, with a typed client; only those that the application uses.
- **51d. The web cartridge:** a transformation and the printing grammar of TypeScript that `typescript-types`
  brought (step 56c). Accessible by construction, tokens from a design system as CSS, a strict content
  security policy, no script from elsewhere. Tests of each flow in a browser.

- **51e. A view in three dimensions.** A component of qed's own, open like the rest, behind the boundary of
  51b: rendering, camera, picking, showing and hiding by group, opacity, section planes and boxes,
  measuring, pins, a view fitted to what is chosen. It knows meshes, identifiers, groups and scalar
  fields, and nothing of what they stand for; layers that do register on it. Written by hand on a
  library with a permissive licence; its contract is a model, its types generated.
  *Considered on 2026-12-27.* A declarative scene graph (X3D 4 with X3DOM or X_ITE; three.js as elements of
  React or Vue with react-three-fiber or TresJS) describes a scene object by object. That reads well for
  scenes of tens or hundreds of objects. Here one mesh holds thousands of elements, drawn in few calls, and what a
  person wants to describe (what is shown, selected, coloured, cut) is already the contract, which is
  declarative. So the component stays on three.js alone, for any framework. Standards come in at the edges:
  **glTF** to read and write geometry, with the identifiers of elements (`EXT_mesh_features`), and **X3D 4**
  as an export for archives and other viewers if somebody asks, both by transformations.

- **51f. IFML, as far as it carries.** The application model takes IFML's concepts and names, and a page
  says construct by construct what is covered, as is done for fUML and Alf: view containers (landmark, default,
  alternatives) and components (list, details, form), events, actions, navigation and data flows,
  parameter bindings, activation conditions, contexts. What qed adds is said as an addition: behaviour as state
  machines that the gate checks, a closed set of typed commands on a versioned document, components
  from outside, rights. Written in sentences; the IFML diagram is a projection in the review pages.
  An export for IFML tools when somebody needs one.

## Progress

- 2026-12-18: planned, then extended the same day with reverse engineering
  of existing interfaces. Depends on use cases (36), exposure (39), state
  charts for interfaces (42b) and measures (48).
- 2026-12-24: design tokens lifted from DTCG files (`qed lift --tokens`,
  [Design tokens](../guide/design-tokens.md)): a model of instances of the
  design classes (`model/fixtures/design.tuml`, to move to
  `model/self/design.tuml` through a recorded patch session), with checks
  for aliases, cycles, types, colours and the WCAG 2.2 contrast of the text
  and background pairs a file declares under `$extensions` /
  `org.qedra.contrast`, in every theme. The checks run in Rust for now; the
  gate re-checks each pair's ratio (`I.Rule`). Open: the `DT.*` rules in the
  catalogue, a Lean token checker, CSS and Style Dictionary input, scales.
- 2026-12-27: a first web application, 51a to 51d and the names of 51f ([Web
  applications](../guide/web-applications.md), [IFML](../reference/ifml.md)). Done: the metamodel
  `model/self/application.tuml` with IFML's names, its flow a state machine the gate checks; the
  cartridge `web-app` (one transformation to the TypeScript metamodel, no markup generated, a runtime
  in React the same for every application); components from outside declared by three classes and checked while
  they run; operations and types lifted from OpenAPI 3.1 and JSON Schema (`qed lift --openapi`), and
  services with a JSON of their own; tokens as CSS, every pair the page draws checked for contrast; the
  example `model/fixtures/application`, followed in a browser by `scripts/check-web-app.sh`.
  Since 2026-12-31 a screen also shows results computed for the version, which may come later than it
  (`AnswerView`), and colours the elements by one of their numbers.
  Left, in the order the two projects need it:
  - long jobs with progress and cancel (a flow of their own on a screen, once composite states are in);
  - controls for lists, moments and a second element of a command, and fields prefilled from what is
    selected;
  - filters by a value of their own (a range, a choice) and a search in what an operation answers (words over the elements of a list are done:
    `ElementSearch`, 2026-12-28);
  - comments pinned to an element, two versions side by side, uploads and downloads;
  - screens in screens, dialogs, landmarks, activation conditions on data;
  - the flow's screens beside the domain diagram, and the IFML diagram, in the review;
  - `[web]` in the profile metamodel; the `DT.*` checks in the Lean gate (above);
  - types that two packages share: each generated package brands its own, so a component in a package of its
    own is not typed by the application's. One published package for the types of a contract, imported by both, or
    brands named after the model instead of a symbol of the package, would do it.
- 2026-12-27: a view in three dimensions (51e), `components/scene`, a package of its own that is
  published with 0.3.0 ([guide](../guide/scene.md)): layers of meshes, instances, segments, points and
  labels; turning, moving and coming closer with a mouse, fingers and keys; picking by trees
  that a worker builds; groups shown, hidden and faded; planes and a box that cut, with solids
  filled where they are closed; fields in colours; selection by rectangle, distances and
  clearances, pins, viewpoints, pictures. Its contract is a model
  (`components/scene/contract/scene.tuml`), and `sceneComponent` mounts it in an application's own
  types (51b). Left: a reader of glTF files (GLB; identifiers from `EXT_mesh_features` and
  `EXT_structural_metadata`, else from the names of nodes; no decoder in WebAssembly); walking and
  flying through; levels of detail; moving the sides of the box by hand; loading in parts with
  checksums and progress; the frame rate on real graphics cards.
- 2026-12-28: what a first real application asked for (51a to 51e). Services: operations by `GET`, values in
  a path and a query, opaque versions, roles team by team, a change answered by a receipt, what is still being made
  asked for again; `qed lift --openapi` reads parameters and `GET`. Screens: one large view with panels that fold
  (`middle`), groupings with names and order of their own, commands that fit what is selected, why nobody can change
  a version, values of the version itself, words for what a name says badly. Components: a worker under trusted types
  (`host.worker`), `host.busy`, and the view in three dimensions mounted in the example with a contract of its
  own, tested in a browser. Left besides the list above: fields filled in from the element selected; the size of the
  side columns; a comparison of a drawing before and after a change.
