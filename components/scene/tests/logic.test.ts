/** The camera, the contents of layers, looks, measures, colours, the contract. */

import assert from "node:assert/strict";
import test from "node:test";
import { box, warehouse } from "../example/warehouse.ts";
import {
  type Camera,
  cameraOf,
  closer,
  fitted,
  frameOf,
  lookingFrom,
  moved,
  planesThrough,
  rayAt,
  seenAt,
  turned,
  viewOf,
} from "../src/camera.ts";
import {
  betweenTriangles,
  closestOf,
  slopeOf,
  type Triangle,
} from "../src/closest.ts";
import {
  ContentError,
  checkContent,
  closedOf,
  isDrawn,
  verticesOf,
} from "../src/content.ts";
import {
  NO_INPUTS,
  commandOf,
  digitsOf,
  eventData,
  inputsOf,
  plainOf,
} from "../src/contract.ts";
import { SceneEvent, SceneInputs, fromData } from "../src/generated/index.ts";
import { type MeshPart, NOBODY, type Vec3 } from "../src/layer.ts";
import { commonGroups, looksOf, statesOf } from "../src/looks.ts";
import { colourAt, hexOf, limitsOf } from "../src/palette.ts";
import { batched, edgesOf } from "../src/shapes.ts";
import {
  cross,
  dot,
  isKept,
  length,
  minus,
  stretchOf,
  planeAt,
} from "../src/vector.ts";
import { chance } from "./chance.ts";

const size = { width: 800, height: 600 };
const camera: Camera = {
  up: "Z",
  target: [5e8, 4e9, 100],
  turn: 0.7,
  tilt: 0.4,
  distance: 9000,
  projection: "Perspective",
  angle: 50,
};
const close = (a: number, b: number, by = 1e-6): void => {
  assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
};
const closeTo = (a: Vec3, b: Vec3, by = 1e-6): void => {
  for (const k of [0, 1, 2] as const) close(a[k], b[k], by);
};

for (const projection of ["Perspective", "Orthographic"] as const) {
  for (const up of ["Z", "Y"] as const) {
    test(`a ray goes through what is seen there: ${projection}, ${up}`, () => {
      const c = { ...camera, projection, up };
      const { right, up: top, back } = frameOf(c);
      closeTo(cross(right, top), back, 1e-12);
      for (const [x, y] of [
        [0, 0],
        [799, 1],
        [400, 300],
        [120, 555],
      ] as const) {
        const ray = rayAt(c, size, x, y);
        const at = ray.origin.map((o, k) => o + 7000 * ray.direction[k]!);
        const seen = seenAt(c, size, at as unknown as Vec3);
        close(seen.across, x, 1e-3);
        close(seen.down, y, 1e-3);
      }
    });

    test(`coming closer keeps the point under the pointer: ${projection}, ${up}`, () => {
      const c = { ...camera, projection, up };
      const ray = rayAt(c, size, 650, 120);
      const point = ray.origin.map(
        (o, k) => o + 8000 * ray.direction[k]!,
      ) as unknown as Vec3;
      const seen = seenAt(closer(c, point, 0.5), size, point);
      close(seen.across, 650, 1e-3);
      close(seen.down, 120, 1e-3);
      const by = seenAt(moved(c, size, 30, -12), size, c.target);
      close(by.across, 430, 1e-3);
      close(by.down, 288, 1e-3);
    });

    test(`a viewpoint gives the camera back: ${projection}, ${up}`, () => {
      const c = { ...camera, projection, up };
      const looks = (
        ["Top", "Bottom", "Front", "Back", "Left", "Right", "Corner"] as const
      ).map((d) => lookingFrom(c, d));
      for (const one of [
        c,
        turned(c, 9, 0.2),
        ...looks,
        { ...lookingFrom(c, "Top"), turn: 1 },
        { ...lookingFrom(c, "Bottom"), turn: 1 },
      ]) {
        const again = cameraOf(viewOf(one), up);
        const [a, b] = [frameOf(one), frameOf(again)];
        closeTo(a.eye, b.eye, 1e-3);
        closeTo(a.up, b.up, 1e-6);
        closeTo(a.right, b.right, 1e-6);
      }
    });

    test(`what is fitted is seen whole, and fills the view: ${projection}, ${up}`, () => {
      const c = { ...camera, projection, up };
      const [low, high]: Vec3[] = [
        [5e8, 4e9, 0],
        [5e8 + 9000, 4e9 + 400, 2500],
      ];
      const fit = fitted(c, size, { low: low!, high: high! });
      let most = 0;
      const [across, down]: number[][] = [[], []];
      for (const x of [low![0], high![0]]) {
        for (const y of [low![1], high![1]]) {
          for (const z of [low![2], high![2]]) {
            const p = seenAt(fit, size, [x, y, z]);
            assert.ok(p.depth > 0 || projection === "Orthographic");
            across!.push(p.across);
            down!.push(p.down);
            most = Math.max(
              most,
              Math.abs(p.across / 400 - 1),
              Math.abs(p.down / 300 - 1),
            );
          }
        }
      }
      assert.ok(most < 1 && most > 0.8, String(most));
      // As much is left on each side.
      for (const [seen, whole] of [
        [across!, 800],
        [down!, 600],
      ] as const) {
        const off = Math.min(...seen) + Math.max(...seen) - whole;
        assert.ok(Math.abs(off) < 0.02 * whole, `${off} of ${whole}`);
      }
    });
  }
}

