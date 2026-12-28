/**
 * The view behind the boundary of an application that qed generates: its
 * inputs, events and commands are objects of the contract's classes, made and
 * checked by the types of the application, which are not those of this package.
 */

import {
  type Command,
  type Event,
  type Inputs,
  eventData,
  plainOf,
} from "./contract.ts";
import { type SceneOptions, SceneView } from "./view.ts";

/** What the page gives a component besides its inputs. */
export interface Host {
  readonly fail: (cause: unknown) => void;
  readonly signal: AbortSignal;
  /** Says that there is nothing to see yet, or that there is now. */
  readonly busy?: (busy: boolean) => void;
  /** Starts a worker where the policy of the page wants a trusted script. */
  readonly worker?: (address: string | URL) => Worker;
}

export interface Mounted<In, Co> {
  readonly update: (inputs: In) => void;
  readonly command: (command: Co) => void;
  readonly dispose: () => void;
}

/** The layers of a view that change with the inputs of the application. */
export interface Followed<In> {
  /** Given all inputs, before the view is. */
  readonly update: (inputs: In) => void;
  readonly dispose: () => void;
}

/**
 * How an application's component is this view. An application whose contract
 * is `Scene` itself gives `event` and `layers`. One with a contract of its
 * own, of rooms rather than elements, says too what its inputs and its
 * commands are to the view.
 */
export interface SceneSettings<In, Ev, Co> extends Omit<
  SceneOptions,
  "inputs" | "onEvent"
> {
  /** The inputs of the view, from those of the application: the same, if left
   * out. A list that is the same object as before is not looked at again. */
  readonly inputs?: (inputs: In) => object;
  /**
   * Makes an event of the application from the data of one of the view:
   * `(data) => fromData(SceneEvent, data)`, with its own `SceneEvent`. `null`:
   * the application does not hear of it.
   */
  readonly event: (data: EventData) => Ev | null;
  /** The command of the view, from one of the application: the same, if left
   * out. `null`: none. */
  readonly command?: (command: Co) => object | null;
  /**
   * Gives the view its layers. What it returns is called at the end, or, when
   * the layers change with the inputs, told of these too.
   */
  readonly layers?: (
    view: SceneView,
    host: Host | undefined,
    inputs: In,
  ) => Followed<In> | (() => void) | void;
  /**
   * The address of `tree-worker.js`, for a page that starts its workers itself
   * (`host.worker`).
   */
  readonly workerAt?: string | URL;
}

/** An event as data: its kind, and values as JSON has them. */
export interface EventData {
  readonly kind: Event["kind"];
  readonly [value: string]: unknown;
}

/** The inputs in plain numbers; those that did not change stay the same. */
function plainInputs(): (inputs: object) => Partial<Inputs> {
  let last = new Map<string, readonly [unknown, unknown]>();
  return (inputs) => {
    const now = new Map<string, readonly [unknown, unknown]>();
    for (const [name, value] of Object.entries(inputs)) {
      const known = last.get(name);
      now.set(
        name,
        known && known[0] === value ? known : [value, plainOf(value)],
      );
    }
    last = now;
    return Object.fromEntries(
      [...now].map(([name, [, plain]]) => [name, plain]),
    );
  };
}

/** The view as a component of a page, in the types of the page. */
export function sceneComponent<In extends object, Ev, Co extends object>(
  settings: SceneSettings<In, Ev, Co>,
): (
  element: HTMLElement,
  inputs: In,
  onEvent: (event: Ev) => void,
  host?: Host,
) => Mounted<In, Co> {
  const {
    event,
    layers,
    workerAt,
    inputs: translated = (inputs: In): object => inputs,
    command: asked = (command: Co): object => command,
    ...options
  } = settings;
  return (element, inputs, onEvent, host) => {
    const plain = plainInputs();
    const starts = host?.worker;
    const view = new SceneView(element, {
      ...(workerAt !== undefined && starts
        ? { worker: () => starts(workerAt) }
        : {}),
      ...options,
      inputs: plain(translated(inputs)),
      onEvent: (said: Event) => {
        const told = event(eventData(said) as EventData);
        if (told !== null) onEvent(told);
      },
    });
    let followed: ReturnType<NonNullable<typeof layers>>;
    try {
      followed = layers?.(view, host, inputs);
    } catch (cause) {
      // The page takes away what fails, and has nothing to dispose of yet.
      view.dispose();
      throw cause;
    }
    return {
      update: (next) => {
        if (typeof followed === "object") followed.update(next);
        view.update(plain(translated(next)));
      },
      command: (command) => {
        const one = asked(command);
        if (one !== null) view.command(plainOf(one) as Command);
      },
      dispose: () => {
        if (typeof followed === "function") followed();
        else followed?.dispose();
        view.dispose();
      },
    };
  };
}
