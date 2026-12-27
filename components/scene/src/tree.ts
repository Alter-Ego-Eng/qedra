/**
 * A tree of boxes over triangles, segments, points or instances: what is under
 * a ray or inside a frustum is found by looking at a few of them. It is two
 * arrays, so that a worker builds it and hands it over without a copy.
 */

export interface Tree {
  /** The primitives, in the order of the leaves. */
  readonly order: Uint32Array;
  /** For each node its least x, y, z and greatest x, y, z. */
  readonly bounds: Float32Array;
  /**
   * For each node two numbers. A leaf: where its primitives start in `order`,
   * and how many they are. Another: its second child, and 0; its first child
   * is the node after it.
   */
  readonly links: Uint32Array;
}

/** At most so many primitives in a leaf. */
const LEAF = 4;
const BINS = 12;
/** Deeper, halves by number: a tree is never deeper than this and 32. */
const DEEP = 48;

/** A tree over boxes, six numbers each: least x, y, z, greatest x, y, z. */
export function buildTree(boxes: Float32Array): Tree {
  const count = boxes.length / 6;
  const order = Uint32Array.from({ length: count }, (_, i) => i);
  const most = Math.max(1, 2 * count);
  const bounds = new Float32Array(6 * most);
  const links = new Uint32Array(2 * most);
  const costs = new Float64Array(BINS);
  const bins = new Float64Array(7 * BINS);
  const box = new Float64Array(6);
  let nodes = 0;

  const middle = (primitive: number, axis: number): number =>
    boxes[6 * primitive + axis]! + boxes[6 * primitive + axis + 3]!;

  /** The best place to split by the surface of the halves, or -1. */
  const split = (start: number, end: number): number => {
    // The longest axis of the middles decides.
    let [axis, low, extent] = [0, 0, -1];
    for (let a = 0; a < 3; a += 1) {
      let [least, greatest] = [Infinity, -Infinity];
      for (let i = start; i < end; i += 1) {
        const m = middle(order[i]!, a);
        if (m < least) least = m;
        if (m > greatest) greatest = m;
      }
      if (greatest - least > extent) {
        [axis, low, extent] = [a, least, greatest - least];
      }
    }
    if (!(extent > 0)) return -1;
    const scale = BINS / extent;
    const binOf = (primitive: number): number =>
      Math.min(BINS - 1, Math.floor((middle(primitive, axis) - low) * scale));
    for (let b = 0; b < BINS; b += 1) {
      bins.fill(Infinity, 7 * b, 7 * b + 3);
      bins.fill(-Infinity, 7 * b + 3, 7 * b + 6);
      bins[7 * b + 6] = 0;
    }
    for (let i = start; i < end; i += 1) {
      const p = order[i]!;
      const at = 7 * binOf(p);
      for (let k = 0; k < 3; k += 1) {
        bins[at + k] = Math.min(bins[at + k]!, boxes[6 * p + k]!);
        bins[at + k + 3] = Math.max(bins[at + k + 3]!, boxes[6 * p + k + 3]!);
      }
      bins[at + 6]! += 1;
    }
    // The cost of a split after each bin: from the left, then from the right.
    const sweep = (from: number, to: number, step: number): void => {
      box.fill(Infinity, 0, 3).fill(-Infinity, 3, 6);
      let held = 0;
      for (let b = from; b !== to; b += step) {
        const at = 7 * b;
        for (let k = 0; k < 3; k += 1) {
          box[k] = Math.min(box[k]!, bins[at + k]!);
          box[k + 3] = Math.max(box[k + 3]!, bins[at + k + 3]!);
        }
        held += bins[at + 6]!;
        const x = box[3]! - box[0]!;
        const y = box[4]! - box[1]!;
        const z = box[5]! - box[2]!;
        const cost = held === 0 ? 0 : held * (x * y + y * z + z * x);
        if (step > 0) costs[b] = cost;
        else costs[b - 1]! += cost;
      }
    };
    sweep(0, BINS - 1, 1);
    sweep(BINS - 1, 0, -1);
    let best = 0;
    for (let b = 1; b < BINS - 1; b += 1)
      if (costs[b]! < costs[best]!) best = b;
    // What is up to the best bin goes first.
    let i = start;
    let j = end - 1;
    while (i <= j) {
      const p = order[i]!;
      if (binOf(p) <= best) i += 1;
      else {
        order[i] = order[j]!;
        order[j] = p;
        j -= 1;
      }
    }
    return i > start && i < end ? i : -1;
  };

  // Built depth first; what is left to do is on a stack.
  const todo: number[] = [0, count, 0, -1];
  while (todo.length > 0) {
    const parent = todo.pop()!;
    const depth = todo.pop()!;
    const end = todo.pop()!;
    const start = todo.pop()!;
    const node = nodes;
    nodes += 1;
    if (parent >= 0) links[2 * parent] = node;
    const at = 6 * node;
    bounds.fill(Infinity, at, at + 3).fill(-Infinity, at + 3, at + 6);
    for (let i = start; i < end; i += 1) {
      const p = 6 * order[i]!;
      for (let k = 0; k < 3; k += 1) {
        if (boxes[p + k]! < bounds[at + k]!) bounds[at + k] = boxes[p + k]!;
        if (boxes[p + k + 3]! > bounds[at + k + 3]!) {
          bounds[at + k + 3] = boxes[p + k + 3]!;
        }
      }
    }
    if (end - start <= LEAF) {
      links[2 * node] = start;
      links[2 * node + 1] = end - start;
      continue;
    }
    let cut = depth < DEEP ? split(start, end) : -1;
    if (cut < 0) cut = (start + end) >>> 1;
    todo.push(cut, end, depth + 1, node, start, cut, depth + 1, -1);
  }
  return {
    order,
    bounds: bounds.slice(0, 6 * nodes),
    links: links.slice(0, 2 * nodes),
  };
}

