// A dataset's display color: red, green, blue and alpha, stored exactly as
// given (no clamping, rounding or checks), with CSS text output and the
// four-number array form used for `colorRGB` in project files.
// Written from docs/cleanroom/spec/core/color.md (clean-room rewrite, 2026-12-21)

type Channels = [number, number, number, number];

/** Channel defaults, red to alpha, used only where an argument is undefined. */
const DEFAULTS: Readonly<Channels> = [0, 0, 0, 255];

/**
 * CSS functional notation: `name(v1, v2, ...)` with default number text.
 * Each value goes through String() first because join() alone would print
 * null and undefined as empty text, and the spec wants them spelled out.
 */
const cssFunction = (name: string, values: readonly number[]): string =>
  `${name}(${values.map(String).join(', ')})`;

export class Color {
  // One array, red to alpha. A plain array rather than a typed one on purpose:
  // values must be kept exactly as passed, including null, NaN and fractions.
  private channels: Channels;

  constructor(r?: number, g?: number, b?: number, a?: number) {
    const given = [r, g, b, a];
    this.channels = DEFAULTS.map((fallback, i) => (given[i] === undefined ? fallback : given[i])) as Channels;
  }

  toRGBString(): string {
    return cssFunction('rgb', this.getRGB());
  }

  toRGBAString(): string {
    return cssFunction('rgba', this.channels);
  }

  serialize(): [number, number, number, number] {
    return this.channels.slice() as Channels;
  }

  getRGB(): [number, number, number] {
    return this.channels.slice(0, 3) as [number, number, number];
  }

  /** Overwrites all four channels; a missing element is stored as undefined. */
  deserialize(data: [number, number, number, number]): void {
    this.channels = DEFAULTS.map((_, i) => data[i]) as Channels;
  }
}
