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
}

export interface Mounted<Inputs, Command> {
  readonly update: (inputs: Inputs) => void;
  readonly command: (command: Command) => void;
  readonly dispose: () => void;
}

export interface SceneSettings<Event> extends Omit<
  SceneOptions,
  "inputs" | "onEvent"
> {
  /**
   * Reads an event of the application from data:
   * `(data) => fromData(SceneEvent, data)`, with its own `SceneEvent`.
   */
  readonly event: (data: unknown) => Event;
  /** Gives the view its layers. What it returns is called at the end. */
  readonly layers?: (view: SceneView, host?: Host) => (() => void) | void;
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
  settings: SceneSettings<Ev>,
): (
  element: HTMLElement,
  inputs: In,
  onEvent: (event: Ev) => void,
  host?: Host,
) => Mounted<In, Co> {
  const { event, layers, ...options } = settings;
  return (element, inputs, onEvent, host) => {
    const plain = plainInputs();
    const view = new SceneView(element, {
      ...options,
      inputs: plain(inputs),
      onEvent: (said: Event) => {
        onEvent(event(eventData(said)));
      },
    });
    const end = layers?.(view, host);
    return {
      update: (next) => {
        view.update(plain(next));
      },
      command: (command) => {
        view.command(plainOf(command) as Command);
      },
      dispose: () => {
        end?.();
        view.dispose();
      },
    };
  };
}
