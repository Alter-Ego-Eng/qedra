/** One layer on the graphics card. The only thing it knows is how to draw. */

import {
  type BufferAttribute,
  BufferGeometry,
  DataTexture,
  DoubleSide,
  Float32BufferAttribute,
  FloatType,
  FrontSide,
  GLSL3,
  Group,
  InstancedBufferAttribute,
  InstancedBufferGeometry,
  InstancedInterleavedBuffer,
  InterleavedBufferAttribute,
  LineSegments,
  Mesh,
  type Object3D,
  Points,
  RGBAFormat,
  RawShaderMaterial,
  RedFormat,
  Sphere,
  Uint16BufferAttribute,
  Uint32BufferAttribute,
  UnsignedByteType,
  Vector3,
  Vector4,
} from "three";
import {
  type DrawnPart,
  type Vertices,
  isDrawn,
  verticesOf,
  withCopies,
} from "./content.ts";
import {
  type LayerContent,
  NOBODY,
  type PartChange,
  type PartField,
  type Vec3,
} from "./layer.ts";
import {
  FRAGMENT,
  FROM,
  MOST_PLANES,
  NO_VALUE,
  PASS,
  ROW,
  VERTEX,
} from "./shaders.ts";
import { type Box, type Plane, length, minus, planeFrom } from "./vector.ts";

/** The uniforms that all layers of a view have in common. */
export interface Shared {
  readonly uRamp: { value: DataTexture | null };
  /** The least value, and one divided by the extent. */
  readonly uLimits: { value: readonly [number, number] };
  readonly uSelected: { value: readonly number[] };
  readonly uPixel: { value: number };
  /** Whether the view has no perspective. */
  readonly uFlat: { value: boolean };
}

/** Planes for a shader, in the coordinates of what it draws. */
export interface PlaneUniforms {
  readonly uPlanes: { value: Vector4[] };
  readonly uPlaneCount: { value: number };
}

export const planeUniforms = (): PlaneUniforms => ({
  uPlanes: { value: Array.from({ length: MOST_PLANES }, () => new Vector4()) },
  uPlaneCount: { value: 0 },
});

export function setPlanes(
  uniforms: PlaneUniforms,
  planes: readonly Plane[],
  origin: Vec3,
): void {
  uniforms.uPlaneCount.value = planes.length;
  for (const [i, plane] of planes.entries()) {
    const { normal, offset } = planeFrom(plane, origin);
    uniforms.uPlanes.value[i]!.set(...normal, offset);
  }
}

/** A texture with a texel for each element, and one for nobody. */
function texels(count: number, floats: boolean): DataTexture {
  const rows = Math.ceil(count / ROW);
  const texture = floats
    ? new DataTexture(
        new Float32Array(ROW * rows),
        ROW,
        rows,
        RedFormat,
        FloatType,
      )
    : new DataTexture(
        new Uint8Array(4 * ROW * rows),
        ROW,
        rows,
        RGBAFormat,
        UnsignedByteType,
      );
  texture.needsUpdate = true;
  return texture;
}

/** A value for the graphics card. */
const kept = (value: number): number =>
  Number.isFinite(value) ? value : NO_VALUE;

/** Draws the sides of solids where a line of sight leaves, or enters. */
export interface Counter {
  readonly side: "leaving" | "entering";
  readonly mesh: Mesh<BufferGeometry, RawShaderMaterial>;
}

interface DrawnThing {
  readonly part: DrawnPart;
  readonly vertices: Vertices;
  readonly geometry: BufferGeometry;
  readonly opaque: Object3D;
  readonly faint: Object3D;
  readonly uFrom: { value: number };
  /** The uniforms besides the pass. */
  readonly uniforms: { readonly [name: string]: { value: unknown } };
  fields: { readonly [field: string]: PartField };
}

type Uniforms = { readonly [name: string]: { value: unknown } };

