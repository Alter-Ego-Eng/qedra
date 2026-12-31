/**
 * The house in three dimensions, behind the same contract as the drawing: the
 * view of `components/scene`, given a layer with a box for each room. The
 * application knows rooms, the view elements; this file is what is between.
 */

import {
  type Layer,
  type Shape,
  batched,
  edgesOf,
  sceneComponent,
} from "../../../../components/scene/dist/index.js";
import workerAt from "../../../../components/scene/dist/tree-worker.js?worker&url";
import {
  type PlanViewCommand,
  type PlanViewEvent,
  type PlanViewInputs,
  type Room,
  RoomsPicked,
} from "../../../../generated/web/house_planner/web-app/src/kit.ts";

import { fromData } from "../../../../generated/web/house_planner/web-app/src/model/codec.ts";

/** Centimetres from floor to floor, and from floor to ceiling. */
const STOREY = 300;
const HIGH = 270;
const FLOORS = { Ground: 0, First: 1 } as const;

const COLOURS = {
  Living: [0.93, 0.78, 0.55],
  Kitchen: [0.86, 0.6, 0.5],
  Bedroom: [0.62, 0.72, 0.86],
  Bath: [0.56, 0.8, 0.79],
  Hall: [0.82, 0.82, 0.78],
  Court: [0.68, 0.8, 0.56],
} as const;

/** The corners of a box as twelve triangles, counterclockwise from outside. */
const FACES = [
  [0, 2, 1, 1, 2, 3],
  [4, 5, 6, 5, 7, 6],
  [0, 1, 4, 1, 5, 4],
  [2, 6, 3, 3, 6, 7],
  [0, 4, 2, 2, 4, 6],
  [1, 3, 5, 3, 7, 5],
].flat();

function box(room: Room, owner: number): Shape {
  const floor = FLOORS[room.floor] * STOREY;
  const [west, east] = [room.left, room.left + room.width];
  // North is up on a plan, and `top` counts down from it.
  const [north, south] = [0 - room.top, 0 - room.top - room.depth];
  const corners = [floor, floor + HIGH].flatMap((z) =>
    [south, north].flatMap((y) => [west, east].map((x) => [x, y, z])),
  );
  return {
    owner,
    positions: new Float32Array(corners.flat()),
    indices: new Uint32Array(FACES),
  };
}

function houseOf(rooms: readonly Room[]): Layer {
  const walls = batched("rooms", rooms.map(box), { solid: true });
  return {
    name: "house",
    elements: rooms.map((room) => ({
      id: room.id,
      name: room.name,
      colour: COLOURS[room.use],
    })),
    parts: [
      ...walls,
      ...walls.map((part) => ({
        kind: "lines" as const,
        key: `edges of ${part.key}`,
        ...edgesOf(part),
        colour: [0.2, 0.2, 0.22] as const,
        pickable: false,
      })),
    ],
  };
}

export const houseView = sceneComponent<
  PlanViewInputs,
  PlanViewEvent,
  PlanViewCommand
>({
  workerAt,
  inputs: ({ selected, hidden }) => ({
    description: "The rooms of the house, floor above floor",
    unit: "cm",
    selected,
    hidden,
  }),
  event: ({ kind, ["selected"]: rooms }) =>
    kind === "SelectionChanged"
      ? fromData(RoomsPicked, { kind: "RoomsPicked", rooms })
      : null,
  // Its one command: ShowEverything.
  command: () => ({ kind: "ShowAll" }),
  layers: (view, host, inputs) => {
    let { rooms, painted } = inputs;
    const channel = (colour: string, at: number): number =>
      parseInt(colour.slice(at, at + 2), 16) / 255;
    // While they are coloured by a value, a room without one is grey.
    const paint = (): void => {
      const by = new Map(
        painted.map((one) => [String(one.element), one.colour]),
      );
      layer.paint(
        new Map(
          rooms.map(({ id }) => {
            const colour = by.get(id);
            if (painted.length === 0) return [id, null];
            return [
              id,
              colour === undefined
                ? ([0.8, 0.8, 0.8] as const)
                : ([
                    channel(colour, 1),
                    channel(colour, 3),
                    channel(colour, 5),
                  ] as const),
            ];
          }),
        ),
      );
    };
    const layer = view.add(houseOf(rooms));
    if (painted.length > 0) paint();
    host?.busy?.(true);
    void layer.ready.then(() => host?.busy?.(false));
    return {
      update: (next) => {
        if (next.rooms !== rooms) {
          rooms = next.rooms;
          layer.replace(houseOf(rooms));
        } else if (next.painted === painted) return;
        painted = next.painted;
        paint();
      },
      dispose: () => {
        layer.dispose();
      },
    };
  },
});
