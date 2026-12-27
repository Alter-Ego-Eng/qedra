/**
 * What a layer gives to a view, and how it changes it. A layer is data:
 * arrays of numbers, and the elements they belong to. The view draws them,
 * finds what is under the pointer, shows, hides and fades. It knows meshes,
 * identifiers, groups and numbers, and nothing of what they stand for.
 */

/** Three numbers: a point or a direction, in the units of the content. */
export type Vec3 = readonly [x: number, y: number, z: number];

/** Red, green and blue from 0 to 1, as a screen shows them (sRGB). */
export type Colour = readonly [red: number, green: number, blue: number];

/** The owner of what belongs to no element. */
export const NOBODY = 0xffffffff;

/** Something a person selects, hides or comments on. */
export interface SceneElement {
  /**
   * Unlike that of any other element of the view. Two layers that draw the
   * same element (its body, its results) name it alike: it is then selected
   * and hidden in both.
   */
  readonly id: string;
  /** What a person calls it; read as text, never as HTML. The id if left out. */
  readonly name?: string;
  /** The groups it is shown, hidden and faded with, besides its layer's name. */
  readonly groups?: readonly string[];
  readonly colour?: Colour;
}

/** Numbers over the content, shown as colours when the view is asked to. */
export interface Field {
  readonly name: string;
  /** For the legend. The name if left out. */
  readonly label?: string;
  readonly unit?: string;
  /** One for each element of the layer; what is not finite has no value. */
  readonly elements?: Float32Array;
}

/** A shape drawn many times. */
export interface Instances {
  /**
   * Twelve numbers for each: the three rows of an affine matrix, whose fourth
   * column is the position from the origin of the layer.
   */
  readonly matrices: Float32Array;
  /** For each, the index of its element in the layer, or `NOBODY`. */
  readonly owners: Uint32Array;
}

/** The numbers of a field on a part. */
export interface PartField {
  readonly per: "vertex" | "instance";
  readonly values: Float32Array;
}

interface Drawn {
  /** Unlike that of any other part of the layer: it names what `change` changes. */
  readonly key: string;
  /** Three numbers for each vertex, from the origin of the layer. */
  readonly positions: Float32Array;
  /**
   * For each triangle, segment or point, the index of its element in the
   * layer, or `NOBODY`. Left out when the instances say it, or for nobody.
   */
  readonly owners?: Uint32Array;
  readonly instances?: Instances;
  /** Instead of the colours of the elements. */
  readonly colour?: Colour;
  /** From 0 to 1; the opacity of groups comes on top. */
  readonly opacity?: number;
  /** Whether the pointer finds it: true if left out. */
  readonly pickable?: boolean;
  /**
   * Three numbers for each vertex, added to its position times the factor
   * given to `displace`: a shape that moves without being sent again.
   */
  readonly displacement?: Float32Array;
  /** By the name of the field. */
  readonly fields?: { readonly [field: string]: PartField };
}

export interface MeshPart extends Drawn {
  readonly kind: "mesh";
  /** Three vertices for each triangle, counterclockwise from outside. */
  readonly indices?: Uint32Array;
  /** Three numbers for each vertex. Left out, each triangle is flat. */
  readonly normals?: Float32Array;
  /** Closed surfaces, filled where a section plane cuts them. */
  readonly solid?: boolean;
}

/** Segments, each between two vertices. */
export interface LinePart extends Drawn {
  readonly kind: "lines";
}

export interface PointPart extends Drawn {
  readonly kind: "points";
  /** In pixels of the page: 6 if left out. */
  readonly size?: number;
}

export interface LabelPart {
  readonly kind: "labels";
  readonly key: string;
  readonly labels: readonly Label[];
}

export interface Label {
  /** Read as text, never as HTML. */
  readonly text: string;
  readonly at: Vec3;
  /** The index of its element in the layer. */
  readonly owner?: number;
  /** Where there is no room for all, the greater ones are shown. */
  readonly weight?: number;
}

export type Part = MeshPart | LinePart | PointPart | LabelPart;

export interface LayerContent {
  readonly elements: readonly SceneElement[];
  readonly parts: readonly Part[];
  readonly fields?: readonly Field[];
}

export interface Layer extends LayerContent {
  /** Unlike that of any other layer of the view, and a group of all it holds. */
  readonly name: string;
  /**
   * Where the positions count from, in the coordinates of the view. Positions
   * are 32-bit numbers, which far from zero are coarse; this is a 64-bit one.
   */
  readonly origin?: Vec3;
}

/** New numbers for a part, each array as long as the one it replaces. */
export interface PartChange {
  readonly positions?: Float32Array;
  readonly matrices?: Float32Array;
  readonly displacement?: Float32Array;
  readonly fields?: { readonly [field: string]: PartField };
}

/** What `add` gives back: the only way to change a layer. */
export interface LayerHandle {
  readonly name: string;
  /** Resolved when the pointer finds what the layer holds now. */
  readonly ready: Promise<void>;
  /** Other content in the place of all there is. */
  replace(content: LayerContent): void;
  /** Other numbers for one part: nothing else is sent to the graphics card. */
  change(part: string, change: PartChange): void;
  /** How much of the displacement is added to the positions: 0 at first. */
  displace(factor: number): void;
  /** Colours by element id; `null` gives an element its own back. */
  paint(colours: ReadonlyMap<string, Colour | null>): void;
  /** Takes the layer from the view, and gives back its memory. */
  dispose(): void;
}

/** What is under a place of the view: enough for a layer to know which. */
export interface Hit {
  readonly layer: string;
  readonly part: string;
  /** Which triangle, segment or point of the part. */
  readonly primitive: number;
  /** Which instance, or `null` for a part drawn once. */
  readonly instance: number | null;
  /** The element's id, or `null` for nobody's. */
  readonly element: string | null;
  /** In the coordinates of the view. */
  readonly point: Vec3;
  /** Of a triangle, towards the eye; `null` for segments and points. */
  readonly normal: Vec3 | null;
  /** Whether a section plane cuts a solid there. */
  readonly cap: boolean;
}
