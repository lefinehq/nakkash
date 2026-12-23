/**
 * Verified studio motion recipes built on top of `CompBuilder`.
 *
 * Every recipe operates in design-space coordinates (e.g. 1920x1080) and
 * scales pixel lengths automatically through `comp.scaler`, so switching a
 * script from 1080p (`scale = 1`) to 4K (`scale = 2`) requires zero edits.
 */

import { CURVES, whipProgress } from "./curves.ts";
import { type AtX, type AtY, proportionalTracking } from "./geometry.ts";
import type { CompBuilder } from "./scene.ts";
import { roundNum } from "./time.ts";
import type {
  AnimMap,
  BlendMode,
  CheckOverrides,
  ColorValue,
  CurveSpec,
  KeyframeTuple,
  Point2D,
  SpanValue,
  TextStyle,
  TimeValue,
} from "./types.ts";

/** Options for `cameraRig(...)`. */
export interface CameraRigOptions {
  cameraId?: string;
  pivotId?: string;
  /** Design-space focal length / zoom in px (default `1500`). */
  focal?: number;
  /** Design-space camera position `[x, y]` (default comp centre). */
  position?: Point2D;
  /** Design-space camera look-at target `[x, y]` (default comp centre). */
  target?: Point2D;
  /** Create a 3D root pivot beside the camera (default `true`). */
  createPivot?: boolean;
  pivotAt?: string | [AtX, AtY];
  pivotAnim?: AnimMap;
  cameraAnim?: AnimMap;
}

/**
 * Adds the canonical 1:1 telephoto 3D camera (`z = -focal`, `zoom = focal`)
 * and optional 3D pivot layer to a composition.
 */
export function cameraRig(
  comp: CompBuilder,
  opts: CameraRigOptions = {},
): { cameraId: string; pivotId?: string } {
  const cameraId = opts.cameraId ?? "cam";
  const focal = opts.focal ?? 1500;
  const cx = comp.scaler.designWidth / 2;
  const cy = comp.scaler.designHeight / 2;
  const pos: Point2D = opts.position ?? [cx, cy];
  const target: Point2D = opts.target ?? [cx, cy];

  comp.camera({
    id: cameraId,
    position: pos,
    z: -focal,
    zoom: focal,
    target,
    anim: opts.cameraAnim,
  });

  if (opts.createPivot === false) {
    return { cameraId };
  }

  const pivotId = opts.pivotId ?? "piv";
  comp.pivot({
    id: pivotId,
    threeD: true,
    at: opts.pivotAt ?? "center center",
    anim: opts.pivotAnim,
  });
  return { cameraId, pivotId };
}

/** Options for `thermalText(...)`. */
export interface ThermalTextOptions {
  id: string;
  text: string;
  fontSize: number;
  fontFamily?: string;
  weight?: number | string;
  at?: string | [AtX, AtY];
  position?: Point2D;
  anchor?: Point2D;
  align?: TextStyle["align"];
  tracking?: number | "auto";
  leading?: number | "auto";
  style?: TextStyle;
  /** Ground polarity: `"dark"` uses `"add"` glow layers; `"light"` uses `"normal"`. */
  theme?: "dark" | "light";
  /** First character ignition frame in local comp time (default `0`). */
  startFrame?: number;
  /** Frames between consecutive characters (default `0.2`). */
  stagger?: number;
  /** Design-space vertical rise per character in px (default `4`). */
  risePx?: number;
  /** Design-space wide halo blur radius in px (default `12`). */
  wideBlur?: number;
  /** Design-space tight core blur radius in px (default `4`). */
  coreBlur?: number;
  /** Design-space per-character focus blur `[bx, by]` (default `[2, 5]`). */
  charBlur?: Point2D;
  /** Cooling colour stops for the sharp letterform `[hot, warm, mid, final]`. */
  colors?: [ColorValue, ColorValue, ColorValue, ColorValue];
  /** Glow halo colour stops `[ignite, mid, cool, tail]`. */
  glowColors?: [ColorValue, ColorValue, ColorValue, ColorValue];
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
  check?: CheckOverrides;
}

/**
 * Adds a 3-layer cooling thermal typography stack (wide optical halo, tight
 * core bloom, and sharp letterform) with polarity-safe blend modes.
 */
