/**
 * What a layer holds, checked, and laid out for the graphics card. Arrays are
 * kept as they are given; copies are made only of vertices that triangles of
 * several elements share, since a vertex there can say one owner.
 */

import {
  type LayerContent,
  type LinePart,
  type MeshPart,
  NOBODY,
  type Part,
  type PointPart,
} from "./layer.ts";

export class ContentError extends Error {
  override readonly name = "ContentError";
}

export type DrawnPart = MeshPart | LinePart | PointPart;

export const isDrawn = (part: Part): part is DrawnPart =>
  part.kind !== "labels";

/** How many vertices a triangle, a segment or a point has. */
export const CORNERS = { mesh: 3, lines: 2, points: 1 } as const;

export const indicesOf = (part: DrawnPart): Uint32Array | undefined =>
  part.kind === "points" ? undefined : part.indices;

export const primitivesOf = (part: DrawnPart): number =>
  (indicesOf(part)?.length ?? part.positions.length / 3) / CORNERS[part.kind];

function finite(numbers: Float32Array, what: string): void {
  for (let i = 0; i < numbers.length; i += 1) {
    if (!Number.isFinite(numbers[i]!)) {
      throw new ContentError(`${what}[${i}] is not finite`);
    }
  }
}

function below(numbers: Uint32Array, limit: number, what: string): void {
  for (let i = 0; i < numbers.length; i += 1) {
    if (
      numbers[i]! >= limit &&
      !(numbers[i] === NOBODY && what !== "indices")
    ) {
      throw new ContentError(`${what}[${i}] is ${numbers[i]!}, of ${limit}`);
    }
  }
}

function long(array: ArrayLike<unknown>, length: number, what: string): void {
  if (array.length !== length) {
    const problem = `${what} has ${array.length} numbers, not ${length}`;
    throw new ContentError(problem);
  }
}

/** Refuses what cannot be drawn, and says where it is. */
export function checkContent(name: string, content: LayerContent): void {
  const where = (path: string, work: () => void): void => {
    try {
      work();
    } catch (e) {
      if (!(e instanceof ContentError)) throw e;
      throw new ContentError(`layer ${name}, ${path}: ${e.message}`);
    }
  };
  const ids = new Set<string>();
  const count = content.elements.length;
  for (const [i, { id }] of content.elements.entries()) {
    if (id === "" || id.length > 200 || id.includes("\n") || ids.has(id)) {
      const problem = ids.has(id) ? "is there twice" : "is no identifier";
      throw new ContentError(`layer ${name}, element ${i}: ${id} ${problem}`);
    }
    ids.add(id);
  }
  for (const field of content.fields ?? []) {
    where(`field ${field.name}`, () => {
      if (field.elements) long(field.elements, count, "elements");
    });
  }
  const keys = new Set<string>();
  for (const part of content.parts) {
    where(`part ${part.key}`, () => {
      if (keys.has(part.key)) throw new ContentError("is there twice");
      keys.add(part.key);
      if (isDrawn(part)) checkPart(part, count, content);
      else {
        for (const { at, owner } of part.labels) {
          if (!at.every(Number.isFinite)) {
            throw new ContentError("a label is at a place that is not finite");
          }
          if (owner !== undefined) {
            below(Uint32Array.of(owner), count, "owner of a label");
          }
        }
      }
    });
  }
}

