/** How each element of a layer looks, from what the application says. */

import type { Inputs } from "./contract.ts";
import type { LayerContent } from "./layer.ts";
import { FLAG } from "./shaders.ts";

/** How faint what is not among the isolated elements is. */
const GHOST = 0.12;

/** The inputs that say how elements look, ready to be asked. */
export interface Looks {
  readonly selected: ReadonlySet<string>;
  readonly hidden: ReadonlySet<string>;
  readonly isolated: ReadonlySet<string> | null;
  readonly groups: ReadonlyMap<string, number>;
}

export const looksOf = (inputs: Inputs): Looks => {
  const groups = new Map<string, number>();
  for (const { group, shown, opacity } of inputs.groups) {
    const faint = groups.get(group) ?? 1;
    groups.set(group, Math.min(faint, shown ? opacity : 0));
  }
  return {
    selected: new Set(inputs.selected),
    hidden: new Set(inputs.hidden),
    isolated: inputs.isolated && new Set(inputs.isolated.elements),
    groups,
  };
};

/** The groups of elements that several layers name. */
export function commonGroups(
  layers: Iterable<LayerContent>,
): ReadonlyMap<string, readonly string[]> {
  const first = new Map<string, readonly string[]>();
  const common = new Map<string, readonly string[]>();
  for (const { elements } of layers) {
    for (const { id, groups = [] } of elements) {
      const known = common.get(id) ?? first.get(id);
      if (known) common.set(id, [...new Set([...known, ...groups])]);
      else first.set(id, groups);
    }
  }
  return common;
}

/**
 * Four bytes for each element and for nobody after them: opacity from 0 to
 * 255, and flags.
 */
export function statesOf(
  layer: { readonly name: string; readonly content: LayerContent },
  looks: Looks,
  common: ReadonlyMap<string, readonly string[]>,
  hovered: string | null,
  closed: Uint8Array | null,
): Uint8Array {
  const { elements } = layer.content;
  const states = new Uint8Array(4 * (elements.length + 1));
  const whole = looks.groups.get(layer.name) ?? 1;
  const put = (i: number, opacity: number, flags: number): void => {
    // Something faint is never quite nothing, nor quite whole.
    const byte = opacity >= 1 ? 255 : Math.min(254, Math.ceil(opacity * 255));
    states[4 * i] = byte;
    states[4 * i + 1] = flags | (closed?.[i] === 1 ? 0 : FLAG.open);
  };
  for (const [i, { id, groups }] of elements.entries()) {
    let opacity = looks.hidden.has(id) ? 0 : whole;
    if (looks.groups.size > 0) {
      for (const group of common.get(id) ?? groups ?? []) {
        opacity = Math.min(opacity, looks.groups.get(group) ?? 1);
      }
    }
    if (looks.isolated && !looks.isolated.has(id)) {
      opacity = Math.min(opacity, GHOST);
    }
    const selected = looks.selected.has(id) ? FLAG.selected : 0;
    put(i, opacity, selected | (id === hovered ? FLAG.hovered : 0));
  }
  put(elements.length, looks.isolated ? Math.min(whole, GHOST) : whole, 0);
  return states;
}

const byte = (part: number): number =>
  Math.round(Math.max(0, Math.min(1, part)) * 255);

/** The colour of what has none. */
const PLAIN = [0.72, 0.74, 0.76] as const;

/** Four bytes for each element and for nobody: a colour, and 255 if painted. */
export function coloursOfElements(
  content: LayerContent,
  painted: ReadonlyMap<string, readonly [number, number, number]>,
): Uint8Array {
  const colours = new Uint8Array(4 * (content.elements.length + 1));
  const put = (i: number, colour: readonly number[], over: number): void => {
    colours.set(
      [byte(colour[0]!), byte(colour[1]!), byte(colour[2]!), over],
      4 * i,
    );
  };
  for (const [i, { id, colour }] of content.elements.entries()) {
    const paint = painted.get(id);
    put(i, paint ?? colour ?? PLAIN, paint ? 255 : 0);
  }
  put(content.elements.length, PLAIN, 0);
  return colours;
}
