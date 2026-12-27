/**
 * The view: it draws layers, moves a camera around them, and says what
 * somebody did. What it is told to show is the application's to decide: its
 * inputs are a state that it never changes.
 */

import {
  type Camera as ThreeCamera,
  Camera as BareCamera,
  DataTexture,
  LinearFilter,
  Matrix4,
  type Mesh,
  NearestFilter,
  NoColorSpace,
  RGBAFormat,
  Scene,
  UnsignedByteType,
  Vector3,
  WebGLRenderer,
} from "three";
import {
  type Camera,
  type Size,
  cameraOf,
  between,
  closer,
  fitted,
  frameOf,
  heightAt,
  lookingFrom,
  moved,
  pixelAt,
  planesThrough,
  rayAt,
  seenAt,
  turned,
  upwards,
  viewOf,
} from "./camera.ts";
import { type Closest, closestOf, slopeOf } from "./closest.ts";
import { type Handler, type Keys, type Point, control } from "./controls.ts";
import {
  type Command,
  type Event,
  type Inputs,
  type Kind,
  NO_INPUTS,
  type Plain,
  commandOf,
  inputsOf,
} from "./contract.ts";
import { ContentError } from "./content.ts";
import type { Shared } from "./drawing.ts";
import { type Cut, Fills } from "./fills.ts";
import type {
  Problem,
  SceneWords,
  SectionPlane,
  SelectionCause,
  Viewpoint,
} from "./generated/index.ts";
import { SceneWords as WordsType, fromData } from "./generated/index.ts";
import { HeldLayer, IN_TURN, type Which } from "./held.ts";
import type {
  Colour,
  Hit,
  Layer,
  LayerContent,
  LayerHandle,
  PartChange,
  Vec3,
} from "./layer.ts";
import { commonGroups, looksOf } from "./looks.ts";
import { Overlay, filled } from "./overlay.ts";
import { coloursOf, hexOf, limitsOf } from "./palette.ts";
import type { PartHit, PartSearch, Search } from "./search.ts";
import type { Work } from "./tree.ts";
import {
  type Box,
  add,
  along,
  boxOfBoxes,
  centreOf,
  cornersOf,
  dot,
  isKept,
  minus,
  planeAt,
  planesOf,
  same,
  stretchOf,
  times,
} from "./vector.ts";
import { Workshop } from "./workshop.ts";

export interface SceneOptions {
  readonly inputs?: Partial<Inputs>;
  readonly onEvent?: (event: Event) => void;
  /**
   * Makes the worker that prepares picking, from `tree-worker.js` of this
   * package. Left out, that file is looked for beside this one; `null`: the
   * page does the work itself.
   */
  readonly worker?: (() => Worker) | null;
  /** Of what is selected, and of cuts through solids. */
  readonly colours?: { readonly selected?: Colour; readonly fill?: Colour };
}

/** Counts of the last picture and of the last search, to compare work by. */
export interface Statistics {
  readonly drawCalls: number;
  readonly triangles: number;
  /** Arrays and textures of the layers on the graphics card. */
  readonly bytes: number;
  readonly elements: number;
  /** Pictures drawn since the start: none is drawn while nothing changes. */
  readonly pictures: number;
  /** How often a layer was measured, which looks at all its vertices. */
  readonly measured: number;
  readonly boxesTried: number;
  readonly primitivesTried: number;
}

interface Found {
  readonly layer: HeldLayer;
  readonly search: PartSearch;
  readonly hit: PartHit;
  readonly told: Hit;
}

/** Milliseconds a camera takes to go where it is asked to. */
const TRAVEL = 280;
/** Pixels around a segment or a point where a pointer finds it. */
const REACH = { mouse: 5, touch: 14 } as const;
/** Pixels around a corner where a measure takes the corner. */
const SNAP = 9;

const position = (v: Vec3): Plain<Viewpoint>["position"] => ({
  x: v[0],
  y: v[1],
  z: v[2],
});
const vector = (p: { x: number; y: number; z: number }): Vec3 => [
  p.x,
  p.y,
  p.z,
];

type Words = Plain<SceneWords>;
const WORDS: Words = fromData(WordsType, {});

