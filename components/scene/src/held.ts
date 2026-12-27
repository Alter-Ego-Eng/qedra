/** A layer that a view holds: drawn, and searched. */

import { checkContent, isDrawn } from "./content.ts";
import { LayerDrawing, type Shared } from "./drawing.ts";
import type {
  Colour,
  LabelPart,
  LayerContent,
  PartChange,
  PartField,
  Vec3,
} from "./layer.ts";
import { type Looks, coloursOfElements, statesOf } from "./looks.ts";
import type { Limits } from "./palette.ts";
import { PartSearch } from "./search.ts";
import { FLAG } from "./shaders.ts";
import { refit } from "./tree.ts";
import { type Box, add } from "./vector.ts";
import type { Workshop } from "./workshop.ts";

/**
 * What a search is for: what counts as whole, what is faint, what counts only
 * where there is nothing else, and the solids that are filled when cut.
 */
export type Which = "whole" | "faint" | "last" | "solid";

/** The searches for what somebody points at, one after the other. */
export const IN_TURN = ["whole", "faint", "last"] as const;

export class HeldLayer {
  readonly name: string;
  readonly origin: Vec3;
  readonly content: LayerContent;
  readonly drawing: LayerDrawing;
  readonly searches: ReadonlyMap<string, PartSearch>;
  readonly labels: readonly LabelPart[];
  /** By id, the index of each element. */
  readonly indices: ReadonlyMap<string, number>;
  readonly painted = new Map<string, Colour>();
  states: Uint8Array;
  factor = 0;
  /** How often it was measured. */
  measured = 0;
  /** The factor at which it was last measured. */
  #measuredAt = 0;
  /** How far the displacement moves a vertex at most, for a factor of 1. */
  #longest: number | null = null;
  ready: Promise<void> = Promise.resolve();
  #closed: Uint8Array | null = null;
  #changedFields: {
    readonly [part: string]: { readonly [f: string]: PartField };
  } = {};
  /** Six numbers for each element, and for nobody. */
  #boxes: Float32Array;
  #stale = false;
  /** Counts the moves, so that a tree that comes late is fitted again. */
  #moves = 0;
  #wanted = new Map<string, Uint8Array>();
  #hovered: number | null = null;
  #seenClosed: Uint8Array | null = null;

  constructor(
    name: string,
    origin: Vec3,
    content: LayerContent,
    shared: Shared,
  ) {
    checkContent(name, content);
    this.name = name;
    this.origin = origin;
    this.content = content;
    this.indices = new Map(content.elements.map(({ id }, i) => [id, i]));
    const parts = content.parts.filter(isDrawn);
    this.searches = new Map(
      parts.map((part) => [
        part.key,
        new PartSearch(part, content.elements.length),
      ]),
    );
    this.labels = content.parts.filter((part) => part.kind === "labels");
    this.drawing = new LayerDrawing(content, shared);
    this.drawing.setColours(coloursOfElements(content, this.painted));
    this.states = new Uint8Array(4 * (content.elements.length + 1));
    this.#boxes = new Float32Array(0);
  }

  /** Measures everything; the trees are built by the workshop. */
  prepare(workshop: Workshop, done: () => void): void {
    const moves = this.#moves;
    const late = (): void => {
      if (moves !== this.#moves) this.#stale = true;
    };
    const building: Promise<unknown>[] = [];
    const made = this.#measure();
    for (const [search, boxes, instances] of made) {
      if (search.part.pickable === false) continue;
      building.push(
        workshop.tree(boxes).then((tree) => {
          search.tree = tree;
          late();
        }),
      );
      if (!instances) continue;
      building.push(
        workshop.tree(instances).then((tree) => {
          search.instances = tree;
          late();
        }),
      );
    }
    const parts = [...this.searches.values()].map(({ part }) => part);
    if (parts.some((part) => part.kind === "mesh" && part.solid === true)) {
      building.push(
        workshop.closed(parts, this.content.elements.length).then((closed) => {
          this.#closed = closed;
        }),
      );
    }
    this.ready = Promise.all(building).then(done);
  }

  /** The boxes of all there is: by primitive and instance, and by element. */
  #measure(): readonly (readonly [
    PartSearch,
    Float32Array,
    Float32Array | null,
  ])[] {
    const count = this.content.elements.length + 1;
    const all = new Float32Array(6 * count);
    for (let i = 0; i < count; i += 1) {
      all
        .fill(Infinity, 6 * i, 6 * i + 3)
        .fill(-Infinity, 6 * i + 3, 6 * i + 6);
    }
    const reach = new Map<string, Box | null>();
    const made = [...this.searches].map(([key, search]) => {
      const boxes = search.boxes();
      const instances = search.instanceBoxes(boxes);
      search.gather(all, boxes, instances);
      reach.set(key, around(instances ?? boxes));
      return [search, boxes, instances] as const;
    });
    this.#boxes = all;
    this.#stale = false;
    this.#measuredAt = this.factor;
    this.measured += 1;
    this.drawing.bound(reach);
    return made;
  }

  /** Fits what is known of places to numbers that changed since. */
  settle(): void {
    if (!this.#stale) return;
    for (const [search, boxes, instances] of this.#measure()) {
      if (search.tree) refit(search.tree, boxes);
      if (search.instances && instances) refit(search.instances, instances);
    }
  }

  change(key: string, change: PartChange): void {
    const keys = this.drawing.sharing(key);
    for (const name of keys) {
      this.searches
        .get(name)
        ?.change(
          change.positions,
          name === key ? change.matrices : undefined,
          change.displacement,
          this.factor,
        );
    }
    const own = { ...change };
    delete (own as { matrices?: unknown }).matrices;
    delete (own as { fields?: unknown }).fields;
    this.drawing.change(keys, own);
    const { matrices, fields } = change;
    this.drawing.change(new Set([key]), {
      ...(matrices && { matrices }),
      ...(fields && { fields }),
    });
    if (fields) {
      const known = this.#changedFields[key];
      this.#changedFields = {
        ...this.#changedFields,
        [key]: { ...known, ...fields },
      };
    }
    if (change.displacement || change.matrices) this.#longest = null;
    if (change.positions || change.matrices || change.displacement) {
      this.#moved();
    }
  }

  /** How far things may have moved since they were measured. */
  get slack(): number {
    if (this.factor === this.#measuredAt) return 0;
    if (this.#longest === null) {
      let most = 0;
      for (const { part, displacement: d } of this.searches.values()) {
        if (!d) continue;
        let long = 0;
        for (let i = 0; i < d.length; i += 3) {
          long = Math.max(long, Math.hypot(d[i]!, d[i + 1]!, d[i + 2]!));
        }
        // Instances may enlarge their shape, by no more than this.
        let larger = 1;
        const m = part.instances?.matrices ?? [];
        for (let i = 0; i < m.length; i += 12) {
          const row = (k: number): readonly number[] => [
            ...m.slice(i + k, i + k + 3),
          ];
          larger = Math.max(
            larger,
            Math.hypot(...row(0), ...row(4), ...row(8)),
          );
        }
        most = Math.max(most, long * larger);
      }
      this.#longest = most;
    }
    return Math.abs(this.factor - this.#measuredAt) * this.#longest;
  }

  displace(factor: number): void {
    if (factor === this.factor) return;
    this.factor = factor;
    for (const search of this.searches.values()) {
      search.change(undefined, undefined, undefined, factor);
    }
    this.drawing.displace(factor);
    this.#moved();
  }

  #moved(): void {
    this.#moves += 1;
    this.#stale = true;
    this.drawing.unbound();
  }

  /** Whether something is shown, hidden, faint or open that was not before. */
  look(looks: Looks, common: ReadonlyMap<string, readonly string[]>): boolean {
    const before = this.states;
    this.states = statesOf(this, looks, common, this.#closed);
    if (this.#hovered !== null)
      this.states[4 * this.#hovered + 1]! |= FLAG.hovered;
    const other = ~(FLAG.selected | FLAG.hovered);
    const changed =
      this.#closed !== this.#seenClosed ||
      this.states.some((byte, i) => {
        if (i % 4 === 0) return byte !== before[i];
        return i % 4 === 1 && (byte & other) !== (before[i]! & other);
      });
    this.#seenClosed = this.#closed;
    this.drawing.setStates(this.states);
    if (changed) this.#wanted.clear();
    return changed;
  }

  /** Marks the element under the pointer, and no other. */
  hover(id: string | null): void {
    const next = id === null ? null : (this.indices.get(id) ?? null);
    for (const [element, on] of [
      [this.#hovered, false],
      [next, true],
    ] as const) {
      if (element === null) continue;
      const flags = this.states[4 * element + 1]!;
      const own = on ? flags | FLAG.hovered : flags & ~FLAG.hovered;
      this.states[4 * element + 1] = own;
      this.drawing.setFlags(element, own);
    }
    this.#hovered = next;
  }

  paint(colours: ReadonlyMap<string, Colour | null>): void {
    for (const [id, colour] of colours) {
      if (colour) this.painted.set(id, colour);
      else this.painted.delete(id);
    }
    this.drawing.setColours(coloursOfElements(this.content, this.painted));
  }

  /** 1 for the elements that a search is for; see `Which`. */
  wanted(part: PartSearch["part"], which: Which): Uint8Array {
    const { pickable = true, opacity = 1 } = part;
    const clear = opacity <= 0.998;
    const key = `${pickable} ${clear} ${which}`;
    const known = this.#wanted.get(key);
    if (known) return known;
    const count = this.states.length / 4;
    const wanted = new Uint8Array(count);
    this.#wanted.set(key, wanted);
    if (pickable === false) return wanted;
    for (let i = 0; i < count; i += 1) {
      const state = this.states[4 * i]!;
      if (state === 0) continue;
      const whole = state === 255 && (!clear || pickable === "always");
      const as = pickable === "last" ? "last" : whole ? "whole" : "faint";
      // What is seen through is not filled.
      const filled = state === 255 && !clear && this.#closed?.[i] === 1;
      wanted[i] = which === "solid" ? Number(filled) : Number(as === which);
    }
    return wanted;
  }

  isShown(owner: number): boolean {
    return this.states[4 * owner]! > 0;
  }

  /** The box of an element, by its index, in the coordinates of the view. */
  boxOf(index: number): Box | null {
    this.settle();
    const b = this.#boxes.subarray(6 * index, 6 * index + 6);
    if (!(b[0]! <= b[3]!)) return null;
    return {
      low: add([b[0]!, b[1]!, b[2]!], this.origin),
      high: add([b[3]!, b[4]!, b[5]!], this.origin),
    };
  }

  /** The boxes of what is drawn, nobody's things too. */
  *shownBoxes(but: ReadonlySet<string> = new Set()): Iterable<Box> {
    this.settle();
    if (but.has(this.name)) return;
    const { elements } = this.content;
    for (let i = 0; i <= elements.length; i += 1) {
      if (!this.isShown(i)) continue;
      if (elements[i]?.groups?.some((group) => but.has(group))) continue;
      const box = this.boxOf(i);
      if (box) yield box;
    }
  }

  /** The values of a field, wherever the layer has them. */
  *valuesOf(field: string): Iterable<Float32Array> {
    const elements = this.elementValues(field);
    if (elements) yield elements;
    for (const [key, { part }] of this.searches) {
      const own = this.#changedFields[key]?.[field] ?? part.fields?.[field];
      if (own) yield own.values;
    }
  }

  elementValues(field: string): Float32Array | undefined {
    return this.content.fields?.find(({ name }) => name === field)?.elements;
  }

  limitsOf(field: string): Limits | null {
    let [minimum, maximum] = [Infinity, -Infinity];
    for (const values of this.valuesOf(field)) {
      for (const value of values) {
        if (!Number.isFinite(value)) continue;
        if (value < minimum) minimum = value;
        if (value > maximum) maximum = value;
      }
    }
    return minimum <= maximum ? { minimum, maximum } : null;
  }

  dispose(): void {
    this.drawing.dispose();
  }
}

function around(boxes: Float32Array): Box | null {
  const low: [number, number, number] = [Infinity, Infinity, Infinity];
  const high: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < boxes.length; i += 6) {
    for (const k of [0, 1, 2] as const) {
      if (boxes[i + k]! < low[k]) low[k] = boxes[i + k]!;
      if (boxes[i + k + 3]! > high[k]) high[k] = boxes[i + k + 3]!;
    }
  }
  return low[0] <= high[0] ? { low, high } : null;
}
