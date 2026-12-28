/** A view in three dimensions for the browser (docs/guide/scene.md of qed). */

export {
  type EventData,
  type Followed,
  type Host,
  type Mounted,
  type SceneSettings,
  sceneComponent,
} from "./component.ts";
export { ContentError } from "./content.ts";
export type { Command, Event, Inputs, Kind, Plain } from "./contract.ts";
export * from "./layer.ts";
export { type Shape, batched, edgesOf } from "./shapes.ts";
export { type SceneOptions, SceneView, type Statistics } from "./view.ts";
