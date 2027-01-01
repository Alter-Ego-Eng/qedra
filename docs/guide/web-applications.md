# Web applications

`qed gen web` writes an interactive web application from a model: screens over a **versioned
document that people change by a few typed commands**. Somebody signs in, opens a document, selects
elements in a table, an outline or a view of the team's own, fills in a command, says why, and sees the
new version, what it touched and the history. All rules and all computation stay with the service; the
page shows, selects and asks.

The result is a folder of static files in strict TypeScript, for the application's own domain. It is a
first version (roadmap step 51): [what it does not do yet](#limits) is at the end.

```text
qed check model/fixtures/application/house-planner.tuml
qed gen web --model model/fixtures/application/house-planner.tuml
# writes generated/web/house_planner/web-app/
cd generated/web/house_planner/web-app && npm ci --ignore-scripts && npm run build
# dist/: the files to serve
```

## What a team writes

| File | What | Who else writes it |
| --- | --- | --- |
| `model/plans.tuml` | the data: what the service takes and answers, the commands | lifted from [OpenAPI](#a-service-described-by-openapi), if the service has it |
| `model/planner.tuml` | the application: its flow, screens and components | |
| `web/outside.ts` | the team's view components and other languages; `{ components: {} }` if none | |
| `profiles/web.toml` | where `outside.ts` is, and under which path the files are served (`served_at = "/plans/"`; none: beside the page) | |
| `model/tokens.tuml` | optional: colours, spaces and sizes | lifted from [design tokens](design-tokens.md) |

The example of this page is whole in
[`model/fixtures/application/`](../../model/fixtures/application/): plans of houses, with two
components from outside: a drawing in SVG, and the house in three dimensions.

## The data

The classes of the objects that go to the service and come back. JSON is that of qed's
[types](types-in-typescript.md#json): names in snake case, the kind of an object under `kind`. The
commands are the kinds of one abstract class: that is the closed set.

```tuml
Model Rooms, version 1.

A Room has:
  - id: identifier
  - name: text of at least 1 and at most 40 characters
  - width: measure in centimetres from 100 to 1500

A Change is abstract.
> What may be done to a plan.

A WidenRoom is a kind of Change and has:
> Moves the east wall of a room.
  - room: reference to Room
  - by: measure in centimetres from 1 to 300
    > How far the wall moves.

A ChangeRequest has:
  - plan: identifier
  - base: integer from 1 to 100000
    > The version the change was made for.
  - change: Change
  - reason: text of at least 3 and at most 200 characters

A PlanVersion has:
  - plan: identifier
  - version: integer from 1 to 100000
  - rooms: list of Room
  - touched: list of references to Room
```

A form is made from the class of its command: `by` becomes a field with its unit, its range
and its description, and what somebody writes is checked before it is sent. The service checks again.

## The application

An application is **instances** of the classes of [`Application`](../../model/self/application.tuml),
which qed brings, as it brings those of [ownership](ownership.md): there is no file to copy. We chose
instances over sentences of their own because each says one thing on one line, and patches, diffs, the
gate and the editor work on them already. Only the flow has sentences, those of any
[state machine](language.md#state-machines):

```text
Model HousePlanner, version 1, uses Application and HousePlans.

A Visit has no attributes.

State machine Flow for a Visit:
  - states: SigningIn (initial), Choosing, Editing
  - on signed in, SigningIn becomes Choosing
  - on open plan, Choosing becomes Editing
  - on leave, Editing becomes Choosing
  - on sign out, Choosing becomes SigningIn
  - on sign out, Editing becomes SigningIn

A Viewer is an actor.
A Drafter is an actor and a kind of Viewer.

The WebApplication Planner has:
  - title: "House plans"
  - flow: "Visit"
  - service: PlanService
  - documents: Plan
  - outside components: PlanView
  - screens: SignInScreen, PlansScreen and PlanScreen

The VersionedDocument Plan has:
  - opens: OpenPlan
  - changes: ChangePlan
  - undoes: UndoPlan
  - watches: LatestPlan
  - document: "plan"
  - version: "version"
  - base: "base"
  - command: "change"
  - reason: "reason"
  - touched: "touched"
  - elements: Rooms

The ElementList Rooms has:
  - list: "rooms"
  - label: "name"
  - groupings: Floors and Uses

The ElementGrouping Floors has:
  - value: "floor"

The ViewContainer PlanScreen has:
  - state: "Editing"
  - title: "Plan"
  - document: Plan
  - components: Outline, Drawing, RoomTable, Inspector, Widen, InWords and Versions
  - middle: Drawing and RoomTable
  - flows: BackToPlans and LeaveFromPlan

The CommandForm Widen has:
  - title: "Widen the room"
  - seen by: "Drafter"
  - command: "WidenRoom"
  - about: "room"
  - elements: Rooms
  - telling: "use"
  - fits: "Living" and "Bedroom"
  - folded: true
  - button: "Widen"
```

Texts in quotes name a class (`"WidenRoom"`), or a value of one in the words of the model (`"room"`).
The names of the parts are those of OMG's IFML: [what is covered](../reference/ifml.md).

| Part of a screen | Shows or does |
| --- | --- |
| `SignInForm` | asks for an address; the service sends a link |
| `ResultList` | a table of what an operation answers; choosing a row can `open` a document |
| `ElementTable` | elements of the document in a table, selected there |
| `ElementSearch` | a box of words; the elements that lack one are left out of every list and drawing of the [screen](#search) |
| `OutlineList` | the elements by [group](#groups), and by groups within them; each group shown or hidden |
| `DetailsView` | the values of what is selected, or those named under `values`; what an element does not have is left out |
| `VersionView` | values of the version itself: what holds for all of it, what is not in it |
| `AnswerView` | what an operation answers about the version shown, which may [come later](#results-of-a-version): notes, values, tables |
| `CommandForm` | one command for what is selected, with its reason |
| `WordsForm` | a command in somebody's own words, which the service turns into a typed one to confirm |
| `SettingsForm` | values kept beside the document for all its versions, [given one by one](#values-kept-for-all-versions) |
| `EntriesForm` | entries kept beside the document by their names, such as materials, [each as a whole](#entries-kept-by-name) |
| `StackForm` | ordered lists kept beside the document, such as the layers of a wall, [one thing at a time](#ordered-lists) |
| `HistoryList` | the versions, by whom and why, and undo |
| `OutsideView` | a [component from outside](#a-component-from-outside) |

**One selection** is shared by the whole screen, whoever makes it. **A newer version** saved by
somebody else is noticed (`watches`, every 20 seconds and when the window is looked at again), and a command
made for an old one is refused by the service and never sent again by itself: what was written stays in
the form.

### One large view, and panels

`middle` names the components that get the room of the window, the first of them the most: a
drawing, a map, a scene. The components written before them stand at the start as panels, those after them at
the end, each a title that opens and closes; `folded: true` starts closed. On a narrow window all are
below the view: what is selected and its commands first, then the lists, closed until somebody opens them. A screen without `middle` has its parts side by side.
While a document is loading, its places are already there, so nothing moves.

### Groups

An `ElementGrouping` says a way to list elements together, by a value of each. The groups are the
values there are, or the objects of a `list` of the version, in their order, with a name (`label`) and
whether each is `shown` at first. An `OutlineList` takes one grouping or several, the second within the
first: floors, and uses within them. With `naming: false` it has the groups alone, with how many elements
each has. An element is hidden when one of its groups is, whichever list hid it. What somebody selects in the
view is opened and brought into sight in the list. A grouping with one group tells nothing: it is passed over,
and an outline of groups alone is left out where another one begins with the same groups.

A file may give one name to many elements. `differences` lists values that tell them apart: they are added, in
that order, until the names differ (*Window, 1200 mm*), and where nothing does a number is (*Window (2)*). An element
has that name in every list, in its details and in the forms.

```text
The ElementList Rooms has:
  - list: "rooms"
  - label: "name"
  - differences: "width" and "use"
```

### Search

An `ElementSearch` is a box where somebody types words. An element is shown only if it has every
one of them, in its name or in the values the list says are `searched`; capitals and accents are not told
apart. A value that is a group is looked for by the name of the group, one of a choice by the words the page
has for it. What is left out is left out everywhere: in the tables, in the outlines, and in a drawing that takes
the elements hidden (`hidden` of an outside view), so what somebody sees in one is what they see in the others. The
box says how many match, or that none has the words; nothing selected is unselected by it.

```text
The ElementList Rooms has:
  - list: "rooms"
  - label: "name"
  - searched: "use" and "floor"

The ElementSearch Find has:
  - title: "Find a room"
  - elements: Rooms
```

### Commands that fit

With `telling` and `fits`, the form of a command is there only while what is selected is something it
is for: a window can be widened, a room renamed. Until something fits, the page says so. When nobody can
change the version, its value under `locked` says why, in the place of the commands; when the person may
not, the page says that instead.

### What is still being made

Something slow may follow a change: a drawing, a check. A `VersionNote` is a sentence shown as long as a value
of the version is one of some (`among`; `"true"` for a value that is true or false); with `asks again: true`
the page opens the same version again, after longer and longer pauses and only while it is looked at, until
the value is another:

```text
The VersionNote BeingDrawn has:
  - value: "stage"
  - among: "Drawing"
  - says: "The picture of this version is still being drawn."
  - asks again: true
```

### Results of a version

What is computed for a version may come long after it. An `AnswerView` asks its operation for the version
shown, asks again while one of its notes `asks again`, and once more when the version changes. What was
answered for another version is never shown.

```text
The AnswerView Figures has:
  - title: "Heating"
  - loads: ReadFigures
  - notes: BeingReckoned and NotReckonedYet
  - values: "why"
  - tables: WholeHouse, ByRoom and OfTheChange

The AnswerTable OfTheChange has:
  - title: "What the last change did"
  - inside: "change"
  - list: "rooms"
  - columns: NameOfChanged, HeatingBefore, HeatingAfter and HeatingDifference
  - elements: Rooms
  - empty: "It changed no figure."

The AnswerColumn HeatingBefore has:
  - inside: "heating"
  - value: "earlier"
  - title: "Before"
```

- The operation takes the document by the name the document gives it and, if it has a value of that name, the
  version.
- `inside` is a value that holds an object: that of a table is in the answer, that of a column in the row. A
  table without a `list` has one row, that object. Where the object is absent, the table is not
  there, or the cell is empty: no result is never shown as zero. A column without a value in any row is
  left out, and so is a table that has only names left.
- With a `button`, the operation is asked only when somebody presses it, after the values it `asks` for: for
  what takes long or is seldom wanted. `file` names the value that is the address of a file; the page offers it
  under the rest of the answer, so that what to look at in it is read first, and only when the address is at the
  service itself:

  ```text
  The AnswerView SheetToTake has:
    - title: "The plan as a file"
    - loads: DrawSheet
    - button: "Draw it"
    - asks: "paper"
    - tables: LookAt
    - file: "address"
  ```
- A column or a colour may have a `condition`, a value beside it, or else of the row, that is true or false:
  where it is false, the number says nothing, so the element has no colour and the cell says `instead`, such
  as "Not heated" for a zero that is not a good result. `closing` names lists of text shown folded, after the
  tables.
- A column's `decimals` are how many a decimal is shown with, since a service may send every digit it computed.
- With `elements`, each row is about an element of the document, found by the `key` of the row. The first
  column is a button that selects it, in every list and drawing of the screen.

Elements can be **coloured by a number** of such a table: an `AnswerColour` under `colours`. Somebody chooses
one, or none, as at first:

```text
The AnswerColour HeatingPerArea has:
  - title: "Heating by floor area"
  - unit: "kWh/m²"
  - table: ByRoom
  - inside: "warmth"
  - value: "heating"
  - per: "area"
```

- With `per`, the number is divided by another of the same object. Where a number is absent, or `per` is zero, the
  element has no value. A number that no element has is not offered.
- The page has five steps of even lightness between the least and the greatest, told apart without seeing
  hues, and says beside the choice what each stands for, and that an element may have no value.
- A drawing takes the colours by the input that its `OutsideView` calls `coloured`: a list of objects with an
  `element` and its `colour` (`#rrggbb`). The list is empty while nothing is chosen, and elements without a value
  are not in it. So all the drawings of a screen, and the legend, agree.

### Values kept for all versions

What a calculation is to assume (the temperature kept inside, the place whose weather is used) belongs to
the document, not to one version of it. A `SettingsForm` holds such values:

```text
The SettingsForm ReckonedWith has:
  - title: "What the heating is reckoned with"
  - loads: ReadAssumptions
  - holds: "assumptions"
  - state: "state"
  - saves: SetAssumptions
  - given: "assumptions"
  - told: "done"
  - values: "inside", "weather" and "cooled"
  - button: "Keep"
```

- `loads` answers an object with the values (`holds`) and which `state` of them it is. `saves` takes an object
  of the same values (`given`), and the state they were read in under the name that the document gives to `base`.
- Only what somebody changed is sent. **A value left out of the JSON stays, and `null` takes one back**: a control
  that is emptied sends `null`. So every value is optional in what `saves` takes.
- When somebody else was first, the service refuses with the document's `outdated status`. The page then shows what
  is kept now, keeps what was written over it, and says so.
- After a change, every `AnswerView` of the screen is asked again: its answer rests on these values.
- **A list of elements** is ticked: a value that is a list of texts, each the key of an element, has a `SettingsPick`
  that says of which `ElementList`, and with `telling` and `fits` which of them may be ticked. An element that is
  kept and not in the version shown is there by its key, and can be left out. With none ticked, `null` is sent.

  ```text
  The SettingsPick WarmRooms has:
    - value: "warm rooms"
    - elements: Rooms
    - telling: "use"
    - fits: "Living", "Kitchen", "Bedroom" and "Bath"
  ```

- Whoever may not change the document reads the values. An optional true or false is a choice of three: yes, no,
  or not said.

### Entries kept by name

The materials of a house, each with its numbers, are a list that grows. An `EntriesForm` keeps one entry at a time:

```text
The EntriesForm MadeOf has:
  - title: "What the walls are made of"
  - loads: ReadAssumptions
  - holds: "assumptions"
  - state: "state"
  - list: "materials"
  - key: "name"
  - saves: SetMaterial
  - entry: "material"
  - told: "done"
  - values: "conductivity" and "density"
  - button: "Keep the material"
  - missing: AskedByTheFigures

The MissingEntry AskedByTheFigures has:
  - view: Figures
  - list: "questions"
  - value: "about"
  - after: "materials."
```

- Somebody chooses a name that is kept or asked for, or writes another. The controls then hold what is kept under it.
- `saves` takes the name (`entry`) and **all** the `values` of that entry, not only those that changed. With none
  written, the entry is taken back, so each is optional in what `saves` takes.
- `missing` offers the names that an `AnswerView` of the same screen asks for: here, a question about
  `materials.Brick` offers *Brick*. The answer is read from that view, and not asked for twice.
- Where somebody else was first, and after a change, it does as a `SettingsForm`. Both may rest on the same state:
  each reads it again when the other has saved.
- Whoever may not change the document reads the entries.

### Ordered lists

The layers of a wall have an order, from outside to inside. A `StackForm` keeps one list for each value of an
enumeration, and changes one thing of it at a time:

```text
The StackForm LayersOf has:
  - title: "The layers of the walls"
  - loads: ReadAssumptions
  - holds: "assumptions"
  - state: "state"
  - list: "walls"
  - key: "wall"
  - inside: "layers"
  - adds: AddLayer
  - sets: SetLayer
  - removes: RemoveLayer
  - moves: MoveLayer
  - entry: "wall"
  - place: "place"
  - destination: "target"
  - told: "done"
  - values: "name", "thickness" and "conductivity"
  - button: "Add the layer"
  - change button: "Keep the layer"
  - missing: WallsAskedFor
```

- Somebody chooses which list (`entry`, an enumeration whose values are the `key` of the entries kept). Each thing is
  there in its order, with buttons to move it up or down, to change it and to remove it.
- Four operations save: `adds`, `sets`, `removes` and `moves`. Each takes the state the lists were read in, as a
  `SettingsForm` does, and which `entry`. A `place` is counted from 1, and moving takes the new one (`destination`).
  The page leaves the place out where a thing is added: it is then the last.
- The first of the `values` is what a thing is called. Changing one sends all its values.
- Where somebody else was first, nothing is done: a place may be another thing's by then. The page shows what is
  kept now, for whoever sends again to look at.
- `missing` marks the lists that an `AnswerView` asks for, as in an [`EntriesForm`](#entries-kept-by-name).

### What is checked

The gate checks the flow and the instances as in any model: every screen is reached, no event has two
outcomes, every part has what it needs. `qed gen web` refuses the rest, at the instance it is about:

- a screen without a state or a state without a screen; an event the flow does not have there; a
  transition that nothing on the screen makes happen;
- a name that no class has: a column, a group, the reason, what the service says of who is signed in;
- a command that no form gives, a form for something that is no command, and a form that could not be
  sent because no control writes one of its values;
- an actor that the model does not have;
- a value in the path of an operation that is not one of what it takes;
- an input of a component without a value or with one of another type, an event that nothing
  follows or ignores.

```text
qed: cartridge `web-app`: Widen: it names `room`, which is no value of the command
```

## The service

Each operation is asked at `path` + its own path, on the page's own domain. One that only reads
(`reading: true`) is a `GET`; any other is a `POST` of one JSON object. `{plan}` in a path stands for a
value of what the operation takes, by its name in JSON: it is sent there, percent-encoded, and nowhere else. The
other values of a `GET` are in its query; what is absent is left out. A reading takes neither lists nor
objects.

```text
The ServiceOperation OpenPlan has:
  - path: "/plans/{plan}"
  - reading: true
  - accepts: "OpenRequest"
  - answers: "PlanVersion"
```

- **The session** is a cookie: `HttpOnly`, `Secure`, `SameSite=Lax` or `Strict`. The page cannot read
  it, and never asks. The operation `session` answers who is signed in, what they are (`roles`, the
  actors of the model) and a `token` against forged requests, which the page keeps in memory and sends
  back in a header (`X-CSRF-Token`) with everything but readings. Nothing of a session is in an address or in the browser's storage.
- **Versions** may be numbers or any text: the page compares them for equality, and no more. `numbered`
  names a value for people, when `version` is not for them.
- **What a change answers** is the new version, or a class of its own with the `version`, what it
  `touched` and what was `done` in words: the page then opens the document again.
- **Answers.** 200 with the class in `answers`; 401: nobody is signed in, and the page goes to the first
  screen; 409 (or the `outdated status`): the version is not the latest; any other 4xx, and 503,
  with the `refusal` class: its reason is shown at the value it names, or on the form. An answer that is not of
  its class is never shown: the page says so, with a line to pass on to whoever runs the service, which names
  the operation and the place (`HouseOpen answered out of its contract: House.elements[51]:
  HouseElement.sill_mm must be at least 0`), never a value. The browser's console has it too.
- **Rights.** `roles` lists the actors somebody is; `actors` translates the service's names for them. Where
  rights are given team by team, `roles inside` names the list of the teams, `roles for` what names a team in it, and
  `owner` the value of a document that says whose it is: only the roles in that team count on its screen.
  `seen by` hides what somebody may not do. That is a courtesy: the service must refuse it.
- **The files.** Serve `dist/` with the headers of `headers.json`: the content security policy of the
  page again, with `frame-ancestors`, which a page cannot say of itself. It allows the page's own files
  and its own service, nothing else: no script inside the page, no other host.

### A service described by OpenAPI

```text
qed lift --openapi service.json --operations plans_open plans_change --model PlanService --out model/plan-service.tuml
```

writes a class for each object the named operations take and answer, an abstract class for objects
told apart by `kind`, an enumeration for each closed set of texts, and a `ServiceOperation` for each
operation, from OpenAPI 3.1. Only what is named, and what it leads to: a service may have
hundreds. An `allOf` is one class with the values of each of its parts. `--types NAME...` lifts types alone, from the schemas of the same file or the `$defs` of a
JSON Schema, for the contract of a component, say.

An object that holds others by name (`additionalProperties`), such as `{"Brick": {"density": 1800}}`, becomes a
list, each entry with its key among its values, `name`. A `WireKey` says so, and the page translates both ways:

```text
The WireKey Key1 has:
  - element: "Stock.materials"
  - value: "StockMaterials.name"
```

What a model cannot say is listed with its place in the file (a `pattern`, a list of lists, a
value of any type). It is left out when it comes from the service or may be absent, and refused when
the service requires it: `qed` never guesses.

Such a service has a JSON of its own. Say so, and list the names (the lift writes them):

```text
The OutsideService PlanService has:
  - foreign: true
  - names: Name1, Name2 and Name3
  - keys: Key1
  …
```

Decimals are then numbers, moments may have an offset (`+02:00`), what is absent is left out, and values the model does not know are passed
over. Values in the path, in the query and in the body are lifted into one class. Not lifted yet: methods
other than `GET` and `POST`, headers (`token header` names the one the page sends), more than one file, a
choice told apart by another name than `kind`.

## A component from outside

A plan, a map, a chart or a [scene](scene.md)
in three dimensions is drawn by code of its own. The model says what goes in and out, and nothing of
how it draws:

```text
A PlanViewInputs has:
  - rooms: list of Room
  - selected: list of references to Room
  - hidden: list of references to Room

A PlanViewEvent is abstract.

A RoomsPicked is a kind of PlanViewEvent and has:
  - rooms: list of references to Room

A PlanViewCommand is abstract.

A ShowEverything is a kind of PlanViewCommand.

The OutsideComponent PlanView has:
  - inputs: "PlanViewInputs"
  - events: "PlanViewEvent"
  - commands: "PlanViewCommand"

The OutsideView Drawing has:
  - title: "Drawing"
  - component: PlanView
  - shows: "rooms"
  - selection: "selected"
  - hidden: "hidden"
  - selects: "RoomsPicked"
  - offers: "ShowEverything"
  - instead: "The outline and the table list the same rooms, and select them too."
```

`shows` are values of the document's version of the same name; `selection` and `hidden` are given what
is selected and what is in a hidden group. After an event under `selects`, the elements it lists are
what is selected; one under `follows` is an event of the flow; `ignores` says that nothing follows. A
command that carries nothing can be a button (`offers`). Elements are named by their identifiers, or by
objects with a `kind` and an `id` when the input is a list of such objects and the `ElementList` says its
`kind`.

The component is one function, in any library or none:

```typescript
import type { OutsideComponent } from "…/web-app/src/runtime/component.ts";
import { RoomsPicked, type PlanViewCommand, … } from "…/web-app/src/kit.ts";

export const planView: OutsideComponent<PlanViewInputs, PlanViewEvent, PlanViewCommand> =
  (element, inputs, onEvent, host) => {
    // draw `inputs` in `element`, which is empty and has its size
    // onEvent(RoomsPicked({ rooms: [room.id] })) says what happened
    return {
      update: (inputs) => { /* draw these: all of them, each time */ },
      command: (command) => { /* do it once */ },
      dispose: () => { /* give everything back */ },
    };
  };
```

and `outside.ts` gives it to the page, by the name the model has for it:

```typescript
import type { Given } from "…/web-app/src/application.ts";
import { planView } from "./plan-view.ts";

export const outside: Given = { components: { PlanView: planView } };
```

- **Inputs are state.** A component never changes them: it says what happened, and is given others.
- **What it sends is checked** when it sends it. An event out of the contract is reported and ignored.
- **Its failures stay inside.** When one of its functions throws, or it calls `host.fail`, the page takes
  it away, says so and offers to start it again. `host.signal` is aborted when it goes: give it to `fetch`
  and to `addEventListener`.
- **Large data** does not go through the page: give the component a path as an input, and let it fetch from
  the same service.
- **What it waits for.** `host.busy(true)` says that there is nothing to see yet, `host.busy(false)` that there
  is: meanwhile the page says that it is loading.
- **Workers** need `- workers: true` on the `OutsideComponent`: the policy forbids them otherwise. Start one
  with `host.worker(address)`: under trusted types a browser starts a script only by a policy, and the page has
  one, named in its headers, for files of its own host. The build gives the address of a file:
  `import address from "./work.js?worker&url"`.
- **Names are text.** A name comes from somebody's file: `textContent`, never `innerHTML`. The policy
  refuses markup written from a text (trusted types) in the browsers that know it.
- **Who cannot see it** needs the same elsewhere on the screen, as the outline and the table give it
  here; `instead` says where.
- **In three dimensions**, [`house-view.ts`](../../model/fixtures/application/web/house-view.ts) of the example
  is the view of [the scene](scene.md) with a layer of rooms, behind the same contract as the drawing.
- **A component in a package of its own** cannot be passed directly. The types of each generated
  package are its own (branded, so that a `RoomId` is no other text), so those it was compiled with are
  not the application's, though the data is the same. Such a package exports a function that is
  given the application's readers, `sceneComponent({ event: (data) => fromData(SceneEvent, data), … })` of [the scene](scene.md),
  and gives back a component in the application's types.

## Words and languages

A name of the model becomes words by itself: `floorArea` is *Floor area*. Where that is not good
enough (*Ifc class*, *Width mm*), a `Wording` says it better, for a value, its help (`Room.width.help`), a value of
an enumeration or a unit:

```text
The Wording Wide has:
  - element: "Room.width"
  - says: "Width between the walls"
```

With `shows: "{0} mm"` it says how the value is written too, for a service whose numbers have their unit in
their name only (`width_mm`). Dates and numbers are written as the reader's browser does, whatever language
the page is in.

Every text of the page is in two objects: `words` of `src/application.ts`, those of the model, by element,
and those of the page itself in `src/runtime/words.ts`. Another language is an entry of `languages` in
`outside.ts` with the same keys, and the compiler says which are missing. The page takes the first of the
reader's languages it has.

## Colours and sizes

An application that uses no tokens is drawn with ours, light and dark. To draw it with a design system,
[lift its tokens](design-tokens.md) and add the model to `uses`. The page draws with the colours `ink`,
`paper`, `card`, `line`, `edge`, `quiet`, `accent`, `on-accent`, `focus` and `wrong` (all of them, in the groups
`color.light` and `color.dark`), and with `space.small`, `space.medium`, `space.large`, `size.text`,
`size.heading`, `size.title`, `radius.control`, `radius.card` and `font.body` (any of them).
Every pair of colours the page draws must be a pair whose contrast the tokens declare, so that it is
checked: [`page.tokens.json`](../../model/fixtures/application/page.tokens.json) has them all.

## Accessible by construction

Each part is a section with a heading; tables have headings for rows and columns; each field has a label,
its help and what is wrong with it tied to it, and the first one at fault gets the keyboard. A new
screen's heading gets the keyboard, and what happens is said in a live region. Nothing is told by
colour alone. Everything is done with the keyboard, on a window 360 pixels wide too.
`scripts/check-web-app.sh` follows every flow of the example in a real browser and runs
[axe](https://github.com/dequelabs/axe-core) on each screen and state, in both themes and two widths. axe
finds part of what can be wrong: a component of yours, and your words, need people.

## How it is made

`model/transformations/web-app.tuml` checks the names of the application and writes it as data,
`src/application.ts`, printed by the grammar of TypeScript that `typescript-types` uses. A runtime in
React, the same for every application, shows it. What is generated has no markup, so neither the model, nor
the transformation, nor the grammar knows of a framework; the price is that a screen cannot be changed
except in the model or the runtime. In production the page needs `react` and `react-dom` (MIT), pinned.

## Limits

Planned, in [step 51](../roadmap/51-design-systems-and-interfaces.md): jobs with progress and cancel,
comments on an element, two versions side by side, screens in screens and dialogs, fields for lists, moments and
a second element of a command, fields filled in from what is selected, uploads and downloads, installation as an
application.
