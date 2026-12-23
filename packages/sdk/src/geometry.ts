/**
 * Resolution-parametric geometry scaling, cubic-Bezier path constructors, and
 * optical typography tracking helpers.
 */

import { solveCubicBezier } from "./curves.ts";
import { roundNum } from "./time.ts";
import type { KeyframeTuple, Point2D } from "./types.ts";

/** Magic constant `4 * (sqrt(2) - 1) / 3` for a quarter-circle cubic Bezier. */
const QUARTER_CIRCLE_K = 0.55228475;

/** Horizontal placement anchor keyword or design-space X coordinate. */
export type AtX = number | "left" | "center" | "right";
/** Vertical placement anchor keyword or design-space Y coordinate. */
export type AtY = number | "top" | "center" | "bottom";

/**
 * Maps design-space coordinates (e.g. `1920x1080`) into output resolution
 * coordinates (`scale = 1` for 1080p, `scale = 2` for 4K) while leaving
 * dimensionless values (opacity, rotation, tracking, scale factors) untouched.
 */
export class Scaler {
  readonly scale: number;
  readonly designWidth: number;
  readonly designHeight: number;

  constructor(scale = 1, designWidth = 1920, designHeight = 1080) {
    if (!Number.isFinite(scale) || scale <= 0) {
      throw new RangeError(`scale must be a positive finite number, got ${scale}`);
    }
    this.scale = scale;
    this.designWidth = designWidth;
    this.designHeight = designHeight;
  }

  /** Scaled output width in integer pixels. */
  get width(): number {
    return Math.round(this.designWidth * this.scale);
  }

  /** Scaled output height in integer pixels. */
  get height(): number {
    return Math.round(this.designHeight * this.scale);
  }

  /** Output `"WxH"` size string. */
  get sizeSpec(): `${number}x${number}` {
    return `${this.width}x${this.height}`;
  }

  /** Output centre point `[cx, cy]` in scaled pixels. */
  get center(): Point2D {
    return [this.px(this.designWidth / 2), this.px(this.designHeight / 2)];
  }

  /** Scales a design-space pixel length. */
  px(value: number): number {
    return roundNum(value * this.scale, 2);
  }

  /** Scales a design-space 2D point `[x, y]`. */
  pt(x: number, y: number): Point2D {
    return [this.px(x), this.px(y)];
  }

  /** Formats a scaled `"WxH"` dimension string. */
  dims(w: number, h: number): `${number}x${number}` {
    return `${Math.round(w * this.scale)}x${Math.round(h * this.scale)}`;
  }

  /** Formats a scaled `rect` shorthand (`"300x100"` or `"300x100 r12"`). */
  rect(w: number, h: number, radius?: number): string {
    const base = `${this.px(w)}x${this.px(h)}`;
    if (radius === undefined || radius === 0) return base;
    return `${base} r${this.px(radius)}`;
  }

  /** Formats a scaled `font` shorthand (`"Inter Variable 96 700"`). */
  font(family: string, sizePx: number, weight?: number | string): string {
    const scaledSize = this.px(sizePx);
    return weight === undefined
      ? `${family} ${scaledSize}`
      : `${family} ${scaledSize} ${weight}`;
  }

  /** Formats an `at` placement string, scaling numeric axes and keeping keywords. */
  at(x: AtX, y: AtY): string {
    const sx = typeof x === "number" ? String(this.px(x)) : x;
    const sy = typeof y === "number" ? String(this.px(y)) : y;
    return `${sx} ${sy}`;
  }

  /** Scales a 1D pixel keyframe track (`x`, `y`, `z`, `blurriness`, etc.). */
  trackPx(keys: KeyframeTuple<number>[]): KeyframeTuple<number>[] {
    return keys.map((k) =>
      k.length === 3 ? [k[0], this.px(k[1]), k[2]] : [k[0], this.px(k[1])],
    );
  }

  /** Scales a 2D pixel keyframe track (`position`, `anchor`, `blur`, etc.). */
  trackPt(keys: KeyframeTuple<Point2D>[]): KeyframeTuple<Point2D>[] {
    return keys.map((k) =>
      k.length === 3
        ? [k[0], this.pt(k[1][0], k[1][1]), k[2]]
        : [k[0], this.pt(k[1][0], k[1][1])],
    );
  }

  /** Derives a child scaler with the same scale factor for a subcomp's design size. */
  forComp(designWidth: number, designHeight: number): Scaler {
    return new Scaler(this.scale, designWidth, designHeight);
  }
}

/**
 * Returns optical negative tracking (in thousandths of an em) proportional to a
 * headline or UI label's design-space pixel size.
 */
export function proportionalTracking(designFontSizePx: number): number {
  if (designFontSizePx >= 190) return -70;
  if (designFontSizePx >= 108) return -38;
  if (designFontSizePx >= 70) return -28;
  if (designFontSizePx >= 54) return -22;
  if (designFontSizePx >= 21) return -14;
  return -4;
}

/** A single cubic-Bezier segment defined by its four control points. */
export interface CubicSegment {
  p0: Point2D;
  p1: Point2D;
  p2: Point2D;
  p3: Point2D;
}

/** Evaluates a 2D cubic-Bezier segment at parameter `t` in `[0, 1]`. */
export function evalCubic(seg: CubicSegment, t: number): Point2D {
  const mt = 1 - t;
  const mt2 = mt * mt;
  const t2 = t * t;
  const x =
    mt2 * mt * seg.p0[0] +
    3 * mt2 * t * seg.p1[0] +
    3 * mt * t2 * seg.p2[0] +
    t2 * t * seg.p3[0];
  const y =
    mt2 * mt * seg.p0[1] +
    3 * mt2 * t * seg.p1[1] +
    3 * mt * t2 * seg.p2[1] +
    t2 * t * seg.p3[1];
  return [roundNum(x, 2), roundNum(y, 2)];
}

