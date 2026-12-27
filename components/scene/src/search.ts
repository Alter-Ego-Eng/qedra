/**
 * What is under a ray, inside a frustum or closest to something, in one part
 * of a layer. All coordinates count from the origin of the layer.
 */

import { CORNERS, type DrawnPart, indicesOf, primitivesOf } from "./content.ts";
import { NOBODY, type Vec3 } from "./layer.ts";
import { type Tree, type Visit, type Work, walk, walkAlong } from "./tree.ts";
import {
  type Plane,
  type Ray,
  beyond,
  cross,
  direction,
  dot,
  minus,
} from "./vector.ts";

/** How far from a segment or a point the pointer finds it. */
export interface Reach {
  /** At the origin of the ray, and more for each unit along it. */
  readonly base: number;
  readonly slope: number;
}

export interface PartHit {
  /** How far along the ray it counts as, which decides what is nearest. */
  readonly at: number;
  /** How far along the ray it is. */
  readonly along: number;
  readonly primitive: number;
  readonly instance: number | null;
  readonly owner: number;
  readonly normal: Vec3 | null;
}

export interface Search {
  readonly ray: Ray;
  readonly from: number;
  readonly to: number;
  readonly reach: Reach;
  /** By owner, as `Uint8Array`: 1 for those looked for. */
  readonly wanted: Uint8Array;
  readonly work: Work;
}

type Matrix = Float32Array;

/** A point, or with `w` 0 a direction, by the matrix at `at` in `m`. */
const through = (m: Matrix, at: number, p: Vec3, w: 0 | 1): Vec3 => [
  m[at]! * p[0] + m[at + 1]! * p[1] + m[at + 2]! * p[2] + w * m[at + 3]!,
  m[at + 4]! * p[0] + m[at + 5]! * p[1] + m[at + 6]! * p[2] + w * m[at + 7]!,
  m[at + 8]! * p[0] + m[at + 9]! * p[1] + m[at + 10]! * p[2] + w * m[at + 11]!,
];

/** The ray in the coordinates of an instance; `null` for one that is flat. */
function rayInto(m: Matrix, at: number, ray: Ray): Ray | null {
  const row = (k: number): Vec3 => [m[at + k]!, m[at + k + 1]!, m[at + k + 2]!];
  const [a, b, c] = [row(0), row(4), row(8)];
  const [bc, ca, ab] = [cross(b, c), cross(c, a), cross(a, b)];
  const determinant = dot(a, bc);
  if (determinant === 0) return null;
  // The inverse has the cross products as its columns.
  const back = (p: Vec3): Vec3 => [
    (bc[0] * p[0] + ca[0] * p[1] + ab[0] * p[2]) / determinant,
    (bc[1] * p[0] + ca[1] * p[1] + ab[1] * p[2]) / determinant,
    (bc[2] * p[0] + ca[2] * p[1] + ab[2] * p[2]) / determinant,
  ];
  const place: Vec3 = [m[at + 3]!, m[at + 7]!, m[at + 11]!];
  return {
    origin: back(minus(ray.origin, place)),
    direction: back(ray.direction),
  };
}

/** Where a ray enters a box widened by `wide`, or infinity. */
function entering(
  { origin: o, direction: d }: Ray,
  bounds: Float32Array,
  at: number,
  from: number,
  wide: number,
): number {
  let [start, end] = [from, Infinity];
  for (let k = 0; k < 3; k += 1) {
    const low = bounds[at + k]! - wide;
    const high = bounds[at + k + 3]! + wide;
    if (d[k] === 0) {
      if (o[k]! < low || o[k]! > high) return Infinity;
      continue;
    }
    const a = (low - o[k]!) / d[k]!;
    const b = (high - o[k]!) / d[k]!;
    // A little more, for what rounding takes away from a box without depth.
    const loose = 4e-16 * Math.max(Math.abs(a), Math.abs(b));
    start = Math.max(start, Math.min(a, b) - loose);
    end = Math.min(end, Math.max(a, b) + loose);
  }
  return start <= end ? start : Infinity;
}

