# qedra-scene

A view in three dimensions for web pages: a building, a machine, the measurements of a site.
People turn it, come closer to what they point at, select, hide, cut it open, measure, leave
pins and save viewpoints, with a mouse, with fingers or with keys.

It is not a scene graph and not a file viewer. You give it **layers**, which are plain
arrays of numbers with the identifiers of the elements they belong to, and it tells you
what somebody did, by the same identifiers. It knows meshes, groups and numbers, never
what they stand for.

```typescript
import { type Inputs, SceneView } from "qedra-scene";

let state: Partial<Inputs> = { description: "A floor", unit: "m" };
const view = new SceneView(document.querySelector<HTMLElement>("#view")!, {
  inputs: state,
  onEvent: (event) => {
    if (event.kind === "SelectionChanged") {
      state = { ...state, selected: event.selected };
      view.update(state);
    }
  },
});
const floor = view.add({
  name: "floor",
  elements: [{ id: "slab", name: "Floor" }],
  parts: [
    {
      kind: "mesh",
      key: "slabs",
      positions: new Float32Array([0, 0, 0, 4, 0, 0, 4, 3, 0, 0, 3, 0]),
      indices: new Uint32Array([0, 1, 2, 0, 2, 3]),
      owners: new Uint32Array([0, 0]),
    },
  ],
});
floor.dispose();
view.dispose();
```

- **Your state, not its own.** What is selected, hidden or cut is an input that you hold. The
  view says what somebody wants, and draws what you give it next.
- **Made for many elements.** Showing, hiding and selecting send no geometry; picking looks
  at a few triangles of many, in a tree that a worker builds.
- **Exact far from zero.** Each layer has an origin in 64 bits: a building 500 km from
  where its coordinates start does not tremble.
- **For everybody.** Keys for everything, a description for screen readers, nothing said by
  colour alone, no travelling camera for who does not want one.
- **For strict pages.** It asks nothing of any host, and works with `script-src 'self';
  worker-src 'self'`: no `eval`, no WebAssembly, no style in the markup.

The element needs a size: the view fills it. The worker is the file `tree-worker.js` of this
package. Bundlers that know `new Worker(new URL(…, import.meta.url))` take it along;
otherwise put it beside your script, or give the option `worker`.

It needs [three.js](https://threejs.org) (MIT), and is itself under the Apache License 2.0. The
guide is [here](https://alter-ego-eng.github.io/qedra/guide/scene.html), and `example/` in the
repository is a whole page.

It is developed with [qed](https://github.com/Alter-Ego-Eng/qedra), which generates the types
of its inputs, events and commands from `contract/scene.tuml`. You need no qed to use it.
