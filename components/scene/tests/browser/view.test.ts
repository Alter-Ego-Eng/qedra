/**
 * The example in a browser: what somebody does, what the view says, and what
 * is drawn, compared roughly, since no two graphics cards draw alike.
 */

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { AxeBuilder } from "@axe-core/playwright";
import type { Page } from "playwright";
import type { Command, Event, Inputs, Kind } from "../../src/index.ts";
import { SITE } from "../../example/warehouse.ts";
import { type Site, site } from "./browser.ts";

let pages: Site;
before(async () => {
  pages = await site();
});
after(async () => {
  await pages.close();
});

/** Two pictures later, when everything asked for is drawn. */
const drawn = (page: Page): Promise<void> =>
  page.evaluate(
    () =>
      new Promise((done) => {
        requestAnimationFrame(() =>
          requestAnimationFrame(() => setTimeout(done)),
        );
      }),
  );

const show = async (page: Page, change: Partial<Inputs>): Promise<void> => {
  await page.evaluate((c) => {
    window.example.show(c);
  }, change);
  await drawn(page);
};

const command = async (page: Page, asked: Command): Promise<void> => {
  await page.evaluate((c) => {
    window.example.view.command(c);
  }, asked);
  await drawn(page);
};

/** The events of a kind since the last time they were asked for. */
const heard = async <K extends Event["kind"]>(
  page: Page,
  kind: K,
): Promise<Kind<K>[]> => {
  await drawn(page);
  return page.evaluate((k) => {
    const { events } = window.example;
    const found = events.filter((e) => e.kind === k);
    events.splice(0, events.length, ...events.filter((e) => e.kind !== k));
    return found;
  }, kind) as Promise<Kind<K>[]>;
};

const pick = (page: Page, across: number, down: number) =>
  page.evaluate(([x, y]) => window.example.view.pick(x!, y!), [across, down]);

/** Red, green, blue and opacity in the middle of a cell of 5 × 5 pixels. */
const colourAt = (
  page: Page,
  across: number,
  down: number,
): Promise<number[]> =>
  page.evaluate(
    async ([x, y]) => {
      const { view } = window.example;
      const { clientWidth: w, clientHeight: h } =
        document.getElementById("view")!;
      const image = new Image();
      image.src = view.picture(w, h)!;
      await image.decode();
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [w, h];
      const context = canvas.getContext("2d")!;
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(x! - 2, y! - 2, 5, 5);
      const sums = [0, 0, 0, 0];
      for (let i = 0; i < data.length; i += 1) sums[i % 4]! += data[i]! / 25;
      return sums;
    },
    [across, down],
  );

const middle = async (
  page: Page,
): Promise<{ x: number; y: number; left: number; top: number }> => {
  const box = (await page.locator("canvas").boundingBox())!;
  return {
    x: Math.round(box.width / 2),
    y: Math.round(box.height / 2),
    left: box.x,
    top: box.y,
  };
};

const open = async (options?: Parameters<Site["open"]>[1]) => {
  const opened = await pages.open("index.html", options);
  await opened.page.waitForFunction(
    () =>
      window.example.events.filter((e) => e.kind === "LayerReady").length === 3,
  );
  await drawn(opened.page);
  return opened;
};

const cutAt = (z: number, filled = true): Partial<Inputs> => ({
  planes: [
    {
      key: "cut",
      point: { x: SITE[0], y: SITE[1], z },
      normal: { x: 0, y: 0, z: 1 },
      enabled: true,
      filled,
    },
  ],
});

test("the first picture shows the building, not all the land around it", async () => {
  const { page, problems } = await open();
  const { x, y } = await middle(page);
  const hit = await pick(page, x, y);
  assert.ok(hit?.element && hit.element !== "land", JSON.stringify(hit));
  // Far from zero, the place is still exact to a millimetre or so.
  assert.ok(hit.point[0] > SITE[0] && hit.point[0] < SITE[0] + 12_000);
  const [, , , opacity] = await colourAt(page, x, y);
  assert.equal(Math.round(opacity!), 255);
  assert.deepEqual(problems, []);
  // Nothing is drawn while nothing changes.
  const pictures = () =>
    page.evaluate(() => window.example.view.statistics.pictures);
  const earlier = await pictures();
  await page.waitForTimeout(300);
  assert.equal(await pictures(), earlier);
});

test("a view that is not shown yet is fitted when it is", async () => {
  const { page } = await open();
  const seen = await page.evaluate(async () => {
    const { view } = window.example;
    const View = view.constructor as new (host: HTMLElement) => typeof view;
    const host = document.createElement("div");
    host.style.display = "none";
    document.body.append(host);
    const later = new View(host);
    // Ten times as wide as it is high, as the element will be.
    later.add({
      name: "sheet",
      elements: [{ id: "sheet" }],
      parts: [
        {
          kind: "mesh",
          key: "s",
          positions: Float32Array.of(
            -50,
            0,
            -5,
            50,
            0,
            -5,
            50,
            0,
            5,
            -50,
            0,
            -5,
            50,
            0,
            5,
            -50,
            0,
            5,
          ),
          owners: Uint32Array.of(0, 0),
        },
      ],
    });
    later.command({ kind: "LookFrom", from: "Front" });
    const wait = (): Promise<void> =>
      new Promise((done) => {
        setTimeout(done, 100);
      });
    await wait();
    Object.assign(host.style, {
      display: "block",
      position: "fixed",
      inset: "0 auto auto 0",
      width: "600px",
      height: "60px",
    });
    await wait();
    const { height } = later.viewpoint;
    later.dispose();
    host.remove();
    return height;
  });
  assert.ok(seen > 10 && seen < 13, String(seen));
});

