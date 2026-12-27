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
  AddressRequest,
  type Change,
  ChangeRequest,
  LatestVersion,
  PlanEntry,
  PlanHistory,
  PlanList,
  PlanRequest,
  PlanVersion,
  Refusal,
  Room,
  Session,
  UndoRequest,
  VersionEntry,
  WordsAnswer,
  WordsRequest,
} from "./app/src/model/model.ts";
import { decode, encode, fromData, toData } from "./app/src/model/codec.ts";
import { Moment, type Schema } from "./app/src/model/values.ts";

interface Saved {
  readonly rooms: readonly Room[];
  readonly touched: readonly Room["id"][];
  readonly by: string;
  readonly what: string;
  readonly reason: string;
}

interface Plan {
  readonly name: string;
  readonly versions: Saved[];
}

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
  ]);
  /** The links sent, by address. */
  readonly links = new Map<string, string>();
  /** The next answers instead of the right ones, by path. */
  readonly instead = new Map<string, { status: number; body: string }>();
  /** Every request, for what a test looks for in it. */
  readonly asked: { path: string; url: string; body: string }[] = [];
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
        version: plan.versions.length,
        rooms: last.rooms.map((one) => toData(Room, one)),
        touched: last.touched,
      }),
    );
  }

  answer(path: string, text: string, person: string): string {
    const taken = <T>(type: Schema<T>): T => decode(type, text);
    switch (path) {
      case "/plans/list":
        return encode(
          PlanList,
          PlanList({
            plans: [...this.plans].map(([id, plan]) =>
              fromData(PlanEntry, {
                id,
                name: plan.name,
                version: plan.versions.length,
                changed: STARTS,
                by: plan.versions.at(-1)!.by,
              }),
            ),
          }),
        );
      case "/plans/open":
        return this.version(taken(PlanRequest).plan);
      case "/plans/latest": {
        const { versions } = this.plan(taken(PlanRequest).plan);
        return encode(
          LatestVersion,
          LatestVersion({ version: versions.length }),
        );
      }
      case "/plans/history":
        return encode(
          PlanHistory,
          PlanHistory({
            versions: this.plan(taken(PlanRequest).plan)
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
      case "/plans/change": {
        const request = taken(ChangeRequest);
        this.save(
          request.plan,
          request.base,
          person,
          request.reason,
          request.change,
        );
        return this.version(request.plan);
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

    if (request.method === "GET") {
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
    house.asked.push({ path, url: request.url ?? "", body: text });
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
        const roles = session.person === "vera" ? ["Viewer"] : ["Drafter"];
        json(
          200,
          encode(
            Session,
            fromData(Session, {
              person: session.person,
              roles,
              token: session.token,
            }),
          ),
        );
        return;
      }
      if (request.headers["x-csrf-token"] !== session.token) {
        refuse(403, "This request is not from the page.");
        return;
      }
      if (path === "/session/end") {
        house.sessions.delete(cookie ?? "");
        json(200, "{}", { "Set-Cookie": "session=; Max-Age=0; Path=/" });
        return;
      }
      if (/change|undo/.test(path) && session.person === "vera") {
        refuse(403, "You may only read.");
        return;
      }
      json(200, house.answer(path, text, session.person));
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
