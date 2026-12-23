/**
 * Time arithmetic and span helpers for frame-exact choreography.
 *
 * Centralising frame/second conversion and `{ span, offset }` pairing removes
 * the most common scene authoring mistake: animating a layer with `offset` in
 * parent-comp coordinates instead of local `0..dur` coordinates.
 */

import type { SpanValue, TimeValue } from "./types.ts";

/** Rounds a finite number cleanly and eliminates negative zero. */
export function roundNum(value: number, decimals = 2): number {
  if (!Number.isFinite(value)) {
    throw new RangeError(`expected a finite number, got ${value}`);
  }
  const factor = 10 ** decimals;
  const rounded = Math.round(value * factor) / factor;
  return Object.is(rounded, -0) ? 0 : rounded;
}

/** Formats a frame count as a nakkash frame string (e.g. `f(24)` -> `"24f"`). */
export function f(frames: number): `${number}f` {
  return `${roundNum(frames, 3)}f`;
}

/** Formats seconds as a nakkash seconds string (e.g. `s(1.5)` -> `"1.5s"`). */
export function s(seconds: number): `${number}s` {
  return `${roundNum(seconds, 4)}s`;
}

/** Formats a start and end moment into a nakkash `span` string. */
export function span(start: TimeValue, end: TimeValue): SpanValue {
  const left = typeof start === "number" ? f(start) : start;
  const right = typeof end === "number" ? f(end) : end;
  return `${left}-${right}`;
}

/**
 * Converts a numeric frame count, `"Nf"`, or `"Ns"` time into frame units.
 * Throws on symbolic label expressions that require scene-level resolution.
 */
export function toFrames(value: TimeValue, fps: number): number {
  if (typeof value === "number") {
    return roundNum(value, 4);
  }
  const trimmed = value.trim();
  if (trimmed.endsWith("f")) {
    const n = Number(trimmed.slice(0, -1));
    if (Number.isFinite(n)) return roundNum(n, 4);
  }
  if (trimmed.endsWith("s")) {
    const n = Number(trimmed.slice(0, -1));
    if (Number.isFinite(n)) return roundNum(n * fps, 4);
  }
  throw new Error(
    `cannot convert symbolic time "${value}" to frames without resolving labels`,
  );
}

/** Converts a numeric frame count, `"Nf"`, or `"Ns"` time into seconds. */
export function toSeconds(value: TimeValue, fps: number): number {
  return roundNum(toFrames(value, fps) / fps, 6);
}

/**
 * Builds a matched `{ span, offset }` pair for a layer starting at `start`
 * and lasting `dur`, so its own `anim` tracks always run in local `0..dur` time.
 */
export function localSpan(
  start: TimeValue,
  dur: TimeValue,
  fps: number,
): { span: SpanValue; offset: `${number}f`; startFrame: number; endFrame: number } {
  const startFrame = toFrames(start, fps);
  const durFrames = toFrames(dur, fps);
  if (durFrames <= 0) {
    throw new RangeError(`localSpan duration must be positive, got ${durFrames}f`);
  }
  const endFrame = roundNum(startFrame + durFrames, 4);
  return {
    span: span(f(startFrame), f(endFrame)),
    offset: f(startFrame),
    startFrame,
    endFrame,
  };
}
