/**
 * What the generated class calls: the compiled module of this platform with
 * the gate beside it, calls that a program can stop, failures as errors, and
 * results read by their types.
 */

import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

import * as errors from "./generated/errors.ts";
import * as results from "./generated/library-types/index.ts";
import type { NativeWorkspace } from "./generated/native.ts";

export { type Facts, facts } from "./facts.ts";

/** The texts of a workspace by their names: `{ "shop.tuml": "Model Shop…" }`. */
export type Texts = Readonly<Record<string, string>>;

/** How a workspace works; each has a value when it is left out. */
export type Settings = Partial<results.Settings>;

/** What any call may be given last. */
export interface Options {
  /** Stops the call, which then fails with the reason of the signal. */
  readonly signal?: AbortSignal | undefined;
}

/** What the compiled module answers. */
export interface Answer {
  readonly json?: string;
  readonly failure?: string;
  readonly message?: string;
}

/** Stops a call that runs on another thread. */
export interface Stop {
  stop(): void;
}

interface Native {
  readonly Workspace: new (
    texts: Record<string, string>,
    settings: string,
  ) => NativeWorkspace;
  readonly Stop: new () => Stop;
  readonly _panic: (stop: Stop) => Promise<Answer>;
}

const platform = `${process.platform}-${process.arch}`;
const folder = new URL(`../prebuilt/${platform}/`, import.meta.url);

/** The compiled module, loaded when it is first needed. */
function native(): Native {
  const path = fileURLToPath(new URL("qedra.node", folder));
  if (!existsSync(path)) {
    throw new errors.FaultError(`this package has no build for ${platform}`);
  }
  // Loaded once: `require` keeps what it has loaded.
  return createRequire(import.meta.url)(path) as Native;
}

/** The gate inside the package, if it has one. */
function gate(): string | null {
  const name = process.platform === "win32" ? "qed-check.exe" : "qed-check";
  const path = fileURLToPath(new URL(name, folder));
  return existsSync(path) ? path : null;
}

/** A workspace. What is refused here was given wrong. */
export function open(texts: Texts, settings: Settings): NativeWorkspace {
  const { Workspace } = native();
  const own = settings.gateless ? null : gate();
  const all = results.Settings({ ...settings, gate: settings.gate ?? own });
  try {
    return new Workspace({ ...texts }, results.encode(results.Settings, all));
  } catch (e) {
    throw new errors.MisuseError(said(e));
  }
}

function said(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/**
 * Asks the compiled module and reads its answer. The work is done on a thread
 * of Node's pool (`UV_THREADPOOL_SIZE`, four by default): more calls than
 * that wait for one another, and the program goes on.
 */
export async function call<T>(
  type: results.Schema<T>,
  options: Options,
  ask: (stop: Stop) => Promise<Answer>,
): Promise<T> {
  const { signal } = options;
  signal?.throwIfAborted();
  const stop = new (native().Stop)();
  const stopped = (): void => stop.stop();
  signal?.addEventListener("abort", stopped, { once: true });
  let answer: Answer;
  try {
    answer = await ask(stop);
  } catch (e) {
    // The module refuses an argument that is no text or no truth value.
    throw new errors.MisuseError(said(e));
  } finally {
    signal?.removeEventListener("abort", stopped);
  }
  if (typeof answer.json === "string") return results.decode(type, answer.json);
  signal?.throwIfAborted();
  // The errors are generated from the same kinds: the compiler checks that
  // each has its class.
  const kind = answer.failure as results.FailureKind;
  throw new errors[`${kind}Error`](answer.message);
}

/** For the tests: a call whose work panics. */
export function panic(): Promise<results.Checked> {
  return call(results.Checked, {}, (stop) => native()._panic(stop));
}