function materialOf(
  part: DrawnPart,
  uniforms: Uniforms,
  pass: number,
): RawShaderMaterial {
  const defines: { [name: string]: string } = {};
  if (part.kind === "mesh") defines["SHADED"] = "";
  if (part.kind === "mesh" && part.normals) defines["NORMALS"] = "";
  if (part.kind === "points") defines["POINTS"] = "";
  if (part.instances) defines["INSTANCED"] = "";
  const faint = pass === PASS.faint;
  const material = new RawShaderMaterial({
    glslVersion: GLSL3,
    defines,
    uniforms: { ...uniforms, uPass: { value: pass } },
    vertexShader: VERTEX,
    fragmentShader: FRAGMENT,
    transparent: faint,
    depthWrite: !faint,
    side:
      faint && part.kind === "mesh" && part.solid === true
        ? FrontSide
        : DoubleSide,
  });
  if (part.kind === "mesh") {
    // Behind the lines that are drawn on it.
    material.polygonOffset = true;
    material.polygonOffsetFactor = 1;
    material.polygonOffsetUnits = 1;
  }
  return material;
}

export class LayerDrawing {
  readonly root = new Group();
  readonly #things: DrawnThing[] = [];
  readonly #elements: number;
  readonly #states: DataTexture;
  readonly #colours: DataTexture;
  #amounts: DataTexture | null = null;
  readonly #uAmounts: { value: DataTexture };
  readonly #uShift = { value: 0 };
  readonly #planes = planeUniforms();
  /** Attributes by the arrays they were made from. */
  readonly #made = new Map<Vertices, Map<Float32Array, BufferAttribute>>();

  constructor(content: LayerContent, shared: Shared) {
    this.#elements = content.elements.length;
    this.#states = texels(this.#elements + 1, false);
    this.#colours = texels(this.#elements + 1, false);
    this.#uAmounts = { value: this.#states };
    this.root.matrixAutoUpdate = false;
    this.root.matrixWorldAutoUpdate = false;
    const parts = content.parts.filter(isDrawn);
    const byPart = new Map<string, Vertices>();
    for (const vertices of verticesOf(parts, this.#elements)) {
      for (const key of vertices.indices.keys()) byPart.set(key, vertices);
    }
    for (const part of parts) this.#build(part, byPart.get(part.key)!, shared);
  }

  #attribute(
    vertices: Vertices,
    numbers: Float32Array,
    size: number,
  ): BufferAttribute {
    const made = this.#made.get(vertices) ?? new Map();
    this.#made.set(vertices, made);
    const found = made.get(numbers) as BufferAttribute | undefined;
    if (found) return found;
    const attribute = new Float32BufferAttribute(0, size);
    // Not the constructor's, which copies.
    attribute.array = numbers;
    (attribute as { count: number }).count = numbers.length / size;
    made.set(numbers, attribute);
    return attribute;
  }

