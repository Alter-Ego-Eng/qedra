/**
 * The service of the example, in memory: it does what the contract of
 * `house-plans.tuml` says, reading and writing with the types generated from
 * it, and keeps the session as the guide tells a service to. For tests only.
 */

import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import {
  type IncomingMessage,
  type Server,
  type ServerResponse,
  createServer,
} from "node:http";
import { extname, join, normalize } from "node:path";
import {
  AddLayerRequest,
  AddressRequest,
  Assumptions,
  AssumptionsRequest,
  AssumptionsSaved,
  type Change,
  ChangeRequest,
  KeptAssumptions,
  LatestVersion,
  Material,
  MaterialRequest,
  MoveLayerRequest,
  OpenRequest,
  PlanEntry,
  PlanFigures,
  PlanHistory,
  PlanList,
  PlanSaved,
  PlanVersion,
  Refusal,
  RemoveLayerRequest,
  Room,
  Session,
  SheetAnswer,
  SetLayerRequest,
  SheetRequest,
  UndoRequest,
  VersionEntry,
  WallLayer,
  WordsAnswer,
  WordsRequest,
} from "./app/src/model/model.ts";
import { decode, encode, fromData, toData } from "./app/src/model/codec.ts";
import { Decimal, Moment, type Schema } from "./app/src/model/values.ts";

interface Saved {
  readonly rooms: readonly Room[];
  readonly touched: readonly Room["id"][];
  readonly by: string;
  readonly what: string;
  readonly reason: string;
}

interface Plan {
  readonly name: string;
  readonly team: string;
  readonly versions: Saved[];
}

/** What each person may do in each team. */
const TEAMS: {
  readonly [person: string]: readonly {
    readonly team: string;
    readonly may: readonly string[];
  }[];
} = {
  ada: [{ team: "Lake", may: ["read", "change"] }],
  // Of two teams, and not the same in both.
  vera: [
    { team: "Lake", may: ["read"] },
    { team: "Hill", may: ["read", "change"] },
  ],
};

const room = (data: object): Room =>
  fromData(Room, {
    floor: "Ground",
    left: 0,
    top: 0,
    width: 300,
    depth: 300,
    ...data,
  });

/** Markup in a name is a name. */
export const HOSTILE = '<img src=x onerror="alert(1)">';

const STARTS = "2026-01-05T09:30:00Z";

/** What somebody asks that cannot be done, and the value at fault. */
class Refused extends Error {
  readonly field: string | null;
  constructor(reason: string, field: string | null = null) {
    super(reason);
    this.field = field;
  }
}

class Outdated extends Error {}

export class House {
  readonly plans = new Map<string, Plan>([
    [
      "p1",
      {
        name: "House by the lake",
        team: "Lake",
        versions: [
          {
            rooms: [
              room({ id: "r1", name: "Kitchen", use: "Kitchen", width: 400 }),
              room({
                id: "r2",
                name: "Living room",
                use: "Living",
                left: 400,
                width: 500,
                depth: 500,
              }),
              room({
                id: "r3",
                name: "Bedroom",
                use: "Bedroom",
                floor: "First",
              }),
              room({
                id: "r4",
                name: HOSTILE,
                use: "Bath",
                floor: "First",
                left: 300,
              }),
            ],
            touched: [],
            by: "Ada",
            what: "Drew the plan",
            reason: "The first sketch",
          },
        ],
      },
    ],
    [
      // An identifier is any text, in an address too.
      "p/2 ?&#",
      {
        name: "Cabin",
        team: "Hill",
        versions: [
          {
            rooms: [
              room({ id: "r1", name: "Hut", use: "Living" }),
              // One name for several, as in many a file.
              ...[200, 200, 260].map((width, n) =>
                room({
                  id: `b${n}`,
                  name: "Bunk",
                  use: "Bedroom",
                  left: 300 + 300 * n,
                  width,
                }),
              ),
            ],
            touched: [],
            by: "Vera",
            what: "Drew the plan",
            reason: "For the summer",
          },
        ],
      },
    ],
  ]);
  /** A plan of so many rooms that its view prepares itself in a worker. */
  tower(): void {
    const rooms = Array.from({ length: 600 }, (_, n) =>
      room({
        id: `t${n}`,
        name: `Room ${n}`,
        use: "Living",
        width: 100,
        depth: 100,
        left: 110 * (n % 25),
        top: 110 * Math.floor(n / 25),
      }),
    );
    const [first] = this.plan("p1").versions;
    this.plans.set("tower", {
      name: "Tower",
      team: "Lake",
      versions: [{ ...first!, rooms }],
    });
  }
  /** How far the picture of a version is. */
  stage = "Drawn";
  /** Why nobody can change a plan. */
  locked: string | null = null;
  /** The links sent, by address. */
  readonly links = new Map<string, string>();
  /** The next answers instead of the right ones, by path. */
  readonly instead = new Map<string, { status: number; body: string }>();
  /** Every request, for what a test looks for in it. */
  readonly asked: {
    method: string;
    path: string;
    url: string;
    body: string;
  }[] = [];
  readonly sessions = new Map<string, { person: string; token: string }>();