function checkPart(
  part: DrawnPart,
  elements: number,
  content: LayerContent,
): void {
  const { positions, owners, instances } = part;
  const indices = indicesOf(part);
  const corners = CORNERS[part.kind];
  if ((indices?.length ?? positions.length / 3) % corners !== 0) {
    const what = indices ? "indices" : "positions";
    throw new ContentError(
      `${what} end in the middle of one of the ${part.kind}`,
    );
  }
  finite(positions, "positions");
  if (indices) below(indices, positions.length / 3, "indices");
  if (owners) {
    long(owners, primitivesOf(part), "owners");
    below(owners, elements, "owners");
  }
  if (instances) {
    long(instances.matrices, 12 * instances.owners.length, "matrices");
    finite(instances.matrices, "matrices");
    below(instances.owners, elements, "owners of instances");
    if (owners) {
      throw new ContentError("owners are of the part or of its instances");
    }
  }
  if (part.kind === "mesh" && part.normals) {
    long(part.normals, positions.length, "normals");
  }
  if (part.displacement) {
    long(part.displacement, positions.length, "displacement");
    finite(part.displacement, "displacement");
  }
  for (const [name, { per, values }] of Object.entries(part.fields ?? {})) {
    if (!content.fields?.some((field) => field.name === name)) {
      throw new ContentError(`the layer has no field ${name}`);
    }
    if (per === "instance" && !instances) {
      throw new ContentError(
        `field ${name} is of instances, and there are none`,
      );
    }
    const count =
      per === "instance" ? instances!.owners.length : positions.length / 3;
    long(values, count, `field ${name}`);
  }
}

/** The vertices that parts of a layer have in common. */
export interface Vertices {
  readonly positions: Float32Array;
  readonly normals: Float32Array | undefined;
  readonly displacement: Float32Array | undefined;
  /**
   * The owner of each vertex; `undefined` where instances say it. Nobody is
   * the number after the last element.
   */
  readonly owners: Uint32Array | undefined;
  /** For each vertex after the given ones, the one it is a copy of. */
  readonly copies: Uint32Array;
  /** By part: the vertices of its primitives; `null` when they are in order. */
  readonly indices: ReadonlyMap<string, Uint32Array | null>;
}

/** Numbers of the given vertices, `size` for each, and of the copies. */
export function withCopies(
  numbers: Float32Array,
  size: number,
  copies: Uint32Array,
): Float32Array {
  if (copies.length === 0) return numbers;
  const all = new Float32Array(numbers.length + size * copies.length);
  all.set(numbers);
  for (const [i, vertex] of copies.entries()) {
    const from = size * vertex;
    all.set(numbers.subarray(from, from + size), numbers.length + size * i);
  }
  return all;
}

const NONE_YET = 0xfffffffe;

/** Parts that are given the same arrays share their vertices. */
export function verticesOf(
  parts: readonly DrawnPart[],
  elements: number,
): readonly Vertices[] {
  const groups = new Map<Float32Array, DrawnPart[][]>();
  const normalsOf = (part: DrawnPart): Float32Array | undefined =>
    part.kind === "mesh" ? part.normals : undefined;
  for (const part of parts) {
    const same = groups.get(part.positions) ?? [];
    groups.set(part.positions, same);
    const group = same.find(
      ([first]) =>
        normalsOf(first!) === normalsOf(part) &&
        first!.displacement === part.displacement &&
        !first!.instances === !part.instances,
    );
    if (group) group.push(part);
    else same.push([part]);
  }
  return [...groups.values()].flat().map((group): Vertices => {
    const [first] = group as [DrawnPart];
    const { positions, displacement } = first;
    const normals = normalsOf(first);
    if (first.instances) {
      const copies = new Uint32Array(0);
      const indices = new Map(
        group.map((part) => [part.key, indicesOf(part) ?? null]),
      );
      const owners = undefined;
      return { positions, normals, displacement, owners, copies, indices };
    }
    const count = positions.length / 3;
    const owners = new Uint32Array(count).fill(NONE_YET);
    const copied = new Map<number, number>();
    const copies: number[] = [];
    const copyOwners: number[] = [];
    const indices = new Map<string, Uint32Array | null>();
    for (const part of group) {
      const given = indicesOf(part);
      const corners = CORNERS[part.kind];
      let own: Uint32Array | null = null;
      const length = given?.length ?? count;
      for (let i = 0; i < length; i += 1) {
        const vertex = given ? given[i]! : i;
        const said = part.owners
          ? part.owners[Math.floor(i / corners)]!
          : NOBODY;
        const owner = said === NOBODY ? elements : said;
        const known = owners[vertex]!;
        if (known === owner) continue;
        if (known === NONE_YET) {
          owners[vertex] = owner;
          continue;
        }
        const pair = vertex * (elements + 1) + owner;
        let copy = copied.get(pair);
        if (copy === undefined) {
          copy = count + copies.length;
          copied.set(pair, copy);
          copies.push(vertex);
          copyOwners.push(owner);
        }
        own ??= given?.slice() ?? Uint32Array.from({ length }, (_, k) => k);
        own[i] = copy;
      }
      indices.set(part.key, own ?? given ?? null);
    }
    const all = new Uint32Array(count + copies.length);
    all.set(owners);
    all.set(copyOwners, count);
    for (let i = 0; i < count; i += 1)
      if (all[i] === NONE_YET) all[i] = elements;
    const doubled = Uint32Array.from(copies);
    return {
      positions: withCopies(positions, 3, doubled),
      normals: normals && withCopies(normals, 3, doubled),
      displacement: displacement && withCopies(displacement, 3, doubled),
      owners: all,
      copies: doubled,
      indices,
    };
  });
}

