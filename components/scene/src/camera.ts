/**
 * Where the view is seen from. A camera turns around its target like a globe
 * on its stand: `turn` around the axis that points up, `tilt` above the level.
 * So the horizon stays level, and a plan is seen exactly from above.
 */

import type { Direction, Projection, UpAxis } from "./generated/index.ts";
import type { Vec3 } from "./layer.ts";
import {
  type Box,
  type Plane,
  type Ray,
  add,
  along,
  centreOf,
  cornersOf,
  cross,
  direction,
  dot,
  length,
  minus,
  mix,
  planeAt,
  times,
} from "./vector.ts";

export interface Camera {
  readonly up: UpAxis;
  readonly target: Vec3;
  /** In radians: 0 looks from the front. */
  readonly turn: number;
  /** In radians, from below (-π/2) to above (π/2). */
  readonly tilt: number;
  /** From the target to the eye. */
  readonly distance: number;
  readonly projection: Projection;
  /** From bottom to top, in degrees. */
  readonly angle: number;
}

/** The size of what is drawn on, in pixels of the page. */
export interface Size {
  readonly width: number;
  readonly height: number;
}

export interface Frame {
  readonly eye: Vec3;
  readonly right: Vec3;
  readonly up: Vec3;
  /** From the target towards the eye. */
  readonly back: Vec3;
}

const STEEPEST = Math.PI / 2;

/** From coordinates whose third axis points up to those of the content. */
const standing = (up: UpAxis, [x, y, z]: Vec3): Vec3 =>
  up === "Z" ? [x, y, z] : [x, z, -y];
const lying = (up: UpAxis, [x, y, z]: Vec3): Vec3 =>
  up === "Z" ? [x, y, z] : [x, -z, y];

export const upwards = (up: UpAxis): Vec3 => standing(up, [0, 0, 1]);

export function frameOf(camera: Camera): Frame {
  const { turn, tilt, up, target, distance } = camera;
  const [s, c] = [Math.sin(turn), Math.cos(turn)];
  // Exact where the view looks straight down or up.
  const steep = Math.abs(tilt) >= STEEPEST;
  const [high, level] = steep
    ? [Math.sign(tilt), 0]
    : [Math.sin(tilt), Math.cos(tilt)];
  const back = standing(up, [s * level, -c * level, high]);
  const right = standing(up, [c, s, 0]);
  return {
    eye: along(target, back, distance),
    right,
    up: cross(back, right),
    back,
  };
}

const halfTangent = (camera: Camera): number =>
  Math.tan((camera.angle * Math.PI) / 360);

/** How much is seen from bottom to top at the target. */
export const heightAt = (camera: Camera): number =>
  2 * camera.distance * halfTangent(camera);

/** The size of a pixel at a distance from the eye along the view. */
export const pixelAt = (camera: Camera, size: Size, depth: number): number =>
  camera.projection === "Orthographic"
    ? heightAt(camera) / size.height
    : (2 * depth * halfTangent(camera)) / size.height;

export function turned(camera: Camera, turn: number, tilt: number): Camera {
  const next = Math.max(-STEEPEST, Math.min(STEEPEST, camera.tilt + tilt));
  return { ...camera, turn: camera.turn + turn, tilt: next };
}

/** Moves with the pointer, which stays on the point at `depth`. */
export function moved(
  camera: Camera,
  size: Size,
  across: number,
  down: number,
  depth: number = camera.distance,
): Camera {
  const frame = frameOf(camera);
  const pixel = pixelAt(camera, size, depth);
  const by = add(
    times(frame.right, -across * pixel),
    times(frame.up, down * pixel),
  );
  return { ...camera, target: add(camera.target, by) };
}

/** `factor` below 1 comes closer to `fixed`, which stays where it is seen. */
export function closer(camera: Camera, fixed: Vec3, factor: number): Camera {
  return {
    ...camera,
    target: mix(fixed, camera.target, factor),
    distance: camera.distance * factor,
  };
}

/** The ray through a pixel of the page, from the eye or its plane. */
export function rayAt(
  camera: Camera,
  size: Size,
  across: number,
  down: number,
): Ray {
  const frame = frameOf(camera);
  const pixel = pixelAt(camera, size, camera.distance);
  const at = add(
    add(camera.target, times(frame.right, (across - size.width / 2) * pixel)),
    times(frame.up, (size.height / 2 - down) * pixel),
  );
  if (camera.projection === "Orthographic") {
    return { origin: at, direction: times(frame.back, -1) };
  }
  return { origin: frame.eye, direction: direction(minus(at, frame.eye)) };
}

/** Where a point is seen, and how far in front of the eye it is. */
export function seenAt(
  camera: Camera,
  size: Size,
  point: Vec3,
): { readonly across: number; readonly down: number; readonly depth: number } {
  const frame = frameOf(camera);
  const from = minus(point, frame.eye);
  const depth = -dot(from, frame.back);
  const pixel = pixelAt(camera, size, depth);
  return {
    across: size.width / 2 + dot(from, frame.right) / pixel,
    down: size.height / 2 - dot(from, frame.up) / pixel,
    depth,
  };
}