  plan(id: string): Plan {
    const plan = this.plans.get(id);
    if (!plan) throw new Refused("There is no such plan.");
    return plan;
  }

  save(
    id: string,
    base: number,
    by: string,
    reason: string,
    change: Change,
  ): void {
    const plan = this.plan(id);
    if (base !== plan.versions.length) throw new Outdated();
    const { rooms } = plan.versions[base - 1]!;
    const find = (wanted: string): Room => {
      const found = rooms.find((one) => one.id === wanted);
      if (!found) throw new Refused("There is no such room.", "room");
      return found;
    };
    const put = (next: Room): readonly Room[] =>
      rooms.map((one) => (one.id === next.id ? next : one));
    switch (change.kind) {
      case "RenameRoom": {
        const one = find(change.room);
        if (
          rooms.some((other) => other !== one && other.name === change.name)
        ) {
          throw new Refused(`Another room is called ${change.name}.`, "name");
        }
        plan.versions.push({
          rooms: put(Room({ ...one, name: change.name })),
          touched: [one.id],
          by,
          reason,
          what: `Renamed ${one.name} to ${change.name}`,
        });
        break;
      }
      case "WidenRoom": {
        const one = find(change.room);
        const width = one.width + change.by;
        const limit = one.left + width;
        const neighbour = rooms.find(
          (o) =>
            o !== one &&
            o.floor === one.floor &&
            o.left >= one.left + one.width &&
            o.left < limit &&
            o.top < one.top + one.depth &&
            one.top < o.top + o.depth,
        );
        if (neighbour) {
          throw new Refused(`${neighbour.name} is in the way.`, "by");
        }
        plan.versions.push({
          rooms: put(
            fromData(Room, { ...(toData(Room, one) as object), width }),
          ),
          touched: [one.id],
          by,
          reason,
          what: `Widened ${one.name} by ${change.by} cm`,
        });
        break;
      }
      case "UseRooms": {
        const all = change.rooms.map(find);
        plan.versions.push({
          rooms: rooms.map((one) =>
            all.includes(one) ? Room({ ...one, use: change.use }) : one,
          ),
          touched: all.map((one) => one.id),
          by,
          reason,
          what: `${all.length} rooms are for ${change.use}`,
        });
      }
    }
  }

  undo(id: string, base: number, by: string, reason: string): void {
    const plan = this.plan(id);
    if (base !== plan.versions.length) throw new Outdated();
    if (base === 1) throw new Refused("There is nothing to undo.");
    plan.versions.push({
      ...plan.versions[base - 2]!,
      touched: plan.versions[base - 1]!.touched,
      by,
      reason,
      what: `Undid version ${base}`,
    });
  }

  version(id: string): string {
    const plan = this.plan(id);
    const last = plan.versions.at(-1)!;
    return encode(
      PlanVersion,
      fromData(PlanVersion, {
        plan: id,
        name: plan.name,
        team: plan.team,
        locked: this.locked,
        stage: this.stage,
        version: plan.versions.length,
        floors: [
          { id: "Ground", name: "Ground floor", shown: true },
          { id: "First", name: "First floor", shown: true },
        ],
        left_out: [{ what: "Trees", count: 3 }],
        terms: "A sketch: measure before you build.",
        rooms: last.rooms.map((one) => toData(Room, one)),
        touched: last.touched,
      }),
    );
  }

