/**
 * Fifty thousand boxes, once as instances of one shape and once with triangles
 * of their own, for counting what a picture and a search cost.
 */

import { box, warehouse } from "../../example/warehouse.ts";
import { type Layer, SceneView, batched } from "../../src/index.ts";

const [building, boxes] = warehouse({ rows: 50, bays: 50, levels: 20 });

/** The same boxes, each with twelve triangles of its own. */
function apart(layer: Layer): Layer {
  const [crate] = layer.parts;
  if (crate?.kind !== "mesh" || !crate.instances) throw new Error("no crates");
  const { matrices } = crate.instances;
  const shapes = layer.elements.map((_, owner) => {
    const m = matrices.subarray(12 * owner, 12 * owner + 12);
    const low = [m[3]!, m[7]!, m[11]!] as const;
    const high = [low[0] + m[0]!, low[1] + m[5]!, low[2] + m[10]!] as const;
    return { owner, ...box(low, high) };
  });
  return { ...layer, parts: batched("crates", shapes, { solid: true }) };
}

const view = new SceneView(document.getElementById("view")!, {
  inputs: { description: "Fifty thousand boxes" },
});

declare global {
  interface Window {
    large: { view: SceneView; start: (own: boolean) => Promise<void> };
  }
}
window.large = {
  view,
  start: async (own) => {
    const layers = [building!, own ? apart(boxes!) : boxes!];
    await Promise.all(layers.map((layer) => view.add(layer).ready));
  },
};
