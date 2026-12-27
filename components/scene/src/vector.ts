/** Points, directions, planes and boxes in 64-bit numbers. */

import type { Vec3 } from "./layer.ts";

export const ZERO: Vec3 = [0, 0, 0];

export const add = (a: Vec3, b: Vec3): Vec3 => [
  a[0] + b[0],
  a[1] + b[1],
  a[2] + b[2],
];

export const minus = (a: Vec3, b: Vec3): Vec3 => [
  a[0] - b[0],
  a[1] - b[1],
  a[2] - b[2],
];

export const times = (a: Vec3, by: number): Vec3 => [
  a[0] * by,
  a[1] * by,
  a[2] * by,
];

/** `a`, and `by` times `b`. */
export const along = (a: Vec3, b: Vec3, by: number): Vec3 => [
  a[0] + b[0] * by,
  a[1] + b[1] * by,
  a[2] + b[2] * by,
];

export const dot = (a: Vec3, b: Vec3): number =>
  a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

export const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];

export const length = (a: Vec3): number => Math.hypot(a[0], a[1], a[2]);

/** The direction of `a`; of a point at zero, `otherwise`. */
export function direction(a: Vec3, otherwise: Vec3 = [0, 0, 1]): Vec3 {
  const l = length(a);
  return l > 0 && Number.isFinite(l) ? times(a, 1 / l) : otherwise;
}

export const mix = (a: Vec3, b: Vec3, t: number): Vec3 =>
  along(a, minus(b, a), t);

export const same = (a: Vec3, b: Vec3): boolean =>
  a[0] === b[0] && a[1] === b[1] && a[2] === b[2];

export const isFinite3 = (a: Vec3): boolean => a.every(Number.isFinite);

/** The points where `dot(normal, p) + offset` is at most 0 are kept. */
export interface Plane {
  readonly normal: Vec3;
  readonly offset: number;
}

export const planeAt = (point: Vec3, normal: Vec3): Plane => {
  const n = direction(normal);
  return { normal: n, offset: -dot(n, point) };
};

/** The same plane for coordinates that count from `origin`. */
export const planeFrom = (plane: Plane, origin: Vec3): Plane => ({
  normal: plane.normal,
  offset: plane.offset + dot(plane.normal, origin),
});

/** How far beyond the plane, in what is cut away, a point is. */
export const beyond = (plane: Plane, p: Vec3): number =>
  dot(plane.normal, p) + plane.offset;

export const isKept = (planes: readonly Plane[], p: Vec3): boolean =>
  planes.every((plane) => beyond(plane, p) <= 0);

export interface Box {
  readonly low: Vec3;
  readonly high: Vec3;
}

export function boxAround(points: Iterable<Vec3>): Box | null {
  const low: [number, number, number] = [Infinity, Infinity, Infinity];
  const high: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (const p of points) {
    for (const i of [0, 1, 2] as const) {
      low[i] = Math.min(low[i], p[i]);
      high[i] = Math.max(high[i], p[i]);
    }
  }
  return low[0] <= high[0] ? { low, high } : null;
}

export const boxOfBoxes = (boxes: Iterable<Box>): Box | null =>
  boxAround([...boxes].flatMap((box) => [box.low, box.high]));

export const centreOf = (box: Box): Vec3 => mix(box.low, box.high, 0.5);

export function cornersOf({ low, high }: Box): readonly Vec3[] {
  const corners: Vec3[] = [];
  for (const x of [low[0], high[0]]) {
    for (const y of [low[1], high[1]]) {
      for (const z of [low[2], high[2]]) corners.push([x, y, z]);
    }
  }
  return corners;
}

/** The six planes that keep what is inside a box. */
export function planesOf({ low, high }: Box): readonly Plane[] {
  return [
    planeAt(high, [1, 0, 0]),
    planeAt(low, [-1, 0, 0]),
    planeAt(high, [0, 1, 0]),
    planeAt(low, [0, -1, 0]),
    planeAt(high, [0, 0, 1]),
    planeAt(low, [0, 0, -1]),
  ];
}

export interface Ray {
  readonly origin: Vec3;
  /** Of length 1 in the view; not in the coordinates of an instance. */
  readonly direction: Vec3;
}

/** The part of a ray that planes keep, and the plane where it enters. */
export interface Stretch {
  readonly from: number;
  readonly to: number;
  readonly entry: number | null;
}

export function stretchOf(
  ray: Ray,
  planes: readonly Plane[],
  from: number,
): Stretch | null {
  let [start, end] = [from, Infinity];
  let entry: number | null = null;
  for (const [i, plane] of planes.entries()) {
    const slope = dot(plane.normal, ray.direction);
    const height = beyond(plane, ray.origin);
    if (slope === 0) {
      if (height > 0) return null;
    } else {
      const t = -height / slope;
      if (slope > 0) end = Math.min(end, t);
      else if (t > start) [start, entry] = [t, i];
    }
  }
  return start <= end ? { from: start, to: end, entry } : null;
}