export function thermalText(
  comp: CompBuilder,
  opts: ThermalTextOptions,
): { wideId: string; coreId: string; textId: string } {
  const theme = opts.theme ?? "dark";
  const t0 = opts.startFrame ?? 0;
  const stagger = opts.stagger ?? 0.2;
  const rise = comp.px(opts.risePx ?? 4);
  const wideBlur = comp.px(opts.wideBlur ?? 12);
  const coreBlur = comp.px(opts.coreBlur ?? 4);
  const charBlur = opts.charBlur ?? [2, 5];
  const glowBlend: BlendMode = theme === "dark" ? "add" : "normal";

  const colors: [ColorValue, ColorValue, ColorValue, ColorValue] =
    opts.colors ??
    (theme === "dark"
      ? ["#EBFFF8", "#4FF0C2", "#1AA882", "#F4F5F7"]
      : ["#42DCFF", "#1892FF", "#1B52F5", "#0A1020"]);

  const glowColors: [ColorValue, ColorValue, ColorValue, ColorValue] =
    opts.glowColors ??
    (theme === "dark"
      ? ["#E6FFF7", "#4FF0C2", "#128C6C", "#04241C"]
      : ["#7FE8FF", "#289CFF", "#1B52F5", "#142442"]);

  const tPeak = roundNum(t0 + 1.3, 2);
  const tCool = roundNum(t0 + 3.8, 2);
  const tTail = roundNum(t0 + 6.4, 2);
  const tEnd = roundNum(t0 + 9.2, 2);

  const shared = {
    text: opts.text,
    fontFamily: opts.fontFamily ?? "Inter Variable",
    fontSize: opts.fontSize,
    weight: opts.weight ?? 600,
    at: opts.at,
    position: opts.position,
    anchor: opts.anchor,
    align: opts.align,
    tracking: opts.tracking ?? "auto",
    leading: opts.leading,
    style: opts.style,
    parent: opts.parent,
    span: opts.span,
    offset: opts.offset,
  };

  const wideId = `${opts.id}-glow-wide`;
  const coreId = `${opts.id}-glow-core`;
  const glowCheck: CheckOverrides = {
    ...(opts.check ?? {}),
    overlap: "intended",
    contrast: "intended",
    text_hold: "intended",
  };

  comp.text({
    ...shared,
    id: wideId,
    fill: colors[3],
    blend: glowBlend,
    fx: [{ "gaussian-blur": wideBlur }],
    check: glowCheck,
    animate: [
      {
        animator: [{ range: "char" }],
        by: "char",
        order: "first",
        stagger,
        anim: {
          opacity: [
            [t0, 0, "out-cubic"],
            [tPeak, theme === "dark" ? 0.8 : 0.45, "in-out-sine"],
            [tCool, theme === "dark" ? 0.38 : 0.2, "in-out-sine"],
            [tTail, 0.08, "out-cubic"],
            [tEnd, 0],
          ],
          fill: [
            [t0, glowColors[0], "out-cubic"],
            [tPeak, glowColors[1], "in-out-sine"],
            [tCool, glowColors[2], "in-out-sine"],
            [tEnd, glowColors[3]],
          ],
        },
      },
    ],
  });

  comp.text({
    ...shared,
    id: coreId,
    fill: colors[3],
    blend: glowBlend,
    fx: [{ "gaussian-blur": coreBlur }],
    check: glowCheck,
    animate: [
      {
        animator: [{ range: "char" }],
        by: "char",
        order: "first",
        stagger,
        anim: {
          opacity: [
            [t0, 0, "out-cubic"],
            [tPeak, theme === "dark" ? 0.95 : 0.55, "in-out-sine"],
            [tCool, theme === "dark" ? 0.48 : 0.24, "in-out-sine"],
            [tTail, 0.1, "out-cubic"],
            [tEnd, 0],
          ],
          fill: [
            [t0, glowColors[0], "out-cubic"],
            [tPeak, glowColors[1], "in-out-sine"],
            [tCool, glowColors[2], "in-out-sine"],
            [tEnd, glowColors[3]],
          ],
        },
      },
    ],
  });

  comp.text({
    ...shared,
    id: opts.id,
    fill: colors[3],
    check: opts.check,
    animate: [
      {
        animator: [{ range: "char" }],
        by: "char",
        order: "first",
        stagger,
        anim: {
          opacity: [
            [t0, 0, CURVES.expoSnap],
            [tPeak, 1],
          ],
          y: [
            [t0, rise, CURVES.expoSnap],
            [tCool, 0],
          ],
          blur: [
            [t0, comp.pt(charBlur[0], charBlur[1]), "out-cubic"],
            [tCool, [0, 0]],
          ],
          fill: [
            [t0, colors[0], "out-cubic"],
            [tPeak, colors[1], "in-out-sine"],
            [tCool, colors[2], "in-out-sine"],
            [tEnd, colors[3]],
          ],
        },
      },
    ],
  });

  return { wideId, coreId, textId: opts.id };
}