/**
 * Builds an SVG path string for a rounded rectangle using pure cubic Beziers
 * (no `A` arc commands) so `trim` sweeps smoothly around every corner.
 */
export function roundedRectPath(
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
  scaler?: Scaler,
): string {
  const px = (v: number) => (scaler ? scaler.px(v) : roundNum(v, 2));
  const r = Math.max(0, Math.min(radius, w / 2, h / 2));
  const k = r * QUARTER_CIRCLE_K;

  const x0 = px(x);
  const y0 = px(y);
  const x1 = px(x + w);
  const y1 = px(y + h);
  const pr = px(r);
  const pk = px(k);

  if (r === 0) {
    return `M${x0},${y0} L${x1},${y0} L${x1},${y1} L${x0},${y1} Z`;
  }

  return [
    `M${roundNum(x0 + pr, 2)},${y0}`,
    `L${roundNum(x1 - pr, 2)},${y0}`,
    `C${roundNum(x1 - pr + pk, 2)},${y0} ${x1},${roundNum(y0 + pr - pk, 2)} ${x1},${roundNum(y0 + pr, 2)}`,
    `L${x1},${roundNum(y1 - pr, 2)}`,
    `C${x1},${roundNum(y1 - pr + pk, 2)} ${roundNum(x1 - pr + pk, 2)},${y1} ${roundNum(x1 - pr, 2)},${y1}`,
    `L${roundNum(x0 + pr, 2)},${y1}`,
    `C${roundNum(x0 + pr - pk, 2)},${y1} ${x0},${roundNum(y1 - pr + pk, 2)} ${x0},${roundNum(y1 - pr, 2)}`,
    `L${x0},${roundNum(y0 + pr, 2)}`,
    `C${x0},${roundNum(y0 + pr - pk, 2)} ${roundNum(x0 + pr - pk, 2)},${y0} ${roundNum(x0 + pr, 2)},${y0}`,
    "Z",
  ].join(" ");
}

/**
 * Builds a pure cubic-Bezier circular arc path (`k = (4/3) * tan(da / 4)`),
 * suitable for smooth `trim` drawing without SVG `A` arc commands.
 */
export function circleArcPath(
  cx: number,
  cy: number,
  radius: number,
  startRad: number,
  endRad: number,
  scaler?: Scaler,
): { d: string; segments: CubicSegment[] } {
  const px = (v: number) => (scaler ? scaler.px(v) : roundNum(v, 2));
  const sweep = endRad - startRad;
  const count = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2)));
  const da = sweep / count;
  const k = (4 / 3) * Math.tan(da / 4);

  const segments: CubicSegment[] = [];
  const parts: string[] = [];

  for (let i = 0; i < count; i++) {
    const a0 = startRad + i * da;
    const a1 = a0 + da;
    const c0 = Math.cos(a0);
    const s0 = Math.sin(a0);
    const c1 = Math.cos(a1);
    const s1 = Math.sin(a1);

    const p0: Point2D = [px(cx + radius * c0), px(cy + radius * s0)];
    const p1: Point2D = [
      px(cx + radius * (c0 - k * s0)),
      px(cy + radius * (s0 + k * c0)),
    ];
    const p2: Point2D = [
      px(cx + radius * (c1 + k * s1)),
      px(cy + radius * (s1 - k * c1)),
    ];
    const p3: Point2D = [px(cx + radius * c1), px(cy + radius * s1)];

    if (i === 0) {
      parts.push(`M${p0[0]},${p0[1]}`);
    }
    parts.push(`C${p1[0]},${p1[1]} ${p2[0]},${p2[1]} ${p3[0]},${p3[1]}`);
    segments.push({ p0, p1, p2, p3 });
  }

  return { d: parts.join(" "), segments };
}

/**
 * Samples a traveling bead's per-frame `x` and `y` keyframe tracks along a
 * cubic-Bezier polyline so a glowing dot stays locked 1:1 with a `trim` sweep.
 */
export function sampleTrimBead(opts: {
  segments: CubicSegment[];
  startFrame: number;
  endFrame: number;
  cubicEase?: [number, number, number, number];
  progressFn?: (u: number) => number;
}): { x: KeyframeTuple<number>[]; y: KeyframeTuple<number>[] } {
  const { segments, startFrame, endFrame, cubicEase, progressFn } = opts;
  if (segments.length === 0) {
    throw new Error("sampleTrimBead requires at least one cubic segment");
  }
  const total = Math.max(1, Math.round(endFrame - startFrame));
  const xKeys: KeyframeTuple<number>[] = [];
  const yKeys: KeyframeTuple<number>[] = [];

  for (let i = 0; i <= total; i++) {
    const frame = startFrame + i;
    const u = i / total;
    const eased = progressFn
      ? progressFn(u)
      : cubicEase
        ? solveCubicBezier(cubicEase[0], cubicEase[1], cubicEase[2], cubicEase[3], u)
        : u;
    const clamped = Math.max(0, Math.min(1, eased));
    const scaled = clamped * segments.length;
    const segIndex = Math.min(segments.length - 1, Math.floor(scaled));
    const localT = segIndex === segments.length - 1 && clamped === 1 ? 1 : scaled - segIndex;
    const [x, y] = evalCubic(segments[segIndex]!, localT);
    xKeys.push([frame, x]);
    yKeys.push([frame, y]);
  }

  return { x: xKeys, y: yKeys };
}