test("from above, north is up; from the front, the level is level", () => {
  const top = frameOf(lookingFrom(camera, "Top"));
  assert.deepEqual(
    [top.back, top.up, top.right].map((v) => v.map((x) => x + 0)),
    [
      [0, 0, 1],
      [0, 1, 0],
      [1, 0, 0],
    ],
  );
  const front = frameOf(lookingFrom({ ...camera, up: "Y" }, "Front"));
  assert.deepEqual(
    [front.back, front.up].map((v) => v.map((x) => x + 0)),
    [
      [0, 0, 1],
      [0, 1, 0],
    ],
  );
});

test("a rectangle keeps what is seen inside it", () => {
  for (const projection of ["Perspective", "Orthographic"] as const) {
    const c = { ...camera, projection };
    const planes = planesThrough(c, size, [500, 400], [200, 100]);
    const at = (x: number, y: number): Vec3 => {
      const { origin, direction } = rayAt(c, size, x, y);
      return origin.map((o, k) => o + 5000 * direction[k]!) as unknown as Vec3;
    };
    for (const [x, y, inside] of [
      [210, 110, true],
      [490, 390, true],
      [190, 200, false],
      [300, 410, false],
      [510, 200, false],
      [300, 90, false],
    ] as const) {
      assert.equal(isKept(planes, at(x, y)), inside, `${projection} ${x} ${y}`);
    }
  }
});

test("a ray between planes starts at the one it comes in by", () => {
  const planes = [
    planeAt([0, 0, 5], [0, 0, 1]),
    planeAt([0, 0, 1], [0, 0, -1]),
  ];
  const ray = { origin: [0, 0, 9], direction: [0, 0, -1] } as const;
  assert.deepEqual(stretchOf(ray, planes, 0), { from: 4, to: 8, entry: 0 });
  assert.equal(stretchOf({ ...ray, direction: [1, 0, 0] }, planes, 0), null);
});

const shape = box([0, 0, 0], [1, 1, 1]);
const mesh = (more: Partial<MeshPart>): MeshPart => ({
  kind: "mesh",
  key: "m",
  ...shape,
  ...more,
});
const elements = [{ id: "a" }, { id: "b" }, { id: "c" }];

test("content that cannot be drawn is refused, with where", () => {
  const refused = (
    parts: readonly MeshPart[],
    says: RegExp,
    more = {},
  ): void => {
    assert.throws(
      () => {
        checkContent("l", { elements, parts, ...more });
      },
      (e) => e instanceof ContentError && says.test(e.message),
    );
  };
  refused(
    [mesh({ positions: Float32Array.of(NaN, 0, 0) })],
    /layer l, part m: positions\[0\] is not finite/,
  );
  refused(
    [mesh({ indices: Uint32Array.of(0, 1, 8) })],
    /indices\[2\] is 8, of 8/,
  );
  refused([mesh({ indices: Uint32Array.of(0, 1, NOBODY) })], /indices/);
  refused([mesh({ indices: Uint32Array.of(0, 1) })], /end in the middle/);
  refused(
    [mesh({ owners: new Uint32Array(12).fill(3) })],
    /owners\[0\] is 3, of 3/,
  );
  refused([mesh({ owners: new Uint32Array(11) })], /11 numbers, not 12/);
  refused([mesh({}), mesh({})], /twice/);
  refused(
    [
      mesh({
        fields: { heat: { per: "vertex", values: new Float32Array(8) } },
      }),
    ],
    /no field heat/,
  );
  refused([], /element 1: a is there twice/, {
    elements: [{ id: "a" }, { id: "a" }],
  });
  checkContent("l", {
    elements: [{ id: "a:$ è" }],
    parts: [mesh({ owners: new Uint32Array(12).fill(NOBODY) })],
  });
});

