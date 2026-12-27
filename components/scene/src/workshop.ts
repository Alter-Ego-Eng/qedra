/** Gives work to a worker, or does it at once: small work, or no worker. */

import type { DrawnPart } from "./content.ts";
import type { Tree } from "./tree.ts";
import {
  type Answered,
  type Asked,
  type Done,
  type Job,
  work,
} from "./tree-work.ts";

/** Below so many primitives, sending the work costs more than doing it. */
const SMALL = 5_000;

export class Workshop {
  readonly #start: (() => Worker) | null;
  #worker: Worker | null = null;
  #failed = false;
  readonly #waiting = new Map<
    number,
    { readonly job: Job; readonly end: (done: Done) => void }
  >();
  #next = 0;

  /** `start` makes the worker when it is first needed; `null`: there is none. */
  constructor(start: (() => Worker) | null) {
    this.#start = start;
  }

  #running(): Worker | null {
    if (this.#worker || this.#failed || !this.#start) return this.#worker;
    try {
      const worker = this.#start();
      worker.onmessage = ({ data }: MessageEvent<Answered>) => {
        const waiting = this.#waiting.get(data.id);
        this.#waiting.delete(data.id);
        waiting?.end(data.done ?? work(waiting.job));
      };
      // It could not be loaded: a policy, or a file that is not there.
      worker.onerror = () => {
        this.#failed = true;
        this.#worker?.terminate();
        this.#worker = null;
        for (const { job, end } of this.#waiting.values()) end(work(job));
        this.#waiting.clear();
      };
      this.#worker = worker;
    } catch {
      this.#failed = true;
    }
    return this.#worker;
  }

  #do(job: Job, size: number): Promise<Done> {
    const worker = size < SMALL ? null : this.#running();
    if (!worker) return Promise.resolve(work(job));
    return new Promise((end) => {
      const id = this.#next;
      this.#next += 1;
      this.#waiting.set(id, { job, end });
      const asked: Asked = { id, job };
      worker.postMessage(asked);
    });
  }

  async tree(boxes: Float32Array): Promise<Tree> {
    return (await this.#do({ do: "tree", boxes }, boxes.length / 6)) as Tree;
  }

  async closed(
    parts: readonly DrawnPart[],
    elements: number,
  ): Promise<Uint8Array> {
    // Only what the work reads: the rest would be copied for nothing.
    const solids = parts.flatMap((part): DrawnPart[] => {
      if (part.kind !== "mesh" || part.solid !== true) return [];
      const { kind, key, positions, indices, owners, instances, solid } = part;
      return [
        {
          kind,
          key,
          positions,
          solid,
          ...(indices && { indices }),
          ...(owners && { owners }),
          ...(instances && { instances }),
        },
      ];
    });
    const size = solids.reduce((n, part) => n + part.positions.length / 3, 0);
    const job: Job = { do: "closed", parts: solids, elements };
    return (await this.#do(job, size)) as Uint8Array;
  }

  dispose(): void {
    this.#worker?.terminate();
    this.#worker = null;
    this.#failed = true;
    this.#waiting.clear();
  }
}