/* A sum over the edges of closed surfaces is zero: each edge is there as often
 * in one direction as in the other. Places are hashed, so that vertices at one
 * place are one; 64 bits of sum make a wrong zero a matter of chance alone. */

const bits = new DataView(new ArrayBuffer(4));

function stirred(a: number, b: number): number {
  let h = Math.imul(a ^ (b >>> 15) ^ (b << 17), 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b);
  return h ^ (h >>> 13);
}

function hashOf(positions: Float32Array, vertex: number, seed: number): number {
  let hash = seed;
  for (let k = 0; k < 3; k += 1) {
    // Without the sign of zero.
    bits.setFloat32(0, positions[3 * vertex + k]! + 0);
    hash = stirred(hash, bits.getInt32(0) + k);
  }
  return hash;
}

/**
 * Of each element, and of nobody after them, whether its solid parts are
 * closed together. An instance is as closed as its shape.
 */
export function closedOf(
  parts: readonly DrawnPart[],
  elements: number,
): Uint8Array {
  const sums = new Int32Array(2 * (elements + 1));
  const closed = new Uint8Array(elements + 1);
  const open = new Uint8Array(elements + 1);
  for (const part of parts) {
    if (part.kind !== "mesh" || part.solid !== true) continue;
    const { positions, indices, owners, instances } = part;
    const count = positions.length / 3;
    const [first, second] = [new Int32Array(count), new Int32Array(count)];
    for (let v = 0; v < count; v += 1) {
      first[v] = hashOf(positions, v, 0x2545f491);
      second[v] = hashOf(positions, v, 0x5bd1e995);
    }
    const shape = new Int32Array(2);
    for (let t = 0; t < primitivesOf(part); t += 1) {
      const said = owners ? owners[t]! : NOBODY;
      const owner = said === NOBODY ? elements : said;
      const [into, at] = instances ? [shape, 0] : [sums, 2 * owner];
      if (!instances) closed[owner] = 1;
      for (let k = 0; k < 3; k += 1) {
        const i = 3 * t + k;
        const j = 3 * t + ((k + 1) % 3);
        const a = indices ? indices[i]! : i;
        const b = indices ? indices[j]! : j;
        const forward =
          first[a]! < first[b]! ||
          (first[a] === first[b] && second[a]! < second[b]!);
        const [p, q] = forward ? [a, b] : [b, a];
        if (first[a] === first[b] && second[a] === second[b]) continue;
        const sign = forward ? 1 : -1;
        into[at]! += Math.imul(sign, stirred(first[p]!, first[q]!));
        into[at + 1]! += Math.imul(sign, stirred(second[p]!, second[q]!));
      }
    }
    if (!instances) continue;
    const whole = shape[0] === 0 && shape[1] === 0;
    for (const said of instances.owners) {
      const owner = said === NOBODY ? elements : said;
      closed[owner] = 1;
      if (!whole) open[owner] = 1;
    }
  }
  for (let e = 0; e <= elements; e += 1) {
    const zero = sums[2 * e] === 0 && sums[2 * e + 1] === 0;
    if (!zero || open[e] === 1) closed[e] = 0;
  }
  return closed;
}
