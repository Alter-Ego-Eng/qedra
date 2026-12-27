/** Helpers for whoever writes a layer: many small shapes as few draw calls. */

import { type MeshPart, NOBODY, type Vec3 } from "./layer.ts";
import { cross, direction, dot, minus } from "./vector.ts";

/** A shape of one element, before it is put together with others. */
export interface Shape {
  /** The index of its element in the layer. */
  readonly owner: number;
  readonly positions: Float32Array;
  readonly indices?: Uint32Array;
  readonly normals?: Float32Array;
}

/** As many vertices as 16-bit indices reach. */
const MOST = 0xffff;

/** Interleaves the bits of three numbers of 10 bits: near ones stay near. */
function mortonOf(x: number, y: number, z: number): number {
  let code = 0;
  for (let bit = 9; bit >= 0; bit -= 1) {
    code =
      code * 8 +
      (((x >> bit) & 1) * 4 + ((y >> bit) & 1) * 2 + ((z >> bit) & 1));
  }
  return code;
}

/**
 * Puts shapes together in parts, each drawn at once and each of shapes that
 * are near each other, so that what is out of sight costs little. All shapes
 * have normals or none has. `like` gives what the parts have in common.
 */
export function batched(
  key: string,
  shapes: readonly Shape[],
  like: Omit<
    MeshPart,
    "kind" | "key" | "positions" | "indices" | "normals" | "owners"
  > = {},
): readonly MeshPart[] {
  const middles = shapes.map(({ positions }): Vec3 => {
    const sum: [number, number, number] = [0, 0, 0];
    for (let i = 0; i < positions.length; i += 1)
      sum[(i % 3) as 0 | 1 | 2] += positions[i]!;
    const count = Math.max(1, positions.length / 3);
    return [sum[0] / count, sum[1] / count, sum[2] / count];
  });
  const [low, extent] = [
    [Infinity, Infinity, Infinity] as [number, number, number],
    [0, 0, 0] as [number, number, number],
  ];
  for (const k of [0, 1, 2] as const) {
    let high = -Infinity;
    for (const middle of middles) {
      low[k] = Math.min(low[k], middle[k]);
      high = Math.max(high, middle[k]);
    }
    extent[k] = high - low[k] || 1;
  }
  const codes = middles.map((middle) => {
    const at = (k: 0 | 1 | 2): number =>
      Math.floor(((middle[k] - low[k]) / extent[k]) * 1023);
    return mortonOf(at(0), at(1), at(2));
  });
  const order = shapes
    .map((_, i) => i)
    .toSorted((a, b) => codes[a]! - codes[b]! || a - b);
  const chunks: number[][] = [];
  let size = Infinity;
  for (const i of order) {
    const count = shapes[i]!.positions.length / 3;
    if (size + count > MOST) {
      chunks.push([]);
      size = 0;
    }
    chunks.at(-1)!.push(i);
    size += count;
  }
  return chunks.map((chunk, n): MeshPart => {
    const held = chunk.map((i) => shapes[i]!);
    const vertices = held.reduce((sum, s) => sum + s.positions.length, 0);
    const corners = held.reduce(
      (sum, s) => sum + (s.indices?.length ?? s.positions.length / 3),
      0,
    );
    const positions = new Float32Array(vertices);
    const normals = held.every((s) => s.normals)
      ? new Float32Array(vertices)
      : null;
    const indices = new Uint32Array(corners);
    const owners = new Uint32Array(corners / 3);
    let [p, c] = [0, 0];
    for (const shape of held) {
      const own =
        shape.indices ??
        shape.positions
          .map((_, i) => i)
          .subarray(0, shape.positions.length / 3);
      positions.set(shape.positions, p);
      if (normals) normals.set(shape.normals!, p);
      for (let i = 0; i < own.length; i += 1) indices[c + i] = own[i]! + p / 3;
      owners.fill(shape.owner, c / 3, (c + own.length) / 3);
      p += shape.positions.length;
      c += own.length;
    }
    return {
      ...like,
      kind: "mesh",
      key: `${key} ${n + 1}`,
      positions,
      indices,
      owners,
      ...(normals && { normals }),
    };
  });
}

/**
 * The segments where a shape has an edge: between two triangles that meet at
 * more than `angle` degrees, or of one triangle only. Positions for a part of
 * lines, with the owner of each segment.
 */
export function edgesOf(
  shape: Pick<MeshPart, "positions" | "indices" | "owners">,
  angle = 30,
): { readonly positions: Float32Array; readonly owners: Uint32Array } {
  const { positions, indices, owners } = shape;
  const count = (indices?.length ?? positions.length / 3) / 3;
  const least = Math.cos((angle * Math.PI) / 180);
  const at = (v: number): Vec3 => [
    positions[3 * v]!,
    positions[3 * v + 1]!,
    positions[3 * v + 2]!,
  ];
  const places = new Map<string, number>();
  const placeOf = (v: number): number => {
    const key = at(v)
      .map((x) => x + 0)
      .join();
    const known = places.get(key);
    if (known !== undefined) return known;
    places.set(key, v);
    return v;
  };
  const edges = new Map<
    string,
    { a: number; b: number; owner: number; normals: Vec3[] }
  >();
  for (let t = 0; t < count; t += 1) {
    const v = [0, 1, 2].map((k) =>
      placeOf(indices ? indices[3 * t + k]! : 3 * t + k),
    );
    const [p, q, r] = v.map(at) as [Vec3, Vec3, Vec3];
    const normal = direction(cross(minus(q, p), minus(r, p)));
    const owner = owners?.[t] ?? NOBODY;
    for (const [i, j] of [
      [0, 1],
      [1, 2],
      [2, 0],
    ] as const) {
      const [a, b] = v[i]! < v[j]! ? [v[i]!, v[j]!] : [v[j]!, v[i]!];
      if (a === b) continue;
      const key = `${owner} ${a} ${b}`;
      const edge = edges.get(key) ?? { a, b, owner, normals: [] };
      edge.normals.push(normal);
      edges.set(key, edge);
    }
  }
  const sharp = [...edges.values()].filter(
    ({ normals: [first, second, ...more] }) =>
      more.length > 0 || !second || dot(first!, second) < least,
  );
  return {
    positions: Float32Array.from(
      sharp.flatMap(({ a, b }) => [...at(a), ...at(b)]),
    ),
    owners: Uint32Array.from(sharp, ({ owner }) => owner),
  };
}
