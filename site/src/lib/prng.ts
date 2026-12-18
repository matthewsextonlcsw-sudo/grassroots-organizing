/**
 * A tiny seeded random number source for the drawings (stars, grass blades, confetti).
 * Seeded on purpose: every build draws the same picture, so nothing shifts between deploys.
 */
export function makeRng(seed: number): () => number {
  let state = Math.max(1, Math.trunc(seed)) % 2147483647;
  return () => {
    state = (state * 16807) % 2147483647;
    return (state - 1) / 2147483646;
  };
}

/** A zig-zag row of grass blades as an SVG path, sitting on the line y = base. */
export function grassBlades(options: {
  from: number;
  to: number;
  base: number;
  floor: number;
  step?: number;
  minHeight?: number;
  maxHeight?: number;
  seed?: number;
}): string {
  const { from, to, base, floor, step = 9, minHeight = 5, maxHeight = 16, seed = 11 } = options;
  const rnd = makeRng(seed);
  const parts: string[] = [`M${from},${floor}`, `L${from},${base}`];
  for (let x = from; x < to; x += step) {
    const height = minHeight + rnd() * (maxHeight - minHeight);
    parts.push(`L${(x + step / 2).toFixed(1)},${(base - height).toFixed(1)}`, `L${x + step},${base}`);
  }
  parts.push(`L${to},${floor}`, 'Z');
  return parts.join(' ');
}