test("a press selects, with Shift and Control more; the page decides", async () => {
  const { page, problems } = await open();
  const { left, top } = await middle(page);
  const found: { [id: string]: readonly [number, number] } = {};
  for (let x = 100; x < 700; x += 40) {
    for (let y = 60; y < 560; y += 40) {
      const hit = await pick(page, x, y);
      if (hit?.element?.startsWith("box:")) found[hit.element] ??= [x, y];
    }
  }
  const [[a, at], [b, other]] = Object.entries(found) as [
    [string, readonly [number, number]],
    [string, readonly [number, number]],
  ];
  await page.mouse.click(left + at[0], top + at[1]);
  const [picked] = await heard(page, "Picked");
  assert.equal(picked!.element, a);
  assert.equal(picked!.layer, "boxes");
  assert.equal(picked!.cap, false);
  assert.deepEqual((await heard(page, "SelectionChanged"))[0], {
    kind: "SelectionChanged",
    selected: [a],
    cause: "Press",
  });
  await page.keyboard.down("Shift");
  await page.mouse.click(left + other[0], top + other[1]);
  await page.keyboard.up("Shift");
  assert.deepEqual((await heard(page, "SelectionChanged"))[0]!.selected, [
    a,
    b,
  ]);
  await page.keyboard.down("Control");
  await page.mouse.click(left + at[0], top + at[1]);
  await page.keyboard.up("Control");
  assert.deepEqual((await heard(page, "SelectionChanged"))[0]!.selected, [b]);
  assert.match(
    (await page.getByRole("status").textContent())!,
    /Box .* is selected/,
  );
  // Selected is drawn otherwise.
  const now = await colourAt(page, ...other);
  await show(page, { selected: [] });
  const then = await colourAt(page, ...other);
  assert.ok(
    Math.abs(now[0]! - then[0]!) + Math.abs(now[2]! - then[2]!) > 40,
    `${now} ${then}`,
  );
  await page.keyboard.press("Escape");
  assert.deepEqual(await heard(page, "SelectionChanged"), []);
  assert.deepEqual(problems, []);
});

test("hidden is not found, faint only where nothing is behind", async () => {
  const { page } = await open();
  await command(page, { kind: "LookFrom", from: "Front" });
  await show(page, {
    groups: [{ group: "shelves", shown: false, opacity: 1 }],
  });
  await command(page, {
    kind: "ShowElements",
    elements: ["box:1-3-1", "box:2-3-1", "box:3-3-1"],
  });
  const { x, y } = await middle(page);
  const first = await pick(page, x, y);
  assert.equal(first?.element, "box:1-3-1");
  await show(page, { hidden: ["box:1-3-1"] });
  assert.notEqual((await pick(page, x, y))?.element, "box:1-3-1");
  // Faint: what is whole behind it is meant.
  await show(page, { hidden: [], isolated: { elements: ["wall:north"] } });
  assert.equal((await pick(page, x, y))?.element, "wall:north");
  const through = await colourAt(page, x, y);
  await show(page, { isolated: { elements: [] } });
  assert.equal((await pick(page, x, y))?.element, "box:1-3-1");
  await show(page, { isolated: null });
  const whole = await colourAt(page, x, y);
  assert.ok(Math.abs(through[2]! - whole[2]!) > 25, `${through} ${whole}`);
});

test("a cut is filled: drawn and found as the solid it goes through", async () => {
  const { page, problems } = await open();
  await command(page, { kind: "LookFrom", from: "Top" });
  await show(page, { projection: "Orthographic" });
  await command(page, {
    kind: "ShowElements",
    elements: ["wall:west", "wall:east"],
  });
  // The west wall is 200 wide: look at it from above.
  const wall = await page.evaluate(() => {
    for (let x = 0; x < 700; x += 1) {
      const hit = window.example.view.pick(x, 200);
      if (hit?.element === "wall:west") return x + 10;
    }
    return -1;
  });
  assert.ok(wall > 0);
  await show(page, cutAt(1800));
  const cut = await pick(page, wall, 200);
  assert.equal(cut?.element, "wall:west");
  assert.equal(cut.cap, true);
  assert.ok(Math.abs(cut.point[2] - 1800) < 0.01, String(cut.point[2]));
  assert.deepEqual(cut.normal!.map(Math.abs), [0, 0, 1]);
  const filled = await colourAt(page, wall, 200);
  assert.ok(
    Math.max(...filled.slice(0, 3)) < 130,
    `the fill is dark: ${filled}`,
  );
  await show(page, cutAt(1800, false));
  const hollow = await pick(page, wall, 200);
  assert.equal(hollow?.cap, false);
  assert.ok(hollow.point[2] < 1799);
  // Inside a solid that is not cut there is no fill: the floor is below.
  await show(page, cutAt(1800));
  const between = await pick(page, wall + 30, 200);
  assert.equal(between?.cap, false);
  assert.deepEqual(problems, []);
});

