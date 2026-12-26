/** What every chart shares: the page, its margins, the headline and the source. */

import type { CompBuilder, TextLayerOptions } from "@nakkash/sdk";
import { path, roundTo } from "./format.ts";
import type { Options } from "./table.ts";
import { fit, shorten } from "./type.ts";

export const W = 1920;
export const H = 1080;
export const FPS = 60;
export const LEFT = 96;
export const RIGHT = 1824;

/** A chart ready to draw. */
export interface Drawing {
  /** Its length in frames. */
  frames: number;
  /** The colour behind it. */
  ground: string;
  /** Named moments, in frames. */
  labels: Record<string, number>;
  /** What the picture must read, and on which frame. */
  moments: Moment[];
  /** Adds its layers to a page of 1920x1080 at 60 fps. */
  draw: (page: CompBuilder) => void;
}

export type Moment = [frame: number, words: string];

export const span = (from: number, to: number): string => `${from}f-${to}f`;

/** A line of text whose baseline starts, ends or centres at x, y. */
export function text(
  id: string,
  words: string,
  x: number,
  y: number,
  size: number,
  fill: string,
  weight = 600,
  more: Partial<TextLayerOptions> = {},
): TextLayerOptions {
  const tracking = size >= 60 ? -20 : size >= 40 ? -10 : undefined;
  return {
    id,
    text: words,
    fontSize: size,
    weight,
    fill,
    position: [roundTo(x, 1), roundTo(y, 1)],
    anchor: [0, 0],
    tracking,
    ...more,
  };
}

/** The unit and the source on one line, after any `first` words. */
export function subline(o: Options, first = ""): string {
  const unit = o.unit?.trim();
  // "mm" and "kg" stay as they are.
  const starts = unit && [...unit.split(/\s+/)[0]].length > 2;
  const parts = [first, starts ? unit[0].toUpperCase() + unit.slice(1) : unit, o.source];
  return parts
    .filter((p) => p)
    .map((p) => p!.replace(/\.+$/, ""))
    .join(". ");
}

/** The one headline and, under it, the unit and the source. */
export function headline(
  o: Options,
  ink: string,
  { room = RIGHT - LEFT, sub = subline(o), soft = ink }: { room?: number; sub?: string; soft?: string } = {},
): TextLayerOptions[] {
  const y = 158;
  const enter = { in: "rise 36px 26f out-quart" };
  const title = o.title ?? "";
  const size = fit([title], room, 88, 40);
  const out = [text("headline", shorten(title, room, size), LEFT, y, size, ink, 600, enter)];
  if (sub) {
    const small = fit([sub], room, 34, 24);
    out.push(text("source", shorten(sub, room, small), LEFT, y + 34 + small * 0.72, small, soft, 500, enter));
  }
  return out;
}

/** A bar that stands on 0, 0 with two round corners at its top. */
export function roundedTop(w: number, h: number, radius: number): string {
  const r = Math.min(radius, w / 2);
  const k = r * 0.4477;
  return path("M0,0 L0,# C0,# #,# #,# L#,# C#,# #,# #,# L#,0 Z", [
    -(h - r), -(h - k), k, -h, r, -h, w - r, -h, w - k, -h, w, -(h - k), w, -(h - r), w,
  ]);
}
