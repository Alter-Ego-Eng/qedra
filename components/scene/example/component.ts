/**
 * The view as a component of an application that qed generates. The contract's
 * types are the application's own, generated from its model: other types than
 * those inside this package, though they say the same.
 */

import {
  ElementId,
  type SceneCommand,
  SceneEvent,
  SceneInputs,
  ShowElements,
  fromData,
} from "../../../generated/scene/typescript-types/src/index.ts";
import { sceneComponent } from "../src/index.ts";
import { warehouse } from "./warehouse.ts";

const mount = sceneComponent<SceneInputs, SceneEvent, SceneCommand>({
  event: (data) => fromData(SceneEvent, data),
  layers: (view) => {
    const [building] = warehouse({ rows: 2, bays: 4, levels: 2 });
    const layer = view.add(building!);
    return () => {
      layer.dispose();
    };
  },
});

const events: SceneEvent[] = [];
const element = document.getElementById("view")!;
const mounted = mount(
  element,
  SceneInputs({ description: "Two shelves" }),
  (event) => {
    events.push(event);
    if (event.kind !== "SelectionChanged") return;
    const { selected } = event;
    mounted.update(SceneInputs({ description: "Two shelves", selected }));
  },
);

declare global {
  interface Window {
    component: {
      events: SceneEvent[];
      choose: (id: string) => void;
      end: () => void;
    };
  }
}
window.component = {
  events,
  choose: (id) => {
    mounted.command(ShowElements({ elements: [ElementId(id)] }));
  },
  end: () => {
    mounted.dispose();
  },
};
