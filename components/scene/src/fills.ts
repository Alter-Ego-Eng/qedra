/**
 * Fills solids where section planes cut them. For each plane the stencil counts,
 * at each pixel, how often a line of sight leaves a solid beyond the plane
 * minus how often it enters one: where something is left, the plane is inside.
 */

import {
  AlwaysStencilFunc,
  BackSide,
  BufferGeometry,
  DecrementWrapStencilOp,
  DoubleSide,
  Float32BufferAttribute,
  FrontSide,
  GLSL3,
  Group,
  IncrementWrapStencilOp,
  Matrix4,
  Mesh,
  NotEqualStencilFunc,
  RawShaderMaterial,
  type WebGLRenderer,
} from "three";
import { planeUniforms, setPlanes } from "./drawing.ts";
import type { HeldLayer } from "./held.ts";
import type { Colour, Vec3 } from "./layer.ts";
import { FILL_FRAGMENT, FILL_VERTEX } from "./shaders.ts";
import {
  type Box,
  type Plane,
  along,
  beyond,
  centreOf,
  cross,
  direction,
  length,
  minus,
  times,
} from "./vector.ts";

/** A plane of a section, and whether solids are filled where it cuts. */
export interface Cut {
  readonly plane: Plane;
  readonly filled: boolean;
}

/** After everything that is not filled. */
const FIRST = 10;

export class Fills {
  readonly root = new Group();
  readonly #materials: RawShaderMaterial[] = [];
  readonly #quads: BufferGeometry[] = [];

  constructor() {
    this.root.matrixAutoUpdate = false;
    this.root.matrixWorldAutoUpdate = false;
  }

  /** Makes again what the cuts need. */
  set(
    cuts: readonly Cut[],
    layers: Iterable<HeldLayer>,
    box: Box | null,
    base: Vec3,
    colour: Colour,
    uPixel: { value: number },
    renderer: WebGLRenderer,
  ): void {
    this.clear();
    if (!box) return;
    const held = [...layers];
    const size = length(minus(box.high, box.low));
    const middle = centreOf(box);
    let order = FIRST;
    for (const cut of cuts) {
      const away = beyond(cut.plane, middle);
      // Nothing is that far from the middle.
      if (!cut.filled || Math.abs(away) > size / 2) continue;
      for (const layer of held) {
        const planes = planeUniforms();
        setPlanes(planes, [cut.plane], layer.origin);
        for (const { side, mesh } of layer.drawing.counters(planes)) {
          const { material } = mesh;
          const leaving = side === "leaving";
          const operation = leaving
            ? IncrementWrapStencilOp
            : DecrementWrapStencilOp;
          material.side = leaving ? BackSide : FrontSide;
          material.colorWrite = false;
          material.depthWrite = false;
          material.depthTest = false;
          material.stencilWrite = true;
          material.stencilFunc = AlwaysStencilFunc;
          material.stencilFail = operation;
          material.stencilZFail = operation;
          material.stencilZPass = operation;
          this.#materials.push(material);
          mesh.renderOrder = order;
          this.root.add(mesh);
        }
      }
      const at = along(middle, cut.plane.normal, -away);
      const others = cuts.filter((other) => other !== cut);
      const quad = this.#quad(cut.plane, others, at, size, colour, uPixel);
      quad.matrixWorld = new Matrix4().makeTranslation(...minus(at, base));
      quad.renderOrder = order + 1;
      quad.onAfterRender = () => {
        renderer.clearStencil();
      };
      this.root.add(quad);
      order += 2;
    }
  }

  /** The whole plane, as far as the content reaches, where the stencil says. */
  #quad(
    plane: Plane,
    others: readonly Cut[],
    at: Vec3,
    size: number,
    colour: Colour,
    uPixel: { value: number },
  ): Mesh {
    const n = plane.normal;
    const aside: Vec3 = Math.abs(n[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
    const u = times(direction(cross(n, aside)), size);
    const v = cross(n, u);
    const corner = (a: number, b: number): Vec3 => along(times(u, a), v, b);
    const corners = [
      ...[corner(-1, -1), corner(1, -1), corner(1, 1)],
      ...[corner(-1, -1), corner(1, 1), corner(-1, 1)],
    ];
    const geometry = new BufferGeometry();
    geometry.setAttribute(
      "position",
      new Float32BufferAttribute(corners.flat(), 3),
    );
    this.#quads.push(geometry);
    const planes = planeUniforms();
    setPlanes(
      planes,
      others.map((other) => other.plane),
      at,
    );
    const material = new RawShaderMaterial({
      glslVersion: GLSL3,
      uniforms: { ...planes, uFill: { value: colour }, uPixel },
      vertexShader: FILL_VERTEX,
      fragmentShader: FILL_FRAGMENT,
      side: DoubleSide,
      stencilWrite: true,
      stencilRef: 0,
      stencilFunc: NotEqualStencilFunc,
    });
    this.#materials.push(material);
    const quad = new Mesh(geometry, material);
    quad.matrixAutoUpdate = false;
    quad.matrixWorldAutoUpdate = false;
    quad.frustumCulled = false;
    return quad;
  }

  clear(): void {
    this.root.clear();
    for (const material of this.#materials) material.dispose();
    for (const quad of this.#quads) quad.dispose();
    this.#materials.length = 0;
    this.#quads.length = 0;
  }
}
