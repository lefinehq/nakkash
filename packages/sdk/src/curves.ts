/**
 * Validated easing curve builders and a cubic-Bezier evaluator matching
 * `nakkash-format`'s curve grammar.
 */

import { roundNum } from "./time.ts";
import type { CurveSpec, TimeValue } from "./types.ts";

function fmtCompact(n: number): string {
  const s = String(roundNum(n, 4));
  if (s.startsWith("0.")) return s.slice(1);
  if (s.startsWith("-0.")) return `-${s.slice(2)}`;
  return s;
}

/** Builds a validated `cubic(x1,y1,x2,y2)` curve string. */
export function cubic(x1: number, y1: number, x2: number, y2: number): CurveSpec {
  if (x1 < 0 || x1 > 1 || x2 < 0 || x2 > 1) {
    throw new RangeError(
      `cubic x1 and x2 must lie in [0, 1], got (${x1}, ${x2})`,
    );
  }
  return `cubic(${fmtCompact(x1)},${fmtCompact(y1)},${fmtCompact(x2)},${fmtCompact(y2)})`;
}

/** Builds a validated `spring(bounce[,perceived])` curve string. */
export function spring(bounce: number, perceived?: TimeValue): CurveSpec {
  if (bounce <= -1 || bounce >= 1) {
    throw new RangeError(`spring bounce must lie in (-1, 1), got ${bounce}`);
  }
  if (perceived === undefined) {
    return `spring(${fmtCompact(bounce)})`;
  }
  const p = typeof perceived === "number" ? `${roundNum(perceived, 3)}f` : perceived;
  return `spring(${fmtCompact(bounce)},${p})`;
}

/** Builds a validated `steps(count[,start])` curve string. */
export function steps(count: number, atStart = false): CurveSpec {
  if (!Number.isInteger(count) || count < 1) {
    throw new RangeError(`steps count must be an integer >= 1, got ${count}`);
  }
  return atStart ? `steps(${count},start)` : `steps(${count})`;
}

/** Builds a validated `speed(out,out-reach,in,in-reach)` curve string. */
export function speed(
  outSpeed: number,
  outReach: number,
  inSpeed: number,
  inReach: number,
): CurveSpec {
  if (outReach < 0 || outReach > 1 || inReach < 0 || inReach > 1) {
    throw new RangeError("speed reach values must lie in [0, 1]");
  }
  return `speed(${fmtCompact(outSpeed)},${fmtCompact(outReach)},${fmtCompact(inSpeed)},${fmtCompact(inReach)})`;
}

/** Builds an `out-back(overshoot)` curve string. */
export function outBack(overshoot = 1.70158): CurveSpec {
  if (overshoot < 0) {
    throw new RangeError(`out-back overshoot must be >= 0, got ${overshoot}`);
  }
  return `out-back(${fmtCompact(overshoot)})`;
}

/**
 * Evaluates a cubic-Bezier easing curve `cubic(x1, y1, x2, y2)` at normalised
 * progress `u` in `[0, 1]` using Newton-Raphson with bisection fallback.
 */
export function solveCubicBezier(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  u: number,
): number {
  if (u <= 0) return 0;
  if (u >= 1) return 1;

  const sampleX = (t: number) =>
    ((1 - 3 * x2 + 3 * x1) * t + (3 * x2 - 6 * x1)) * t * t + 3 * x1 * t;
  const sampleY = (t: number) =>
    ((1 - 3 * y2 + 3 * y1) * t + (3 * y2 - 6 * y1)) * t * t + 3 * y1 * t;
  const sampleDX = (t: number) =>
    (3 * (1 - 3 * x2 + 3 * x1) * t + 2 * (3 * x2 - 6 * x1)) * t + 3 * x1;

  let t = u;
  for (let i = 0; i < 8; i++) {
    const err = sampleX(t) - u;
    if (Math.abs(err) < 1e-7) return sampleY(t);
    const dx = sampleDX(t);
    if (Math.abs(dx) < 1e-6) break;
    t -= err / dx;
  }

  let lo = 0;
  let hi = 1;
  t = u;
  for (let i = 0; i < 24; i++) {
    const x = sampleX(t);
    if (Math.abs(x - u) < 1e-7) break;
    if (x < u) lo = t;
    else hi = t;
    t = 0.5 * (lo + hi);
  }
  return sampleY(t);
}
