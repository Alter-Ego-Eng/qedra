/**
 * How smooth the view is on this machine: thousands of boxes, turned for some
 * seconds, and how long each picture took to come.
 */

import {
  type Event,
  type Inputs,
  type Layer,
  SceneView,
  batched,
} from "../src/index.ts";
import { SITE, box, warehouse } from "./warehouse.ts";

const find = <T extends HTMLElement>(id: string): T =>
  document.getElementById(id) as T;

let state: Partial<Inputs> = {
  description: "A warehouse with many boxes",
  unit: "mm",
  surroundings: ["land"],
};

/** The same boxes, each with twelve triangles of its own. */
export function apart(layer: Layer): Layer {
  const [crate] = layer.parts;
  if (crate?.kind !== "mesh" || !crate.instances) return layer;
  const { matrices } = crate.instances;
  const shapes = layer.elements.map((_, owner) => {
    const m = matrices.subarray(12 * owner, 12 * owner + 12);
    const low = [m[3]!, m[7]!, m[11]!] as const;
    const high = [low[0] + m[0]!, low[1] + m[5]!, low[2] + m[10]!] as const;
    return { owner, ...box(low, high) };
  });
  return { ...layer, parts: batched("crates", shapes, { solid: true }) };
}

const params = new URLSearchParams(location.search);
const view = new SceneView(find("view"), {
  inputs: state,
  onEvent,
  // Opened as a file, a page may not start a worker.
  ...(location.protocol === "file:" || params.has("alone")
    ? { worker: null }
    : {}),
});
const show = (change: Partial<Inputs>): void => {
  state = { ...state, ...change };
  view.update(state);
};

function onEvent(event: Event): void {
  if (event.kind === "SelectionChanged") {
    show({ selected: event.selected });
    find("picked").textContent = event.selected.join(", ");
  } else if (event.kind === "ViewFailed") {
    find("result").textContent = event.message;
  }
}

let shown: { dispose: () => void }[] = [];
async function fill(): Promise<void> {
  const [rows, bays, levels] = find<HTMLSelectElement>("size")
    .value.split(" ")
    .map(Number) as [number, number, number];
  for (const layer of shown) layer.dispose();
  const own = find<HTMLInputElement>("own").checked;
  const layers = warehouse({ rows, bays, levels });
  const handles = layers.map((layer) => view.add(own ? apart(layer) : layer));
  shown = handles;
  await Promise.all(handles.map(({ ready }) => ready));
  view.command({ kind: "ShowAll" });
}

const next = async (): Promise<number> =>
  new Promise((done) => {
    requestAnimationFrame(done);
  });

async function measure(): Promise<void> {
  find("result").textContent = "Turning…";
  const from = view.viewpoint;
  const { target, position } = from;
  const [dx, dy] = [position.x - target.x, position.y - target.y];
  const start = await next();
  const took: number[] = [];
  let last = start;
  while (last - start < 6000) {
    const angle = ((last - start) / 6000) * 2 * Math.PI;
    const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
    show({
      viewpoint: {
        ...from,
        position: {
          x: target.x + dx * cos - dy * sin,
          y: target.y + dx * sin + dy * cos,
          z: position.z,
        },
      },
    });
    const now = await next();
    took.push(now - last);
    last = now;
  }
  took.sort((a, b) => a - b);
  const at = (share: number): number =>
    took[Math.min(took.length - 1, Math.floor(share * took.length))] ?? 0;
  const mean = (1000 * took.length) / (last - start);
  find("result").textContent =
    `${mean.toFixed(0)} pictures a second. Half came within ${at(0.5).toFixed(1)} ms, ` +
    `95 in a hundred within ${at(0.95).toFixed(1)} ms, the slowest took ${at(1).toFixed(0)} ms.`;
}

const checked = (id: string, work: (on: boolean) => void): void => {
  const input = find<HTMLInputElement>(id);
  input.addEventListener("change", () => {
    work(input.checked);
  });
};
checked("walls", (on) => {
  show({ groups: on ? [{ group: "walls", shown: true, opacity: 0.2 }] : [] });
});
checked("cut", (on) => {
  const plane = {
    key: "cut",
    point: { x: SITE[0], y: SITE[1], z: 1800 },
    normal: { x: 0, y: 0, z: 1 },
    enabled: true,
    filled: true,
  };
  show({ planes: on ? [plane] : [] });
});
checked("weight", (on) => {
  const colouring = {
    field: "weight",
    palette: "Sequential",
    steps: 6,
    minimum: null,
    maximum: null,
  } as const;
  show({ colouring: on ? colouring : null });
});
checked("own", () => void fill());
find("size").addEventListener("change", () => void fill());
find("measure").addEventListener("click", () => void measure());

const gl = document.createElement("canvas").getContext("webgl2");
const names = gl?.getExtension("WEBGL_debug_renderer_info");
find("card").textContent = String(
  (names && gl?.getParameter(names.UNMASKED_RENDERER_WEBGL)) ?? "",
);
void fill();
