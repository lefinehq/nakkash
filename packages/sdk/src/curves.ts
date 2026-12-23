/**
 * Canonical easing curves, builders, and deterministic curve samplers.
 */

import { roundNum } from "./time.ts";
import type { CurveSpec, TimeValue } from "./types.ts";

/** Studio-tested easing curves ready to drop into behaviours and keyframes. */
export const CURVES = {
  /** Fast exponential snap for entrances, cursor glides, and card pop-ins. */
  expoSnap: "cubic(.16,1,.3,1)" as CurveSpec,
  /** Heavy slam for display headlines and rotating emblems. */
  monumentalSlam: "cubic(.14,1,.24,1)" as CurveSpec,
  /** Smooth optical glide for opposing columns, wipes, and specular sweeps. */
  opticalGlide: "cubic(.22,1,.36,1)" as CurveSpec,
  /** Weighted crane motion for 3D cameras and heavy props. */
  weightedCrane: "cubic(.46,0,.20,1)" as CurveSpec,
  /** Symmetric match-cut curve for card-to-fullscreen expansions. */
  matchCut: "cubic(.65,0,.35,1)" as CurveSpec,
  /** Accelerating whip exit for zoom-outs and aperture collapses. */
  whipExit: "cubic(.68,0,1,1)" as CurveSpec,
  /** Tactile click rebound. */
  tactilePop: "out-back(1.35)" as CurveSpec,
  /** Continuous subtle breathing drift. */
  livingDrift: "in-out-sine" as CurveSpec,
  /** Clean opacity fade-in. */
  fadeIn: "out-cubic" as CurveSpec,
  /** Clean opacity fade-out. */
  fadeOut: "in-quad" as CurveSpec,
  linear: "linear" as CurveSpec,
  hold: "hold" as CurveSpec,
} as const;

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

/** Builds a `speed(out,out-reach,in,in-reach)` curve string. */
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
 * Evaluates a CSS/nakkash cubic-Bezier easing curve `cubic(x1, y1, x2, y2)` at
 * normalised progress `u` in `[0, 1]` using Newton-Raphson with bisection fallback.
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

/**
 * Asymmetric whip-glide progress curve: ramps over the first 28% (`3f` pre-beat)
 * to peak velocity dead on the beat, then decays smoothly over the remaining 72%.
 */
export function whipProgress(u: number, split = 0.28): number {
  if (u <= 0) return 0;
  if (u >= 1) return 1;
  if (u < split) {
    const k = u / split;
    return 0.36 * (k * k * (2 - k));
  }
  const k = (u - split) / (1 - split);
  return 0.36 + 0.64 * (1 - (1 - k) ** 3.6);
}
