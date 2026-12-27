/**
 * What the graphics card runs. How an element looks (its opacity, its colour,
 * whether it is selected) is in textures with a texel for each element, so
 * that showing, hiding and selecting send no geometry and add no draw call.
 */

/** Texels in a row of a texture of elements. */
export const ROW = 2048;

/** Planes of sections: six, and the six sides of a box. */
export const MOST_PLANES = 12;

/** Which elements a draw call is for. */
export const PASS = { opaque: 0, faint: 1, fill: 2 } as const;

/** What is said of an element besides its opacity, as bits. */
export const FLAG = { selected: 1, hovered: 2, open: 4 } as const;

/** Where the value of a field comes from. */
export const FROM = { nowhere: 0, vertex: 1, instance: 2, element: 3 } as const;

/** What is not finite is this on the graphics card, which may not keep NaN. */
export const NO_VALUE = -1e38;

const CLIPPED = `
uniform vec4 uPlanes[${MOST_PLANES}];
uniform int uPlaneCount;
bool isCut(vec3 at) {
  for (int i = 0; i < uPlaneCount; i += 1) {
    if (dot(uPlanes[i].xyz, at) + uPlanes[i].w > 0.0) return true;
  }
  return false;
}`;

export const VERTEX = `
precision highp float;
precision highp int;
precision highp sampler2D;
uniform mat4 projectionMatrix;
uniform mat4 modelViewMatrix;
uniform mat3 normalMatrix;
uniform sampler2D uStates;
uniform sampler2D uColours;
uniform sampler2D uAmounts;
uniform vec4 uPart;
uniform bool uPartColoured;
uniform int uPass;
uniform int uFrom;
uniform float uShift;
uniform float uSize;
uniform float uPixel;
in vec3 position;
in vec3 shift;
in float amount;
in float rate;
in uint owner;
#ifdef NORMALS
in vec3 normal;
out vec3 vNormal;
#endif
#ifdef INSTANCED
in vec4 row0;
in vec4 row1;
in vec4 row2;
#endif
out vec3 vAt;
out vec3 vSeen;
out float vAmount;
out float vKnown;
flat out vec4 vColour;
flat out int vFlags;

void main() {
  ivec2 texel = ivec2(int(owner) % ${ROW}, int(owner) / ${ROW});
  vec4 state = texelFetch(uStates, texel, 0);
  vec4 own = texelFetch(uColours, texel, 0);
  vFlags = int(state.g * 255.0 + 0.5);
  float opacity = state.r * uPart.a;
  bool opaque = opacity > 0.998;
  bool wanted = uPass == ${PASS.faint}
    ? !opaque && opacity > 0.0
    : opaque && (uPass != ${PASS.fill} || (vFlags & ${FLAG.open}) == 0);
  if (!wanted) {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  // Painted, then the part's colour, then the element's.
  vColour = vec4(own.a < 0.5 && uPartColoured ? uPart.rgb : own.rgb, opacity);
  float value = uFrom == ${FROM.vertex} ? amount
    : uFrom == ${FROM.instance} ? rate
    : uFrom == ${FROM.element} ? texelFetch(uAmounts, texel, 0).r : 0.0;
  vKnown = value > -1e37 ? 1.0 : 0.0;
  vAmount = vKnown * value;
  vec3 at = position + uShift * shift;
#ifdef INSTANCED
  at = vec3(dot(row0, vec4(at, 1.0)), dot(row1, vec4(at, 1.0)), dot(row2, vec4(at, 1.0)));
#endif
#ifdef NORMALS
  vec3 outwards = normal;
#ifdef INSTANCED
  // By the cofactors, which keep a normal square to a shape that is stretched.
  outwards = vec3(
    dot(cross(row1.xyz, row2.xyz), normal),
    dot(cross(row2.xyz, row0.xyz), normal),
    dot(cross(row0.xyz, row1.xyz), normal));
#endif
  vNormal = normalMatrix * outwards;
#endif
  vAt = at;
  vec4 seen = modelViewMatrix * vec4(at, 1.0);
  vSeen = seen.xyz;
  gl_Position = projectionMatrix * seen;
#ifdef POINTS
  gl_PointSize = uSize * uPixel * ((vFlags & ${FLAG.selected | FLAG.hovered}) != 0 ? 1.6 : 1.0);
#endif
}`;

export const FRAGMENT = `
precision highp float;
precision highp int;
precision highp sampler2D;
uniform sampler2D uRamp;
uniform vec2 uLimits;
uniform vec3 uSelected;
uniform float uPixel;
uniform bool uFlat;
uniform int uPass;
uniform int uFrom;
#ifdef NORMALS
in vec3 vNormal;
#endif
in vec3 vAt;
in vec3 vSeen;
in float vAmount;
in float vKnown;
flat in vec4 vColour;
flat in int vFlags;
out vec4 colour;
${CLIPPED}

void main() {
  if (isCut(vAt)) discard;
  if (uPass == ${PASS.fill}) {
    colour = vec4(0.0);
    return;
  }
  vec3 paint = vColour.rgb;
  if (uFrom != ${FROM.nowhere}) {
    float t = clamp((vAmount - uLimits.x) * uLimits.y, 0.0, 1.0);
    paint = vKnown > 0.999 ? texture(uRamp, vec2(t, 0.5)).rgb : vec3(0.62);
  }
  bool selected = (vFlags & ${FLAG.selected}) != 0;
#ifdef SHADED
#ifdef NORMALS
  vec3 n = normalize(vNormal);
#else
  vec3 n = normalize(cross(dFdx(vSeen), dFdy(vSeen)));
#endif
  vec3 eye = uFlat ? vec3(0.0, 0.0, 1.0) : normalize(-vSeen);
  if (dot(n, eye) < 0.0) n = -n;
  float light = 0.32 + 0.5 * max(dot(n, vec3(0.2822, 0.5241, 0.8035)), 0.0) + 0.18 * abs(n.z);
  if (selected) {
    // Stripes, so that it is told by more than its colour.
    float stripe = step(0.5, fract((gl_FragCoord.x + gl_FragCoord.y) / (10.0 * uPixel)));
    paint = mix(uSelected, uSelected * 0.55, stripe);
  }
  paint *= pow(light, 0.4545);
#else
  if (selected) paint = uSelected;
#endif
#ifdef POINTS
  if (length(gl_PointCoord - 0.5) > 0.5) discard;
#endif
  if ((vFlags & ${FLAG.hovered}) != 0) paint = mix(paint, vec3(1.0), 0.3);
  colour = vec4(paint, vColour.a);
}`;

/** The fill of a cut: a surface with lines across, one colour for all. */
export const FILL_VERTEX = `
precision highp float;
uniform mat4 projectionMatrix;
uniform mat4 modelViewMatrix;
in vec3 position;
out vec3 vAt;
void main() {
  vAt = position;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;

export const FILL_FRAGMENT = `
precision highp float;
precision highp int;
uniform vec3 uFill;
uniform float uPixel;
in vec3 vAt;
out vec4 colour;
${CLIPPED}
void main() {
  if (isCut(vAt)) discard;
  float line = step(0.85, fract((gl_FragCoord.x - gl_FragCoord.y) / (8.0 * uPixel)));
  colour = vec4(uFill * (1.0 - 0.45 * line), 1.0);
}`;