/** Whether any part of a triangle, a segment or a point is kept by planes. */
export function isTouched(
  corners: readonly Vec3[],
  planes: readonly Plane[],
): boolean {
  let polygon = corners;
  for (const plane of planes) {
    const kept: Vec3[] = [];
    for (const [i, p] of polygon.entries()) {
      const q = polygon[(i + 1) % polygon.length]!;
      const [a, b] = [beyond(plane, p), beyond(plane, q)];
      if (a <= 0) kept.push(p);
      if (a * b < 0) {
        const t = a / (a - b);
        kept.push([
          p[0] + (q[0] - p[0]) * t,
          p[1] + (q[1] - p[1]) * t,
          p[2] + (q[2] - p[2]) * t,
        ]);
      }
    }
    if (kept.length === 0) return false;
    polygon = kept;
  }
  return true;
}

function visitOf(
  planes: readonly Plane[],
  bounds: Float32Array,
  at: number,
): Visit {
  let whole = true;
  for (const { normal: n, offset } of planes) {
    let [least, most] = [offset, offset];
    for (let k = 0; k < 3; k += 1) {
      const a = n[k]! * bounds[at + k]!;
      const b = n[k]! * bounds[at + k + 3]!;
      least += Math.min(a, b);
      most += Math.max(a, b);
    }
    if (least > 0) return "skip";
    if (most > 0) whole = false;
  }
  return whole ? "all" : "enter";
}

export class PartSearch {
  readonly part: DrawnPart;
  readonly count: number;
  /** What a primitive without an owner says: the last element and one. */
  readonly #nobody: number;
  readonly #corners: 1 | 2 | 3;
  #positions: Float32Array;
  #matrices: Float32Array | null;
  #factor = 0;
  #displacement: Float32Array | undefined;
  /** Of the primitives, and of the instances. */
  tree: Tree | null = null;
  instances: Tree | null = null;

  constructor(part: DrawnPart, elements: number) {
    this.part = part;
    this.count = primitivesOf(part);
    this.#nobody = elements;
    this.#corners = CORNERS[part.kind];
    this.#positions = part.positions;
    this.#matrices = part.instances?.matrices ?? null;
    this.#displacement = part.displacement;
  }

  get displacement(): Float32Array | undefined {
    return this.#displacement;
  }

  /** Takes other numbers: the trees have to be made to fit them. */
  change(
    positions: Float32Array | undefined,
    matrices: Float32Array | undefined,
    displacement: Float32Array | undefined,
    factor: number,
  ): void {
    this.#positions = positions ?? this.#positions;
    this.#matrices = matrices ?? this.#matrices;
    this.#displacement = displacement ?? this.#displacement;
    this.#factor = factor;
  }