export class SceneView {
  readonly #host: HTMLElement;
  readonly #send: (event: Event) => void;
  readonly #renderer: WebGLRenderer | null;
  readonly #scene = new Scene();
  readonly #camera3: ThreeCamera = new BareCamera();
  readonly #fills = new Fills();
  readonly #overlay: Overlay;
  readonly #workshop: Workshop;
  readonly #layers = new Map<string, HeldLayer>();
  readonly #life = new AbortController();
  readonly #still: MediaQueryList;
  readonly #colours: { readonly selected: Colour; readonly fill: Colour };
  readonly #shared: Shared = {
    uRamp: { value: null },
    uLimits: { value: [0, 1] },
    uSelected: { value: [0.96, 0.55, 0.05] },
    uPixel: { value: 1 },
    uFlat: { value: false },
  };
  #given: Partial<Inputs> = {};
  #inputs: Inputs = NO_INPUTS;
  #words: Words = WORDS;
  #size: Size = { width: 1, height: 1 };
  /** Whether the element has had a size: what is not shown is not fitted. */
  #sized = false;
  #camera: Camera = {
    ...lookingFrom(
      {
        up: "Z",
        target: [0, 0, 0],
        turn: 0,
        tilt: 0,
        distance: 10,
        projection: "Perspective",
        angle: 45,
      },
      "Corner",
    ),
  };
  #travel: { from: Camera; to: Camera; start: number } | null = null;
  /** The camera the application was last told of. */
  #told: Camera | null = null;
  #moving = false;
  /** Where the graphics card counts from. */
  #base: Vec3 | null = null;
  #cuts: readonly Cut[] = [];
  #box: Box | null = null;
  #common: ReadonlyMap<string, readonly string[]> = new Map();
  #hovered: { key: string; element: string | null } | null = null;
  #over: Point | null = null;
  #overChanged = false;
  #frame = 0;
  /** How many layers the looks were last given to. */
  #seen = 0;
  #displaced = -Infinity;
  /** How often the layers were measured when the box was made. */
  #measured = 0;
  #disposed = false;
  #lost = false;
  #shown = false;
  /** What has to be made again before the next picture. */
  readonly #due = { looks: true, box: true, fills: true, tags: true };
  #measures: { from: Vec3; to: Vec3; text: string }[] = [];
  #measuring: Found | null = null;
  #work: Work = { boxes: 0, primitives: 0 };
  #pictures = 0;
  #dragged: readonly Plain<SectionPlane>[] | null = null;

  constructor(host: HTMLElement, options: SceneOptions = {}) {
    this.#host = host;
    this.#send = options.onEvent ?? (() => undefined);
    this.#colours = {
      selected: options.colours?.selected ?? [0.96, 0.55, 0.05],
      fill: options.colours?.fill ?? [0.35, 0.38, 0.42],
    };
    this.#shared.uSelected.value = this.#colours.selected;
    this.#inputs = inputsOf(options.inputs ?? {}, {
      given: {},
      inputs: NO_INPUTS,
    });
    this.#given = options.inputs ?? {};
    const page = host.ownerDocument;
    const window = page.defaultView!;
    this.#still = window.matchMedia("(prefers-reduced-motion: reduce)");
    const canvas = page.createElement("canvas");
    this.#overlay = new Overlay(host, canvas, (key) => {
      this.#emit({ kind: "PinChosen", key });
    });
    this.#workshop = new Workshop(
      options.worker === undefined
        ? () =>
            new Worker(new URL("./tree-worker.js", import.meta.url), {
              type: "module",
            })
        : options.worker,
    );
    this.#scene.matrixWorldAutoUpdate = false;
    this.#scene.add(this.#fills.root);
    this.#camera3.matrixWorldAutoUpdate = false;
    this.#renderer = this.#start(canvas);
    this.#take(NO_INPUTS);
    control(canvas, this.#handler(), this.#life.signal);
    const observer = new window.ResizeObserver(() => {
      this.#resize();
    });
    observer.observe(host);
    this.#life.signal.addEventListener("abort", () => {
      observer.disconnect();
    });
    this.#resize();
  }

  #start(canvas: HTMLCanvasElement): WebGLRenderer | null {
    let renderer: WebGLRenderer;
    try {
      renderer = new WebGLRenderer({
        canvas,
        alpha: true,
        antialias: true,
        stencil: true,
      });
    } catch (e) {
      this.#overlay.explain(this.#words.noGraphics);
      this.#fail("NoGraphics", e);
      return null;
    }
    renderer.setClearColor(0x000000, 0);
    renderer.sortObjects = true;
    const { signal } = this.#life;
    canvas.addEventListener(
      "webglcontextlost",
      () => {
        this.#lost = true;
        this.#fail("GraphicsLost", "the graphics card was taken away");
      },
      { signal },
    );
    canvas.addEventListener(
      "webglcontextrestored",
      () => {
        // Everything is sent again from the arrays that the layers keep.
        this.#lost = false;
        this.#due.fills = true;
        this.request();
        this.#emit({ kind: "GraphicsRestored" });
      },
      { signal },
    );
    return renderer;
  }

  /** After the call that is running, so that nobody hears before they listen. */
  #emit(event: Event): void {
    queueMicrotask(() => {
      if (!this.#disposed) this.#send(event);
    });
  }

  #fail(problem: Problem, cause: unknown): void {
    const message = cause instanceof Error ? cause.message : String(cause);
    this.#emit({
      kind: "ViewFailed",
      problem,
      message: message.slice(0, 1000),
    });
  }

  // What the application says.

  /** What the view was given last, with what was left out. */
  get inputs(): Inputs {
    return this.#inputs;
  }

  /**
   * Takes all the inputs, where those left out are as if never given. A value
   * that is the same object as before is taken as unchanged.
   */
  update(given: Partial<Inputs>): void {
    if (this.#disposed) return;
    const before = this.#inputs;
    this.#inputs = inputsOf(given, { given: this.#given, inputs: before });
    this.#given = given;
    this.#take(before);
  }

  #take(before: Inputs): void {
    const now = this.#inputs;
    const first = before === NO_INPUTS;
    const changed = (...names: (keyof Inputs)[]): boolean =>
      first || names.some((name) => now[name] !== before[name]);
    if (changed("words", "description")) {
      this.#words = now.words ?? WORDS;
      this.#overlay.describe(now, this.#words);
    }
    if (changed("up", "angle", "projection")) {
      const { up, angle, projection } = now;
      // As much is seen of the target as before.
      const height = heightAt(this.#camera);
      const next = { ...this.#camera, up, projection, angle };
      const distance = (next.distance * height) / heightAt(next);
      this.#travel = null;
      this.#camera = { ...next, distance };
      this.#due.box = true;
    }
    if (changed("selected", "hidden", "isolated", "groups")) {
      this.#due.looks = true;
    }
    if (changed("planes", "box")) {
      this.#dragged = null;
      this.#cut(now.planes);
    }
    if (changed("colouring")) this.#colour();
    if (changed("pins", "words")) this.#due.tags = true;
    if (changed("tool")) {
      this.#measuring = null;
      this.#overlay.rectangle(null);
      this.#overlay.cursor(now.tool === "Select" ? "default" : "crosshair");
    }
    if (changed("hovering") && !now.hovering) this.#leave();
    if (!first && changed("selected")) this.#announce();
    if (changed("viewpoint") && now.viewpoint) {
      const { position: from, target, up, ...rest } = now.viewpoint;
      const view = {
        ...rest,
        position: vector(from),
        target: vector(target),
        up: vector(up),
      };
      this.#go(cameraOf(view, now.up), first);
      this.#shown = true;
    }
    this.request();
  }

  #announce(): void {
    const { selected } = this.#inputs;
    const words = this.#words;
    const [one] = selected;
    this.#overlay.say(
      one === undefined
        ? words.selectedNone
        : selected.length === 1
          ? filled(words.selectedOne, { name: this.#nameOf(one) })
          : filled(words.selectedMany, { count: String(selected.length) }),
    );
  }

  #nameOf(id: string): string {
    for (const { indices, content } of this.#layers.values()) {
      const name = content.elements[indices.get(id) ?? -1]?.name;
      if (name !== undefined) return name;
    }
    return id;
  }

  #cut(planes: Inputs["planes"]): void {
    const { box } = this.#inputs;
    this.#cuts = [
      ...planes
        .filter(({ enabled }) => enabled)
        .map(({ point, normal, filled: isFilled }) => ({
          plane: planeAt(vector(point), vector(normal)),
          filled: isFilled,
        })),
      ...(box?.enabled
        ? planesOf({ low: vector(box.low), high: vector(box.high) }).map(
            (plane) => ({ plane, filled: box.filled }),
          )
        : []),
    ];
    for (const layer of this.#layers.values()) this.#cutLayer(layer);
    this.#due.fills = true;
  }

  #cutLayer(layer: HeldLayer): void {
    const planes = this.#cuts.map(({ plane }) => plane);
    layer.drawing.setPlanes(planes, layer.origin);
  }

  #colour(): void {
    const { colouring } = this.#inputs;
    const layers = [...this.#layers.values()];
    for (const layer of layers) {
      const elements = colouring
        ? layer.elementValues(colouring.field)
        : undefined;
      layer.drawing.showField(colouring?.field ?? null, elements);
    }
    this.#shared.uRamp.value?.dispose();
    this.#shared.uRamp.value = null;
    if (!colouring) return;
    const { field, palette, steps } = colouring;
    const known = layers
      .flatMap(({ content }) => content.fields ?? [])
      .find(({ name }) => name === field);
    if (!known) {
      if (layers.length > 0) {
        this.#fail("RefusedInput", `no layer has the field ${field}`);
      }
      return;
    }
    const all = layers.map((layer) => layer.limitsOf(field)).filter((l) => !!l);
    const found =
      all.length === 0
        ? null
        : {
            minimum: Math.min(...all.map(({ minimum }) => minimum)),
            maximum: Math.max(...all.map(({ maximum }) => maximum)),
          };
    const { minimum, maximum } = limitsOf(palette, found, colouring);
    const ramp = coloursOf(palette, steps ?? 256);
    const bytes = Uint8Array.from(
      ramp.flatMap((c) => [...c.map((part) => Math.round(part * 255)), 255]),
    );
    const filter = steps === null ? LinearFilter : NearestFilter;
    const texture = new DataTexture(
      bytes,
      ramp.length,
      1,
      RGBAFormat,
      UnsignedByteType,
    );
    texture.colorSpace = NoColorSpace;
    texture.magFilter = filter;
    texture.minFilter = filter;
    texture.needsUpdate = true;
    this.#shared.uRamp.value = texture;
    this.#shared.uLimits.value = [minimum, 1 / (maximum - minimum)];
    this.#emit({
      kind: "LegendChanged",
      field,
      label: known.label ?? field,
      unit: known.unit ?? "",
      palette,
      minimum,
      maximum,
      clamped:
        found !== null && (found.minimum < minimum || found.maximum > maximum),
      colours: (steps === null ? coloursOf(palette, 32) : ramp).map(hexOf),
    });
  }

  /** Does something once. */
  command(asked: Command): void {
    if (this.#disposed) return;
    const command = commandOf(asked);
    const surroundings = new Set(this.#inputs.surroundings);
    switch (command.kind) {
      case "ShowAll":
        this.#show(this.#shownBox(surroundings));
        return;
      case "ShowAllBut":
        this.#show(this.#shownBox(new Set(command.groups)));
        return;
      case "ShowSelected":
        this.#show(this.#boxOf(this.#inputs.selected));
        return;
      case "ShowElements":
        this.#show(this.#boxOf(command.elements));
        return;
      case "LookFrom": {
        const to = lookingFrom(this.#travel?.to ?? this.#camera, command.from);
        this.#go(to);
        return;
      }
      case "SaveViewpoint": {
        const viewpoint = { ...this.viewpoint, name: command.name };
        const { width, height } = this.#size;
        const across = Math.min(320, Math.max(1, Math.round(width)));
        const picture = command.pictured
          ? this.picture(
              across,
              Math.max(1, Math.round((across * height) / width)),
            )
          : null;
        this.#emit({ kind: "ViewpointSaved", viewpoint, picture });
        return;
      }
      case "TakePicture": {
        const { width, height } = this.#size;
        const across = command.width ?? Math.round(width);
        const picture = this.picture(
          across,
          command.height ?? Math.max(1, Math.round((across * height) / width)),
        );
        if (picture === null) {
          this.#fail("RefusedInput", "there is no picture to take");
        } else this.#emit({ kind: "PictureTaken", picture });
        return;
      }
      case "ClearMeasures":
        this.#measures = [];
        this.#measuring = null;
        this.#overlay.setMeasures([]);
        this.request();
        return;
    }
  }

  /** Where it is seen from now. */
  get viewpoint(): Plain<Viewpoint> {
    const view = viewOf(this.#camera);
    return {
      name: null,
      position: position(view.position),
      target: position(view.target),
      up: position(view.up),
      projection: view.projection,
      angle: view.angle,
      height: view.height,
    };
  }

  // Layers.

  /** Draws a layer. One that holds something wrong is refused by an error. */
  add(layer: Layer): LayerHandle {
    if (this.#disposed) throw new Error("the view is disposed of");
    const { name, origin = [0, 0, 0] } = layer;
    if (this.#layers.has(name)) {
      throw new ContentError(`there is a layer ${name} already`);
    }
    if (!origin.every(Number.isFinite)) {
      throw new ContentError(`layer ${name}: its origin is not finite`);
    }
    let held = this.#hold(name, origin, layer);
    const current = (): HeldLayer | null =>
      this.#layers.get(name) === held && !this.#disposed ? held : null;
    return {
      name,
      get ready() {
        return held.ready;
      },
      replace: (content) => {
        const old = current();
        if (!old) return;
        // The new one first: if it is refused, the old one stays.
        held = this.#hold(name, origin, content);
        if (old.factor !== 0) held.displace(old.factor);
        old.dispose();
      },
      change: (part, change) => {
        this.#change(current(), part, change);
      },
      displace: (factor) => {
        if (!Number.isFinite(factor)) {
          throw new ContentError(`layer ${name}: the factor is not finite`);
        }
        current()?.displace(factor);
        // Nothing is measured again until somebody asks where things are: a
        // shape that moves at each picture costs the page next to nothing.
        this.#displaced = performance.now();
        if (this.#inputs.pins.length > 0) this.#due.tags = true;
        this.request();
      },
      paint: (colours) => {
        current()?.paint(colours);
        this.request();
      },
      dispose: () => {
        const old = current();
        if (!old) return;
        this.#layers.delete(name);
        old.dispose();
        this.#changed();
      },
    };
  }

  #hold(name: string, origin: Vec3, content: LayerContent): HeldLayer {
    let held: HeldLayer;
    try {
      held = new HeldLayer(name, origin, content, this.#shared);
    } catch (e) {
      if (e instanceof ContentError) this.#fail("RefusedContent", e);
      throw e;
    }
    this.#layers.set(name, held);
    this.#scene.add(held.drawing.root);
    this.#cutLayer(held);
    held.prepare(this.#workshop, () => {
      if (this.#layers.get(name) !== held || this.#disposed) return;
      // It is known now which solids are closed.
      this.#due.looks = true;
      this.request();
      let triangles = 0;
      for (const { part, count } of held.searches.values()) {
        const copies = part.instances?.owners.length ?? 1;
        if (part.kind === "mesh") triangles += count * copies;
      }
      const elements = content.elements.length;
      this.#emit({ kind: "LayerReady", layer: name, elements, triangles });
    });
    this.#changed();
    return held;
  }

  #change(held: HeldLayer | null, key: string, change: PartChange): void {
    if (!held) return;
    const old = held.searches.get(key)?.part;
    const refuse = (problem: string): never => {
      throw new ContentError(`layer ${held.name}, part ${key}: ${problem}`);
    };
    if (!old) return refuse("is not there");
    const { positions, displacement, instances } = old;
    const check = (
      what: string,
      now: Float32Array | undefined,
      before: Float32Array | undefined,
    ): void => {
      if (!now) return;
      if (!before) return refuse(`had no ${what}`);
      if (now.length !== before.length) {
        return refuse(
          `${what} has ${now.length} numbers, not ${before.length}`,
        );
      }
      if (!now.every(Number.isFinite)) refuse(`${what} is not finite`);
    };
    check("positions", change.positions, positions);
    check("displacement", change.displacement, displacement);
    check("matrices", change.matrices, instances?.matrices);
    for (const [name, { per, values }] of Object.entries(change.fields ?? {})) {
      const before = old.fields?.[name];
      if (before?.per !== per || before.values.length !== values.length) {
        refuse(`the field ${name} is of another size`);
      }
    }
    held.change(key, change);
    if (change.fields) this.#colour();
    this.#due.box = true;
    this.#due.fills = true;
    this.request();
  }

  /** Layers came or went. */
  #changed(): void {
    this.#common = commonGroups(
      [...this.#layers.values()].map(({ content }) => content),
    );
    const [first] = this.#layers.values();
    if (!first) this.#base = null;
    else this.#base ??= first.origin;
    if (this.#inputs.colouring) this.#colour();
    this.#due.looks = true;
    this.#due.tags = true;
    this.request();
  }

  #boxOf(ids: readonly string[]): Box | null {
    const boxes: Box[] = [];
    for (const layer of this.#layers.values()) {
      for (const id of ids) {
        const index = layer.indices.get(id);
        const box = index === undefined ? null : layer.boxOf(index);
        if (box) boxes.push(box);
      }
    }
    return boxOfBoxes(boxes);
  }

  #shownBox(but: ReadonlySet<string>): Box | null {
    this.#settleLooks();
    const boxes: Box[] = [];
    for (const layer of this.#layers.values()) {
      const box = boxOfBoxes(layer.shownBoxes(but));
      if (box) boxes.push(box);
    }
    return boxOfBoxes(boxes);
  }

  // The camera.

  #show(box: Box | null): void {
    if (!box) return;
    this.#go(fitted(this.#travel?.to ?? this.#camera, this.#size, box));
  }

  #go(to: Camera, atOnce = false): void {
    if (atOnce || this.#still.matches || !this.#shown) {
      this.#travel = null;
      this.#camera = to;
    } else {
      const start = performance.now();
      this.#travel = { from: this.#camera, to, start };
    }
    this.request();
  }

  /** Somebody moves it: what it was doing by itself ends. */
  #moveTo(camera: Camera): void {
    this.#travel = null;
    this.#camera = camera;
    this.#moving = true;
    this.request();
  }

  #handler(): Handler {
    let zoomed: { at: Point; point: Vec3; time: number } | null = null;
    return {
      takesDrag: () => ["BoxSelect", "MoveSection"].includes(this.#inputs.tool),
      turn: (across, down) => {
        const by = Math.PI / Math.max(200, this.#size.height);
        this.#moveTo(turned(this.#camera, -across * by, down * by));
      },
      move: (across, down) => {
        this.#moveTo(moved(this.#camera, this.#size, across, down));
      },
      zoom: (factor, at) => {
        const camera = this.#camera;
        let fixed = camera.target;
        if (at) {
          // One search for a turn of the wheel, not one for each step.
          const now = performance.now();
          const [x, y] = zoomed?.at ?? [Infinity, Infinity];
          const moved2 = Math.hypot(x - at[0], y - at[1]) > 2;
          if (!zoomed || moved2 || now - zoomed.time > 400) {
            const ray = rayAt(camera, this.#size, ...at);
            const { back } = frameOf(camera);
            const flat = camera.projection === "Orthographic";
            const found = this.#find(at, REACH.mouse)?.told.point;
            const depth = flat
              ? 0
              : camera.distance / -dot(ray.direction, back);
            const point = found ?? along(ray.origin, ray.direction, depth);
            zoomed = { at, point, time: now };
          }
          zoomed.time = now;
          fixed = zoomed.point;
        }
        const next = closer(camera, fixed, factor);
        const size = this.#box
          ? Math.hypot(...minus(this.#box.high, this.#box.low))
          : 1;
        const within =
          next.distance > size * 1e-6 &&
          next.distance < Math.max(size, 1e-6) * 1e3;
        if (within || factor > 1 === next.distance < size) this.#moveTo(next);
      },
      rest: () => {
        this.#moving = false;
        this.request();
      },
      press: (at, button, keys, touch) => {
        this.#press(
          at,
          button,
          keys,
          touch ? REACH.touch : REACH.mouse,
          "Press",
        );
      },
      act: (keys) => {
        const { width, height } = this.#size;
        const middle: Point = [width / 2, height / 2];
        this.#press(middle, 0, keys, REACH.touch, "Keyboard");
      },
      drag: (from, to, keys, done) => {
        if (this.#inputs.tool === "MoveSection") {
          this.#dragSection(from, to, done);
        } else this.#dragBox(from, to, keys, done);
      },
      giveUpDrag: () => {
        this.#overlay.rectangle(null);
        this.#dragged = null;
        this.#cut(this.#inputs.planes);
        this.request();
      },
      over: (at) => {
        this.#over = at;
        this.#overChanged = true;
        if (at) this.request();
        else this.#leave();
      },
      showAll: () => {
        this.#show(this.#shownBox(new Set(this.#inputs.surroundings)));
      },
      clear: () => {
        if (this.#measuring) this.#measuring = null;
        else if (this.#inputs.selected.length > 0) this.#select([], "Clear");
      },
      nudge: (steps) => {
        const plane = this.#inputs.planes.find(({ enabled }) => enabled);
        if (this.#inputs.tool !== "MoveSection" || !plane || !this.#box) return;
        const size = Math.hypot(...minus(this.#box.high, this.#box.low));
        this.#moveSection(this.#inputs.planes, (steps * size) / 100);
      },
      focus: (shown) => {
        this.#overlay.focus(shown);
      },
    };
  }

  // What somebody points at.

  /** What is at a place of the view, in pixels from its top left corner. */
  pick(across: number, down: number): Hit | null {
    return this.#find([across, down], REACH.mouse)?.told ?? null;
  }

  #find([across, down]: Point, pixels: number): Found | null {
    this.#settleLooks();
    const camera = this.#camera;
    const ray = rayAt(camera, this.#size, across, down);
    const flat = camera.projection === "Orthographic";
    const planes = this.#cuts.map(({ plane }) => plane);
    const stretch = stretchOf(ray, planes, flat ? -Infinity : 0);
    const work = { boxes: 0, primitives: 0 };
    this.#work = work;
    if (!stretch) return null;
    const pixel = pixelAt(camera, this.#size, 1) * pixels;
    const reach = flat ? { base: pixel, slope: 0 } : { base: 0, slope: pixel };
    const inLayer = (
      layer: HeldLayer,
      search: PartSearch,
      which: Which,
    ): Search => ({
      ray: { ...ray, origin: minus(ray.origin, layer.origin) },
      from: stretch.from,
      to: stretch.to,
      reach,
      wanted: layer.wanted(search.part, which),
      work,
    });
    const found = (
      layer: HeldLayer,
      search: PartSearch,
      hit: PartHit,
      cap: Vec3 | null,
    ): Found => {
      const turnedTo = (n: Vec3): Vec3 =>
        dot(n, ray.direction) > 0 ? times(n, -1) : n;
      const at = cap ? stretch.from : hit.along;
      return {
        layer,
        search,
        hit,
        told: {
          layer: layer.name,
          part: search.part.key,
          primitive: hit.primitive,
          instance: hit.instance,
          element: layer.content.elements[hit.owner]?.id ?? null,
          point: along(ray.origin, ray.direction, at),
          normal: cap ?? (hit.normal && turnedTo(hit.normal)),
          cap: cap !== null,
        },
      };
    };
    for (const layer of this.#layers.values()) layer.settle();
    const cut = stretch.entry === null ? null : this.#cuts[stretch.entry]!;
    if (cut?.filled) {
      // Inside a solid where the ray comes in: it goes out once more than in.
      let best: { at: number; make: () => Found } | null = null;
      for (const layer of this.#layers.values()) {
        const inside = new Map<
          number,
          { left: number; last: PartHit; of: PartSearch }
        >();
        for (const search of layer.searches.values()) {
          if (search.part.kind !== "mesh" || search.part.solid !== true)
            continue;
          search.all(inLayer(layer, search, "solid"), (hit) => {
            const leaves = dot(hit.normal!, ray.direction) > 0;
            const known = inside.get(hit.owner);
            const nearer = !known || hit.at < known.last.at;
            inside.set(hit.owner, {
              left: (known?.left ?? 0) + (leaves ? 1 : -1),
              last: leaves && nearer ? hit : (known?.last ?? hit),
              of: leaves && nearer ? search : (known?.of ?? search),
            });
          });
        }
        for (const { left, last, of } of inside.values()) {
          if (left <= 0 || (best && best.at <= last.at)) continue;
          const normal = cut.plane.normal;
          best = { at: last.at, make: () => found(layer, of, last, normal) };
        }
      }
      if (best) return best.make();
    }
    // Something faint counts only where nothing whole is behind it.
    for (const which of IN_TURN) {
      let best: Found | null = null;
      let to = stretch.to;
      for (const layer of this.#layers.values()) {
        for (const search of layer.searches.values()) {
          const last = search.part.pickable === "last";
          if (last !== (which === "last")) continue;
          const hit = search.nearest({ ...inLayer(layer, search, which), to });
          if (!hit || (best && hit.at >= best.hit.at)) continue;
          best = found(layer, search, hit, null);
          to = hit.at;
        }
      }
      if (best) return best;
    }
    return null;
  }

  #press(
    at: Point,
    button: number,
    keys: Keys,
    reach: number,
    cause: SelectionCause,
  ): void {
    const found = this.#find(at, reach);
    const hit = found?.told ?? null;
    this.#emit({
      kind: "Picked",
      element: hit?.element ?? null,
      point: hit && position(hit.point),
      normal: hit?.normal ? position(hit.normal) : null,
      layer: hit?.layer ?? null,
      part: hit?.part ?? null,
      primitive: hit?.primitive ?? null,
      instance: hit?.instance ?? null,
      cap: hit?.cap ?? false,
      across: at[0],
      down: at[1],
      button,
      ...keys,
    });
    if (button !== 0) return;
    if (!hit && cause === "Keyboard")
      this.#overlay.say(this.#words.nothingHere);
    switch (this.#inputs.tool) {
      case "PlacePin":
        if (hit) this.#placePin(hit);
        return;
      case "MeasureDistance":
      case "MeasureClearance":
        if (found) this.#measure(found);
        return;
      case "MoveSection":
        return;
      default:
        if (cause === "Keyboard" && !hit) return;
        this.#select(
          this.#joined(hit?.element ? [hit.element] : [], keys),
          cause,
        );
    }
  }

  /** What is selected after more is, by the keys held. */
  #joined(more: readonly string[], keys: Keys): readonly string[] {
    const { selected } = this.#inputs;
    if (!keys.shift && !keys.control) return more;
    const now = new Set(selected);
    for (const id of more) {
      if (keys.control && now.has(id)) now.delete(id);
      else now.add(id);
    }
    return [...now];
  }

  #select(selected: readonly string[], cause: SelectionCause): void {
    const now = this.#inputs.selected;
    const as = new Set(now);
    if (selected.length === now.length && selected.every((id) => as.has(id))) {
      return;
    }
    this.#emit({ kind: "SelectionChanged", selected, cause });
  }

  #placePin(hit: Hit): void {
    const box = hit.element === null ? null : this.#boxOf([hit.element]);
    this.#emit({
      kind: "PinPlaced",
      anchor: {
        element: box && hit.element,
        point: position(hit.point),
        offset: box && position(minus(hit.point, centreOf(box))),
      },
    });
  }

  #dragBox(from: Point, to: Point, keys: Keys, done: boolean): void {
    this.#overlay.rectangle(done ? null : [from, to]);
    if (!done) return;
    const mode = to[0] >= from[0] ? "Inside" : "Touching";
    const elements = this.elementsIn(from, to, mode);
    this.#emit({ kind: "BoxSelected", elements, mode });
    this.#select(this.#joined(elements, keys), "Box");
  }

  /** The elements in a rectangle of the view, seen or behind others. */
  elementsIn(
    from: Point,
    to: Point,
    mode: Kind<"BoxSelected">["mode"],
  ): readonly string[] {
    this.#settleLooks();
    const sides = planesThrough(this.#camera, this.#size, from, to);
    const cuts = this.#cuts.map(({ plane }) => plane);
    const inside = new Map<string, boolean>();
    for (const layer of this.#layers.values()) {
      layer.settle();
      const local = (planes: readonly (typeof sides)[number][]) =>
        planes.map((plane) => ({
          normal: plane.normal,
          offset: plane.offset + dot(plane.normal, layer.origin),
        }));
      const [ofBox, all] = [local(sides), local([...sides, ...cuts])];
      const { elements } = layer.content;
      const touched = new Uint8Array(elements.length + 1);
      for (const search of layer.searches.values()) {
        for (const which of IN_TURN) {
          search.mark(all, layer.wanted(search.part, which), touched);
        }
      }
      const whole = touched.slice();
      if (mode === "Inside") {
        for (const search of layer.searches.values()) {
          if (search.part.pickable !== false) search.unmarkCut(ofBox, whole);
        }
      }
      for (const [i, { id }] of elements.entries()) {
        if (touched[i] === 1) {
          inside.set(id, (inside.get(id) ?? true) && whole[i] === 1);
        }
      }
    }
    return [...inside].filter(([, is]) => is).map(([id]) => id);
  }

  /** The place somebody means: a corner nearby, or where they point. */
  #snapped({ layer, search, hit, told }: Found): Vec3 {
    if (told.cap) return told.point;
    const seen = seenAt(this.#camera, this.#size, told.point);
    let best = SNAP;
    let point = told.point;
    for (const corner of search.cornersOf(hit.primitive, hit.instance)) {
      const at = add(corner, layer.origin);
      const p = seenAt(this.#camera, this.#size, at);
      const away = Math.hypot(p.across - seen.across, p.down - seen.down);
      if (away < best) [best, point] = [away, at];
    }
    return point;
  }

  #measure(found: Found): void {
    const first = this.#measuring;
    const clearance = this.#inputs.tool === "MeasureClearance";
    if (clearance && found.told.element === null) return;
    if (!first || (clearance && first.told.element === found.told.element)) {
      this.#measuring = found;
      return;
    }
    this.#measuring = null;
    let closest: Closest | null;
    if (clearance) {
      const trianglesOf = (id: string | null) =>
        [...this.#layers.values()].flatMap((layer) => {
          const owner = id === null ? undefined : layer.indices.get(id);
          if (owner === undefined || !layer.isShown(owner)) return [];
          return [...layer.searches.values()]
            .filter(({ part }) => part.pickable !== false)
            .flatMap((search) => search.trianglesOf(owner))
            .map(
              ([a, b, c]) =>
                [
                  add(a, layer.origin),
                  add(b, layer.origin),
                  add(c, layer.origin),
                ] as const,
            );
        });
      closest = closestOf(
        trianglesOf(first.told.element),
        trianglesOf(found.told.element),
      );
    } else {
      closest = {
        distance: 0,
        from: this.#snapped(first),
        to: this.#snapped(found),
      };
    }
    if (!closest) return;
    const { from, to } = closest;
    const up = upwards(this.#inputs.up);
    const parts = slopeOf(from, to, up);
    this.#emit({
      kind: "Measured",
      kindOfMeasure: clearance ? "Clearance" : "Distance",
      start: position(from),
      finish: position(to),
      startElement: first.told.element,
      finishElement: found.told.element,
      ...parts,
    });
    const { unit } = this.#inputs;
    const distance = String(Number(parts.distance.toPrecision(6)));
    const text = filled(this.#words.measured, { distance, unit });
    this.#overlay.say(text);
    this.#measures.push({ from, to, text: `${distance} ${unit}`.trim() });
    this.#overlay.setMeasures(this.#measures);
    this.request();
  }

  #dragSection(from: Point, to: Point, done: boolean): void {
    const plane = this.#inputs.planes.find(({ enabled }) => enabled);
    if (!plane) return;
    const { normal } = planeAt(vector(plane.point), vector(plane.normal));
    const at = vector(plane.point);
    const pixel = pixelAt(this.#camera, this.#size, this.#camera.distance);
    const step = 20 * pixel;
    const a = seenAt(this.#camera, this.#size, at);
    const b = seenAt(this.#camera, this.#size, along(at, normal, step));
    const seen: Point = [
      (b.across - a.across) / step,
      (b.down - a.down) / step,
    ];
    const [across, down] = [to[0] - from[0], to[1] - from[1]];
    const square = seen[0] ** 2 + seen[1] ** 2;
    // Seen along its normal, it goes with the pointer up and down.
    const steep = !(square * pixel ** 2 > 0.01);
    const by = steep
      ? -down * pixel
      : (across * seen[0] + down * seen[1]) / square;
    this.#moveSection(this.#inputs.planes, by, !done);
  }

  /** Moves the first enabled plane; it is drawn there at once while dragged. */
  #moveSection(planes: Inputs["planes"], by: number, dragging = false): void {
    let first = true;
    const next = planes.map((plane) => {
      if (!plane.enabled || !first) return plane;
      first = false;
      const { normal } = planeAt(vector(plane.point), vector(plane.normal));
      return {
        ...plane,
        point: position(along(vector(plane.point), normal, by)),
      };
    });
    if (dragging) {
      this.#dragged = next;
      this.#cut(next);
      this.request();
      return;
    }
    if (this.#dragged) {
      // From here on the application decides.
      this.#dragged = null;
      this.#cut(this.#inputs.planes);
      this.request();
    }
    this.#emit({ kind: "SectionMoved", planes: next });
  }

  #leave(): void {
    if (!this.#hovered) return;
    this.#hovered = null;
    for (const layer of this.#layers.values()) layer.hover(null);
    this.request();
    this.#emit({
      kind: "Hovered",
      element: null,
      point: null,
      layer: null,
      part: null,
      primitive: null,
      instance: null,
      cap: false,
    });
  }

  #hover(): void {
    if (!this.#overChanged || !this.#over || !this.#inputs.hovering) return;
    // What moves is looked at when it has come to rest.
    if (performance.now() - this.#displaced < 100) return;
    this.#overChanged = false;
    const hit = this.#find(this.#over, REACH.mouse)?.told;
    if (!hit) {
      this.#leave();
      return;
    }
    const key = [hit.layer, hit.part, hit.primitive, hit.instance].join("\n");
    if (this.#hovered?.key === key) return;
    if (this.#hovered?.element !== hit.element) {
      for (const layer of this.#layers.values()) layer.hover(hit.element);
    }
    this.#hovered = { key, element: hit.element };
    this.#emit({
      kind: "Hovered",
      element: hit.element,
      point: position(hit.point),
      layer: hit.layer,
      part: hit.part,
      primitive: hit.primitive,
      instance: hit.instance,
      cap: hit.cap,
    });
  }

  // Drawing.

  /** Draws at the next occasion; nothing is drawn while nothing changes. */
  request(): void {
    if (this.#frame !== 0 || this.#disposed || !this.#renderer) return;
    this.#frame = this.#host.ownerDocument.defaultView!.requestAnimationFrame(
      () => {
        this.#frame = 0;
        this.#next();
      },
    );
  }

  #resize(): void {
    const { clientWidth, clientHeight } = this.#host;
    if (clientWidth === 0 || clientHeight === 0) return;
    this.#size = { width: clientWidth, height: clientHeight };
    this.#sized = true;
    this.request();
  }

  #settleLooks(): void {
    if (!this.#due.looks) return;
    this.#due.looks = false;
    const looks = looksOf(this.#inputs);
    let changed = this.#seen !== this.#layers.size;
    this.#seen = this.#layers.size;
    for (const layer of this.#layers.values()) {
      changed = layer.look(looks, this.#common) || changed;
    }
    // Selecting shows and hides nothing.
    if (!changed) return;
    this.#due.box = true;
    this.#due.fills = true;
    this.#due.tags = true;
  }

  #next(): void {
    if (!this.#sized) return;
    if (this.#travel) {
      const { from, to, start } = this.#travel;
      const t = Math.min(1, (performance.now() - start) / TRAVEL);
      this.#camera = between(from, to, t * t * (3 - 2 * t));
      if (t === 1) {
        this.#camera = to;
        this.#travel = null;
      } else this.request();
    }
    this.#hover();
    this.#settle();
    if (!this.#shown && this.#box) {
      // The first picture shows everything.
      this.#shown = true;
      const box =
        this.#shownBox(new Set(this.#inputs.surroundings)) ?? this.#box;
      this.#camera = fitted(this.#camera, this.#size, box);
    }
    const ratio = Math.min(
      2,
      this.#host.ownerDocument.defaultView!.devicePixelRatio || 1,
    );
    this.#draw(this.#size, ratio);
    this.#overlay.place(
      (point) => {
        if (
          !isKept(
            this.#cuts.map(({ plane }) => plane),
            point,
          )
        )
          return null;
        const seen = seenAt(this.#camera, this.#size, point);
        const flat = this.#camera.projection === "Orthographic";
        return flat || seen.depth > 0 ? seen : null;
      },
      this.#size.width,
      this.#size.height,
    );
    this.#tell();
  }

  /** Makes again what changed since the last picture. */
  #settle(): void {
    this.#settleLooks();
    const measured = (): number =>
      [...this.#layers.values()].reduce(
        (sum, layer) => sum + layer.measured,
        0,
      );
    if (this.#due.box || measured() !== this.#measured) {
      this.#due.box = false;
      this.#box = this.#shownBox(new Set());
      this.#measured = measured();
      this.#due.fills = true;
      this.#due.tags = true;
    }
    if (this.#due.fills && this.#renderer) {
      this.#due.fills = false;
      const base = this.#base ?? [0, 0, 0];
      for (const layer of this.#layers.values()) {
        layer.drawing.place(layer.origin, base);
      }
      this.#fills.set(
        this.#cuts,
        this.#layers.values(),
        this.#box,
        base,
        this.#colours.fill,
        this.#shared.uPixel,
        this.#renderer,
      );
    }
    if (this.#due.tags) {
      this.#due.tags = false;
      this.#overlay.setLabels(
        [...this.#layers.values()].flatMap((layer) =>
          layer.labels
            .flatMap((part) => part.labels)
            .filter(({ owner }) =>
              layer.isShown(owner ?? layer.content.elements.length),
            )
            .map(({ text, at, weight = 0 }) => ({
              text,
              at: add(at, layer.origin),
              weight,
            })),
        ),
      );
      const { pinOpen, pinResolved } = this.#words;
      this.#overlay.setPins(
        this.#inputs.pins.map(({ key, anchor, label, state }) => {
          const { element, offset, point } = anchor;
          const box = element === null ? null : this.#boxOf([element]);
          const at =
            box && offset ? add(centreOf(box), vector(offset)) : vector(point);
          return { key, at, label, open: state === "Open" };
        }),
        pinOpen,
        pinResolved,
      );
    }
  }

  /** Tells where it is seen from, once a picture and once at rest. */
  #tell(): void {
    const moving = this.#moving || this.#travel !== null;
    const told = this.#told;
    const { target, turn, tilt, distance, projection, angle } = this.#camera;
    const still =
      told !== null &&
      same(told.target, target) &&
      told.turn === turn &&
      told.tilt === tilt &&
      told.distance === distance &&
      told.projection === projection &&
      told.angle === angle;
    if (still && moving === this.#toldMoving) return;
    if (!this.#shown) return;
    this.#told = this.#camera;
    this.#toldMoving = moving;
    this.#emit({ kind: "CameraMoved", viewpoint: this.viewpoint, moving });
  }
  #toldMoving = false;

  /** Sets the camera of the graphics card for the content there is. */
  #aim({ width, height }: Size): void {
    const camera = this.#camera;
    const { eye, right, up, back } = frameOf(camera);
    const flat = camera.projection === "Orthographic";
    const at = minus(eye, this.#base ?? [0, 0, 0]);
    const three = this.#camera3;
    three.matrixWorld.makeBasis(
      new Vector3(...right),
      new Vector3(...up),
      new Vector3(...back),
    );
    three.matrixWorld.setPosition(...at);
    three.matrixWorldInverse.copy(three.matrixWorld).invert();
    let [near, far] = [Infinity, -Infinity];
    for (const corner of this.#box ? cornersOf(this.#box) : [camera.target]) {
      const depth = -dot(minus(corner, eye), back);
      near = Math.min(near, depth);
      far = Math.max(far, depth);
    }
    // Room for rounding, also around a single point.
    const slack = Math.max(
      0,
      ...[...this.#layers.values()].map((l) => l.slack),
    );
    const room = slack + 1e-3 * (far - near + heightAt(camera));
    [near, far] = [near - room, far + room];
    const top = heightAt(camera) / 2;
    const side = (top * width) / height;
    const projection = three.projectionMatrix;
    if (flat) {
      const depth = far - near;
      projection.set(
        1 / side,
        0,
        0,
        0,
        0,
        1 / top,
        0,
        0,
        0,
        0,
        -2 / depth,
        -(far + near) / depth,
        0,
        0,
        0,
        1,
      );
    } else {
      // Near enough for a room inside a landscape, and not nearer: the card
      // tells depths apart by their ratio to it.
      far = Math.max(far, 1e-6 * camera.distance);
      near = Math.max(near, Math.min(1e-5 * far, 1e-2 * camera.distance));
      far = Math.max(far, near * 2);
      const half = Math.tan((camera.angle * Math.PI) / 360);
      projection.set(
        height / (width * half),
        0,
        0,
        0,
        0,
        1 / half,
        0,
        0,
        0,
        0,
        -(far + near) / (far - near),
        (-2 * far * near) / (far - near),
        0,
        0,
        -1,
        0,
      );
    }
    three.projectionMatrixInverse.copy(projection).invert();
    this.#shared.uFlat.value = flat;
  }

  #draw(size: Size, ratio: number): void {
    const renderer = this.#renderer;
    if (!renderer || this.#lost) return;
    if (renderer.getPixelRatio() !== ratio) renderer.setPixelRatio(ratio);
    const { domElement } = renderer;
    const [w, h] = [
      Math.floor(size.width * ratio),
      Math.floor(size.height * ratio),
    ];
    if (domElement.width !== w || domElement.height !== h) {
      renderer.setSize(size.width, size.height, true);
    }
    this.#shared.uPixel.value = ratio;
    this.#aim(size);
    const inverse = this.#camera3.matrixWorldInverse;
    const depths = new Map<unknown, number>();
    const depthOf = (object: unknown): number => {
      const known = depths.get(object);
      if (known !== undefined) return known;
      const { geometry, matrixWorld } = object as Mesh;
      const centre = geometry.boundingSphere!.center.clone();
      const depth = centre.applyMatrix4(
        new Matrix4().multiplyMatrices(inverse, matrixWorld),
      ).z;
      depths.set(object, depth);
      return depth;
    };
    // What is faint, from the farthest to the nearest.
    renderer.setTransparentSort(
      (a, b) => depthOf(a.object) - depthOf(b.object) || a.id - b.id,
    );
    renderer.render(this.#scene, this.#camera3);
    this.#pictures += 1;
  }

  /** A picture as it is seen now, as a `data:` address of a PNG. */
  picture(width: number, height: number): string | null {
    if (!this.#renderer || this.#lost || this.#disposed) return null;
    this.#settle();
    this.#draw({ width, height }, 1);
    // Read before anything else runs: the picture is not kept after that.
    const picture = this.#renderer.domElement.toDataURL("image/png");
    this.#draw(
      this.#size,
      Math.min(2, this.#host.ownerDocument.defaultView!.devicePixelRatio || 1),
    );
    return picture;
  }

  get statistics(): Statistics {
    const layers = [...this.#layers.values()];
    const render = this.#renderer?.info.render;
    return {
      drawCalls: render?.calls ?? 0,
      triangles: render?.triangles ?? 0,
      bytes: layers.reduce((sum, { drawing }) => sum + drawing.bytes(), 0),
      elements: layers.reduce((sum, l) => sum + l.content.elements.length, 0),
      pictures: this.#pictures,
      measured: layers.reduce((sum, l) => sum + l.measured, 0),
      boxesTried: this.#work.boxes,
      primitivesTried: this.#work.primitives,
    };
  }

  /** Gives everything back; the element is empty again. */
  dispose(): void {
    if (this.#disposed) return;
    this.#disposed = true;
    this.#life.abort();
    this.#host.ownerDocument.defaultView?.cancelAnimationFrame(this.#frame);
    for (const layer of this.#layers.values()) layer.dispose();
    this.#layers.clear();
    this.#fills.clear();
    this.#shared.uRamp.value?.dispose();
    this.#workshop.dispose();
    this.#overlay.dispose();
    if (this.#renderer) {
      this.#renderer.dispose();
      // A page has a few contexts only: this one is given back now.
      this.#renderer.forceContextLoss();
    }
  }
}