  saved(id: string): string {
    const { versions } = this.plan(id);
    const last = versions.at(-1)!;
    return encode(
      PlanSaved,
      PlanSaved({
        version: versions.length,
        done: last.what,
        touched: last.touched,
      }),
    );
  }

  /** Where the file of a version is said to be; none: where it is. */
  elsewhere: string | null = null;

  /** A version drawn as a file; one that was changed needs its paper. */
  sheet(id: string, query: URLSearchParams): string {
    const { version, paper } = fromData(SheetRequest, {
      plan: id,
      version: Number(query.get("version")),
      paper: query.get("paper"),
    });
    if (this.plan(id).versions.length > 1 && paper === null) {
      throw new Refused("Choose the paper: the plan has grown.", "paper");
    }
    const address = `/api/plans/${encodeURIComponent(id)}/file?version=${version}`;
    return encode(
      SheetAnswer,
      fromData(SheetAnswer, {
        version,
        remarks:
          paper === "Small"
            ? [{ what: "Kitchen", why: "Its name does not fit." }]
            : [],
        address: this.elsewhere ?? address,
      }),
    );
  }

  /** How far the figures are; a bathroom is not heated. */
  /** Whether any room is. */
  heated = true;
  /** A room that is not kept warm: its heating is zero. */
  cold: string | null = null;
  /** Whether the version before is still being reckoned. */
  comparing = false;
  reckoning: "Reckoned" | "Reckoning" | "NotReckoned" = "Reckoned";

  /** What the heating is reckoned with, and how often it was changed. */
  assumed: { readonly [name: string]: unknown } = {
    inside: "20",
    remarks: ["As measured."],
  };
  settled = 0;
  /** The materials whose numbers the figures need. */
  needed: readonly string[] = [];

  /** One layer of the walls of a kind, added, set, removed or moved. */
  layered(plan: string, what: string, text: string): string {
    const given = { plan, ...(JSON.parse(text) as object) };
    const walls = fromData(Assumptions, this.assumed).walls;
    const layersOf = (base: string, wall: string) => {
      if (base !== `s${this.settled}`) throw new Outdated();
      return [...(walls.find((one) => one.wall === wall)?.layers ?? [])];
    };
    const settle = (
      wall: string,
      layers: readonly object[],
      done: string,
    ): string => {
      this.assumed = {
        ...this.assumed,
        walls: [
          ...walls.filter((one) => one.wall !== wall),
          ...(layers.length === 0 ? [] : [{ wall, layers }]),
        ].map((one) => JSON.parse(JSON.stringify(one)) as object),
      };
      this.settled += 1;
      return encode(AssumptionsSaved, AssumptionsSaved({ done }));
    };
    switch (what) {
      case "add": {
        const { base, wall, place, name, thickness, conductivity } = fromData(
          AddLayerRequest,
          given,
        );
        const layers = layersOf(base, wall);
        const at = place ?? layers.length + 1;
        const layer = WallLayer({ name, thickness, conductivity });
        layers.splice(at - 1, 0, layer);
        return settle(wall, layers, `${name}: layer ${at} added.`);
      }
      case "set": {
        const { base, wall, place, name, thickness, conductivity } = fromData(
          SetLayerRequest,
          given,
        );
        const layers = layersOf(base, wall);
        if (thickness === 13) {
          throw new Refused("No layer is as thick.", "thickness");
        }
        layers[place - 1] = WallLayer({ name, thickness, conductivity });
        return settle(wall, layers, `${name}: layer ${place} changed.`);
      }
      case "remove": {
        const { base, wall, place } = fromData(RemoveLayerRequest, given);
        const layers = layersOf(base, wall);
        layers.splice(place - 1, 1);
        return settle(wall, layers, `Layer ${place} removed.`);
      }
      default: {
        const { base, wall, place, target } = fromData(MoveLayerRequest, given);
        const layers = layersOf(base, wall);
        layers.splice(target - 1, 0, ...layers.splice(place - 1, 1));
        return settle(wall, layers, `Layer ${place} moved to ${target}.`);
      }
    }
  }

