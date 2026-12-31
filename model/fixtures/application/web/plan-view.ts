/**
 * A view component of our own, behind the boundary of a web application: the
 * plan of a house in SVG, a drawing for each floor. It shows how little a
 * component needs, and has no dependency. Everything it does is done without
 * it in the outline and the table, so it is one picture to who cannot see it.
 */

import type { OutsideComponent } from "../../../../generated/web/house_planner/web-app/src/runtime/component.ts";
import {
  type PlanViewCommand,
  type PlanViewEvent,
  type PlanViewInputs,
  type Room,
  type RoomId,
  RoomPointed,
  RoomsPicked,
} from "../../../../generated/web/house_planner/web-app/src/kit.ts";

const SVG = "http://www.w3.org/2000/svg";
const GAP = 100;

function svg(
  name: string,
  attributes: { readonly [name: string]: string | number },
): SVGElement {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) {
    element.setAttribute(key, String(value));
  }
  return element;
}

/** Whether white is read on a colour, `#rrggbb`, rather than black. */
const isDark = (colour: string): boolean => {
  const [red = 0, green = 0, blue = 0] = [1, 3, 5].map((at) =>
    parseInt(colour.slice(at, at + 2), 16),
  );
  return 0.3 * red + 0.6 * green + 0.1 * blue < 128;
};

const right = (room: Room): number => room.left + room.width;
const bottom = (room: Room): number => room.top + room.depth;

export const planView: OutsideComponent<
  PlanViewInputs,
  PlanViewEvent,
  PlanViewCommand
> = (element, first, onEvent, host) => {
  const picture = svg("svg", {
    role: "img",
    width: "100%",
    height: "100%",
    preserveAspectRatio: "xMidYMid meet",
  });
  element.append(picture);
  let inputs = first;
  let zoom = 1;
  let whole = { width: 1, height: 1 };

  const frame = (): void => {
    const [width, height] = [whole.width / zoom, whole.height / zoom];
    const [x, y] = [(whole.width - width) / 2, (whole.height - height) / 2];
    picture.setAttribute("viewBox", `${x} ${y} ${width} ${height}`);
  };

  const draw = (): void => {
    const shown = inputs.rooms.filter((one) => !inputs.hidden.includes(one.id));
    const selected = new Set<RoomId>(inputs.selected);
    const floors = [...new Set(shown.map((one) => one.floor))];
    const content: SVGElement[] = [];
    let from = GAP;
    let deepest = 1;
    for (const floor of floors) {
      const rooms = shown.filter((one) => one.floor === floor);
      const group = svg("g", { transform: `translate(${from} ${GAP})` });
      for (const room of rooms) {
        const chosen = selected.has(room.id);
        const colour = inputs.painted.find(
          (one) => String(one.element) === room.id,
        )?.colour;
        const box = svg("rect", {
          x: room.left,
          y: room.top,
          width: room.width,
          height: room.depth,
          fill: chosen
            ? "var(--color-accent)"
            : (colour ?? "var(--color-paper)"),
          stroke: "var(--color-ink)",
          "stroke-width": chosen ? 12 : 6,
          "data-room": room.id,
          cursor: "pointer",
        });
        const name = svg("text", {
          x: room.left + room.width / 2,
          y: room.top + room.depth / 2,
          "text-anchor": "middle",
          "dominant-baseline": "middle",
          "font-size": 36,
          "pointer-events": "none",
          fill: chosen
            ? "var(--color-on-accent)"
            : colour === undefined
              ? "var(--color-ink)"
              : isDark(colour)
                ? "#ffffff"
                : "#000000",
        });
        // A name comes from somebody's file: text, never markup.
        name.textContent = room.name;
        group.append(box, name);
      }
      content.push(group);
      from += Math.max(...rooms.map(right)) + GAP;
      deepest = Math.max(deepest, ...rooms.map(bottom));
    }
    whole = { width: from, height: deepest + 2 * GAP };
    picture.setAttribute(
      "aria-label",
      `Plan: ${shown.map((one) => one.name).join(", ")}`,
    );
    picture.replaceChildren(...content);
    frame();
  };

  const roomAt = (event: Event): RoomId | null => {
    const at = (event.target as Element).getAttribute("data-room");
    return inputs.rooms.find((one) => one.id === at)?.id ?? null;
  };
  const { signal } = host;
  picture.addEventListener(
    "click",
    (event) => {
      const room = roomAt(event);
      const adds = event instanceof MouseEvent && event.shiftKey;
      if (room === null) {
        onEvent(RoomsPicked({ rooms: [] }));
      } else if (!adds) {
        onEvent(RoomsPicked({ rooms: [room] }));
      } else {
        const others = inputs.selected.filter((one) => one !== room);
        const had = others.length < inputs.selected.length;
        onEvent(RoomsPicked({ rooms: had ? others : [...others, room] }));
      }
    },
    { signal },
  );
  picture.addEventListener(
    "pointerover",
    (event) => {
      onEvent(RoomPointed({ room: roomAt(event) }));
    },
    { signal },
  );
  picture.addEventListener(
    "wheel",
    (event) => {
      if (!(event instanceof WheelEvent) || !event.ctrlKey) return;
      event.preventDefault();
      zoom = Math.min(
        8,
        Math.max(1, zoom * (event.deltaY < 0 ? 1.2 : 1 / 1.2)),
      );
      frame();
    },
    { signal, passive: false },
  );

  draw();
  return {
    update: (next) => {
      inputs = next;
      draw();
    },
    // Its one command: ShowEverything.
    command: () => {
      zoom = 1;
      frame();
    },
    dispose: () => {
      picture.remove();
    },
  };
};