/** Options for `opticalRim(...)`. */
export interface OpticalRimOptions {
  idPrefix: string;
  /** SVG path `d` string (already scaled if built with `comp.scaler`). */
  path: string;
  /** Optional shifted path for the warm bounce pass (defaults to `path` offset +2px). */
  bouncePath?: string;
  /** Five-pass colour ladder `[deep, mid, warmBounce, platinum, core]`. */
  colors?: [ColorValue, ColorValue, ColorValue, ColorValue, ColorValue];
  /** Blend mode for all 5 passes (default `"add"`). */
  blend?: BlendMode;
  /** Optional intensity multiplier applied to every pass's opacity (default `1`). */
  intensity?: number;
  matte?: string;
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
  check?: CheckOverrides;
}

/**
 * Stacks the 5-layer exponential optical rim bloom on a single path
 * (`w=24/blur=120`, `w=10/blur=36`, `w=4.5/blur=14`, `w=3/blur=6.5`,
 * `w=1.35/blur=0.7`), replacing flat neon strokes.
 */
export function opticalRim(comp: CompBuilder, opts: OpticalRimOptions): string[] {
  const colors: [ColorValue, ColorValue, ColorValue, ColorValue, ColorValue] =
    opts.colors ?? ["#2A64D8", "#8AB8FF", "#FFE6CF", "#EBF3FF", "#FFFFFF"];
  const blend = opts.blend ?? "add";
  const gain = opts.intensity ?? 1;

  const passes: Array<{
    suffix: string;
    color: ColorValue;
    width: number;
    blur: number;
    opacity: number;
    shift: Point2D;
    path: string;
  }> = [
    { suffix: "r1", color: colors[0], width: 24, blur: 120, opacity: 0.28, shift: [0, 0], path: opts.path },
    { suffix: "r2", color: colors[1], width: 10, blur: 36, opacity: 0.5, shift: [0, 0], path: opts.path },
    {
      suffix: "r3",
      color: colors[2],
      width: 4.5,
      blur: 14,
      opacity: 0.24,
      shift: opts.bouncePath ? [0, 0] : [2, 2],
      path: opts.bouncePath ?? opts.path,
    },
    { suffix: "r4", color: colors[3], width: 3.0, blur: 6.5, opacity: 0.85, shift: [0, 0], path: opts.path },
    { suffix: "r5", color: colors[4], width: 1.35, blur: 0.7, opacity: 1.0, shift: [0, 0], path: opts.path },
  ];

  const ids: string[] = [];
  for (const pass of passes) {
    const id = `${opts.idPrefix}-${pass.suffix}`;
    ids.push(id);
    comp.shapes({
      id,
      anchor: [0, 0],
      position: pass.shift,
      blend,
      opacity: roundNum(Math.min(1, pass.opacity * gain), 3),
      matte: opts.matte,
      parent: opts.parent,
      span: opts.span,
      offset: opts.offset,
      check: {
        offscreen: "intended",
        unsafe: "intended",
        ...(opts.check ?? {}),
      },
      shapes: [
        { path: pass.path },
        {
          stroke: pass.color,
          width: comp.px(pass.width),
          cap: "round",
          join: "round",
        },
      ],
      fx: [{ "gaussian-blur": comp.px(pass.blur) }],
    });
  }
  return ids;
}

