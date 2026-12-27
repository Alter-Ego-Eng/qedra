/**
 * The colours of a scale, computed rather than listed: even steps of lightness
 * in Oklab (Björn Ottosson, 2020), so that values are told apart without
 * seeing hues, and in grey on paper.
 */

import type { Palette } from "./generated/index.ts";
import type { Colour } from "./layer.ts";

const encoded = (linear: number): number =>
  linear <= 0.0031308 ? 12.92 * linear : 1.055 * linear ** (1 / 2.4) - 0.055;

/** Lightness from 0 to 1, chroma, and hue in degrees, as sRGB. */
function coloured(lightness: number, chroma: number, hue: number): Colour {
  const a = chroma * Math.cos((hue * Math.PI) / 180);
  const b = chroma * Math.sin((hue * Math.PI) / 180);
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const colour = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].map(encoded) as unknown as Colour;
  // As much chroma as a screen has at this lightness.
  const shown = colour.every((c) => c >= -0.0005 && c <= 1.0005);
  if (!shown && chroma > 0.001) return coloured(lightness, chroma * 0.95, hue);
  return colour.map((c) => Math.min(1, Math.max(0, c))) as unknown as Colour;
}

/** The colour at `t`, from 0, the least value, to 1. */
export function colourAt(palette: Palette, t: number): Colour {
  if (palette === "Sequential") {
    return coloured(0.93 - 0.63 * t, 0.15, 100 + 165 * t);
  }
  const side = 2 * t - 1;
  const strength = Math.abs(side);
  return coloured(0.95 - 0.5 * strength, 0.17 * strength, side < 0 ? 255 : 40);
}

/** So many colours of a scale, from the least value to the greatest. */
export const coloursOf = (palette: Palette, count: number): readonly Colour[] =>
  Array.from({ length: count }, (_, i) => colourAt(palette, i / (count - 1)));

export const hexOf = (colour: Colour): string =>
  `#${colour
    .map((c) =>
      Math.round(c * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;

export interface Limits {
  readonly minimum: number;
  readonly maximum: number;
}

/**
 * The limits of a scale: those asked for, else those of the values. Zero is in
 * the middle of a diverging one.
 */
export function limitsOf(
  palette: Palette,
  found: Limits | null,
  asked: { readonly minimum: number | null; readonly maximum: number | null },
): Limits {
  const minimum = asked.minimum ?? found?.minimum ?? 0;
  const maximum = asked.maximum ?? found?.maximum ?? 1;
  if (palette === "Diverging") {
    const most = Math.max(Math.abs(minimum), Math.abs(maximum)) || 1;
    return { minimum: -most, maximum: most };
  }
  return maximum > minimum
    ? { minimum, maximum }
    : { minimum, maximum: minimum + 1 };
}