test("a box keeps its inside, and its cuts are filled", async () => {
  const { page } = await open();
  await command(page, { kind: "LookFrom", from: "Front" });
  await show(page, {
    box: {
      low: { x: SITE[0] + 3000, y: SITE[1] + 4000, z: -1000 },
      high: { x: SITE[0] + 6000, y: SITE[1] + 11_500, z: 4000 },
      enabled: true,
      filled: true,
    },
    projection: "Orthographic",
  });
  await command(page, { kind: "ShowElements", elements: ["floor"] });
  const found = await page.evaluate(() => {
    const seen: {
      element: string | null;
      point: readonly number[];
      cap: boolean;
    }[] = [];
    for (let x = 0; x < 740; x += 12) {
      for (let y = 0; y < 640; y += 12) {
        const hit = window.example.view.pick(x, y);
        if (hit) seen.push(hit);
      }
    }
    return seen;
  });
  assert.ok(found.length > 50);
  for (const { point } of found) {
    assert.ok(point[0]! >= SITE[0] + 2999.9 && point[0]! <= SITE[0] + 6000.1);
    assert.ok(point[1]! >= SITE[1] + 3999.9);
  }
  assert.ok(found.some(({ element, cap }) => element === "floor" && cap));
});

test("a rectangle to the right takes what is inside, to the left what it touches", async () => {
  const { page } = await open();
  await command(page, { kind: "LookFrom", from: "Front" });
  await show(page, {
    tool: "BoxSelect",
    groups: [
      { group: "building", shown: false, opacity: 1 },
      { group: "land", shown: false, opacity: 1 },
    ],
  });
  await command(page, { kind: "ShowAll" });
  const { left, top, x, y } = await middle(page);
  const drag = async (
    from: readonly [number, number],
    to: readonly [number, number],
  ) => {
    await page.mouse.move(left + from[0], top + from[1]);
    await page.mouse.down();
    await page.mouse.move(left + to[0], top + to[1], { steps: 4 });
    await page.mouse.up();
    return (await heard(page, "BoxSelected"))[0]!;
  };
  const inside = await drag([x - 150, y - 100], [x + 150, y + 100]);
  const touching = await drag([x + 150, y + 100], [x - 150, y - 100]);
  assert.equal(inside.mode, "Inside");
  assert.equal(touching.mode, "Touching");
  assert.ok(inside.elements.length > 0);
  assert.ok(touching.elements.length > inside.elements.length);
  assert.ok(inside.elements.every((id) => touching.elements.includes(id)));
  // Those behind others too.
  assert.ok(touching.elements.some((id) => id.startsWith("box:3")));
  const [last] = (await heard(page, "SelectionChanged")).slice(-1);
  assert.equal(last!.cause, "Box");
  assert.deepEqual(new Set(last!.selected), new Set(touching.elements));
});

test("turning, moving and coming closer, by mouse and by keys", async () => {
  const { page } = await open();
  const { left, top, x, y } = await middle(page);
  const viewpoint = () => page.evaluate(() => window.example.view.viewpoint);
  const start = await viewpoint();
  const under = await pick(page, x + 60, y + 40);
  await heard(page, "CameraMoved");
  await page.mouse.move(left + x + 60, top + y + 40);
  await page.mouse.wheel(0, -300);
  await page.waitForTimeout(350);
  const near = await viewpoint();
  assert.ok(near.height < start.height);
  const again = await pick(page, x + 60, y + 40);
  const away = Math.hypot(...again!.point.map((p, i) => p - under!.point[i]!));
  assert.ok(away < 30, `the same place, ${away} mm away`);
  const moves = await heard(page, "CameraMoved");
  assert.ok(moves.length >= 2);
  assert.equal(moves.at(-1)!.moving, false);
  // A drag turns, and selects nothing.
  await page.mouse.down();
  await page.mouse.move(left + x + 160, top + y + 40, { steps: 3 });
  await page.mouse.up();
  await drawn(page);
  assert.notEqual((await viewpoint()).position.x, near.position.x);
  assert.deepEqual(await heard(page, "Picked"), []);
  // The other button moves.
  const earlier = await viewpoint();
  await page.mouse.down({ button: "right" });
  await page.mouse.move(left + x + 60, top + y + 40, { steps: 3 });
  await page.mouse.up({ button: "right" });
  await drawn(page);
  assert.notDeepEqual((await viewpoint()).target, earlier.target);
  // Keys: turn, move, closer, everything.
  await page.locator("canvas").focus();
  for (const key of ["ArrowLeft", "Shift+ArrowUp", "+", "f"]) {
    const now = await viewpoint();
    await page.keyboard.press(key);
    await drawn(page);
    assert.notDeepEqual(await viewpoint(), now, key);
  }
  await heard(page, "SelectionChanged");
  await page.keyboard.press("Space");
  const [chosen] = await heard(page, "SelectionChanged");
  assert.equal(chosen!.cause, "Keyboard");
});

