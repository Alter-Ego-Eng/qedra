/**
 * A warehouse, made by a program: a floor, walls, shelves of boxes, and the
 * land around it. Lengths are in millimetres, and it stands 500 km from where
 * its coordinates count from, as real sites do.
 */

import {
  type Layer,
  type MeshPart,
  type SceneElement,
  type Shape,
  batched,
  edgesOf,
} from "../src/index.ts";

export const SITE = [500_000_000, 4_649_000_000, 0] as const;

/** A closed box between two corners, its triangles outwards. */
export function box(
  low: readonly [number, number, number],
  high: readonly [number, number, number],
): { readonly positions: Float32Array; readonly indices: Uint32Array } {
  const positions = new Float32Array(24);
  for (let i = 0; i < 8; i += 1) {
    positions[3 * i] = (i & 1 ? high : low)[0];
    positions[3 * i + 1] = (i & 2 ? high : low)[1];
    positions[3 * i + 2] = (i & 4 ? high : low)[2];
  }
  // prettier-ignore
  const indices = Uint32Array.of(
    0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4,
    2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5,
  );
  return { positions, indices };
}

/** Rows of shelves, and how many boxes along each and above one another. */
export interface Measures {
  readonly rows: number;
  readonly bays: number;
  readonly levels: number;
}

const BAY = 1200;
const LEVEL = 900;
const ROW = 3000;

export function warehouse({ rows, bays, levels }: Measures): readonly Layer[] {
  const width = bays * BAY + 4000;
  const depth = rows * ROW + 2000;
  const height = levels * LEVEL + 1500;
  const elements: SceneElement[] = [];
  const shapes: Shape[] = [];
  const add = (
    element: SceneElement,
    ...boxes: readonly (readonly [
      readonly [number, number, number],
      readonly [number, number, number],
    ])[]
  ): void => {
    const owner = elements.push(element) - 1;
    for (const [low, high] of boxes) shapes.push({ owner, ...box(low, high) });
  };
  const grey = [0.74, 0.73, 0.7] as const;
  add({ id: "floor", name: "Floor", groups: ["structure"], colour: grey }, [
    [0, 0, -300],
    [width, depth, 0],
  ]);
  const wall = (
    id: string,
    name: string,
    low: readonly [number, number],
    high: readonly [number, number],
  ): void => {
    add(
      { id, name, groups: ["structure", "walls"], colour: [0.86, 0.82, 0.74] },
      [
        [...low, 0],
        [...high, height],
      ],
    );
  };
  wall("wall:west", "West wall", [0, 0], [200, depth]);
  wall("wall:east", "East wall", [width - 200, 0], [width, depth]);
  wall("wall:north", "North wall", [200, depth - 200], [width - 200, depth]);
  for (let row = 0; row < rows; row += 1) {
    const y = 1500 + row * ROW;
    const posts = Array.from({ length: bays + 1 }, (_, bay) => {
      const x = 1900 + bay * BAY;
      return [
        [x, y, 0],
        [x + 80, y + 80, levels * LEVEL],
      ] as const;
    });
    const boards = Array.from({ length: levels }, (_, level) => {
      const z = 100 + level * LEVEL;
      return [
        [1900, y - 400, z],
        [1900 + bays * BAY + 80, y + 480, z + 40],
      ] as const;
    });
    add(
      {
        id: `shelf:${row + 1}`,
        name: `Shelf ${row + 1}`,
        groups: ["shelves"],
        colour: [0.25, 0.42, 0.6],
      },
      ...posts,
      ...boards,
    );
  }
  const solids = batched("solids", shapes, { solid: true });
  const building: Layer = {
    name: "building",
    origin: SITE,
    elements,
    parts: [
      ...solids,
      ...solids.map((part) => ({
        kind: "lines" as const,
        key: `edges of ${part.key}`,
        colour: [0.2, 0.22, 0.25] as const,
        ...edgesOf(part),
      })),
      {
        kind: "labels",
        key: "names",
        labels: elements
          .map(({ name, id }, owner) => ({ text: name!, id, owner }))
          .filter(({ id }) => id.startsWith("shelf:"))
          .map(({ text, owner }, row) => ({
            text,
            owner,
            at: [1900, 1500 + row * ROW, levels * LEVEL + 300] as const,
          })),
      },
    ],
  };

  // Boxes are one shape drawn many times, each with its own size.
  const count = rows * bays * levels;
  const matrices = new Float32Array(12 * count);
  const weights = new Float32Array(count);
  const owners = new Uint32Array(count);
  const packed: SceneElement[] = [];
  // Numbers that look like chance and are the same each time.
  let seed = 7;
  const chance = (): number => {
    seed = (Math.imul(seed, 1_103_515_245) + 12_345) & 0x7fffffff;
    return seed / 0x7fffffff;
  };
  let i = 0;
  for (let row = 0; row < rows; row += 1) {
    for (let bay = 0; bay < bays; bay += 1) {
      for (let level = 0; level < levels; level += 1) {
        const [w, d, h] = [
          500 + 450 * chance(),
          450 + 300 * chance(),
          300 + 400 * chance(),
        ];
        const x = 1900 + bay * BAY + 140 + (BAY - 140 - w) / 2;
        const y = 1540 + row * ROW - d / 2;
        const z = 140 + level * LEVEL;
        matrices.set([w, 0, 0, x, 0, d, 0, y, 0, 0, h, z], 12 * i);
        // The scales of the last bay are broken.
        weights[i] =
          bay === bays - 1 ? NaN : (w * d * h * (1 + chance())) / 1e7;
        owners[i] = i;
        packed.push({
          id: `box:${row + 1}-${bay + 1}-${level + 1}`,
          name: `Box ${row + 1}-${bay + 1}-${level + 1}`,
          groups: [`level ${level + 1}`],
          colour: [0.76, 0.58, 0.38],
        });
        i += 1;
      }
    }
  }
  const crate: MeshPart = {
    kind: "mesh",
    key: "crates",
    ...box([0, 0, 0], [1, 1, 1]),
    instances: { matrices, owners },
    solid: true,
  };
  const boxes: Layer = {
    name: "boxes",
    origin: SITE,
    elements: packed,
    parts: [crate],
    fields: [
      { name: "weight", label: "Weight", unit: "kg", elements: weights },
    ],
  };

  // Two hundred times as wide as the building.
  const far = 200 * width;
  const land: Layer = {
    name: "land",
    origin: [SITE[0] + width / 2, SITE[1] + depth / 2, SITE[2] - 350],
    elements: [{ id: "land", name: "Land", colour: [0.62, 0.7, 0.52] }],
    parts: [
      {
        kind: "mesh",
        key: "ground",
        positions: Float32Array.of(
          -far,
          -far,
          0,
          far,
          -far,
          0,
          far,
          far,
          0,
          -far,
          far,
          0,
        ),
        indices: Uint32Array.of(0, 1, 2, 0, 2, 3),
        owners: Uint32Array.of(0, 0),
      },
    ],
  };
  return [building, boxes, land];
}
