/**
 * What is written over the picture: labels, pins, measures, and what a screen
 * reader says. Texts are set as texts, never as HTML, and styles as properties,
 * which a strict content security policy allows.
 */

import type { Inputs } from "./contract.ts";
import type { Vec3 } from "./layer.ts";

export type Placed = {
  readonly across: number;
  readonly down: number;
  readonly depth: number;
};
export type Place = (point: Vec3) => Placed | null;

export interface OverlayLabel {
  readonly text: string;
  readonly at: Vec3;
  readonly weight: number;
}

export interface OverlayPin {
  readonly key: string;
  readonly at: Vec3;
  readonly label: string;
  readonly open: boolean;
}

export interface OverlayMeasure {
  readonly from: Vec3;
  readonly to: Vec3;
  readonly text: string;
}

/** More labels than this are not read, and slow the page down. */
const MOST_LABELS = 150;
const SVG = "http://www.w3.org/2000/svg";

type Style = { readonly [property: string]: string };

export function styled<E extends HTMLElement | SVGElement>(
  element: E,
  style: Style,
): E {
  for (const [property, value] of Object.entries(style)) {
    element.style.setProperty(property, value);
  }
  return element;
}

const HIDDEN: Style = {
  position: "absolute",
  width: "1px",
  height: "1px",
  overflow: "hidden",
  "clip-path": "inset(50%)",
  "white-space": "nowrap",
};

const TAG: Style = {
  position: "absolute",
  left: "0",
  top: "0",
  padding: "1px 5px",
  "border-radius": "3px",
  background: "rgb(255 255 255 / 88%)",
  color: "#1b1f24",
  font: "12px/1.4 system-ui, sans-serif",
  "white-space": "nowrap",
};

let views = 0;

const filled = (text: string, values: { readonly [name: string]: string }) =>
  text.replace(/\{([a-z]+)\}/g, (whole, name: string) => values[name] ?? whole);

export { filled };

export class Overlay {
  readonly #root: HTMLElement;
  readonly #canvas: HTMLCanvasElement;
  readonly #drawing: SVGSVGElement;
  readonly #tags: HTMLElement;
  readonly #pins: HTMLElement;
  readonly #keys: HTMLElement;
  readonly #live: HTMLElement;
  readonly #rectangle: HTMLElement;
  readonly #cross: HTMLElement;
  readonly #choose: (key: string) => void;
  #labels: readonly OverlayLabel[] = [];
  #measures: readonly OverlayMeasure[] = [];
  #tagged: HTMLElement[] = [];
  #placedPins: { pin: OverlayPin; button: HTMLButtonElement }[] = [];