  #build(part: DrawnPart, vertices: Vertices, shared: Shared): void {
    const { instances } = part;
    const geometry = instances
      ? new InstancedBufferGeometry()
      : new BufferGeometry();
    const { positions, normals, displacement, owners } = vertices;
    geometry.setAttribute("position", this.#attribute(vertices, positions, 3));
    if (normals) {
      geometry.setAttribute("normal", this.#attribute(vertices, normals, 3));
    }
    if (displacement) {
      geometry.setAttribute(
        "shift",
        this.#attribute(vertices, displacement, 3),
      );
    }
    if (owners) {
      const made = this.#made.get(vertices)!;
      const key = owners as unknown as Float32Array;
      let attribute = made.get(key);
      if (!attribute) {
        attribute = new Uint32BufferAttribute(owners, 1);
        made.set(key, attribute);
      }
      geometry.setAttribute("owner", attribute);
    }
    if (instances) {
      const rows = new InstancedInterleavedBuffer(instances.matrices, 12);
      for (const k of [0, 1, 2]) {
        const row = new InterleavedBufferAttribute(rows, 4, 4 * k);
        geometry.setAttribute(`row${k}`, row);
      }
      const said = instances.owners.includes(NOBODY)
        ? instances.owners.map((o) => (o === NOBODY ? this.#elements : o))
        : instances.owners;
      geometry.setAttribute("owner", new InstancedBufferAttribute(said, 1));
      (geometry as InstancedBufferGeometry).instanceCount = said.length;
    }
    const index = vertices.indices.get(part.key);
    if (index) {
      const count = positions.length / 3;
      const attribute =
        count <= 0xffff
          ? new Uint16BufferAttribute(index, 1)
          : new Uint32BufferAttribute(index, 1);
      geometry.setIndex(attribute);
    }
    geometry.boundingSphere = new Sphere(new Vector3(), Infinity);
    const uFrom = { value: FROM.nowhere as number };
    const colour = part.colour ?? [0, 0, 0];
    const size = part.kind === "points" ? (part.size ?? 6) : 0;
    const uniforms: Uniforms = {
      ...shared,
      ...this.#planes,
      uStates: { value: this.#states },
      uColours: { value: this.#colours },
      uAmounts: this.#uAmounts,
      uShift: this.#uShift,
      uFrom,
      uPart: { value: new Vector4(...colour, part.opacity ?? 1) },
      uPartColoured: { value: part.colour !== undefined },
      uSize: { value: size },
    };
    const object = (pass: number): Object3D => {
      const material = materialOf(part, uniforms, pass);
      const drawn =
        part.kind === "mesh"
          ? new Mesh(geometry, material)
          : part.kind === "lines"
            ? new LineSegments(geometry, material)
            : new Points(geometry, material);
      drawn.matrixAutoUpdate = false;
      drawn.matrixWorldAutoUpdate = false;
      this.root.add(drawn);
      return drawn;
    };
    const opaque = object(PASS.opaque);
    const faint = object(PASS.faint);
    faint.renderOrder = 1;
    const fields = part.fields ?? {};
    this.#things.push({
      part,
      vertices,
      geometry,
      opaque,
      faint,
      uFrom,
      uniforms,
      fields,
    });
  }

  /** Puts the layer where its origin is, seen from the origin of the view. */
  place(origin: Vec3, base: Vec3): void {
    const at = minus(origin, base);
    this.root.matrixWorld.makeTranslation(...at);
    for (const { opaque, faint } of this.#things) {
      opaque.matrixWorld.copy(this.root.matrixWorld);
      faint.matrixWorld.copy(this.root.matrixWorld);
    }
  }

  /** How far what a part draws reaches; by its key. */
  bound(boxes: ReadonlyMap<string, Box | null>): void {
    for (const { part, geometry } of this.#things) {
      const box = boxes.get(part.key);
      if (!box) continue;
      const centre = new Vector3().addVectors(
        new Vector3(...box.low),
        new Vector3(...box.high),
      );
      const radius = length(minus(box.high, box.low)) / 2;
      geometry.boundingSphere = new Sphere(centre.multiplyScalar(0.5), radius);
    }
  }

  /** Until it is known again how far things reach, all are drawn. */
  unbound(): void {
    for (const { geometry } of this.#things) {
      geometry.boundingSphere = new Sphere(new Vector3(), Infinity);
    }
  }

  /**
   * How each element looks: opacity from 0 to 255, and flags, four bytes each.
   * What has no faint elements, or no opaque ones, costs no draw call.
   */
  setStates(states: Uint8Array): void {
    (this.#states.image.data as Uint8Array).set(states);
    this.#states.needsUpdate = true;
    let [opaque, faint] = [false, false];
    for (let i = 0; i < states.length; i += 4) {
      if (states[i] === 255) opaque = true;
      else if (states[i]! > 0) faint = true;
    }
    for (const thing of this.#things) {
      const whole = (thing.part.opacity ?? 1) > 0.998;
      const count = thing.part.instances?.owners.length ?? 1;
      thing.opaque.visible = opaque && whole && count > 0;
      thing.faint.visible = (faint || (opaque && !whole)) && count > 0;
    }
  }

  /** Other flags for one element. */
  setFlags(element: number, flags: number): void {
    (this.#states.image.data as Uint8Array)[4 * element + 1] = flags;
    this.#states.needsUpdate = true;
  }

  /** Red, green and blue of each element, and 255 where it is painted. */
  setColours(colours: Uint8Array): void {
    (this.#colours.image.data as Uint8Array).set(colours);
    this.#colours.needsUpdate = true;
  }

  setPlanes(planes: readonly Plane[], origin: Vec3): void {
    setPlanes(this.#planes, planes, origin);
  }

  displace(factor: number): void {
    this.#uShift.value = factor;
  }

  /** Shows a field where the layer has it: `elements`, or the parts' own. */
  showField(name: string | null, elements: Float32Array | undefined): void {
    if (name !== null && elements) {
      this.#amounts ??= texels(this.#elements + 1, true);
      const data = this.#amounts.image.data as Float32Array;
      data.fill(NO_VALUE);
      for (const [i, value] of elements.entries()) data[i] = kept(value);
      this.#amounts.needsUpdate = true;
      this.#uAmounts.value = this.#amounts;
    }
    for (const thing of this.#things) {
      const field = name === null ? undefined : thing.fields[name];
      thing.uFrom.value = field
        ? FROM[field.per]
        : name !== null && elements
          ? FROM.element
          : FROM.nowhere;
      if (!field) continue;
      const values =
        field.per === "vertex"
          ? withCopies(field.values, 1, thing.vertices.copies).map(kept)
          : field.values.map(kept);
      const place = field.per === "vertex" ? "amount" : "rate";
      const old = thing.geometry.getAttribute(place) as
        BufferAttribute | undefined;
      if (old) {
        old.array = values;
        old.needsUpdate = true;
      } else {
        const attribute =
          field.per === "vertex"
            ? new Float32BufferAttribute(values, 1)
            : new InstancedBufferAttribute(values, 1);
        thing.geometry.setAttribute(place, attribute);
      }
    }
  }

  /** Other numbers for the parts that `keys` names, which share vertices. */
  change(keys: ReadonlySet<string>, change: PartChange): void {
    for (const thing of this.#things) {
      if (!keys.has(thing.part.key)) continue;
      const { geometry, vertices } = thing;
      const send = (name: string, numbers: Float32Array | undefined): void => {
        if (!numbers) return;
        const attribute = geometry.getAttribute(name) as BufferAttribute;
        attribute.array = withCopies(numbers, 3, vertices.copies);
        attribute.needsUpdate = true;
      };
      send("position", change.positions);
      send("shift", change.displacement);
      if (change.matrices) {
        const row = geometry.getAttribute("row0") as InterleavedBufferAttribute;
        row.data.array = change.matrices;
        row.data.needsUpdate = true;
      }
      if (change.fields) thing.fields = { ...thing.fields, ...change.fields };
    }
  }

  /** The parts that share vertices with one, and itself. */
  sharing(key: string): ReadonlySet<string> {
    const thing = this.#things.find(({ part }) => part.key === key);
    return new Set(thing?.vertices.indices.keys() ?? []);
  }

  /**
   * Draws of the solids that count, in the stencil, how often a line of sight
   * goes in and out beyond a plane: what is left over is inside.
   */
  counters(planes: PlaneUniforms): readonly Counter[] {
    return this.#things
      .filter(({ part, opaque }) => {
        return part.kind === "mesh" && part.solid === true && opaque.visible;
      })
      .flatMap(({ part, geometry, uniforms, opaque }) =>
        (["leaving", "entering"] as const).map((side): Counter => {
          const own = { ...uniforms, ...planes };
          const mesh = new Mesh(geometry, materialOf(part, own, PASS.fill));
          mesh.matrixAutoUpdate = false;
          mesh.matrixWorldAutoUpdate = false;
          mesh.matrixWorld.copy(opaque.matrixWorld);
          return { side, mesh };
        }),
      );
  }

  /** What it holds on the graphics card. */
  bytes(): number {
    const arrays = new Set<ArrayLike<number> & { byteLength: number }>();
    const hold = (array: unknown): void => {
      arrays.add(array as ArrayLike<number> & { byteLength: number });
    };
    for (const { geometry } of this.#things) {
      if (geometry.index) hold(geometry.index.array);
      for (const attribute of Object.values(geometry.attributes)) {
        hold(
          "data" in attribute
            ? (attribute.data as { array: unknown }).array
            : (attribute as BufferAttribute).array,
        );
      }
    }
    for (const texture of [this.#states, this.#colours, this.#amounts]) {
      if (texture) hold(texture.image.data);
    }
    let bytes = 0;
    for (const array of arrays) bytes += array.byteLength;
    return bytes;
  }

  dispose(): void {
    for (const { geometry, opaque, faint } of this.#things) {
      geometry.dispose();
      for (const object of [opaque, faint]) {
        (object as Mesh<BufferGeometry, RawShaderMaterial>).material.dispose();
      }
    }
    this.root.removeFromParent();
    this.root.clear();
    this.#states.dispose();
    this.#colours.dispose();
    this.#amounts?.dispose();
    this.#things.length = 0;
    this.#made.clear();
  }
}