test("fingers turn, move and come closer", async () => {
  const { page } = await open({ touch: true });
  const { left, top, x, y } = await middle(page);
  const devtools = await page.context().newCDPSession(page);
  const touch = (
    type: string,
    ...points: readonly (readonly [number, number])[]
  ) =>
    devtools.send("Input.dispatchTouchEvent", {
      type: type as "touchStart",
      touchPoints: points.map(([a, b], id) => ({
        x: left + a,
        y: top + b,
        id,
      })),
    });
  const viewpoint = () => page.evaluate(() => window.example.view.viewpoint);
  const start = await viewpoint();
  await touch("touchStart", [x - 50, y], [x + 50, y]);
  await touch("touchMove", [x - 90, y], [x + 90, y]);
  await touch("touchMove", [x - 120, y], [x + 120, y]);
  await touch("touchEnd");
  await drawn(page);
  const near = await viewpoint();
  assert.ok(
    near.height < 0.6 * start.height,
    `${near.height} of ${start.height}`,
  );
  await touch("touchStart", [x, y]);
  await touch("touchMove", [x + 40, y]);
  await touch("touchMove", [x + 90, y + 5]);
  await touch("touchEnd");
  await drawn(page);
  const turned = await viewpoint();
  assert.notEqual(turned.position.x, near.position.x);
  assert.ok(Math.abs(turned.target.x - near.target.x) < 1);
  await heard(page, "Picked");
  await touch("touchStart", [x, y]);
  await touch("touchEnd");
  assert.equal((await heard(page, "Picked")).length, 1);
});

test("a camera goes there in steps, unless motion is unwanted", async () => {
  for (const still of [true, false]) {
    const { page } = await open({ still });
    await heard(page, "CameraMoved");
    await command(page, { kind: "LookFrom", from: "Top" });
    await page.waitForTimeout(500);
    const moves = await heard(page, "CameraMoved");
    assert.equal(moves.at(-1)!.moving, false);
    assert.equal(
      moves.some(({ moving }) => moving),
      !still,
      `still: ${still}`,
    );
    assert.ok(moves.at(-1)!.viewpoint.up.y > 0.999);
  }
});

test("measures: between corners, and the clearance of two elements", async () => {
  const { page } = await open();
  await command(page, { kind: "LookFrom", from: "Front" });
  await show(page, {
    projection: "Orthographic",
    tool: "MeasureClearance",
    groups: [{ group: "shelves", shown: false, opacity: 1 }],
  });
  await command(page, {
    kind: "ShowElements",
    elements: ["box:1-2-1", "box:1-3-1"],
  });
  const { left, top } = await middle(page);
  const centres = await page.evaluate(() => {
    const at: { [id: string]: number[] } = {};
    for (let x = 0; x < 740; x += 8) {
      const hit = window.example.view.pick(
        x,
        Math.round(document.querySelector("canvas")!.clientHeight / 2) + 30,
      );
      if (hit?.element) (at[hit.element] ??= []).push(x);
    }
    return at;
  });
  const y = Math.round((await middle(page)).y) + 30;
  const at = (id: string): number =>
    centres[id]![Math.floor(centres[id]!.length / 2)]!;
  await page.mouse.click(left + at("box:1-2-1"), top + y);
  await page.mouse.click(left + at("box:1-3-1"), top + y);
  const [clear] = await heard(page, "Measured");
  assert.equal(clear!.kindOfMeasure, "Clearance");
  assert.deepEqual(
    [clear!.startElement, clear!.finishElement],
    ["box:1-2-1", "box:1-3-1"],
  );
  // Side by side: the gap is along x.
  assert.ok(
    Math.abs(clear!.distance - (clear!.finish.x - clear!.start.x)) < 0.01,
  );
  assert.ok(
    clear!.distance > 100 && clear!.distance < 900,
    String(clear!.distance),
  );
  await show(page, { tool: "MeasureDistance" });
  const edge = Math.max(...centres["box:1-2-1"]!);
  const next = Math.min(...centres["box:1-3-1"]!);
  await page.mouse.click(left + edge, top + y);
  await page.mouse.click(left + next, top + y);
  const [level] = await heard(page, "Measured");
  assert.ok(
    level!.distance >= clear!.distance - 0.01 &&
      level!.distance < clear!.distance + 300,
  );
  assert.equal(await page.getByText(/^[\d.]+ mm$/).count(), 2);
  await command(page, { kind: "ClearMeasures" });
  assert.equal(await page.getByText(/^[\d.]+ mm$/).count(), 0);
});

test("pins stay on their element, and are buttons", async () => {
  const { page } = await open();
  await show(page, { tool: "PlacePin" });
  const { left, top, x, y } = await middle(page);
  await page.mouse.click(left + x, top + y);
  const [placed] = await heard(page, "PinPlaced");
  assert.ok(placed!.anchor.element && placed!.anchor.offset);
  const pin = page.getByRole("button", { name: "Open: Question 1" });
  const box = (await pin.boundingBox())!;
  assert.ok(
    Math.abs(box.x - left - x) < 2 &&
      Math.abs(box.y + box.height - top - y) < 2,
  );
  await pin.click();
  assert.deepEqual(await heard(page, "PinChosen"), [
    { kind: "PinChosen", key: "1" },
  ]);
  await page.evaluate(() => {
    const { view, show: change } = window.example;
    change({
      pins: view.inputs.pins.map((p) => ({
        ...p,
        label: "<b>x</b>",
        state: "Resolved",
      })),
    });
  });
  await drawn(page);
  // A name is never read as HTML.
  await page.getByRole("button", { name: "Resolved: <b>x</b>" }).waitFor();
});

