/**
 * Values over time. The curves are the engine's own, so a value worked out here
 * is the value drawn.
 */

import type { AnimTrack } from "@nakkash/sdk";
import { clean, range } from "./format.ts";

// Products, as `**` differs in its last digit between runtimes.
const sq = (t: number) => t * t;
const cube = (t: number) => t * t * t;

const CURVES = {
  linear: (t: number) => t,
  hold: (_: number) => 0,
  "in-quad": (t: number) => t * t,
  "out-quad": (t: number) => 1 - sq(1 - t),
  "out-cubic": (t: number) => 1 - cube(1 - t),
  "out-quart": (t: number) => 1 - sq(sq(1 - t)),
  "in-out-sine": (t: number) => (1 - Math.cos(Math.PI * t)) / 2,
  "in-out-quad": (t: number) => (t < 0.5 ? 2 * t * t : 1 - 2 * sq(1 - t)),
  "in-out-cubic": (t: number) => (t < 0.5 ? 4 * cube(t) : 1 - 4 * cube(1 - t)),
};

/** A curve worked out here, or one only the engine draws. */
export type Curve = keyof typeof CURVES | "out-back";
export type Point = [number, number];
/** A frame, the value on it, and the curve to the next key (linear unless given). */
export type Key<T = number> = [frame: number, value: T, curve?: Curve];
export type Track<T = number> = Key<T>[];

export const ease = (curve: keyof typeof CURVES, t: number): number => CURVES[curve](t);

/** The value of a track on a frame. */
export function at(track: Track, f: number): number {
  if (f <= track[0][0]) return track[0][1];
  for (let i = 1; i < track.length; i++) {
    const [f0, a, curve = "linear"] = track[i - 1];
    const [f1, b] = track[i];
    if (f < f1) return a + (b - a) * ease(curve as keyof typeof CURVES, (f - f0) / (f1 - f0));
  }
  return track[track.length - 1][1];
}

/** The same keys with other values. */
export const mapped = <A, B>(track: Track<A>, to: (v: A) => B): Track<B> =>
  track.map(([f, v, curve]): Key<B> => (curve ? [f, to(v), curve] : [f, to(v)]));

/** A track as the scene writes it. `exact` keeps every decimal. */
export function keys<T extends number | Point | string>(track: Track<T>, exact = false): AnimTrack {
  return track.map(([f, v, curve], i) => {
    const value = exact ? v : clean(v);
    return i + 1 < track.length && curve && curve !== "linear" ? [f, value, curve] : [f, value];
  }) as AnimTrack;
}

/** `{name: value}` when a track never changes, else `{anim: {name: keys}}`. */
export function setOrMove<T extends number | Point>(name: string, track: Track<T>, exact = false): Record<string, unknown> {
  const first = JSON.stringify(track[0][1]);
  if (track.every(([, v]) => JSON.stringify(v) === first)) {
    return { [name]: exact ? track[0][1] : clean(track[0][1]) };
  }
  return { anim: { [name]: keys(track, exact) } };
}

/** Linear keys that stay within `near` of value(frame) at every frame, through every knot. */
export function bake<T extends number | Point>(
  from: number,
  to: number,
  value: (f: number) => T,
  near: number,
  knots: number[] = [],
): Track<T> {
  const points = range(from, to + 1).map(value);
  const flat = points.map((p): number[] => (Array.isArray(p) ? p : [p as number]));
  const keep = new Set([0, points.length - 1]);
  for (const k of knots) if (from <= k && k <= to) keep.add(k - from);
  const order = [...keep].sort((a, b) => a - b);
  const stack = order.slice(1).map((b, i): Point => [order[i], b]);
  for (let pair = stack.pop(); pair; pair = stack.pop()) {
    const [a, b] = pair;
    let worst = near;
    let where = 0;
    for (let i = a + 1; i < b; i++) {
      const t = (i - a) / (b - a);
      const off = Math.max(...flat[i].map((p, k) => Math.abs(p - (flat[a][k] + (flat[b][k] - flat[a][k]) * t))));
      if (off > worst) [worst, where] = [off, i];
    }
    if (where) {
      keep.add(where);
      stack.push([a, where], [where, b]);
    }
  }
  return [...keep].sort((a, b) => a - b).map((i): Key<T> => [from + i, points[i]]);
}

/** Not there before a count starts: a 0 that waits would be a wrong value. */
export const appear = (f: number, over = 8): Track => [
  [f, 0, "out-quad"],
  [f + over, 1],
];