  /** All the numbers of one material; with none, it is taken back. */
  made(plan: string, text: string): string {
    const { base, material, conductivity, density } = fromData(
      MaterialRequest,
      { plan, ...(JSON.parse(text) as object) },
    );
    if (base !== `s${this.settled}`) throw new Outdated();
    if (density === 13) throw new Refused("Nothing weighs that.", "density");
    const others = fromData(Assumptions, this.assumed).materials.filter(
      (one) => one.name !== material,
    );
    const back = conductivity === null && density === null;
    const now = Material({ name: material, conductivity, density });
    this.assumed = {
      ...this.assumed,
      materials: [...others, ...(back ? [] : [now])].map((one) =>
        toData(Material, one),
      ),
    };
    this.settled += 1;
    const done = `${material}: ${back ? "taken back" : "kept"}.`;
    return encode(AssumptionsSaved, AssumptionsSaved({ done }));
  }

  assumptions(): string {
    return encode(
      KeptAssumptions,
      fromData(KeptAssumptions, {
        state: `s${this.settled}`,
        assumptions: this.assumed,
      }),
    );
  }

  /** Only what the JSON has changes; the types say what a value may be. */
  assume(plan: string, text: string): string {
    const given = JSON.parse(text) as { assumptions: object };
    const { base } = fromData(AssumptionsRequest, { plan, ...given });
    if (base !== `s${this.settled}`) throw new Outdated();
    const next: { [name: string]: unknown } = {
      ...this.assumed,
      ...given.assumptions,
    };
    // A list that is taken back has nothing in it.
    next["warm_rooms"] ??= [];
    if (fromData(Assumptions, next).weather === "Atlantis") {
      throw new Refused("No weather is known there.", "weather");
    }
    this.assumed = next;
    this.settled += 1;
    const what = Object.keys(given.assumptions).join(", ");
    return encode(
      AssumptionsSaved,
      AssumptionsSaved({ done: `Kept: ${what}.` }),
    );
  }

  /** Heating by room, and what the last change did to it. */
  figures(id: string, version: number): string {
    const { versions } = this.plan(id);
    const heating = (room: Room): number | null =>
      room.use === "Bath" || !this.heated
        ? null
        : (room.width * room.depth) / 1000;
    const now = versions[version - 1]?.rooms ?? [];
    const old = versions[version - 2]?.rooms;
    const done = this.reckoning === "Reckoned";
    return encode(
      PlanFigures,
      fromData(PlanFigures, {
        version,
        state: this.reckoning,
        why: this.reckoning === "NotReckoned" ? "No weather is known." : null,
        assumptions: done ? ["The walls are of brick."] : [],
        questions: this.needed
          .filter(
            (name) =>
              !fromData(Assumptions, this.assumed).materials.some(
                (one) => one.name === name,
              ),
          )
          .map((name) => ({
            about: `materials.${name}`,
            ask: `What are the numbers of ${name}?`,
          })),
        comparing: this.comparing,
        whole: done
          ? {
              heating: now.reduce((sum, one) => sum + (heating(one) ?? 0), 0),
              method: "By the floor area",
            }
          : null,
        rooms: done
          ? now.map((one) => ({
              id: one.id,
              name: one.name,
              remark: null,
              warmth:
                heating(one) === null
                  ? null
                  : {
                      kept: one.id !== this.cold,
                      heating: one.id === this.cold ? 0 : heating(one),
                      area: (one.width * one.depth) / 100,
                    },
            }))
          : [],
        change:
          done && old && !this.comparing
            ? {
                rooms: now.flatMap((one) => {
                  const was = old.find((other) => other.id === one.id);
                  const [before, after] = [
                    was ? heating(was) : null,
                    heating(one),
                  ];
                  return before === after || before === null || after === null
                    ? []
                    : [
                        {
                          id: one.id,
                          name: one.name,
                          kept: one.id === this.cold ? false : null,
                          heating: {
                            earlier: before,
                            later: after,
                            // Every digit that was computed.
                            difference: new Decimal(
                              `${after - before}.0400001`,
                            ),
                          },
                        },
                      ];
                }),
              }
            : null,
      }),
    );
  }