test("a section moves with the pointer, and the page is told where", async () => {
  const { page } = await open();
  await command(page, { kind: "LookFrom", from: "Front" });
  await show(page, {
    ...cutAt(1800),
    tool: "MoveSection",
    projection: "Orthographic",
  });
  const { left, top, x, y } = await middle(page);
  const { height } = await page.evaluate(() => window.example.view.viewpoint);
  const pixel = height / (2 * y);
  await page.mouse.move(left + x, top + y);
  await page.mouse.down();
  await page.mouse.move(left + x, top + y - 50, { steps: 5 });
  assert.deepEqual(await heard(page, "SectionMoved"), []);
  await page.mouse.up();
  const [moved] = await heard(page, "SectionMoved");
  const by = moved!.planes[0]!.point.z - 1800;
  assert.ok(Math.abs(by - 50 * pixel) < 2 * pixel, `${by}, ${50 * pixel}`);
  await page.locator("canvas").focus();
  await page.keyboard.press("PageDown");
  const [back] = await heard(page, "SectionMoved");
  assert.ok(back!.planes[0]!.point.z < moved!.planes[0]!.point.z);
});

test("a field in colours, with a legend, and the picture of a value", async () => {
  const { page, problems } = await open();
  await page.locator("#weight").check();
  const [legend] = await heard(page, "LegendChanged");
  assert.equal(legend!.colours.length, 6);
  assert.equal(legend!.unit, "kg");
  assert.ok(legend!.minimum > 0 && legend!.maximum > legend!.minimum);
  assert.equal(legend!.clamped, false);
  // Hiding changes no limits: no other legend.
  await show(page, { hidden: ["box:1-1-1"] });
  assert.deepEqual(await heard(page, "LegendChanged"), []);
  await show(page, { hidden: [] });
  await show(page, {
    colouring: {
      field: "weight",
      palette: "Diverging",
      steps: null,
      minimum: null,
      maximum: 20,
    },
  });
  const [other] = await heard(page, "LegendChanged");
  assert.equal(other!.minimum, -other!.maximum);
  assert.equal(other!.clamped, true);
  assert.equal(other!.colours.length, 32);
  assert.deepEqual(problems, []);
  await show(page, {
    colouring: {
      field: "smell",
      palette: "Diverging",
      steps: null,
      minimum: null,
      maximum: null,
    },
  });
  assert.equal((await heard(page, "ViewFailed"))[0]!.problem, "RefusedInput");
});

test("layers: colours, changes, displacement, replacing, refusing", async () => {
  const { page } = await open();
  await command(page, { kind: "LookFrom", from: "Front" });
  await page.evaluate(() => {
    const { view, show: change } = window.example;
    const positions = Float32Array.of(
      0,
      0,
      0,
      4000,
      0,
      0,
      4000,
      0,
      4000,
      0,
      0,
      4000,
    );
    const layer = view.add({
      name: "test",
      origin: [5e8, 4.649e9 - 5000, 0],
      elements: [{ id: "left", colour: [0, 0, 1] }, { id: "right" }],
      fields: [{ name: "heat", unit: "K" }],
      parts: [
        {
          kind: "mesh",
          key: "sheet",
          positions,
          indices: Uint32Array.of(0, 1, 2, 0, 2, 3),
          owners: Uint32Array.of(0, 1),
          colour: [0, 1, 0],
          displacement: Float32Array.from({ length: 12 }, (_, i) =>
            i % 3 === 0 ? 100 : 0,
          ),
          fields: {
            heat: { per: "vertex", values: Float32Array.of(0, 1, 2, NaN) },
          },
        },
        {
          kind: "labels",
          key: "names",
          labels: [{ text: "<i>sheet</i>", at: [2000, 0, 2000], weight: 9 }],
        },
      ],
    });
    change({
      hidden: [],
      groups: ["building", "boxes", "land"].map((group) => ({
        group,
        shown: false,
        opacity: 1,
      })),
      projection: "Orthographic",
    });
    Object.assign(window, { layer });
    return layer.ready;
  });
  await command(page, { kind: "ShowAll" });
  const { x, y } = await middle(page);
  const [low, high] = [
    [x + 80, y + 40],
    [x - 80, y - 40],
  ] as const;
  type Handle = { layer: import("../../src/index.ts").LayerHandle };
  const greenest = async ([a, b]: readonly [number, number]) => {
    const c = await colourAt(page, a, b);
    return c.indexOf(Math.max(...c.slice(0, 3)));
  };
  assert.equal((await pick(page, ...low))?.element, "left");
  assert.equal((await pick(page, ...high))?.element, "right");
  assert.equal(await greenest(low), 1, "the part's colour");
  await page.evaluate(() => {
    (window as unknown as Handle).layer.paint(new Map([["left", [1, 0, 0]]]));
  });
  assert.equal(await greenest(low), 0, "painted");
  assert.equal(await greenest(high), 1);
  await page.evaluate(() => {
    (window as unknown as Handle).layer.paint(new Map([["left", null]]));
  });
  assert.equal(await greenest(low), 1, "the part's again");
  assert.match(await page.locator("#view").innerText(), /<i>sheet<\/i>/);
  // While it moves nothing is measured, and all of it is drawn.
  const measured = await page.evaluate(async () => {
    const { layer } = window as unknown as Handle;
    const { view } = window.example;
    const start = view.statistics;
    for (let i = 1; i <= 10; i += 1) {
      layer.displace(i / 5);
      await new Promise((done) => {
        requestAnimationFrame(done);
      });
    }
    const { measured: now, pictures } = view.statistics;
    layer.displace(0);
    return [now - start.measured, pictures - start.pictures >= 9];
  });
  assert.deepEqual(measured, [0, true]);
  // Moved by its displacement, it is found where it is drawn.
  await page.evaluate(() => {
    (window as unknown as Handle).layer.displace(50);
  });
  await drawn(page);
  assert.equal(await pick(page, ...low), null);
  assert.equal(Math.round((await colourAt(page, ...low))[3]!), 0);
  await command(page, { kind: "ShowAll" });
  assert.equal((await pick(page, ...low))?.element, "left");
  await page.evaluate(() => {
    const { layer } = window as unknown as Handle;
    layer.displace(0);
    layer.change("sheet", {
      positions: Float32Array.of(0, 0, 0, 40, 0, 0, 40, 0, 40, 0, 0, 40),
    });
  });
  await command(page, { kind: "ShowAll" });
  const { height } = await page.evaluate(() => window.example.view.viewpoint);
  assert.ok(height < 60, String(height));
  const said = await page.evaluate(() => {
    const { layer } = window as unknown as Handle;
    const refused: string[] = [];
    for (const wrong of [
      () => layer.change("sheet", { positions: new Float32Array(3) }),
      () => layer.change("none", {}),
      () =>
        layer.replace({
          elements: [],
          parts: [{ kind: "lines", key: "l", positions: new Float32Array(3) }],
        }),
    ]) {
      try {
        wrong();
      } catch (e) {
        refused.push((e as Error).message);
      }
    }
    return refused;
  });
  assert.equal(said.length, 3, said.join("; "));
  assert.equal(
    (await pick(page, ...low))?.element,
    "left",
    "what was there stays",
  );
  await page.evaluate(() => {
    const { layer } = window as unknown as Handle;
    layer.replace({
      elements: [{ id: "dot" }],
      parts: [
        {
          kind: "points",
          key: "p",
          positions: Float32Array.of(20, 0, 20),
          owners: Uint32Array.of(0),
          size: 30,
        },
      ],
    });
    return layer.ready;
  });
  assert.equal((await pick(page, x, y))?.element, "dot");
  assert.equal(Math.round((await colourAt(page, x, y))[3]!), 255);
  await page.evaluate(() => {
    (window as unknown as Handle).layer.dispose();
  });
  assert.equal(await pick(page, x, y), null);
});