/** The boxes of a tree again, for primitives that moved. */
export function refit(tree: Tree, boxes: Float32Array): void {
  const { order, bounds, links } = tree;
  // A child comes after its parent.
  for (let node = links.length / 2 - 1; node >= 0; node -= 1) {
    const at = 6 * node;
    const count = links[2 * node + 1]!;
    bounds.fill(Infinity, at, at + 3).fill(-Infinity, at + 3, at + 6);
    const include = (from: Float32Array, b: number): void => {
      for (let k = 0; k < 3; k += 1) {
        bounds[at + k] = Math.min(bounds[at + k]!, from[b + k]!);
        bounds[at + k + 3] = Math.max(bounds[at + k + 3]!, from[b + k + 3]!);
      }
    };
    if (count > 0 || order.length === 0) {
      const start = links[2 * node]!;
      for (let i = start; i < start + count; i += 1)
        include(boxes, 6 * order[i]!);
    } else {
      include(bounds, at + 6);
      include(bounds, 6 * links[2 * node]!);
    }
  }
}

/** What a walk decides about a box, given where its numbers are. */
export type Visit = "skip" | "enter" | "all";

/**
 * Walks the tree: `box` says of each node whether to go in, or that
 * everything in it counts; `leaf` gets the primitives.
 */
export function walk(
  tree: Tree,
  box: (bounds: Float32Array, at: number) => Visit,
  leaf: (primitive: number, all: boolean) => void,
): void {
  if (tree.order.length === 0) return;
  const todo: number[] = [0];
  while (todo.length > 0) {
    const entry = todo.pop()!;
    const all = entry < 0;
    const node = all ? ~entry : entry;
    const visit = all ? "all" : box(tree.bounds, 6 * node);
    if (visit === "skip") continue;
    const inside = visit === "all";
    const [first, count] = [tree.links[2 * node]!, tree.links[2 * node + 1]!];
    if (count > 0) {
      for (let i = first; i < first + count; i += 1) {
        leaf(tree.order[i]!, inside);
      }
    } else if (inside) todo.push(~first, ~(node + 1));
    else todo.push(first, node + 1);
  }
}

/** What a search did, for tests and for whoever tunes a layer. */
export interface Work {
  boxes: number;
  primitives: number;
}

const entries = new Float64Array(2);

/**
 * Walks the tree nearest first along a ray. `enter` gives where the ray enters
 * a box, or infinity; `leaf` tries a primitive and gives how far the search
 * still has to go.
 */
export function walkAlong(
  tree: Tree,
  enter: (bounds: Float32Array, at: number) => number,
  leaf: (primitive: number) => number,
  limit: number,
  work: Work,
): void {
  if (tree.order.length === 0) return;
  let far = limit;
  const nodes: number[] = [0];
  const starts: number[] = [enter(tree.bounds, 0)];
  work.boxes += 1;
  while (nodes.length > 0) {
    const node = nodes.pop()!;
    const start = starts.pop()!;
    if (start > far || start === Infinity) continue;
    const [first, count] = [tree.links[2 * node]!, tree.links[2 * node + 1]!];
    if (count > 0) {
      for (let i = first; i < first + count; i += 1) {
        work.primitives += 1;
        far = Math.min(far, leaf(tree.order[i]!));
      }
      continue;
    }
    work.boxes += 2;
    entries[0] = enter(tree.bounds, 6 * (node + 1));
    entries[1] = enter(tree.bounds, 6 * first);
    const [near, other] = entries[0]! <= entries[1]! ? [0, 1] : [1, 0];
    const children = [node + 1, first];
    for (const side of [other, near]) {
      if (entries[side]! <= far && entries[side]! < Infinity) {
        nodes.push(children[side]!);
        starts.push(entries[side]!);
      }
    }
  }
}
