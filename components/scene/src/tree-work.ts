/** What a worker does for a view, and the view itself where there is none. */

import type { Tree } from "./tree.ts";
import { type DrawnPart, closedOf } from "./content.ts";
import { buildTree } from "./tree.ts";

export type Job =
  | { readonly do: "tree"; readonly boxes: Float32Array }
  | {
      readonly do: "closed";
      readonly parts: readonly DrawnPart[];
      readonly elements: number;
    };

export type Done = Tree | Uint8Array;

export const work = (job: Job): Done =>
  job.do === "tree" ? buildTree(job.boxes) : closedOf(job.parts, job.elements);

export interface Asked {
  readonly id: number;
  readonly job: Job;
}

export interface Answered {
  readonly id: number;
  readonly done?: Done;
  /** What went wrong. */
  readonly error?: string;
}