test("a window is meant though it is clear, and a room only where nothing else is", async () => {
  const { page } = await open();
  await page.evaluate(() => {
    const { view, show: change } = window.example;
    // From the front: a room, a pane in it on the left, a board behind the lower half.
    const sheet = (x0: number, x1: number, y: number, z0: number, z1: number) =>
      Float32Array.of(
        x0,
        y,
        z0,
        x1,
        y,
        z0,
        x1,
        y,
        z1,
        x0,
        y,
        z0,
        x1,
        y,
        z1,
        x0,
        y,
        z1,
      );
    const part = (owner: number, positions: Float32Array) =>
      ({
        kind: "mesh",
        key: String(owner),
        positions,
        owners: new Uint32Array(2).fill(owner),
      }) as const;
    const layer = view.add({
      name: "test",
      elements: [{ id: "room" }, { id: "pane" }, { id: "board" }],
      parts: [
        {
          ...part(0, sheet(0, 100, 0, 0, 100)),
          opacity: 0.2,
          pickable: "last",
        },
        {
          ...part(1, sheet(0, 50, 10, 0, 100)),
          opacity: 0.4,
          pickable: "always",
        },
        part(2, sheet(0, 100, 20, 0, 50)),
      ],
    });
    change({
      groups: ["building", "boxes", "land"].map((group) => ({
        group,
        shown: false,
        opacity: 1,
      })),
      projection: "Orthographic",
    });
    return layer.ready;
  });
  await command(page, { kind: "LookFrom", from: "Front" });
  await command(page, { kind: "ShowAll" });
  const { x, y } = await middle(page);
  const seen = async () => {
    const found: (string | null | undefined)[] = [];
    for (const [a, b] of [
      [-90, 90],
      [90, 90],
      [-90, -90],
      [90, -90],
    ] as const) {
      found.push((await pick(page, x + a, y + b))?.element);
    }
    return found;
  };
  assert.deepEqual(await seen(), ["pane", "board", "pane", "room"]);
  // Made faint by the application, a window is as faint as anything.
  await show(page, { isolated: { elements: ["board"] } });
  assert.deepEqual(await seen(), ["board", "board", "pane", "room"]);
  await show(page, { isolated: null, hidden: ["pane"] });
  assert.deepEqual(await seen(), ["board", "board", "room", "room"]);
});