  #owner(primitive: number, instance: number | null): number {
    const { owners, instances } = this.part;
    const said =
      instance === null ? owners?.[primitive] : instances?.owners[instance];
    return said === undefined || said === NOBODY ? this.#nobody : said;
  }

  /** The corner `k` of a primitive, in the coordinates of its shape. */
  corner(primitive: number, k: number): Vec3 {
    const i = this.#corners * primitive + k;
    const at = 3 * (indicesOf(this.part)?.[i] ?? i);
    const p = this.#positions;
    const d = this.#factor === 0 ? undefined : this.#displacement;
    if (!d) return [p[at]!, p[at + 1]!, p[at + 2]!];
    const f = this.#factor;
    return [
      p[at]! + f * d[at]!,
      p[at + 1]! + f * d[at + 1]!,
      p[at + 2]! + f * d[at + 2]!,
    ];
  }

  /** The corners of a primitive where they are drawn. */
  cornersOf(primitive: number, instance: number | null): readonly Vec3[] {
    const corners: Vec3[] = [];
    for (let k = 0; k < this.#corners; k += 1) {
      const p = this.corner(primitive, k);
      const placed =
        instance === null ? p : through(this.#matrices!, 12 * instance, p, 1);
      corners.push(placed);
    }
    return corners;
  }

  /** The box of each primitive, in the coordinates of its shape. */
  boxes(): Float32Array {
    const boxes = new Float32Array(6 * this.count);
    for (let i = 0; i < this.count; i += 1) {
      const at = 6 * i;
      boxes.fill(Infinity, at, at + 3).fill(-Infinity, at + 3, at + 6);
      for (let k = 0; k < this.#corners; k += 1) {
        const p = this.corner(i, k);
        for (let a = 0; a < 3; a += 1) {
          boxes[at + a] = Math.min(boxes[at + a]!, Math.fround(p[a]!));
          boxes[at + a + 3] = Math.max(boxes[at + a + 3]!, Math.fround(p[a]!));
        }
      }
    }
    return boxes;
  }

  /** The box of each instance, around the box of the shape. */
  instanceBoxes(boxes: Float32Array): Float32Array | null {
    const m = this.#matrices;
    if (!m) return null;
    const shape = [
      Infinity,
      Infinity,
      Infinity,
      -Infinity,
      -Infinity,
      -Infinity,
    ];
    for (let i = 0; i < boxes.length; i += 1) {
      const k = i % 6;
      shape[k] =
        k < 3 ? Math.min(shape[k]!, boxes[i]!) : Math.max(shape[k]!, boxes[i]!);
    }
    const all = new Float32Array(m.length / 2);
    for (let i = 0; i < m.length / 12; i += 1) {
      for (let a = 0; a < 3; a += 1) {
        let low = m[12 * i + 4 * a + 3]!;
        let high = low;
        for (let k = 0; k < 3 && boxes.length > 0; k += 1) {
          const by = m[12 * i + 4 * a + k]!;
          const [p, q] = [by * shape[k]!, by * shape[k + 3]!];
          low += Math.min(p, q);
          high += Math.max(p, q);
        }
        // Outwards, so that rounding to 32 bits loses nothing.
        const loose = 1e-7 * Math.max(Math.abs(low), Math.abs(high));
        all[6 * i + a] = low - loose;
        all[6 * i + a + 3] = high + loose;
      }
    }
    return all;
  }

  /** Widens the box of each owner, six numbers, by what is given here. */
  gather(
    owners: Float32Array,
    boxes: Float32Array,
    instances: Float32Array | null,
  ): void {
    const from = instances ?? boxes;
    for (let i = 0; i < from.length / 6; i += 1) {
      const owner = instances ? this.#owner(0, i) : this.#owner(i, null);
      for (let k = 0; k < 3; k += 1) {
        const at = 6 * owner + k;
        owners[at] = Math.min(owners[at]!, from[6 * i + k]!);
        owners[at + 3] = Math.max(owners[at + 3]!, from[6 * i + k + 3]!);
      }
    }
  }

  /**
   * Tries what a ray may meet, nearest boxes first. `found` gets each hit and
   * says how far the search still has to go.
   */
  #along(search: Search, found: (hit: PartHit) => number, limit: number): void {
    const { tree, instances } = this;
    if (!tree) return;
    const { ray, from, reach, wanted, work } = search;
    let far = limit;
    const inShape = (
      r: Ray,
      instance: number | null,
      scale: number,
    ): number => {
      const flat = this.part.kind === "mesh";
      // The reach where the box is, in the units of the shape.
      const wide = (bounds: Float32Array, at: number): number => {
        if (flat) return 0;
        let [far2, size] = [0, 0];
        for (let k = 0; k < 3; k += 1) {
          const [low, high] = [bounds[at + k]!, bounds[at + k + 3]!];
          const away = Math.max(
            Math.abs(low - r.origin[k]!),
            Math.abs(high - r.origin[k]!),
          );
          far2 += away * away;
          size += r.direction[k]! * r.direction[k]!;
        }
        const along = Math.sqrt(far2 / size);
        return (reach.base + reach.slope * along) * scale;
      };
      walkAlong(
        tree,
        (bounds, at) => entering(r, bounds, at, from, wide(bounds, at)),
        (primitive) => {
          const owner = this.#owner(primitive, instance);
          if (wanted[owner] !== 1) return far;
          const hit = flat
            ? this.#triangle(r, primitive, instance, owner, from)
            : this.#thin(search, primitive, instance, owner);
          if (hit && hit.at <= far) far = found(hit);
          return far;
        },
        far,
        work,
      );
      return far;
    };
    if (!this.#matrices) {
      inShape(ray, null, 1);
      return;
    }
    if (!instances) return;
    const thin = this.part.kind !== "mesh";
    walkAlong(
      instances,
      (bounds, at) => {
        let wide = 0;
        if (thin) {
          const away = [0, 1, 2].map((k) =>
            Math.max(
              Math.abs(bounds[at + k]! - ray.origin[k]!),
              Math.abs(bounds[at + k + 3]! - ray.origin[k]!),
            ),
          );
          wide = reach.base + reach.slope * Math.hypot(...away);
        }
        return entering(ray, bounds, at, from, wide);
      },
      (instance) => {
        if (wanted[this.#owner(0, instance)] !== 1) return far;
        const m = this.#matrices!;
        const inside = rayInto(m, 12 * instance, ray);
        // The direction gets longer as the shape gets smaller.
        const scale = inside ? Math.hypot(...inside.direction) : 1;
        return inside ? inShape(inside, instance, scale) : far;
      },
      far,
      work,
    );
  }

  /** Möller and Trumbore's test, from both sides. */
  #triangle(
    ray: Ray,
    primitive: number,
    instance: number | null,
    owner: number,
    from: number,
  ): PartHit | null {
    const a = this.corner(primitive, 0);
    const e = minus(this.corner(primitive, 1), a);
    const f = minus(this.corner(primitive, 2), a);
    const p = cross(ray.direction, f);
    const determinant = dot(e, p);
    if (determinant === 0) return null;
    const s = minus(ray.origin, a);
    const u = dot(s, p) / determinant;
    if (!(u >= 0 && u <= 1)) return null;
    const q = cross(s, e);
    const v = dot(ray.direction, q) / determinant;
    if (!(v >= 0 && u + v <= 1)) return null;
    const at = dot(f, q) / determinant;
    if (!(at >= from)) return null;
    // Outwards by the order of the corners, where they are placed.
    const [i, j, k] = this.cornersOf(primitive, instance) as readonly [
      Vec3,
      Vec3,
      Vec3,
    ];
    const normal = direction(cross(minus(j, i), minus(k, i)));
    return { at, along: at, primitive, instance, owner, normal };
  }

  /** A segment or a point, found from as far as the reach goes. */
  #thin(
    search: Search,
    primitive: number,
    instance: number | null,
    owner: number,
  ): PartHit | null {
    const { ray, reach, from } = search;
    const [a, b] = this.cornersOf(primitive, instance) as readonly [
      Vec3,
      Vec3?,
    ];
    const w = minus(ray.origin, a);
    const d = ray.direction;
    let along = -dot(w, d);
    let s = 0;
    if (b) {
      const e = minus(b, a);
      const [ee, de, we] = [dot(e, e), dot(d, e), dot(w, e)];
      const denominator = ee - de * de;
      const free =
        denominator > 1e-12 * ee ? (we + along * de) / denominator : 0;
      s = Math.max(0, Math.min(1, free));
      along = s * de - dot(w, d);
    }
    if (along < from) return null;
    const e = b ? minus(b, a) : ([0, 0, 0] as Vec3);
    const apart = Math.hypot(
      w[0] + along * d[0] - s * e[0],
      w[1] + along * d[1] - s * e[1],
      w[2] + along * d[2] - s * e[2],
    );
    const reached = reach.base + reach.slope * along;
    if (apart > reached) return null;
    // In front of the surface it is drawn on.
    const at = Math.max(from, along - 2 * reached);
    return { at, along, primitive, instance, owner, normal: null };
  }

  nearest(search: Search): PartHit | null {
    let best: PartHit | null = null;
    this.#along(
      search,
      (hit) => {
        // Of two at one place the first given, whatever the tree.
        if (
          !best ||
          hit.at < best.at ||
          (hit.at === best.at && hit.primitive < best.primitive)
        ) {
          best = hit;
        }
        return best.at;
      },
      search.to,
    );
    return best;
  }

  /** Every hit from here on, in no order. */
  all(search: Search, found: (hit: PartHit) => void): void {
    this.#along(
      search,
      (hit) => {
        found(hit);
        return Infinity;
      },
      Infinity,
    );
  }

  /** Marks with 1 the owners that planes keep something of. */
  mark(planes: readonly Plane[], wanted: Uint8Array, marked: Uint8Array): void {
    const { tree, instances } = this;
    if (!tree) return;
    const test = (instance: number | null, done: () => boolean): void => {
      const m = this.#matrices;
      const own =
        instance === null
          ? planes
          : planes.map((plane) => planeInto(m!, 12 * instance, plane));
      walk(
        tree,
        (bounds, at) => (done() ? "skip" : visitOf(own, bounds, at)),
        (primitive, all) => {
          const owner = this.#owner(primitive, instance);
          if (wanted[owner] !== 1 || marked[owner] === 1) return;
          const corners = all ? [] : this.cornersOf(primitive, instance);
          if (all || isTouched(corners, planes)) marked[owner] = 1;
        },
      );
    };
    if (!this.#matrices) {
      test(null, () => false);
      return;
    }
    if (!instances) return;
    walk(
      instances,
      (bounds, at) => visitOf(planes, bounds, at),
      (instance, all) => {
        const owner = this.#owner(0, instance);
        if (wanted[owner] !== 1 || marked[owner] === 1) return;
        if (all) marked[owner] = 1;
        else test(instance, () => marked[owner] === 1);
      },
    );
  }

  /** Takes the mark from owners that planes do not keep whole. */
  unmarkCut(planes: readonly Plane[], marked: Uint8Array): void {
    const m = this.#matrices;
    const times = m ? m.length / 12 : 1;
    for (let i = 0; i < times; i += 1) {
      const instance = m ? i : null;
      for (let p = 0; p < this.count; p += 1) {
        const owner = this.#owner(p, instance);
        if (marked[owner] !== 1) continue;
        const cut = this.cornersOf(p, instance).some((corner) =>
          planes.some((plane) => beyond(plane, corner) > 0),
        );
        if (cut) marked[owner] = 0;
      }
    }
  }

  /** The triangles of an owner, or its segments and points as flat ones. */
  trianglesOf(owner: number): (readonly [Vec3, Vec3, Vec3])[] {
    const triangles: (readonly [Vec3, Vec3, Vec3])[] = [];
    const m = this.#matrices;
    for (let i = 0; i < (m ? m.length / 12 : 1); i += 1) {
      const instance = m ? i : null;
      if (instance !== null && this.#owner(0, instance) !== owner) continue;
      for (let p = 0; p < this.count; p += 1) {
        if (this.#owner(p, instance) !== owner) continue;
        const [a, b, c] = this.cornersOf(p, instance);
        triangles.push([a!, b ?? a!, c ?? b ?? a!]);
      }
    }
    return triangles;
  }
}

/** A plane in the coordinates of an instance; its normal is not of length 1. */
function planeInto(m: Matrix, at: number, { normal: n, offset }: Plane): Plane {
  const by = (k: number): number =>
    n[0] * m[at + k]! + n[1] * m[at + 4 + k]! + n[2] * m[at + 8 + k]!;
  return { normal: [by(0), by(1), by(2)], offset: offset + by(3) };
}