test("parts over the same vertices share them, and only what differs is copied", () => {
  const [low, high] = [shape.indices.slice(0, 18), shape.indices.slice(18)];
  const given = shape.positions.slice();
  const parts = [
    mesh({ key: "one", indices: low, owners: new Uint32Array(6) }),
    mesh({ key: "two", indices: high, owners: new Uint32Array(6) }),
  ];
  const [same, ...none] = verticesOf(parts, 3);
  assert.equal(none.length, 0);
  assert.equal(same!.positions, shape.positions);
  assert.equal(same!.indices.get("one"), low);
  const [apart] = verticesOf(
    [parts[0]!, { ...parts[1]!, owners: new Uint32Array(6).fill(1) }],
    3,
  );
  assert.ok(apart!.copies.length > 0 && apart!.copies.length <= 8);
  assert.equal(apart!.positions.length, 24 + 3 * apart!.copies.length);
  for (const [key, owner, indices] of [
    ["one", 0, low],
    ["two", 1, high],
  ] as const) {
    for (const [i, v] of apart!.indices.get(key)!.entries()) {
      assert.equal(apart!.owners![v], owner);
      const from = 3 * indices[i]!;
      assert.deepEqual(
        apart!.positions.slice(3 * v, 3 * v + 3),
        given.slice(from, from + 3),
      );
    }
  }
  assert.deepEqual(shape.positions, given);
  // Another part of the same positions, moved by other numbers, is on its own.
  const alone = verticesOf(
    [parts[0]!, { ...parts[1]!, displacement: new Float32Array(24) }],
    3,
  );
  assert.equal(alone.length, 2);
});

test("closed is what has no edge of its own", () => {
  const owners = (of: number) => new Uint32Array(12).fill(of);
  const lid = shape.indices.slice(0, 33);
  // Closed; without a triangle; closed by two parts; and without shared vertices.
  const loose = Float32Array.from(
    [...shape.indices].flatMap((v) => [
      ...shape.positions.slice(3 * v, 3 * v + 3),
    ]),
  );
  const parts = [
    mesh({ key: "1", solid: true, owners: owners(0) }),
    mesh({
      key: "2",
      solid: true,
      indices: lid,
      owners: new Uint32Array(11).fill(1),
    }),
    mesh({
      key: "3",
      solid: true,
      indices: lid,
      owners: new Uint32Array(11).fill(2),
    }),
    mesh({
      key: "4",
      solid: true,
      indices: shape.indices.slice(33),
      owners: Uint32Array.of(2),
    }),
  ];
  assert.deepEqual([...closedOf(parts, 4)], [1, 0, 1, 0, 0]);
  const { indices: _, ...bare } = mesh({
    solid: true,
    positions: loose,
    owners: owners(0),
  });
  assert.deepEqual([...closedOf([bare], 1)], [1, 0]);
  const identity = Float32Array.of(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0);
  const instances = { matrices: identity, owners: Uint32Array.of(1) };
  assert.deepEqual(
    [...closedOf([mesh({ solid: true, instances })], 2)],
    [0, 1, 0],
  );
  assert.deepEqual(
    [...closedOf([mesh({ solid: true, instances, indices: lid })], 2)],
    [0, 0, 0],
  );
  // The same surface inside out is as closed, and one triangle turned is not.
  assert.deepEqual(
    [
      ...closedOf(
        [
          mesh({
            solid: true,
            owners: owners(0),
            indices: shape.indices.toReversed(),
          }),
        ],
        1,
      ),
    ],
    [1, 0],
  );
  const wrong = shape.indices.slice();
  [wrong[0], wrong[1]] = [wrong[1]!, wrong[0]!];
  assert.deepEqual(
    [
      ...closedOf(
        [mesh({ solid: true, owners: owners(0), indices: wrong })],
        1,
      ),
    ],
    [0, 0],
  );
});