test("a field is drawn in bands at each pixel, and grey where it has no value", async () => {
  const { page } = await open();
  await page.evaluate(() => {
    const { view, show: change } = window.example;
    // From 0 on the left to 3 on the right; above, no value.
    const layer = view.add({
      name: "test",
      elements: [{ id: "low" }, { id: "high", colour: [1, 0, 0] }],
      fields: [{ name: "heat" }],
      parts: [
        {
          kind: "mesh",
          key: "sheet",
          positions: Float32Array.of(
            0,
            0,
            0,
            90,
            0,
            0,
            90,
            0,
            30,
            0,
            0,
            30,
            0,
            0,
            30,
            90,
            0,
            30,
            90,
            0,
            60,
            0,
            0,
            60,
          ),
          indices: Uint32Array.of(0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7),
          owners: Uint32Array.of(0, 0, 1, 1),
          fields: {
            heat: {
              per: "vertex",
              values: Float32Array.of(0, 3, 3, 0, NaN, NaN, NaN, NaN),
            },
          },
        },
      ],
    });
    change({
      groups: ["building", "boxes", "land"].map((group) => ({
        group,
        shown: false,
        opacity: 1,
      })),
      projection: "Orthographic",
      colouring: {
        field: "heat",
        palette: "Sequential",
        steps: 3,
        minimum: null,
        maximum: null,
      },
    });
    return layer.ready;
  });
  const [legend] = await heard(page, "LegendChanged");
  assert.deepEqual([legend!.minimum, legend!.maximum], [0, 3]);
  await command(page, { kind: "LookFrom", from: "Front" });
  await command(page, { kind: "ShowElements", elements: ["low", "high"] });
  const { x, y } = await middle(page);
  const wide = await page.evaluate(() => {
    const { clientHeight } = document.querySelector("canvas")!;
    return (30 * clientHeight) / window.example.view.viewpoint.height;
  });
  const below = y + Math.round(wide / 2);
  // The same light everywhere: colours keep their proportions.
  const hue = (c: readonly number[]): number[] =>
    c.slice(0, 3).map((v) => v / Math.max(...c.slice(0, 3)));
  const near = (a: readonly number[], b: readonly number[]): boolean =>
    a.every((v, i) => Math.abs(v - b[i]!) < 0.04);
  for (const [i, colour] of legend!.colours.entries()) {
    const band = [1, 3, 5].map((k) => parseInt(colour.slice(k, k + 2), 16));
    const [from, to] = [x + (i - 1.4) * wide, x + (i - 0.6) * wide];
    const [a, b] = [
      await colourAt(page, Math.round(from), below),
      await colourAt(page, Math.round(to), below),
    ];
    assert.ok(near(hue(a), hue(band)), `band ${i}: ${a}, ${colour}`);
    assert.ok(near(hue(a), hue(b)), `one colour from end to end: ${a} ${b}`);
  }
  const none = await colourAt(page, x, y - Math.round(wide / 2));
  assert.ok(near(hue(none), [1, 1, 1]), `grey: ${none}`);
});

test("parts over the same vertices send them once", async () => {
  const { page } = await open();
  const [one, ten] = await page.evaluate(async () => {
    const { view } = window.example;
    const next = (): Promise<void> =>
      new Promise((done) => {
        requestAnimationFrame(() => {
          setTimeout(done);
        });
      });
    const positions = Float32Array.from({ length: 30_000 }, (_, i) => i % 7);
    const part = (key: string) =>
      ({
        kind: "mesh",
        key,
        positions,
        indices: Uint32Array.of(0, 1, 2),
      }) as const;
    const costs: number[] = [];
    for (const keys of [["a"], [..."abcdefghij"]]) {
      const without = view.statistics.bytes;
      const layer = view.add({
        name: "test",
        elements: [],
        parts: keys.map(part),
      });
      await next();
      costs.push(view.statistics.bytes - without);
      layer.dispose();
    }
    return costs;
  });
  assert.ok(ten! - one! < 200, `${one} and ${ten} bytes`);
});

test("a surface that is not closed is not filled, and others are", async () => {
  const { page } = await open();
  await page.evaluate(() => {
    const { view, show: change } = window.example;
    // Two boxes side by side; the second has no lid.
    const corners = [0, 1, 2, 3, 4, 5, 6, 7].flatMap((i) => [
      i & 1 ? 100 : 0,
      i & 2 ? 100 : 0,
      i & 4 ? 100 : 0,
    ]);
    const box = [
      0, 2, 1, 1, 2, 3, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1,
      3, 5, 3, 7, 5, 4, 5, 6, 5, 7, 6,
    ];
    const layer = view.add({
      name: "test",
      origin: [5e8, 4.649e9, 0],
      elements: [{ id: "closed" }, { id: "open" }],
      parts: [
        {
          kind: "mesh",
          key: "boxes",
          solid: true,
          positions: Float32Array.from([
            ...corners,
            ...corners.map((c, i) => c + (i % 3 === 0 ? 120 : 0)),
          ]),
          indices: Uint32Array.from([
            ...box,
            ...box.slice(0, 30).map((v) => v + 8),
          ]),
          owners: Uint32Array.from({ length: 22 }, (_, t) => (t < 12 ? 0 : 1)),
        },
      ],
    });
    change({
      groups: ["building", "boxes", "land"].map((group) => ({
        group,
        shown: false,
        opacity: 1,
      })),
    });
    return layer.ready;
  });
  await command(page, { kind: "LookFrom", from: "Top" });
  await show(page, { projection: "Orthographic", ...cutAt(50) });
  await command(page, { kind: "ShowElements", elements: ["closed", "open"] });
  const { x, y } = await middle(page);
  const [closed, opened] = [
    await pick(page, x - 100, y),
    await pick(page, x + 100, y),
  ];
  assert.deepEqual([closed?.element, closed?.cap], ["closed", true]);
  assert.deepEqual([opened?.element, opened?.cap], ["open", false]);
  const [dark, light] = [
    await colourAt(page, x - 100, y),
    await colourAt(page, x + 100, y),
  ];
  assert.ok(dark[1]! < 130 && light[1]! > 130, `${dark} ${light}`);
});