  constructor(
    host: HTMLElement,
    canvas: HTMLCanvasElement,
    choose: (key: string) => void,
  ) {
    const page = host.ownerDocument;
    const make = (style: Style): HTMLElement => {
      const made = styled(page.createElement("div"), style);
      this.#root.append(made);
      return made;
    };
    const over: Style = {
      position: "absolute",
      inset: "0",
      overflow: "hidden",
      "pointer-events": "none",
    };
    this.#canvas = canvas;
    this.#choose = choose;
    this.#root = styled(page.createElement("div"), {
      position: "relative",
      width: "100%",
      height: "100%",
    });
    this.#root.append(canvas);
    this.#drawing = styled(page.createElementNS(SVG, "svg"), {
      ...over,
      width: "100%",
      height: "100%",
    });
    this.#drawing.setAttribute("aria-hidden", "true");
    this.#root.append(this.#drawing);
    this.#tags = make(over);
    this.#tags.setAttribute("aria-hidden", "true");
    this.#pins = make(over);
    this.#rectangle = make({
      position: "absolute",
      border: "1px solid #1b1f24",
      outline: "1px solid #ffffff",
      "pointer-events": "none",
      display: "none",
    });
    this.#cross = make({
      position: "absolute",
      left: "calc(50% - 6px)",
      top: "calc(50% - 6px)",
      width: "10px",
      height: "10px",
      border: "1px solid #ffffff",
      outline: "1px solid #1b1f24",
      "border-radius": "50%",
      "pointer-events": "none",
      display: "none",
    });
    this.#keys = make(HIDDEN);
    views += 1;
    this.#keys.id = `scene-keys-${views}`;
    this.#live = make(HIDDEN);
    this.#live.setAttribute("role", "status");
    styled(canvas, {
      position: "absolute",
      inset: "0",
      display: "block",
      "touch-action": "none",
      "outline-offset": "-3px",
    });
    canvas.tabIndex = 0;
    canvas.setAttribute("role", "application");
    canvas.setAttribute("aria-describedby", this.#keys.id);
    host.append(this.#root);
  }

  describe(inputs: Inputs, words: NonNullable<Inputs["words"]>): void {
    this.#canvas.setAttribute("aria-label", inputs.description);
    this.#canvas.setAttribute("aria-roledescription", words.role);
    this.#keys.textContent = words.keys;
  }

  /** Read aloud once. */
  say(text: string): void {
    this.#live.textContent = text;
  }

  /** Instead of the picture, where there is none. */
  explain(text: string): void {
    const note = this.#root.ownerDocument.createElement("p");
    note.textContent = text;
    this.#root.append(note);
  }

  /** Shows by a frame, and a mark in the middle, that keys come here. */
  focus(shown: boolean): void {
    styled(this.#canvas, { outline: shown ? "3px solid Highlight" : "none" });
    styled(this.#cross, { display: shown ? "block" : "none" });
  }

  cursor(name: string): void {
    styled(this.#canvas, { cursor: name });
  }

  rectangle(
    corners:
      readonly [readonly [number, number], readonly [number, number]] | null,
  ): void {
    if (!corners) {
      styled(this.#rectangle, { display: "none" });
      return;
    }
    const [[a, b], [c, d]] = corners;
    styled(this.#rectangle, {
      display: "block",
      left: `${Math.min(a, c)}px`,
      top: `${Math.min(b, d)}px`,
      width: `${Math.abs(c - a)}px`,
      height: `${Math.abs(d - b)}px`,
      // Dashed, as in drawing programs, where touching is enough.
      "border-style": c < a ? "dashed" : "solid",
    });
  }

  setLabels(labels: readonly OverlayLabel[]): void {
    this.#labels = [...labels].sort((a, b) => b.weight - a.weight);
    this.#retag();
  }

  setMeasures(measures: readonly OverlayMeasure[]): void {
    this.#measures = measures;
    this.#retag();
  }

  #retag(): void {
    const page = this.#root.ownerDocument;
    const count =
      Math.min(MOST_LABELS, this.#labels.length) + this.#measures.length;
    while (this.#tagged.length < count) {
      const tag = styled(page.createElement("div"), TAG);
      this.#tagged.push(tag);
      this.#tags.append(tag);
    }
    for (const tag of this.#tagged.splice(count)) tag.remove();
    this.#drawing.replaceChildren(
      ...this.#measures.flatMap(() =>
        (["#ffffff", "#1b1f24"] as const).map((colour, i) => {
          const line = page.createElementNS(SVG, "line");
          line.setAttribute("stroke", colour);
          line.setAttribute("stroke-width", i === 0 ? "4" : "2");
          return line;
        }),
      ),
    );
  }

  setPins(pins: readonly OverlayPin[], open: string, resolved: string): void {
    const page = this.#root.ownerDocument;
    const known = new Map(this.#placedPins.map((p) => [p.pin.key, p.button]));
    this.#placedPins = pins.map((pin) => {
      let button = known.get(pin.key);
      known.delete(pin.key);
      if (!button) {
        button = styled(page.createElement("button"), {
          position: "absolute",
          left: "0",
          top: "0",
          width: "26px",
          height: "26px",
          padding: "0",
          border: "2px solid #ffffff",
          color: "#ffffff",
          font: "bold 14px/1 system-ui, sans-serif",
          "pointer-events": "auto",
          cursor: "pointer",
        });
        button.type = "button";
        const { key } = pin;
        button.addEventListener("click", () => {
          this.#choose(key);
        });
        this.#pins.append(button);
      }
      // Another shape and another sign, not only another colour.
      styled(button, {
        background: pin.open ? "#9c2f00" : "#2b5d34",
        "border-radius": pin.open ? "50% 50% 50% 0" : "4px",
      });
      button.textContent = pin.open ? "!" : "✓";
      const name = filled(pin.open ? open : resolved, { name: pin.label });
      button.setAttribute("aria-label", name);
      button.title = name;
      return { pin, button };
    });
    for (const button of known.values()) button.remove();
  }

  /** Puts everything where it is seen now. */
  place(place: Place, width: number, height: number): void {
    const inside = (p: Placed | null): p is Placed =>
      p !== null &&
      p.across >= 0 &&
      p.across <= width &&
      p.down >= 0 &&
      p.down <= height;
    const put = (
      element: HTMLElement,
      p: Placed | null,
      shift: string,
    ): void => {
      const shown = inside(p);
      styled(element, {
        display: shown ? "block" : "none",
        ...(shown && {
          transform: `translate(${p.across.toFixed(1)}px, ${p.down.toFixed(1)}px) ${shift}`,
        }),
      });
    };
    let next = 0;
    // The weightier first; one that would cover another is left out.
    const taken: (readonly [number, number, number])[] = [];
    const most = Math.min(MOST_LABELS, this.#labels.length);
    for (const { text, at } of this.#labels) {
      if (next === most) break;
      const p = place(at);
      if (!inside(p)) continue;
      const half = 4 * text.length + 6;
      const covers = taken.some(
        ([x, y, w]) =>
          Math.abs(x - p.across) < w + half && Math.abs(y - p.down) < 20,
      );
      if (covers) continue;
      taken.push([p.across, p.down, half]);
      const tag = this.#tagged[next]!;
      next += 1;
      if (tag.textContent !== text) tag.textContent = text;
      put(tag, p, "translate(-50%, -50%)");
    }
    for (const tag of this.#tagged.slice(next, most)) put(tag, null, "");
    for (const [i, { from, to, text }] of this.#measures.entries()) {
      const [a, b] = [place(from), place(to)];
      const tag = this.#tagged[most + i]!;
      if (tag.textContent !== text) tag.textContent = text;
      const middle = a &&
        b && {
          across: (a.across + b.across) / 2,
          down: (a.down + b.down) / 2,
          depth: 1,
        };
      put(tag, middle, "translate(-50%, -150%)");
      for (const line of [2 * i, 2 * i + 1]) {
        const drawn = this.#drawing.children[line] as SVGLineElement;
        styled(drawn, { display: a && b ? "inline" : "none" });
        if (!a || !b) continue;
        drawn.setAttribute("x1", a.across.toFixed(1));
        drawn.setAttribute("y1", a.down.toFixed(1));
        drawn.setAttribute("x2", b.across.toFixed(1));
        drawn.setAttribute("y2", b.down.toFixed(1));
      }
    }
    for (const { pin, button } of this.#placedPins) {
      put(button, place(pin.at), "translate(0, -100%)");
    }
  }

  dispose(): void {
    this.#root.remove();
  }
}