test("looks: groups, layers, ghosts, and elements of two layers", () => {
  const one = {
    elements: [{ id: "a", groups: ["g"] }, { id: "b" }],
    parts: [],
  };
  const two = { elements: [{ id: "a", groups: ["$:h"] }], parts: [] };
  const common = commonGroups([one, two]);
  assert.deepEqual(common.get("a"), ["g", "$:h"]);
  const opacities = (
    given: Parameters<typeof inputsOf>[0],
    name = "one",
    content = one as typeof one | typeof two,
  ) => {
    const looks = looksOf(inputsOf(given, { given: {}, inputs: NO_INPUTS }));
    const states = statesOf({ name, content }, looks, common, null);
    return [...states].filter((_, i) => i % 4 === 0);
  };
  const group = (g: string, opacity: number, shown = true) => ({
    group: g,
    shown,
    opacity,
  });
  assert.deepEqual(opacities({}), [255, 255, 255]);
  assert.deepEqual(opacities({ groups: [group("$:h", 0.5)] }), [128, 255, 255]);
  assert.deepEqual(
    opacities({ groups: [group("$:h", 0.5), group("g", 1, false)] }),
    [0, 255, 255],
  );
  // A layer's name is of what it draws, not of what another draws of the same.
  assert.deepEqual(opacities({ groups: [group("two", 0.5)] }), [255, 255, 255]);
  assert.deepEqual(
    opacities({ groups: [group("two", 0.5)] }, "two", two),
    [128, 128],
  );
  assert.deepEqual(
    opacities({ hidden: ["a"], isolated: { elements: ["b"] } }),
    [0, 255, 31],
  );
  assert.deepEqual(opacities({ isolated: { elements: [] } }), [31, 31, 31]);
});

test("the closest points of two sets, against many tries", () => {
  const next = chance(3);
  const some = (n: number, x: number): Triangle[] =>
    Array.from({ length: n }, () => {
      const c = [x + 10 * next(), 10 * next(), 10 * next()];
      const corner = () => c.map((v) => v + 2 * next()) as unknown as Vec3;
      return [corner(), corner(), corner()];
    });
  for (let i = 0; i < 20; i += 1) {
    const [a, b] = [some(40, 0), some(60, 9 + i)];
    let least = Infinity;
    for (const p of a)
      for (const q of b)
        least = Math.min(least, betweenTriangles(p, q).distance);
    const found = closestOf(a, b)!;
    close(found.distance, least, 1e-9);
    close(length(minus(found.to, found.from)), least, 1e-9);
  }
  // Two edges that pass each other, and one that goes through.
  const flat: Triangle = [
    [0, 0, 0],
    [4, 0, 0],
    [0, 4, 0],
  ];
  close(
    betweenTriangles(flat, [
      [1, -1, 1],
      [1, 5, 1],
      [1, 2, 6],
    ]).distance,
    1,
  );
  assert.equal(
    betweenTriangles(flat, [
      [1, 1, -1],
      [1, 1, 1],
      [9, 9, 9],
    ]).distance,
    0,
  );
  assert.equal(closestOf([], [flat]), null);
});

test("a slope is told from the level", () => {
  const up = slopeOf([0, 0, 0], [3, 0, 3], [0, 0, 1]);
  close(up.slope, 45);
  close(up.run, 3);
  close(slopeOf([0, 3, 0], [4, 0, 0], [0, 1, 0]).rise, -3);
});

test("scales are told apart by lightness", () => {
  const light = (hex: string): number => {
    const [r, g, b] = [1, 3, 5].map(
      (i) => (parseInt(hex.slice(i, i + 2), 16) / 255) ** 2.2,
    );
    return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
  };
  const steps = Array.from({ length: 21 }, (_, i) =>
    light(hexOf(colourAt("Sequential", i / 20))),
  );
  assert.ok(steps.every((l, i) => i === 0 || l < steps[i - 1]!));
  const sides = Array.from({ length: 21 }, (_, i) =>
    light(hexOf(colourAt("Diverging", i / 20))),
  );
  assert.ok(
    sides.every(
      (l, i) => i === 0 || (i <= 10 ? l > sides[i - 1]! : l < sides[i - 1]!),
    ),
  );
  assert.deepEqual(
    limitsOf(
      "Diverging",
      { minimum: -2, maximum: 5 },
      { minimum: null, maximum: null },
    ),
    { minimum: -5, maximum: 5 },
  );
  assert.deepEqual(
    limitsOf(
      "Sequential",
      { minimum: 3, maximum: 3 },
      { minimum: null, maximum: null },
    ),
    { minimum: 3, maximum: 4 },
  );
});