/** The planes that keep what is seen inside a rectangle of the view. */
export function planesThrough(
  camera: Camera,
  size: Size,
  from: readonly [number, number],
  to: readonly [number, number],
): readonly Plane[] {
  const [left, right] = [Math.min(from[0], to[0]), Math.max(from[0], to[0])];
  const [top, bottom] = [Math.min(from[1], to[1]), Math.max(from[1], to[1])];
  const frame = frameOf(camera);
  const side = (a: Ray, b: Ray, outwards: Vec3): Plane => {
    const edge = add(a.origin, a.direction);
    const over = minus(add(b.origin, b.direction), edge);
    const normal = cross(over, a.direction);
    return planeAt(
      edge,
      dot(normal, outwards) > 0 ? normal : times(normal, -1),
    );
  };
  const at = (across: number, down: number): Ray =>
    rayAt(camera, size, across, down);
  const planes = [
    side(at(left, top), at(left, bottom), times(frame.right, -1)),
    side(at(right, top), at(right, bottom), frame.right),
    side(at(left, top), at(right, top), frame.up),
    side(at(left, bottom), at(right, bottom), times(frame.up, -1)),
  ];
  // What is behind the eye is not seen.
  if (camera.projection === "Perspective") {
    planes.push(planeAt(frame.eye, frame.back));
  }
  return planes;
}

/** The camera, looking as it does, from where the whole box is seen. */
/** A little room around what is shown whole. */
const ROOM = 1.08;

/**
 * The camera nearest to a box that sees it whole, with what it sees in the
 * middle of the view: in perspective that is not the centre of the box, whose
 * near side is seen larger.
 */
export function fitted(camera: Camera, size: Size, box: Box): Camera {
  let target = centreOf(box);
  const frame = frameOf(camera);
  const tall = halfTangent(camera);
  const wide = (tall * size.width) / size.height;
  const flat = camera.projection === "Orthographic";
  const corners = cornersOf(box);
  const nearest = (): number => {
    let distance = 0;
    for (const corner of corners) {
      const from = minus(corner, target);
      const reach = Math.max(
        Math.abs(dot(from, frame.right)) / wide,
        Math.abs(dot(from, frame.up)) / tall,
      );
      distance = Math.max(distance, reach + (flat ? 0 : dot(from, frame.back)));
    }
    return distance;
  };
  let distance = nearest() * ROOM;
  const rounds = flat ? 0 : 40;
  for (let round = 0; round < rounds; round += 1) {
    for (const side of [frame.right, frame.up]) {
      let [least, most] = [Infinity, -Infinity];
      for (const corner of corners) {
        const from = minus(corner, target);
        const depth = distance - dot(from, frame.back);
        if (depth <= 0) continue;
        const seen = dot(from, side) / depth;
        [least, most] = [Math.min(least, seen), Math.max(most, seen)];
      }
      const off = ((least + most) / 2) * distance;
      if (Number.isFinite(off)) target = add(target, times(side, off));
    }
    distance = nearest() * ROOM;
  }
  // Somewhere to stand for a single point.
  const least = Math.max(1e-9, length(target) * 1e-9);
  return {
    ...camera,
    target,
    distance: distance > least ? distance : Math.max(1, least),
  };
}

const CORNER_TILT = Math.atan(Math.SQRT1_2);
const PRESETS: { readonly [D in Direction]: readonly [number, number] } = {
  Top: [0, STEEPEST],
  Bottom: [0, -STEEPEST],
  Front: [0, 0],
  Right: [STEEPEST, 0],
  Back: [Math.PI, 0],
  Left: [-STEEPEST, 0],
  Corner: [Math.PI / 4, CORNER_TILT],
};

export function lookingFrom(camera: Camera, from: Direction): Camera {
  const [turn, tilt] = PRESETS[from];
  return { ...camera, turn, tilt };
}

export interface Viewed {
  readonly position: Vec3;
  readonly target: Vec3;
  readonly up: Vec3;
  readonly projection: Projection;
  readonly angle: number;
  readonly height: number;
}

export function viewOf(camera: Camera): Viewed {
  const frame = frameOf(camera);
  return {
    position: frame.eye,
    target: camera.target,
    up: frame.up,
    projection: camera.projection,
    angle: camera.angle,
    height: heightAt(camera),
  };
}

/**
 * The camera that sees what a viewpoint says. Its `up` counts only where it
 * looks straight down or up: the horizon is level anyway.
 */
export function cameraOf(view: Viewed, up: UpAxis): Camera {
  const from = lying(up, minus(view.position, view.target));
  const level = Math.hypot(from[0], from[1]);
  const steep = level <= 1e-9 * Math.abs(from[2]);
  const above = lying(up, view.up);
  let turn = Math.atan2(from[0], -from[1]);
  // From straight above, the top of the picture says how it is turned.
  if (steep && from[2] > 0) turn = Math.atan2(-above[0], above[1]);
  else if (steep) turn = Math.atan2(above[0], -above[1]);
  const flat = view.projection === "Orthographic";
  const half = Math.tan((view.angle * Math.PI) / 360);
  return {
    up,
    target: view.target,
    turn,
    tilt: steep ? Math.sign(from[2]) * STEEPEST : Math.atan2(from[2], level),
    distance: flat ? view.height / (2 * half) : length(from) || 1,
    projection: view.projection,
    angle: view.angle,
  };
}

/** Between two cameras: `t` from 0 to 1. The shorter way around. */
export function between(a: Camera, b: Camera, t: number): Camera {
  const around = 2 * Math.PI;
  const turn = (((b.turn - a.turn) % around) + 3 * Math.PI) % around;
  return {
    ...b,
    target: mix(a.target, b.target, t),
    turn: a.turn + (turn - Math.PI) * t,
    tilt: a.tilt + (b.tilt - a.tilt) * t,
    distance: a.distance * (b.distance / a.distance) ** t,
  };
}