/** Options for `odometer(...)`. */
export interface OdometerOptions {
  id: string;
  /** Target display text (e.g. `"0.8s"`, `"4,096"`, `"100%"`). Digits roll; symbols hold. */
  value: string;
  /** Design-space centre `[x, y]`. */
  center: Point2D;
  /** Design-space font size in px (default `120`). */
  fontSize?: number;
  fontFamily?: string;
  weight?: number | string;
  fill?: ColorValue;
  /** Design-space horizontal advance per slot (default `fontSize * 0.62`). */
  slotWidth?: number;
  /** Design-space vertical step between stacked digits (default `fontSize * 1.28`). */
  leading?: number;
  /** Start frame of the roll in local comp time (default `0`). */
  startFrame?: number;
  /** Duration of the first digit's roll in frames (default `14`). */
  rollFrames?: number;
  /** Extra settle stagger per column in frames (default `2`). */
  columnStagger?: number;
  /** Number of extra steps each digit rolls through before landing (default `5`). */
  steps?: number;
  curve?: CurveSpec;
  mblur?: boolean;
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
  check?: CheckOverrides;
}

/**
 * Builds a slot-rolling multi-digit odometer clipped by a horizontal slit matte
 * with staggered settle frames per digit column.
 */
export function odometer(
  comp: CompBuilder,
  opts: OdometerOptions,
): { matteId: string; layerIds: string[] } {
  const fontSize = opts.fontSize ?? 120;
  const fontFamily = opts.fontFamily ?? "Inter Variable";
  const weight = opts.weight ?? 700;
  const fill = opts.fill ?? "#F4F5F7";
  const leading = opts.leading ?? roundNum(fontSize * 1.28, 2);
  const slotWidth = opts.slotWidth ?? roundNum(fontSize * 0.62, 2);
  const startFrame = opts.startFrame ?? 0;
  const rollFrames = opts.rollFrames ?? 14;
  const columnStagger = opts.columnStagger ?? 2;
  const rollSteps = Math.max(2, opts.steps ?? 5);
  const curve = opts.curve ?? CURVES.expoSnap;

  const chars = [...opts.value];
  const charWidths = chars.map((ch) =>
    /^[.,:']$/.test(ch) ? roundNum(slotWidth * 0.42, 2) : slotWidth,
  );
  const totalWidth = roundNum(
    charWidths.reduce((acc, w) => acc + w, 0),
    2,
  );
  const leftEdge = opts.center[0] - totalWidth / 2;
  const cy = opts.center[1];

  const matteId = `${opts.id}-slit`;
  const slitW = roundNum(totalWidth + slotWidth * 0.8, 2);
  const slitH = roundNum(leading * 0.92, 2);

  comp.shapes({
    id: matteId,
    hidden: true,
    position: [opts.center[0], cy],
    parent: opts.parent,
    span: opts.span,
    offset: opts.offset,
    shapes: [{ rect: comp.pt(slitW, slitH) }, { fill: "#FFFFFF" }],
  });

  const layerIds: string[] = [];
  let digitCol = 0;
  let cursorX = leftEdge;

  for (let i = 0; i < chars.length; i++) {
    const ch = chars[i]!;
    const cw = charWidths[i]!;
    const colX = roundNum(cursorX + cw / 2, 2);
    cursorX += cw;
    const id = `${opts.id}-c${i}`;
    layerIds.push(id);

    if (/^[0-9]$/.test(ch)) {
      const targetDigit = Number(ch);
      const stripDigits: number[] = [];
      for (let k = rollSteps; k >= 0; k--) {
        stripDigits.push(((targetDigit - k) % 10 + 10) % 10);
      }
      const nLines = stripDigits.length;
      // Box centre sits on the middle line: shift down to show row 0 at start,
      // then travel up to show the final row `(nLines - 1)` at centre `cy`.
      const halfSpan = ((nLines - 1) * leading) / 2;
      const startY = roundNum(cy + halfSpan, 2);
      const endY = roundNum(cy - halfSpan, 2);
      const endFrame = roundNum(startFrame + rollFrames + digitCol * columnStagger, 2);
      digitCol++;

      comp.text({
        id,
        text: stripDigits.join("\n"),
        fontFamily,
        fontSize,
        weight,
        fill,
        align: "center",
        leading,
        tracking: proportionalTracking(fontSize),
        position: [colX, endY],
        matte: matteId,
        mblur: opts.mblur ?? true,
        parent: opts.parent,
        span: opts.span,
        offset: opts.offset,
        check: {
          unsafe: "intended",
          offscreen: "intended",
          overlap: "intended",
          text_hold: "intended",
          ...(opts.check ?? {}),
        },
        anim: {
          y: [
            [startFrame, comp.px(startY), curve],
            [endFrame, comp.px(endY)],
          ],
        },
      });
    } else {
      comp.text({
        id,
        text: ch,
        fontFamily,
        fontSize,
        weight,
        fill,
        align: "center",
        position: [colX, cy],
        matte: matteId,
        parent: opts.parent,
        span: opts.span,
        offset: opts.offset,
        check: {
          overlap: "intended",
          text_hold: "intended",
          ...(opts.check ?? {}),
        },
      });
    }
  }

  return { matteId, layerIds };
}

/** Options for `wipeMatte(...)`. */
export interface WipeMatteOptions {
  id: string;
  direction: "left" | "right" | "top" | "bottom";
  /** Design-space box `[w, h]` (defaults to full comp dimensions). */
  size?: Point2D;
  /** Design-space box centre `[cx, cy]` (defaults to comp centre). */
  center?: Point2D;
  startFrame: number;
  durFrames: number;
  curve?: CurveSpec;
  mblur?: boolean;
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
}

/**
 * Creates a hidden edge-anchored wipe matte (`anchor` locked to the leading
 * edge) so revealed layers open cleanly without anchor math mistakes.
 */
export function wipeMatte(comp: CompBuilder, opts: WipeMatteOptions): string {
  const w = opts.size?.[0] ?? comp.scaler.designWidth;
  const h = opts.size?.[1] ?? comp.scaler.designHeight;
  const cx = opts.center?.[0] ?? comp.scaler.designWidth / 2;
  const cy = opts.center?.[1] ?? comp.scaler.designHeight / 2;
  const curve = opts.curve ?? CURVES.opticalGlide;
  const t0 = opts.startFrame;
  const t1 = roundNum(t0 + opts.durFrames, 2);

  let anchor: Point2D;
  let position: Point2D;
  let anim: AnimMap;

  switch (opts.direction) {
    case "left":
      anchor = [-w / 2, 0];
      position = [cx - w / 2, cy];
      anim = { "scale-x": [[t0, 0, curve], [t1, 1]] };
      break;
    case "right":
      anchor = [w / 2, 0];
      position = [cx + w / 2, cy];
      anim = { "scale-x": [[t0, 0, curve], [t1, 1]] };
      break;
    case "top":
      anchor = [0, -h / 2];
      position = [cx, cy - h / 2];
      anim = { "scale-y": [[t0, 0, curve], [t1, 1]] };
      break;
    case "bottom":
      anchor = [0, h / 2];
      position = [cx, cy + h / 2];
      anim = { "scale-y": [[t0, 0, curve], [t1, 1]] };
      break;
  }

  comp.shapes({
    id: opts.id,
    hidden: true,
    anchor,
    position,
    parent: opts.parent,
    span: opts.span,
    offset: opts.offset,
    shapes: [{ rect: comp.pt(w, h) }, { fill: "#FFFFFF" }],
    anim,
  });
  return opts.id;
}

/** Options for `progressBar(...)`. */
export interface ProgressBarOptions {
  id: string;
  /** Design-space centre `[cx, cy]`. */
  center: Point2D;
  /** Design-space bar width and height `[w, h]`. */
  w: number;
  h: number;
  radius?: number;
  fill: ColorValue;
  trackFill?: ColorValue;
  startFrame: number;
  durFrames: number;
  from?: number;
  to?: number;
  curve?: CurveSpec;
  mblur?: boolean;
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
  check?: CheckOverrides;
}

/**
 * Adds a left-anchored growing progress bar (`rect` layers span `[0..w, 0..h]`,
 * so `anchor: [0, h/2]` pins the left edge at `cx - w/2`) with an optional
 * background track.
 */
export function progressBar(
  comp: CompBuilder,
  opts: ProgressBarOptions,
): { trackId?: string; fillId: string } {
  const [cx, cy] = opts.center;
  const curve = opts.curve ?? CURVES.opticalGlide;
  const from = opts.from ?? 0;
  const to = opts.to ?? 1;
  const t0 = opts.startFrame;
  const t1 = roundNum(t0 + opts.durFrames, 2);

  let trackId: string | undefined;
  if (opts.trackFill) {
    trackId = `${opts.id}-track`;
    comp.rect({
      id: trackId,
      w: opts.w,
      h: opts.h,
      radius: opts.radius,
      fill: opts.trackFill,
      position: [cx, cy],
      parent: opts.parent,
      span: opts.span,
      offset: opts.offset,
      check: opts.check,
    });
  }

  comp.rect({
    id: opts.id,
    w: opts.w,
    h: opts.h,
    radius: opts.radius,
    fill: opts.fill,
    anchor: [0, roundNum(opts.h / 2, 2)],
    position: [roundNum(cx - opts.w / 2, 2), cy],
    mblur: opts.mblur ?? true,
    parent: opts.parent,
    span: opts.span,
    offset: opts.offset,
    check: opts.check,
    anim: {
      "scale-x": [
        [t0, from, curve],
        [t1, to],
      ],
    },
  });

  return { trackId, fillId: opts.id };
}

/** Options for `waveform(...)`. */
export interface WaveformOptions {
  idPrefix: string;
  count: number;
  center: Point2D;
  width: number;
  maxHeight: number;
  barWidth?: number;
  radius?: number;
  unplayedColor: ColorValue;
  playedColor: ColorValue;
  playStart: number;
  playEnd: number;
  /** Optional normalised amplitudes `[0.1..1]` per bar; generated deterministically if omitted. */
  amplitudes?: number[];
  /** Seed for deterministic amplitude generation (default `7`). */
  seed?: number;
  parent?: string;
  span?: SpanValue;
  offset?: TimeValue;
  check?: CheckOverrides;
}

/**
 * Builds a dual-layer unplayed/played waveform meter whose bars crossfade
 * opacity smoothly over `1.2f` as the playhead sweeps across.
 */
export function waveform(comp: CompBuilder, opts: WaveformOptions): string[] {
  const count = opts.count;
  if (count < 1) {
    throw new RangeError(`waveform count must be >= 1, got ${count}`);
  }
  const [cx, cy] = opts.center;
  const step = count === 1 ? 0 : opts.width / (count - 1);
  const left = cx - opts.width / 2;
  const barWidth = opts.barWidth ?? Math.max(3, roundNum(step * 0.45, 2));
  const radius = opts.radius ?? roundNum(barWidth / 2, 2);
  const seed = opts.seed ?? 7;
  const playSpan = Math.max(1, opts.playEnd - opts.playStart);

  const ids: string[] = [];
  for (let i = 0; i < count; i++) {
    const amp =
      opts.amplitudes?.[i] ??
      roundNum(
        0.22 +
          0.78 *
            Math.abs(
              Math.sin((i + 1) * 0.63 + seed) * Math.cos(i * 0.29 + seed * 0.5),
            ),
        3,
      );
    const barH = Math.max(barWidth, roundNum(opts.maxHeight * amp, 2));
    const bx = roundNum(left + i * step, 2);
    const hit = roundNum(opts.playStart + (i / Math.max(1, count - 1)) * playSpan, 2);
    const fadeEnd = roundNum(hit + 1.2, 2);

    const baseId = `${opts.idPrefix}-u${i}`;
    const playedId = `${opts.idPrefix}-p${i}`;
    ids.push(baseId, playedId);

    comp.rect({
      id: baseId,
      w: barWidth,
      h: barH,
      radius,
      fill: opts.unplayedColor,
      position: [bx, cy],
      parent: opts.parent,
      span: opts.span,
      offset: opts.offset,
      check: opts.check,
    });

    comp.rect({
      id: playedId,
      w: barWidth,
      h: barH,
      radius,
      fill: opts.playedColor,
      position: [bx, cy],
      parent: opts.parent,
      span: opts.span,
      offset: opts.offset,
      check: opts.check,
      anim: {
        opacity: [
          [hit, 0, "out-cubic"],
          [fadeEnd, 1],
        ],
      },
    });
  }
  return ids;
}

/** Options for `contrastScrim(...)`. */
export interface ContrastScrimOptions {
  id?: string;
  color?: ColorValue;
  opacity?: number;
  /** Optional vertical or horizontal gradient fade instead of a flat fill. */
  gradient?: {
    from: ColorValue;
    fromOpacity?: number;
    to: ColorValue;
    toOpacity?: number;
    direction?: "vertical" | "horizontal";
  };
  span?: SpanValue;
  offset?: TimeValue;
  anim?: AnimMap;
}

/**
 * Adds a full-frame readability scrim behind typography over live footage or
 * bright backgrounds, pre-marked for intentional canvas bleed.
 */
export function contrastScrim(
  comp: CompBuilder,
  opts: ContrastScrimOptions = {},
): string {
  const id = opts.id ?? "scrim";
  const w = comp.scaler.designWidth;
  const h = comp.scaler.designHeight;
  const bleed: CheckOverrides = { offscreen: "intended", unsafe: "intended" };

  if (opts.gradient) {
    const dir = opts.gradient.direction ?? "vertical";
    const start: Point2D =
      dir === "vertical" ? [0, -comp.px(h / 2)] : [-comp.px(w / 2), 0];
    const end: Point2D =
      dir === "vertical" ? [0, comp.px(h / 2)] : [comp.px(w / 2), 0];
    comp.shapes({
      id,
      at: "center center",
      opacity: opts.opacity,
      span: opts.span,
      offset: opts.offset,
      anim: opts.anim,
      check: bleed,
      shapes: [
        { rect: comp.pt(w, h) },
        {
          "gradient-fill": [
            {
              stop: opts.gradient.from,
              opacity: opts.gradient.fromOpacity ?? 0,
              offset: 0,
            },
            {
              stop: opts.gradient.to,
              opacity: opts.gradient.toOpacity ?? 0.52,
              offset: 1,
            },
          ],
          type: "linear",
          start,
          end,
        },
      ],
    });
    return id;
  }

  comp.rect({
    id,
    w,
    h,
    fill: opts.color ?? "#030508",
    opacity: opts.opacity ?? 0.44,
    at: "center center",
    span: opts.span,
    offset: opts.offset,
    anim: opts.anim,
    check: bleed,
  });
  return id;
}

/** Options for `filmGrain(...)`. */
export interface FilmGrainOptions {
  id?: string;
  amount?: number;
  size?: number;
  softness?: number;
  chroma?: number;
  shadows?: number;
  highlights?: number;
  rate?: number;
  seed?: number;
  span?: SpanValue;
  offset?: TimeValue;
}

/** Adds a subtle calibrated film grain adjustment layer across the canvas. */
export function filmGrain(comp: CompBuilder, opts: FilmGrainOptions = {}): string {
  const id = opts.id ?? "grain";
  comp.adjust({
    id,
    span: opts.span,
    offset: opts.offset,
    check: { offscreen: "intended", unsafe: "intended" },
    fx: [
      {
        grain: opts.amount ?? 0.011,
        size: opts.size ?? 1.1,
        softness: opts.softness ?? 0.5,
        chroma: opts.chroma ?? 0.05,
        shadows: opts.shadows ?? 0.6,
        highlights: opts.highlights ?? 0.2,
        rate: opts.rate ?? comp.fps,
        seed: opts.seed ?? 56,
      },
    ],
  });
  return id;
}

/** Options for `irisBloom(...)`. */
export interface IrisBloomOptions {
  idPrefix: string;
  startFrame: number;
  durFrames?: number;
  center?: Point2D;
  fillColor: ColorValue;
  ringColor?: ColorValue;
  radius?: number;
  span?: SpanValue;
  offset?: TimeValue;
}

/**
 * Adds an electric radial iris bloom + expanding shock ring for clean
 * dark/light polarity flips without fade-to-black pauses.
 */
export function irisBloom(
  comp: CompBuilder,
  opts: IrisBloomOptions,
): { irisId: string; ringId?: string } {
  const t0 = opts.startFrame;
  const dur = opts.durFrames ?? 5;
  const t1 = roundNum(t0 + dur, 2);
  const diameter = opts.radius ? opts.radius * 2 : 1080;
  const pos: Point2D = opts.center ?? [
    comp.scaler.designWidth / 2,
    comp.scaler.designHeight / 2,
  ];
  const curve = "cubic(.52,0,.88,1)";
  const irisId = `${opts.idPrefix}-iris`;

  comp.shapes({
    id: irisId,
    position: pos,
    span: opts.span,
    offset: opts.offset,
    mblur: true,
    check: { offscreen: "intended", unsafe: "intended" },
    shapes: [
      { ellipse: comp.pt(diameter, diameter) },
      {
        "gradient-fill": [
          { stop: opts.fillColor, offset: 0 },
          { stop: opts.fillColor, offset: 0.78 },
          { stop: opts.fillColor, opacity: 0, offset: 1 },
        ],
        type: "radial",
        start: [0, 0],
        end: [comp.px(diameter / 2), 0],
      },
    ],
    anim: {
      scale: [
        [t0, 0.04, curve],
        [t1, 2.45],
      ],
    },
  });

  if (!opts.ringColor) {
    return { irisId };
  }

  const ringId = `${opts.idPrefix}-ring`;
  comp.shapes({
    id: ringId,
    position: pos,
    blend: "add",
    span: opts.span,
    offset: opts.offset,
    mblur: true,
    check: { offscreen: "intended", unsafe: "intended" },
    shapes: [
      { ellipse: comp.pt(diameter, diameter) },
      { stroke: opts.ringColor, width: comp.px(5) },
    ],
    anim: {
      scale: [
        [t0, 0.06, curve],
        [t1, 2.55],
      ],
      opacity: [
        [t0, 0.9, "out-cubic"],
        [t1, 0],
      ],
    },
  });

  return { irisId, ringId };
}

/**
 * Generates paired `opacity` and `gaussian-blur` `blurriness` tracks for an
 * optical defocus crossfade (`in` unblurs, `out` defocuses).
 */
export function defocusEnvelope(opts: {
  inStart: number;
  inDur?: number;
  outStart?: number;
  outDur?: number;
  inBlurPx?: number;
  outBlurPx?: number;
  scale?: number;
}): {
  opacity: KeyframeTuple<number>[];
  blurriness: KeyframeTuple<number>[];
} {
  const s = opts.scale ?? 1;
  const inDur = opts.inDur ?? 5;
  const inEnd = roundNum(opts.inStart + inDur, 2);
  const inBlur = roundNum((opts.inBlurPx ?? 16) * s, 2);

  const opacity: KeyframeTuple<number>[] = [
    [opts.inStart, 0, CURVES.fadeIn],
    [inEnd, 1],
  ];
  const blurriness: KeyframeTuple<number>[] = [
    [opts.inStart, inBlur, CURVES.fadeIn],
    [inEnd, 0],
  ];

  if (opts.outStart !== undefined) {
    const outDur = opts.outDur ?? 5;
    const outEnd = roundNum(opts.outStart + outDur, 2);
    const outBlur = roundNum((opts.outBlurPx ?? 18) * s, 2);
    opacity.push([opts.outStart, 1, CURVES.fadeOut], [outEnd, 0]);
    blurriness.push([opts.outStart, 0, CURVES.fadeOut], [outEnd, outBlur]);
  }

  return { opacity, blurriness };
}

/**
 * Samples per-frame `{ x, y, scale }` keyframe tracks along the asymmetric
 * `12f` whip-glide speed graph with a curved vertical arc and mid-flight zoom dip.
 */
export function whipGlideKeyframes(opts: {
  startFrame: number;
  durFrames?: number;
  from: Point2D;
  to: Point2D;
  /** Design-space vertical arc height in px (default `-84`). */
  arcY?: number;
  /** Peak mid-glide zoom dip subtracted from `1.0` (default `0.21`). */
  zoomDip?: number;
  scale?: number;
}): {
  x: KeyframeTuple<number>[];
  y: KeyframeTuple<number>[];
  scale: KeyframeTuple<number>[];
} {
  const dur = Math.max(2, Math.round(opts.durFrames ?? 12));
  const arcY = opts.arcY ?? -84;
  const zoomDip = opts.zoomDip ?? 0.21;
  const s = opts.scale ?? 1;

  const xKeys: KeyframeTuple<number>[] = [];
  const yKeys: KeyframeTuple<number>[] = [];
  const scaleKeys: KeyframeTuple<number>[] = [];

  for (let i = 0; i <= dur; i++) {
    const frame = opts.startFrame + i;
    const u = i / dur;
    const p = whipProgress(u);
    const sinArc = Math.sin(Math.PI * u);
    const x = (opts.from[0] + (opts.to[0] - opts.from[0]) * p) * s;
    const y = (opts.from[1] + (opts.to[1] - opts.from[1]) * p + arcY * sinArc) * s;
    const zScale = 1 - zoomDip * Math.pow(Math.max(0, sinArc), 0.85);

    xKeys.push([frame, roundNum(x, 2)]);
    yKeys.push([frame, roundNum(y, 2)]);
    scaleKeys.push([frame, roundNum(zScale, 4)]);
  }

  return { x: xKeys, y: yKeys, scale: scaleKeys };
}
