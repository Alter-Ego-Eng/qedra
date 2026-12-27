/** Searches find what looking at everything finds, by looking at little. */

import assert from "node:assert/strict";
import test from "node:test";
import { type DrawnPart } from "../src/content.ts";
import type { Vec3 } from "../src/layer.ts";
import { type PartHit, PartSearch, type Search } from "../src/search.ts";
import { buildTree, refit } from "../src/tree.ts";
import { type Plane, beyond, direction, planeAt } from "../src/vector.ts";
import { chance } from "./chance.ts";

function ready(part: DrawnPart, elements: number): PartSearch {
  const search = new PartSearch(part, elements);
  const boxes = search.boxes();
  search.tree = buildTree(boxes);
  const instances = search.instanceBoxes(boxes);
  if (instances) search.instances = buildTree(instances);
  return search;
}

const all = (count: number): Uint8Array => new Uint8Array(count + 1).fill(1);

const along = (
  origin: Vec3,
  towards: Vec3,
  wanted: Uint8Array,
  reach = { base: 0, slope: 0 },
): Search => ({
  ray: { origin, direction: direction(towards) },
  from: 0,
  to: Infinity,
  reach,
  wanted,
  work: { boxes: 0, primitives: 0 },
});

/** Small triangles all over a cube, one element each. */
function cloud(count: number, seed: number, size = 4) {
  const next = chance(seed);
  const positions = new Float32Array(9 * count);
  for (let t = 0; t < count; t += 1) {
    const centre = [next(), next(), next()];
    for (let i = 0; i < 9; i += 1) {
      positions[9 * t + i] = 100 * centre[i % 3]! + size * (next() - 0.5);
    }
  }
  const owners = Uint32Array.from({ length: count }, (_, i) => i);
  return { kind: "mesh", key: "cloud", positions, owners } as const;
}

/** Without the tree: a leaf that holds everything. */
function slow(part: DrawnPart, elements: number): PartSearch {
  const search = new PartSearch(part, elements);
  const count = search.count;
  search.tree = {
    order: Uint32Array.from({ length: count }, (_, i) => i),
    bounds: Float32Array.of(-1e9, -1e9, -1e9, 1e9, 1e9, 1e9),
    links: Uint32Array.of(0, count),
  };
  return search;
}

test("a ray finds the nearest triangle, and tries few", () => {
  const part = cloud(5000, 1);
  const before = part.positions.slice();
  const [fast, brute] = [ready(part, 5000), slow(part, 5000)];
  const next = chance(2);
  let [tried, hits] = [0, 0];
  for (let i = 0; i < 400; i += 1) {
    const from: Vec3 = [-20, 100 * next(), 100 * next()];
    const to: Vec3 = [100, 100 * next() - from[1], 100 * next() - from[2]];
    const search = along(from, to, all(5000));
    const [a, b] = [
      fast.nearest(search),
      brute.nearest(along(from, to, all(5000))),
    ];
    assert.deepEqual(a, b);
    if (a) hits += 1;
    tried += search.work.primitives;
  }
  assert.ok(hits > 100, `${hits} hits`);
  assert.ok(tried / 400 < 60, `${tried / 400} of 5000 tried for each ray`);
  // What was given is as it was.
  assert.deepEqual(part.positions, before);
});

test("what is not wanted is seen through", () => {
  const part = cloud(3000, 3, 20);
  const search = ready(part, 3000);
  const ray = [
    [50, 50, -50],
    [0.01, 0.02, 1],
  ] as const;
  const first = search.nearest(along(ray[0], ray[1], all(3000)))!;
  const wanted = all(3000);
  wanted[first.owner] = 0;
  const second = search.nearest(along(ray[0], ray[1], wanted));
  assert.ok(second && second.at > first.at && second.owner !== first.owner);
  const hits: PartHit[] = [];
  search.all(along(ray[0], ray[1], all(3000)), (hit) => hits.push(hit));
  hits.sort((a, b) => a.at - b.at);
  assert.equal(hits[0]!.owner, first.owner);
  assert.equal(hits[1]!.owner, second.owner);
});

