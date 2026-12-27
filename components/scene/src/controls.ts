/** What a mouse, fingers, a pen and keys do, told in the words of a view. */

export type Point = readonly [across: number, down: number];

export interface Keys {
  readonly shift: boolean;
  readonly control: boolean;
  readonly alternate: boolean;
}

/** What a view does when somebody moves it. */
export interface Handler {
  /** Whether a drag of the main button is the tool's, not the camera's. */
  readonly takesDrag: () => boolean;
  readonly turn: (across: number, down: number) => void;
  readonly move: (across: number, down: number) => void;
  /** Closer with a factor below 1, to what is at a place of the view. */
  readonly zoom: (factor: number, at: Point | null) => void;
  /** The camera has come to rest. */
  readonly rest: () => void;
  readonly press: (
    at: Point,
    button: number,
    keys: Keys,
    touch: boolean,
  ) => void;
  readonly drag: (from: Point, to: Point, keys: Keys, done: boolean) => void;
  readonly giveUpDrag: () => void;
  readonly over: (at: Point | null) => void;
  readonly act: (keys: Keys) => void;
  readonly showAll: () => void;
  readonly clear: () => void;
  /** Towards the normal of what is moved, or back. */
  readonly nudge: (steps: number) => void;
  readonly focus: (shown: boolean) => void;
}

/** A press that moves by less, in pixels, is no drag. */
const STILL = 4;
/** For one press of a key. */
const STEP = 30;

const keysOf = (event: MouseEvent | KeyboardEvent): Keys => ({
  shift: event.shiftKey,
  control: event.ctrlKey || event.metaKey,
  alternate: event.altKey,
});

export function control(
  canvas: HTMLCanvasElement,
  handler: Handler,
  signal: AbortSignal,
): void {
  const down = new Map<number, Point>();
  let start: Point = [0, 0];
  let button = 0;
  let dragging: "no" | "tool" | "camera" = "no";
  let several = false;
  const at = (event: MouseEvent): Point => {
    const box = canvas.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top];
  };
  const on = <K extends keyof HTMLElementEventMap>(
    name: K,
    work: (event: HTMLElementEventMap[K]) => void,
  ): void => {
    canvas.addEventListener(name, work, { signal, passive: false });
  };

  on("pointerdown", (event) => {
    // Focus without the frame that keys bring.
    canvas.focus({ preventScroll: true });
    canvas.setPointerCapture(event.pointerId);
    down.set(event.pointerId, at(event));
    if (down.size === 1) {
      start = at(event);
      button = event.button;
      dragging = "no";
      several = false;
    } else {
      if (dragging === "tool") handler.giveUpDrag();
      dragging = "camera";
      several = true;
    }
    event.preventDefault();
  });

  on("pointermove", (event) => {
    const now = at(event);
    const before = down.get(event.pointerId);
    if (!before) {
      if (event.pointerType !== "touch") handler.over(now);
      return;
    }
    if (down.size > 1) {
      // Two fingers move the view and come closer to where they are.
      const others = [...down].filter(([id]) => id !== event.pointerId);
      const other = others[0]![1];
      down.set(event.pointerId, now);
      const apart = (p: Point): number =>
        Math.hypot(p[0] - other[0], p[1] - other[1]) || 1;
      handler.move((now[0] - before[0]) / 2, (now[1] - before[1]) / 2);
      handler.zoom(apart(before) / apart(now), [
        (now[0] + other[0]) / 2,
        (now[1] + other[1]) / 2,
      ]);
      return;
    }
    if (dragging === "no") {
      const by = Math.hypot(now[0] - start[0], now[1] - start[1]);
      if (by < STILL) return;
      const tool = button === 0 && !event.altKey && handler.takesDrag();
      dragging = tool ? "tool" : "camera";
      handler.over(null);
    }
    down.set(event.pointerId, now);
    if (dragging === "tool") {
      handler.drag(start, now, keysOf(event), false);
      return;
    }
    const [across, below] = [now[0] - before[0], now[1] - before[1]];
    if (button === 0 && !event.shiftKey) handler.turn(across, below);
    else handler.move(across, below);
  });

  const lift = (event: PointerEvent, given: boolean): void => {
    if (!down.delete(event.pointerId)) return;
    if (down.size > 0) return;
    const now = at(event);
    if (dragging === "tool") {
      if (given) handler.drag(start, now, keysOf(event), true);
      else handler.giveUpDrag();
    } else if (dragging === "camera") handler.rest();
    else if (given && !several) {
      handler.press(
        start,
        button,
        keysOf(event),
        event.pointerType === "touch",
      );
    }
    dragging = "no";
  };
  on("pointerup", (event) => {
    lift(event, true);
  });
  on("pointercancel", (event) => {
    lift(event, false);
  });
  on("pointerleave", () => {
    if (down.size === 0) handler.over(null);
  });
  on("contextmenu", (event) => {
    event.preventDefault();
  });

  let resting: ReturnType<typeof setTimeout> | undefined;
  const restSoon = (): void => {
    clearTimeout(resting);
    resting = setTimeout(handler.rest, 200);
  };
  signal.addEventListener("abort", () => {
    clearTimeout(resting);
  });
  on("wheel", (event) => {
    event.preventDefault();
    // Lines and pages of some wheels, in pixels; no leap at once.
    const unit = event.deltaMode === 0 ? 1 : event.deltaMode === 1 ? 16 : 400;
    const by = Math.max(-300, Math.min(300, event.deltaY * unit));
    handler.zoom(Math.exp(by * 0.0015), at(event));
    restSoon();
  });

  on("keydown", (event) => {
    // The browser's own shortcuts stay its own.
    if ((event.ctrlKey || event.metaKey) && event.key !== " ") return;
    const arrows: { readonly [key: string]: Point } = {
      ArrowLeft: [-STEP, 0],
      ArrowRight: [STEP, 0],
      ArrowUp: [0, -STEP],
      ArrowDown: [0, STEP],
    };
    const arrow = arrows[event.key];
    if (arrow) {
      if (event.shiftKey) handler.move(-arrow[0], -arrow[1]);
      else handler.turn(-arrow[0], -arrow[1]);
      restSoon();
    } else if (event.key === "+" || event.key === "=") {
      handler.zoom(0.85, null);
      restSoon();
    } else if (event.key === "-" || event.key === "_") {
      handler.zoom(1 / 0.85, null);
      restSoon();
    } else if (event.key === "f" || event.key === "F") handler.showAll();
    else if (event.key === " " || event.key === "Enter") {
      handler.act(keysOf(event));
    } else if (event.key === "Escape") handler.clear();
    else if (event.key === "PageUp") handler.nudge(1);
    else if (event.key === "PageDown") handler.nudge(-1);
    else return;
    event.preventDefault();
  });
  on("focus", () => {
    handler.focus(canvas.matches(":focus-visible"));
  });
  on("blur", () => {
    handler.focus(false);
  });
}