test("pictures and saved viewpoints", async () => {
  const { page } = await open();
  await command(page, { kind: "TakePicture", width: 300, height: 200 });
  const [taken] = await heard(page, "PictureTaken");
  const size = await page.evaluate(async (src) => {
    const image = new Image();
    image.src = src;
    await image.decode();
    return [image.width, image.height];
  }, taken!.picture);
  assert.deepEqual(size, [300, 200]);
  await command(page, { kind: "SaveViewpoint", name: "here", pictured: true });
  const [saved] = await heard(page, "ViewpointSaved");
  assert.equal(saved!.viewpoint.name, "here");
  assert.match(saved!.picture!, /^data:image\/png/);
  await command(page, { kind: "LookFrom", from: "Back" });
  await show(page, { viewpoint: saved!.viewpoint });
  const now = await page.evaluate(() => window.example.view.viewpoint);
  assert.ok(Math.abs(now.position.x - saved!.viewpoint.position.x) < 0.01);
});

test("the graphics card is lost and comes back", async () => {
  const { page } = await open();
  await show(page, cutAt(1800));
  const { x, y } = await middle(page);
  const earlier = await colourAt(page, x, y);
  await page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    const lose = canvas
      .getContext("webgl2")!
      .getExtension("WEBGL_lose_context")!;
    Object.assign(window, { lose });
    lose.loseContext();
  });
  await page.waitForFunction(() =>
    window.example.events.some((e) => e.kind === "ViewFailed"),
  );
  assert.equal((await heard(page, "ViewFailed"))[0]!.problem, "GraphicsLost");
  assert.equal(
    await page.evaluate(() => window.example.view.picture(10, 10)),
    null,
  );
  // Picking needs no graphics card.
  assert.ok(await pick(page, x, y));
  await page.evaluate(() => {
    (window as unknown as { lose: WEBGL_lose_context }).lose.restoreContext();
  });
  await page.waitForFunction(() =>
    window.example.events.some((e) => e.kind === "GraphicsRestored"),
  );
  await drawn(page);
  const again = await colourAt(page, x, y);
  for (const i of [0, 1, 2, 3])
    assert.ok(Math.abs(again[i]! - earlier[i]!) < 3, `${earlier} ${again}`);
});

test("without a worker, without graphics, and after the end", async () => {
  const bare = await open({ noWorker: true });
  const { x, y } = await middle(bare.page);
  assert.ok(await pick(bare.page, x, y));
  const none = await pages.open("index.html", { noGraphics: true });
  await none.page
    .getByText("This browser cannot draw in three dimensions.")
    .waitFor();
  const failed = await none.page.evaluate(() =>
    window.example.events.find((e) => e.kind === "ViewFailed"),
  );
  assert.equal(failed?.kind === "ViewFailed" && failed.problem, "NoGraphics");
  const left = await bare.page.evaluate(() => {
    const { view } = window.example;
    view.dispose();
    view.dispose();
    view.update({});
    view.command({ kind: "ShowAll" });
    return document.getElementById("view")!.childElementCount;
  });
  assert.equal(left, 0);
  // Contexts are given back: a page could not have fifty at once.
  const { page, problems } = await open();
  const lost = await page.evaluate(async () => {
    const { view } = window.example;
    const View = view.constructor as new (host: HTMLElement) => typeof view;
    for (let i = 0; i < 50; i += 1) {
      const host = document.createElement("div");
      document.body.append(host);
      new View(host).dispose();
      host.remove();
      await new Promise((done) => {
        setTimeout(done);
      });
    }
    return window.example.events.some((e) => e.kind === "ViewFailed");
  });
  assert.equal(lost, false);
  assert.deepEqual(
    problems.filter((p) => !p.includes("Context Lost")),
    [],
  );
});

test("a component of an application, in the types of the application", async () => {
  const { page, problems } = await pages.open("component.html");
  await page.waitForFunction(() =>
    window.component.events.some((e) => e.kind === "LayerReady"),
  );
  const seen = await page.evaluate(async () => {
    const { events, choose } = window.component;
    choose("shelf:1");
    const { width, height } = document
      .querySelector("canvas")!
      .getBoundingClientRect();
    await new Promise((done) => {
      setTimeout(done, 300);
    });
    const moved = events.findLast((e) => e.kind === "CameraMoved");
    return {
      width,
      height,
      exact: moved?.kind === "CameraMoved" && String(moved.viewpoint.target.x),
    };
  });
  assert.match(String(seen.exact), /^5000/);
  const { left, top } = await middle(page);
  await page.mouse.click(left + seen.width / 2, top + seen.height / 2);
  await drawn(page);
  const kinds = await page.evaluate(() =>
    window.component.events.map((e) => e.kind),
  );
  assert.ok(kinds.includes("Picked"));
  await page.evaluate(() => {
    window.component.end();
  });
  assert.equal(await page.locator("canvas").count(), 0);
  assert.deepEqual(
    problems.filter((p) => !p.includes("Context Lost")),
    [],
  );
});

test("nothing that axe finds is wrong, and the focus is seen", async () => {
  const { page } = await open();
  await show(page, {
    pins: [
      {
        key: "1",
        anchor: {
          element: "floor",
          point: { x: SITE[0], y: SITE[1], z: 0 },
          offset: null,
        },
        label: "Crack",
        state: "Open",
      },
    ],
  });
  const { violations } = await new AxeBuilder({ page }).analyze();
  assert.deepEqual(
    violations.map(({ id, nodes }) => [id, nodes.map((n) => n.html)]),
    [],
  );
  const canvas = page.getByRole("application", {
    name: "A warehouse with three shelves of boxes",
  });
  while (!(await canvas.evaluate((c) => c === document.activeElement))) {
    await page.keyboard.press("Tab");
  }
  assert.match(await canvas.evaluate((c) => c.style.outline), /3px/);
});