test("shapes are put together near each other, and keep their owners", () => {
  const shapes = Array.from({ length: 9000 }, (_, owner) => {
    const [x, y] = [owner % 100, Math.floor(owner / 100)];
    return { owner, ...box([x, y, 0], [x + 1, y + 1, 1]) };
  });
  const parts = batched("boxes", shapes);
  assert.equal(parts.length, 2);
  const seen = new Set<number>();
  for (const { positions, indices, owners } of parts) {
    assert.ok(positions.length / 3 <= 65535);
    for (const [t, owner] of owners!.entries()) {
      seen.add(owner);
      const v = 3 * indices![3 * t]!;
      const [x, y] = [owner % 100, Math.floor(owner / 100)];
      assert.ok(positions[v]! - x <= 1 && positions[v]! >= x);
      assert.ok(positions[v + 1]! - y <= 1 && positions[v + 1]! >= y);
    }
  }
  assert.equal(seen.size, 9000);
  // A box has twelve edges; the diagonals of its sides are none.
  assert.equal(
    edgesOf(mesh({ owners: new Uint32Array(12) })).owners.length,
    12,
  );
});

test("the example is content", () => {
  for (const layer of warehouse({ rows: 2, bays: 3, levels: 2 })) {
    checkContent(layer.name, layer);
    const closed = closedOf(layer.parts.filter(isDrawn), layer.elements.length);
    if (layer.name !== "land")
      assert.ok(closed.slice(0, -1).every((c) => c === 1));
  }
});

test("inputs are read once, checked, and filled in", () => {
  const selected = ["a", "b"];
  const first = inputsOf(
    { selected, angle: 30 },
    { given: {}, inputs: NO_INPUTS },
  );
  assert.equal(first.angle, 30);
  assert.equal(first.hovering, true);
  const second = inputsOf(
    { selected, angle: 31 },
    { given: { selected, angle: 30 }, inputs: first },
  );
  assert.equal(second.selected, first.selected);
  assert.equal(second.angle, 31);
  // Left out is as if never given.
  assert.deepEqual(
    inputsOf({}, { given: { selected }, inputs: first }).selected,
    [],
  );
  const refused = (given: object, says: RegExp): void => {
    assert.throws(
      () => inputsOf(given, { given: {}, inputs: NO_INPUTS }),
      says,
    );
  };
  refused({ angle: 170 }, /angle/);
  refused({ angel: 1 }, /angel|key/);
  refused({ selected: [""] }, /selected/);
  refused({ tool: "Cut" }, /tool/);
  assert.throws(() => commandOf({ kind: "Explode" } as never), /kind/);
  assert.equal(commandOf({ kind: "ShowAll" }).kind, "ShowAll");
});

test("numbers reach the contract and come back", () => {
  for (const n of [
    0,
    1.5,
    -1e-7,
    5e-324,
    1.7976931348623157e308,
    1e21,
    123456789.123,
    0.1 + 0.2,
  ]) {
    assert.equal(Number(digitsOf(n)), n);
  }
  const at = { x: 5e8 + 0.125, y: -1e-9, z: 3 };
  const event = {
    kind: "Hovered",
    element: "$a:b",
    point: at,
    layer: "l",
    part: "p",
    primitive: 3,
    instance: null,
    cap: true,
  } as const;
  assert.deepEqual(plainOf(fromData(SceneEvent, eventData(event))), event);
  const made = SceneInputs({ description: "d" });
  assert.deepEqual(plainOf(made), { ...NO_INPUTS, description: "d" });
});

test("a view of the content's axes", () => {
  const { back } = frameOf(lookingFrom(camera, "Corner"));
  assert.ok(back[0] > 0 && back[1] < 0 && back[2] > 0);
  close(dot(back, back), 1, 1e-12);
});
