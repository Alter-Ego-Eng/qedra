# A view in three dimensions

`components/scene` is a component for web pages that shows something in three
dimensions: a building, a machine, the measurements of a site. People turn it, come closer to
what they point at, select, hide, cut, measure and comment. It is a package of its own
(working name `qedra-scene`), needs [three.js](https://threejs.org) and nothing of qed at
run time, and is not published yet.

It draws what **layers** give it: meshes, segments, points and labels, the elements they
belong to, groups of elements, numbers over them. What they stand for, only the layer knows.

```typescript
import { SceneView } from "qedra-scene";

const view = new SceneView(element, {
  inputs: { description: "A floor and a pump", unit: "mm" },
  onEvent: (event) => {
    if (event.kind === "SelectionChanged") {
      state = { ...state, selected: event.selected };
      view.update(state);
    }
  },
});
const pump = view.add({
  name: "pump",
  elements: [{ id: "housing", name: "Housing", groups: ["cast iron"] }],
  parts: [{ kind: "mesh", key: "body", positions, indices, owners, solid: true }],
});
```

A whole page is in `components/scene/example`: a warehouse of shelves and boxes made by a
program, with a list of its elements beside the view.

## Who holds what

- **Inputs are the state, and the application holds it.** The view never changes one. It
  says what somebody did (`SelectionChanged`, `SectionMoved`, `PinPlaced`), and draws what
  it is given next. An application that ignores an event has decided against it.
- `update` takes **all** the inputs each time: one that is left out has its initial value.
  One that is the same object as before is not looked at again, so keep long lists as they are.
- **The camera is the view's**, since it moves sixty times a second. `CameraMoved` tells where it
  is; another object in the input `viewpoint` moves it there.
- **Commands** are done once: `view.command({ kind: "ShowAll" })`.
- What is wrong is refused with a message that says where: an input that the contract does not
  allow and the content of a layer throw; what happens later comes as `ViewFailed`.

## The contract

The inputs, events and commands are a model, `components/scene/contract/scene.tuml`, and
their types are [generated](types-in-typescript.md) from it into `generated/scene`. It is
short and written to be read: every value with its range and what it means. In outline:

| Inputs | |
| --- | --- |
| `description`, `words`, `unit` | what is to be seen, for those who cannot see it; the texts of the view in another language; the name of a unit of length |
| `up`, `projection`, `angle`, `viewpoint` | the axis that points up (`Z`), perspective or not, how wide it sees, where it is seen from |
| `selected`, `hidden`, `isolated`, `groups` | elements by identifier; groups with `shown` and `opacity` |
| `surroundings` | groups left out when everything is shown, at first and later: the land around a building |
| `planes`, `box` | up to six planes that cut, and a box that keeps its inside; solids are `filled` where they are cut |
| `colouring` | the field shown in colours: palette, steps, limits |
| `pins`, `tool`, `hovering` | places with a label; what a press or a drag does |

| Events | |
| --- | --- |
| `Picked`, `Hovered`, `BoxSelected`, `SelectionChanged` | what is under the pointer, with the element, the place, the triangle and whether a cut is there; what would be selected |
| `CameraMoved`, `ViewpointSaved`, `PictureTaken` | where it is seen from; pictures as PNG |
| `Measured`, `PinPlaced`, `PinChosen`, `SectionMoved` | what a tool did |
| `LegendChanged` | what the colours mean, for the application to draw a legend |
| `LayerReady`, `GraphicsRestored`, `ViewFailed` | |

| Commands | |
| --- | --- |
| `ShowAll`, `ShowSelected`, `ShowElements`, `ShowAllBut` | the camera goes where these are seen whole |
| `LookFrom` | `Top`, `Bottom`, `Front`, `Back`, `Left`, `Right`, `Corner` |
| `SaveViewpoint`, `TakePicture`, `ClearMeasures` | |

## Layers

A layer is data; the types, with every rule, are in `src/layer.ts`. `view.add(layer)` gives
a handle, the only way to change it.

| | |
| --- | --- |
| `origin` | where the positions count from, in 64 bits. The positions themselves are 32 bits: far from zero they are coarse, so give each layer an origin near it |
| `elements` | `id`, `name`, `groups`, `colour`. An `id` is unlike any other of the view, and holds any character but a new line |
| `parts` | `mesh`, `lines`, `points`, `labels`, each with a `key`. `owners` says for each triangle, segment or point the index of its element, or `NOBODY` |
| `instances` | the same shape many times: twelve numbers and an owner for each |
| `fields` | numbers for each element, vertex or instance, shown when `colouring` names them |

- **Two layers may name the same element**, its body and its results: it is then selected
  and hidden in both, and its groups are those of both. The name of a layer is a group
  of what that layer draws only, so that one of two versions can be made faint.
- **What colour wins**: a field that is shown and has a value there, then `paint`, then the
  part's, then the element's. What is not finite has no value and is grey.
- **Limits of a scale**, where none are asked for, come from all the layers have, hidden
  or not: colours do not change when something is hidden. Steps are decided at each
  pixel, so a band ends where the value is, not where a triangle does.
- **Arrays are kept, not copied**, never written to and never put in another order, so
  `primitive` in an event counts as the layer does. Parts given the same `positions`
  share them on the graphics card. Change an array only through `change`.
- **`solid`** says that the surfaces are closed, and lets a cut be filled. Closed means that
  every edge of a triangle has its opposite in another triangle of the same element; vertices at
  one place count as one. An element that is not closed, or whose triangles meet along part of
  an edge, is cut without a fill; the others are filled.
- **`displacement`** is added to the positions times a factor, `displace(factor)`: a shape
  moves without its numbers being sent again, and is found where it is drawn. The factor is
  of the layer.
- **Many small shapes** cost a draw call each when they are parts of their own. Give the
  same shape as `instances`; put others together with `batched`, which keeps the owners.
  `edgesOf` finds the edges of a shape, for a part of lines.

A layer finds out more about an event by itself: `layer`, `part`, `primitive` and
`instance` say which triangle was meant, whatever the layer knows of it.

### What the pointer finds

The nearest thing that is drawn. Two rules more:

- **What is hidden or cut away is never found.** Where a cut is filled, the solid it goes
  through is found, with `cap`.
- **What is faint is found only where nothing whole is behind it**: whoever makes a wall
  faint to look through it means what is behind. A layer may say otherwise of a part:
  `pickable: "always"` for a window, which is clear and meant all the same, and
  `"last"` for the space of a room, which is found only where nothing else is.

## With hands, and without a pointer

| | Mouse or pen | Fingers | Keys |
| --- | --- | --- | --- |
| Turn | drag | one, dragged | arrows |
| Move | right or middle button, or Shift | two, dragged | Shift and arrows |
| Closer, to what is there | wheel | two, apart | `+`, `-` |
| Select | press; Shift adds, Control adds or takes away | tap | Space, what is in the middle |
| Everything | | | `F` |
| Nothing | press beside | tap beside | Escape |
| Move a cut | drag, with the tool | drag | Page Up, Page Down |

A tool that drags (`BoxSelect`, `MoveSection`) takes the main button; Alt turns the view then.

- The view takes the focus, shows it by a frame and a mark in the middle, and tells a
  screen reader its `description`, the keys, and what is selected or measured.
- What is selected has stripes, and pins that are resolved have another shape and sign: nothing
  is said by colour alone. Scales go from light to dark evenly.
- Who prefers reduced motion gets no travelling camera.
- **What can be done here must be possible without the picture**: a list of the elements
  beside it, as in the example, is the application's part.

## In an application that qed generates

There a view is a component from outside: the application's model has the classes of the
contract, and the page mounts a function. The types that an application generates are its
own, not those of this package, so the function is made with the reader of the
application:

```typescript
import { sceneComponent } from "qedra-scene";
import { SceneEvent, fromData } from "./model/index.ts";

export const plan = sceneComponent<SceneInputs, SceneEvent, SceneCommand>({
  event: (data) => fromData(SceneEvent, data),
  layers: (view, host) => {
    const layer = view.add(building);
    return () => layer.dispose();
  },
});
```

`plan(element, inputs, onEvent, host)` gives `update`, `command` and `dispose`. Numbers of
the contract are exact decimals there and plain numbers inside the view.

Most applications have a contract of their own, shorter and in their own words: rooms, not elements.
Three more functions translate, and layers follow the inputs:

```typescript
import workerAt from "qedra-scene/tree-worker.js?worker&url";

export const house = sceneComponent<PlanViewInputs, PlanViewEvent, PlanViewCommand>({
  workerAt,
  inputs: ({ selected, hidden }) => ({ description: "The rooms", unit: "cm", selected, hidden }),
  event: ({ kind, selected }) =>
    kind === "SelectionChanged" ? RoomsPicked({ rooms: selected }) : null,
  command: () => ({ kind: "ShowAll" }),
  layers: (view, host, { rooms }) => {
    const layer = view.add(houseOf(rooms));
    return {
      update: ({ rooms }) => layer.replace(houseOf(rooms)),
      dispose: () => layer.dispose(),
    };
  },
});
```

`workerAt` is the address of `tree-worker.js`, which the page starts by its own policy (`host.worker`).
A whole one is [`house-view.ts`](../../model/fixtures/application/web/house-view.ts) of the example of
[web applications](web-applications.md), followed in a browser by `scripts/check-web-app.sh`.

## Content security

- It asks nothing of any host. With `script-src 'self'` it needs `worker-src 'self'` for one
  worker, `tree-worker.js`, which has to lie beside the script of the page or be given with
  the option `worker`. Without it the page prepares the picking itself, and waits meanwhile.
- Under `require-trusted-types-for 'script'` a browser starts a worker only by a policy of the
  page: give one with the option `worker`.
- No `eval`, no WebAssembly, no style or script in the markup. The tests run with
  `default-src 'none'`.
- Names and labels are set as texts, never as HTML.

## What it costs

How an element looks is a texel in a texture, so selecting, hiding and fading send no
geometry and add no draw call. What is under the pointer is found by a tree of boxes, built
by the worker. Nothing is drawn while nothing changes.

Fifty thousand boxes on shelves, counted by `tests/browser/cost.test.ts`:

| | One shape, drawn 50,000 times | Each with its own twelve triangles |
| --- | --- | --- |
| Draw calls | 3 | 9 |
| with a thousand selected | 3 | 9 |
| with the others as ghosts | 4 | 16 |
| cut, and filled | 8 | 26 |
| Triangles | 642,648 | 642,648 |
| On the graphics card | 5.1 MB | 12.5 MB |
| Tried by a search: median, most | 12, 42 | 12, 42 |

A cut draws the solids it goes through twice more, to count what is inside. A page
receives 172 KB, compressed, for the example with three.js in it.

These are counts, the same on every machine. **How many pictures a second a graphics card
draws has not been measured**: the tests draw with the processor. `view.statistics` gives
the counts of your own content.

## What it does not do

- Walk or fly through; more than one light; shadows; textures; levels of detail (what is far is
  drawn as fully as what is near).
- Labels are not hidden behind what is in front of them, and at most 150 are shown.
- The colour of a fill is one for all solids. Where two solids overlap both are filled as one.
- Reading files: a layer is made by a program. A reader of glTF is planned
  ([roadmap](../roadmap/51-design-systems-and-interfaces.md), 51e).

## Working on it

```text
components/scene/contract/generate.sh   # the types, after a change of the contract
components/scene/build.sh               # the package, and the example as a page
scripts/check-scene.sh                  # types, lint, tests in Node.js and in a browser
```

The tests in a browser use Chromium without a screen. They compare what is drawn with
what picking finds, and colours with a tolerance, never pixel by pixel.