test("instances are found where they are placed, also when stretched", () => {
  const shape = cloud(50, 4, 60);
  const next = chance(5);
  const count = 200;
  const matrices = new Float32Array(12 * count);
  for (let i = 0; i < matrices.length; i += 1) {
    matrices[i] = i % 4 === 3 ? 3000 * next() : 2 * next() - 1;
  }
  const owners = Uint32Array.from({ length: count }, (_, i) => i);
  const { owners: _, ...rest } = shape;
  const part = { ...rest, instances: { matrices, owners } } as const;
  const fast = ready(part, count);
  // The same triangles, each where its instance puts it.
  const positions = new Float32Array(9 * 50 * count);
  for (let i = 0; i < count; i += 1) {
    for (let t = 0; t < 50; t += 1) {
      const corners = fast.cornersOf(t, i);
      positions.set(corners.flat(), 9 * (50 * i + t));
    }
  }
  const placed = Uint32Array.from({ length: 50 * count }, (_, i) =>
    Math.floor(i / 50),
  );
  const brute = slow(
    { kind: "mesh", key: "placed", positions, owners: placed },
    count,
  );
  let hits = 0;
  for (let i = 0; i < 300; i += 1) {
    const from: Vec3 = [-300, 3000 * next(), 3000 * next()];
    const to: Vec3 = [3300, 600 * (next() - 0.5), 600 * (next() - 0.5)];
    const a = fast.nearest(along(from, to, all(count)));
    const b = brute.nearest(along(from, to, all(count)));
    assert.equal(a?.owner, b?.owner);
    if (!a || !b) continue;
    hits += 1;
    assert.ok(Math.abs(a.at - b.at) < 1e-2);
    assert.equal(50 * a.instance! + a.primitive, b.primitive);
  }
  assert.ok(hits > 30, `${hits} hits`);
});

test("segments and points are found from near by, more so far away", () => {
  const lines = ready(
    {
      kind: "lines",
      key: "line",
      positions: Float32Array.of(0, 0, 10, 10, 0, 10),
      owners: Uint32Array.of(0),
    },
    1,
  );
  const reach = { base: 0, slope: 0.05 };
  const hit = lines.nearest(along([5, 0.4, 0], [0, 0, 1], all(1), reach));
  assert.equal(hit?.owner, 0);
  assert.ok(Math.abs(hit.along - 10) < 1e-9 && hit.at < hit.along);
  assert.equal(
    lines.nearest(along([5, 0.6, 0], [0, 0, 1], all(1), reach)),
    null,
  );
  assert.equal(
    lines.nearest(along([10.6, 0, 0], [0, 0, 1], all(1), reach)),
    null,
  );
  const points = ready(
    { kind: "points", key: "p", positions: Float32Array.of(1, 1, 5, 1, 1, 9) },
    0,
  );
  const point = points.nearest(along([1, 1.2, 0], [0, 0, 1], all(0), reach));
  assert.equal(point?.primitive, 0);
  assert.equal(point.normal, null);
});

test("planes mark what they touch and what they hold whole", () => {
  const part = cloud(4000, 6);
  const search = ready(part, 4000);
  const planes: readonly Plane[] = [
    planeAt([20, 0, 0], [-1, 0.2, 0]),
    planeAt([60, 0, 0], [1, 0, 0.3]),
    planeAt([0, 70, 0], [0, 1, 0]),
    planeAt([0, 30, 0], [0.1, -1, 0]),
  ];
  const touched = new Uint8Array(4001);
  search.mark(planes, all(4000), touched);
  const whole = touched.slice();
  search.unmarkCut(planes, whole);
  let [some, inside] = [0, 0];
  for (let t = 0; t < 4000; t += 1) {
    const corners = search.cornersOf(t, null);
    const kept = corners.filter((c) => planes.every((p) => beyond(p, c) <= 0));
    assert.equal(whole[t] === 1, kept.length === 3, `triangle ${t}`);
    if (kept.length > 0) assert.equal(touched[t], 1);
    const out = planes.some((p) => corners.every((c) => beyond(p, c) > 0));
    if (out) assert.equal(touched[t], 0);
    some += touched[t]!;
    inside += whole[t]!;
  }
  assert.ok(some > inside && inside > 100);
});

test("after a move the tree fits again, and a displacement is found", () => {
  const next = chance(7);
  const given = cloud(1000, 8);
  const displacement = Float32Array.from(given.positions, () => 50 * next());
  const part = { ...given, displacement };
  const search = ready(part, 1000);
  search.change(undefined, undefined, undefined, 2);
  refit(search.tree!, search.boxes());
  const moved = given.positions.map((p, i) => p + 2 * displacement[i]!);
  const again = ready({ ...given, positions: moved }, 1000);
  for (let i = 0; i < 200; i += 1) {
    const from: Vec3 = [-20, 200 * next(), 200 * next()];
    const a = search.nearest(along(from, [1, 0, 0], all(1000)));
    const b = again.nearest(along(from, [1, 0, 0], all(1000)));
    assert.equal(a?.owner, b?.owner);
  }
});

test("a tree of equal boxes, of one, and of none", () => {
  const same = new Float32Array(6 * 1000).fill(1);
  const tree = buildTree(same);
  assert.deepEqual(
    [...tree.order].toSorted((a, b) => a - b),
    Array.from({ length: 1000 }, (_, i) => i),
  );
  assert.equal(buildTree(new Float32Array(6)).order.length, 1);
  assert.equal(buildTree(new Float32Array(0)).order.length, 0);
  const none = ready(
    { kind: "mesh", key: "none", positions: new Float32Array(0) },
    0,
  );
  assert.equal(none.nearest(along([0, 0, 0], [1, 0, 0], all(0))), null);
});
