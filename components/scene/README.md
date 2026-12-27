# qedra-scene

A view in three dimensions for the browser: turning, moving, coming closer to the
pointer; picking and selecting; groups shown, hidden and faded; sections with
filled cuts; measuring, pins, saved viewpoints, pictures. It draws what **layers**
give it, and knows meshes, identifiers, groups and numbers, never what they stand
for. Part of [qed](https://github.com/Alter-Ego-Eng/qedra), usable without it.

```typescript
import { SceneView } from "qedra-scene";

const view = new SceneView(document.querySelector("#view")!, {
  inputs: { description: "Two shelves of boxes" },
  onEvent: (event) => {
    if (event.kind === "SelectionChanged") {
      view.update({ ...view.inputs, selected: event.selected });
    }
  },
});
const layer = view.add({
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
layer.dispose();
view.dispose();
```

Its one dependency is [three.js](https://threejs.org) (MIT). It asks nothing of any
host, and works under a content security policy without `unsafe-eval` or
`unsafe-inline`. The guide: [a view in three
dimensions](https://alter-ego-eng.github.io/qedra/guide/scene.html).