  /** `path` with the plan it names taken out: `/plans/{plan}/changes`. */
  answer(
    path: string,
    plan: string,
    text: string,
    query: URLSearchParams,
    person: string,
  ): string {
    const taken = <T>(type: Schema<T>): T => decode(type, text);
    const placed = <T>(type: Schema<T>): T =>
      fromData(type, { plan, ...(JSON.parse(text) as object) });
    switch (path) {
      case "/plans":
        return encode(
          PlanList,
          PlanList({
            plans: [...this.plans].map(([id, plan]) =>
              fromData(PlanEntry, {
                id,
                name: plan.name,
                team: plan.team,
                version: plan.versions.length,
                changed: STARTS,
                by: plan.versions.at(-1)!.by,
              }),
            ),
          }),
        );
      case "/plans/{plan}": {
        const version = query.get("version");
        const { plan: id } = fromData(OpenRequest, {
          plan,
          version: version === null ? null : Number(version),
        });
        return this.version(id);
      }
      case "/plans/{plan}/sheet":
        return this.sheet(plan, query);
      case "/plans/{plan}/figures":
        return this.figures(plan, Number(query.get("version")));
      case "/plans/{plan}/version": {
        const { versions } = this.plan(plan);
        return encode(
          LatestVersion,
          LatestVersion({ version: versions.length }),
        );
      }
      case "/plans/{plan}/history":
        return encode(
          PlanHistory,
          PlanHistory({
            more: false,
            versions: this.plan(plan)
              .versions.map((one, at) =>
                VersionEntry({
                  version: at + 1,
                  at: Moment(STARTS),
                  by: fromData(VersionEntry, {
                    version: 1,
                    at: STARTS,
                    by: one.by,
                    what: "",
                    reason: "",
                  }).by,
                  what: one.what,
                  reason: one.reason,
                }),
              )
              .reverse(),
          }),
        );
      case "/plans/{plan}/assumptions":
        return text === "" ? this.assumptions() : this.assume(plan, text);
      case "/plans/{plan}/layers/add":
      case "/plans/{plan}/layers/set":
      case "/plans/{plan}/layers/remove":
      case "/plans/{plan}/layers/move":
        return this.layered(plan, path.split("/").at(-1) ?? "", text);
      case "/plans/{plan}/material":
        return this.made(plan, text);
      case "/plans/{plan}/changes": {
        const request = placed(ChangeRequest);
        this.save(
          request.plan,
          request.base,
          person,
          request.reason,
          request.change,
        );
        return this.saved(request.plan);
      }
      case "/plans/undo": {
        const request = taken(UndoRequest);
        this.undo(request.plan, request.base, person, request.reason);
        return this.version(request.plan);
      }
      case "/plans/words": {
        const request = taken(WordsRequest);
        const found = /widen it by (\d+) cm/.exec(request.words);
        const [chosen] = request.rooms;
        if (!found)
          throw new Refused("I know only: widen it by … cm.", "words");
        if (chosen === undefined) throw new Refused("Select a room first.");
        return encode(
          WordsAnswer,
          fromData(WordsAnswer, {
            change: { kind: "WidenRoom", room: chosen, by: Number(found[1]) },
            meaning: `Widen the room by ${found[1]} cm`,
          }),
        );
      }
      default:
        throw new Refused("There is no such operation.");
    }
  }
}

const TYPES: { readonly [extension: string]: string } = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
};

async function bodyOf(request: IncomingMessage): Promise<string> {
  let text = "";
  for await (const chunk of request) text += String(chunk);
  return text;
}

