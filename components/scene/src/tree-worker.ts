/** The worker of a view: it builds trees, so that the page never waits. */

import { type Answered, type Asked, work } from "./tree-work.ts";

// The part of a worker's scope that is used: its library and the page's
// cannot be had together.
const scope = globalThis as unknown as {
  onmessage: (event: { readonly data: Asked }) => void;
  postMessage(message: Answered, transfer: readonly ArrayBufferLike[]): void;
};

scope.onmessage = ({ data: { id, job } }) => {
  try {
    const done = work(job);
    const arrays =
      done instanceof Uint8Array
        ? [done]
        : [done.order, done.bounds, done.links];
    scope.postMessage(
      { id, done },
      arrays.map((array) => array.buffer),
    );
  } catch (e) {
    scope.postMessage({ id, error: String(e) }, []);
  }
};
