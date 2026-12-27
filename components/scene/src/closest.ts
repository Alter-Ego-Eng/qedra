/** The closest points of two sets of triangles, and what a measure says. */

import type { Vec3 } from "./layer.ts";
import { type Tree, buildTree } from "./tree.ts";
import { add, along, cross, dot, length, minus, times } from "./vector.ts";

export type Triangle = readonly [Vec3, Vec3, Vec3];

export interface Closest {
  readonly distance: number;
  readonly from: Vec3;
  readonly to: Vec3;
}

/** The point of a triangle closest to `p` (Ericson, 2005, 5.1.5). */
export function closestOn([a, b, c]: Triangle, p: Vec3): Vec3 {
  const [ab, ac, ap] = [minus(b, a), minus(c, a), minus(p, a)];
  const [d1, d2] = [dot(ab, ap), dot(ac, ap)];
  if (d1 <= 0 && d2 <= 0) return a;
  const bp = minus(p, b);
  const [d3, d4] = [dot(ab, bp), dot(ac, bp)];
  if (d3 >= 0 && d4 <= d3) return b;
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) return along(a, ab, d1 / (d1 - d3 || 1));
  const cp = minus(p, c);
  const [d5, d6] = [dot(ab, cp), dot(ac, cp)];
  if (d6 >= 0 && d5 <= d6) return c;
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) return along(a, ac, d2 / (d2 - d6 || 1));
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) {
    return along(b, minus(c, b), (d4 - d3) / (d4 - d3 + (d5 - d6) || 1));
  }
  const all = va + vb + vc;
  return add(a, add(times(ab, vb / all), times(ac, vc / all)));
}

const clamped = (t: number): number => Math.max(0, Math.min(1, t));

/** The closest points of two segments. */
function betweenSegments(p: Vec3, q: Vec3, r: Vec3, s: Vec3): [Vec3, Vec3] {
  const [d, e, w] = [minus(q, p), minus(s, r), minus(p, r)];
  const [a, b, c] = [dot(d, d), dot(d, e), dot(e, e)];
  const [f, g] = [dot(d, w), dot(e, w)];
  const denominator = a * c - b * b;
  let t = denominator > 0 ? clamped((b * g - c * f) / denominator) : 0;
  let u = c > 0 ? (b * t + g) / c : 0;
  if (u < 0 || u > 1 || c === 0) {
    u = clamped(u);
    t = a > 0 ? clamped((b * u - f) / a) : 0;
  }
  return [along(p, d, t), along(r, e, u)];
}

/** Where a segment goes through a triangle. */
function crossing(p: Vec3, q: Vec3, [a, b, c]: Triangle): Vec3 | null {
  const [d, e, f] = [minus(q, p), minus(b, a), minus(c, a)];
  const h = cross(d, f);
  const determinant = dot(e, h);
  if (determinant === 0) return null;
  const s = minus(p, a);
  const u = dot(s, h) / determinant;
  const k = cross(s, e);
  const v = dot(d, k) / determinant;
  const t = dot(f, k) / determinant;
  const inside = u >= 0 && v >= 0 && u + v <= 1 && t >= 0 && t <= 1;
  return inside ? along(p, d, t) : null;
}

export function betweenTriangles(a: Triangle, b: Triangle): Closest {
  let best: Closest = { distance: Infinity, from: a[0], to: b[0] };
  const offer = (from: Vec3, to: Vec3): void => {
    const distance = length(minus(to, from));
    if (distance < best.distance) best = { distance, from, to };
  };
  for (const i of [0, 1, 2] as const) {
    const [p, q] = [a[i], a[((i + 1) % 3) as 0 | 1 | 2]];
    const [r, s] = [b[i], b[((i + 1) % 3) as 0 | 1 | 2]];
    const met = crossing(p, q, b) ?? crossing(r, s, a);
    if (met) return { distance: 0, from: met, to: met };
    offer(p, closestOn(b, p));
    offer(closestOn(a, r), r);
    for (const j of [0, 1, 2] as const) {
      const other = [b[j], b[((j + 1) % 3) as 0 | 1 | 2]] as const;
      offer(...betweenSegments(p, q, ...other));
    }
  }
  return best;
}

const boxesOf = (triangles: readonly Triangle[]): Float64Array => {
  const boxes = new Float64Array(6 * triangles.length);
  for (const [i, corners] of triangles.entries()) {
    for (const k of [0, 1, 2] as const) {
      boxes[6 * i + k] = Math.min(...corners.map((c) => c[k]));
      boxes[6 * i + k + 3] = Math.max(...corners.map((c) => c[k]));
    }
  }
  return boxes;
};

type Numbers = Float32Array | Float64Array;

/** How far apart two boxes are. */
function apart(a: Numbers, i: number, b: Numbers, j: number): number {
  let sum = 0;
  for (let k = 0; k < 3; k += 1) {
    const gap = Math.max(
      a[i + k]! - b[j + k + 3]!,
      b[j + k]! - a[i + k + 3]!,
      0,
    );
    sum += gap * gap;
  }
  return Math.sqrt(sum);
}

/** The closest points of two sets, looking only where they may be. */
export function closestOf(
  a: readonly Triangle[],
  b: readonly Triangle[],
): Closest | null {
  if (a.length === 0 || b.length === 0) return null;
  // Counted from a corner of the content, where 32 bits are enough.
  const origin = a[0]![0];
  const near = (set: readonly Triangle[]): readonly Triangle[] =>
    set.map(([p, q, r]) => [
      minus(p, origin),
      minus(q, origin),
      minus(r, origin),
    ]);
  const [first, second] = [near(a), near(b)];
  const [boxes, others] = [boxesOf(first), boxesOf(second)];
  const loose = Float32Array.from(others, (v, i) => {
    const more = 1e-6 * Math.abs(v);
    return i % 6 < 3 ? v - more : v + more;
  });
  const tree: Tree = buildTree(loose);
  let best: Closest | null = null;
  let least = Infinity;
  for (const [i, triangle] of first.entries()) {
    const todo = [0];
    while (todo.length > 0 && least > 0) {
      const node = todo.pop()!;
      if (apart(boxes, 6 * i, tree.bounds, 6 * node) >= least) continue;
      const [start, count] = [tree.links[2 * node]!, tree.links[2 * node + 1]!];
      if (count === 0) {
        const [p, q] = [node + 1, start];
        const closer =
          apart(boxes, 6 * i, tree.bounds, 6 * p) <=
          apart(boxes, 6 * i, tree.bounds, 6 * q);
        todo.push(closer ? q : p, closer ? p : q);
        continue;
      }
      for (let k = start; k < start + count; k += 1) {
        const other = tree.order[k]!;
        if (apart(boxes, 6 * i, others, 6 * other) >= least) continue;
        const found = betweenTriangles(triangle, second[other]!);
        if (found.distance < least) {
          least = found.distance;
          best = found;
        }
      }
    }
  }
  return (
    best && {
      distance: best.distance,
      from: add(best.from, origin),
      to: add(best.to, origin),
    }
  );
}

/** The parts of a distance: along the level, up, and the slope in degrees. */
export function slopeOf(
  from: Vec3,
  to: Vec3,
  up: Vec3,
): {
  readonly distance: number;
  readonly rise: number;
  readonly run: number;
  readonly slope: number;
} {
  const by = minus(to, from);
  const rise = dot(by, up);
  const run = length(along(by, up, -rise));
  const slope = (Math.atan2(rise, run) * 180) / Math.PI;
  return { distance: length(by), rise, run, slope };
}