/** Serves the files of `dist` and the operations of a house. */
export async function serve(
  house: House,
  dist: string,
  headers: { readonly [name: string]: string },
): Promise<{ readonly url: string; readonly close: () => void }> {
  const handle = async (
    request: IncomingMessage,
    response: ServerResponse,
  ): Promise<void> => {
    const send = (
      status: number,
      type: string,
      body: string | Buffer,
      more = {},
    ): void => {
      response.writeHead(status, { ...headers, "Content-Type": type, ...more });
      response.end(body);
    };
    const json = (status: number, body: string, more = {}): void => {
      send(status, "application/json", body, {
        "Cache-Control": "no-store",
        ...more,
      });
    };
    const refuse = (
      status: number,
      reason: string,
      field: string | null = null,
    ): void => {
      json(status, encode(Refusal, Refusal({ reason, field })));
    };
    const url = new URL(request.url ?? "/", "http://localhost");
    const cookie = /(?:^|; )session=([\w-]+)/.exec(
      request.headers.cookie ?? "",
    )?.[1];
    const session = house.sessions.get(cookie ?? "");

    if (request.method === "GET" && !url.pathname.startsWith("/api/")) {
      const link = /^\/sign-in\/([\w-]+)$/.exec(url.pathname)?.[1];
      if (link !== undefined) {
        const address = [...house.links].find(([, code]) => code === link)?.[0];
        if (address === undefined) {
          refuse(404, "This link is no longer good.");
          return;
        }
        house.links.delete(address);
        const id = randomUUID();
        house.sessions.set(id, {
          person: address.split("@")[0]!,
          token: randomUUID(),
        });
        response.writeHead(303, {
          ...headers,
          Location: "/",
          "Set-Cookie": `session=${id}; HttpOnly; SameSite=Lax; Path=/`,
        });
        response.end();
        return;
      }
      const name =
        url.pathname === "/" ? "index.html" : normalize(url.pathname);
      try {
        const file = await readFile(join(dist, name));
        send(200, TYPES[extname(name)] ?? "application/octet-stream", file);
      } catch {
        refuse(404, "There is no such file.");
      }
      return;
    }

    const text = await bodyOf(request);
    const path = url.pathname.replace(/^\/api/, "");
    house.asked.push({
      method: request.method ?? "",
      path,
      url: request.url ?? "",
      body: text,
    });
    const other = house.instead.get(path);
    if (other) {
      house.instead.delete(path);
      json(other.status, other.body);
      return;
    }
    try {
      if (path === "/session/link") {
        const { address } = decode(AddressRequest, text);
        house.links.set(address.reveal(), randomUUID());
        json(200, "{}");
        return;
      }
      if (!session) {
        refuse(401, "Nobody is signed in.");
        return;
      }
      if (path === "/session") {
        json(
          200,
          encode(
            Session,
            fromData(Session, {
              person: session.person,
              teams: TEAMS[session.person] ?? [],
              token: session.token,
            }),
          ),
        );
        return;
      }
      const reading = request.method === "GET";
      if (reading && request.headers["x-csrf-token"] !== undefined) {
        refuse(400, "What only reads takes no token.");
        return;
      }
      if (!reading && request.headers["x-csrf-token"] !== session.token) {
        refuse(403, "This request is not from the page.");
        return;
      }
      if (path === "/session/end") {
        house.sessions.delete(cookie ?? "");
        json(200, "{}", { "Set-Cookie": "session=; Max-Age=0; Path=/" });
        return;
      }
      const [, , named, ...rest] = path.split("/");
      const last = rest.length === 0 ? undefined : rest.join("/");
      const inside = named !== undefined && !["undo", "words"].includes(named);
      const plan = inside ? decodeURIComponent(named) : "";
      if (reading && inside && last === "file") {
        const version = url.searchParams.get("version") ?? "";
        send(200, "text/plain", `${plan} ${version}`, {
          "Content-Disposition": 'attachment; filename="plan.txt"',
        });
        return;
      }
      const operation = inside
        ? `/plans/{plan}${last === undefined ? "" : `/${last}`}`
        : path;
      // What is kept for all versions is read and changed at one address.
      const both = operation.endsWith("/assumptions");
      if (
        !both &&
        reading === /changes|undo|words|material|layers/.test(operation)
      ) {
        refuse(405, "Asked in another way than the contract says.");
        return;
      }
      if (
        /changes|undo|material|layers/.test(operation) ||
        (both && !reading)
      ) {
        const { team } = house.plan(
          plan || (JSON.parse(text) as { plan: string }).plan,
        );
        const mine = TEAMS[session.person]?.find((one) => one.team === team);
        if (!mine?.may.includes("change")) {
          refuse(403, "You may only read.");
          return;
        }
      }
      json(
        200,
        house.answer(operation, plan, text, url.searchParams, session.person),
      );
    } catch (e) {
      if (e instanceof Outdated) refuse(409, "There is a later version.");
      else if (e instanceof Refused) refuse(422, e.message, e.field);
      else refuse(400, "The request is not in the contract.");
    }
  };
  const server: Server = createServer((request, response) => {
    void handle(request, response);
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const address = server.address();
  if (address === null || typeof address === "string")
    throw new Error("no port");
  return {
    url: `http://127.0.0.1:${address.port}`,
    close: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}
