/** The example's page: the state is here, the view draws it. */

import { type Event, type Inputs, SceneView } from "../src/index.ts";
import { SITE, warehouse } from "./warehouse.ts";

const find = <T extends HTMLElement>(id: string): T =>
  document.getElementById(id) as T;

const layers = warehouse({ rows: 3, bays: 6, levels: 3 });
const events: Event[] = [];
let state: Partial<Inputs> = {
  description: "A warehouse with three shelves of boxes",
  unit: "mm",
  surroundings: ["land"],
};

const view = new SceneView(find("view"), { inputs: state, onEvent });
const show = (change: Partial<Inputs>): void => {
  state = { ...state, ...change };
  view.update(state);
  for (const button of find("elements").querySelectorAll("button")) {
    const chosen = view.inputs.selected.includes(button.value);
    button.setAttribute("aria-pressed", String(chosen));
  }
};

function onEvent(event: Event): void {
  events.push(event);
  switch (event.kind) {
    case "SelectionChanged":
      show({ selected: event.selected });
      break;
    case "SectionMoved":
      show({ planes: event.planes });
      break;
    case "PinPlaced": {
      const pins = view.inputs.pins;
      const n = pins.length + 1;
      const { anchor } = event;
      const pin = { key: String(n), anchor, label: `Question ${n}` };
      show({ pins: [...pins, { ...pin, state: "Open" }] });
      break;
    }
    case "Measured":
      find("measured").textContent =
        `${Math.round(event.distance)} mm, ${event.slope.toFixed(1)}° from the level`;
      break;
    case "LegendChanged": {
      const stops = event.colours.map((colour) => {
        const stop = document.createElement("span");
        stop.className = "stop";
        stop.style.background = colour;
        return stop;
      });
      const [least, most] = [event.minimum, event.maximum].map(Math.round);
      find("legend").replaceChildren(
        `${event.label}: ${least} `,
        ...stops,
        ` ${most} ${event.unit}`,
      );
      break;
    }
    case "ViewFailed":
      console.warn(event.problem, event.message);
      break;
    default:
  }
}

for (const layer of layers) view.add(layer);

// The same can be done without the picture.
for (const { id, name } of layers[0]!.elements) {
  const button = document.createElement("button");
  button.value = id;
  button.textContent = name ?? id;
  button.setAttribute("aria-pressed", "false");
  button.addEventListener("click", () => {
    show({ selected: [id] });
  });
  const item = document.createElement("li");
  item.append(button);
  find("elements").append(item);
}

find("all").addEventListener("click", () => {
  view.command({ kind: "ShowAll" });
});
find("chosen").addEventListener("click", () => {
  view.command({ kind: "ShowSelected" });
});
find("top").addEventListener("click", () => {
  view.command({ kind: "LookFrom", from: "Top" });
});
find("corner").addEventListener("click", () => {
  view.command({ kind: "LookFrom", from: "Corner" });
});
const checked = (id: string, work: (on: boolean) => void): void => {
  const input = find<HTMLInputElement>(id);
  input.addEventListener("change", () => {
    work(input.checked);
  });
};
checked("flat", (on) => {
  show({ projection: on ? "Orthographic" : "Perspective" });
});
checked("walls", (on) => {
  show({ groups: on ? [] : [{ group: "walls", shown: true, opacity: 0.2 }] });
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
  if (!on) find("legend").replaceChildren();
});
find("tool").addEventListener("change", (event) => {
  const { value } = event.target as HTMLSelectElement;
  show({ tool: value as Inputs["tool"] });
});

declare global {
  interface Window {
    /** For the tests, and for whoever tries things in the console. */
    example: {
      view: SceneView;
      events: Event[];
      show: (change: Partial<Inputs>) => void;
    };
  }
}
window.example = { view, events, show };
