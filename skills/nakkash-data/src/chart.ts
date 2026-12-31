/** From a table to a chart that a scene, or a beat of a film, can draw. */

import { basename, extname } from "node:path";
import { CompBuilder, Scaler } from "@nakkash/sdk";
import { bars } from "./charts/bars.ts";
import { count, ICONS } from "./charts/count.ts";
import { line } from "./charts/line.ts";
import { pair } from "./charts/pair.ts";
import { race } from "./charts/race.ts";
import { share } from "./charts/share.ts";
import { stairs } from "./charts/stairs.ts";
import { type Drawing, FPS, H, W } from "./page.ts";
import { BadData, note, OPTIONS, type Options, readTable, type Sheet, type Table, withNotes } from "./table.ts";
import { rgb } from "./type.ts";

const CHARTS = { bars, count, line, pair, race, share, stairs };
export type Kind = keyof typeof CHARTS;
export const KINDS = Object.keys(CHARTS) as Kind[];

export interface Chart extends Drawing {
  /** What a person should know: a value rounded, a name cut, no source. */
  notes: string[];
}

/**
 * Makes a chart of a table. In a film at 60 fps, at any `scale`:
 *
 *   const sales = chart("bars", "sales.csv", { title: "May was the best month" });
 *   timeline.beat("sales", { dur: `${sales.frames}f`, bg: sales.ground }, sales.draw);
 */
export function chart(kind: Kind, table: Table, options: Options = {}): Chart {
  const { result, notes } = withNotes(() => {
    if (!(kind in CHARTS)) throw new BadData(`no chart "${kind}"; use one of ${KINDS.join(", ")}`);
    const sheet = readTable(table);
    const o = settle(sheet, options);
    if (o.title || kind === "count") return ready(CHARTS[kind](sheet, o), o);
    if (typeof table !== "string") throw new BadData("no title; say what the numbers show");
    const title = fromFileName(table);
    const drawing = CHARTS[kind](sheet, { ...o, title });
    note(`no title; using "${title}". Say what the numbers show instead`);
    return ready(drawing, o);
  });
  return { ...result, draw: (page) => place(result, page), notes };
}

function ready(drawing: Drawing, o: Options): Drawing {
  if (!o.source) note("no source; say who measured this and when");
  return drawing;
}

/** The options given, over those the table sets. */
function settle(sheet: Sheet, options: Options): Options {
  const known = Object.keys(OPTIONS).sort();
  const unknown = Object.keys(sheet.given).find((k) => !known.includes(k));
  if (unknown !== undefined) {
    throw new BadData(`the table sets "${unknown}", which is not an option; use one of ${known.join(", ")}`);
  }
  const chosen = Object.entries(options).filter(([, v]) => v !== undefined);
  const o: Options = { ...sheet.given, ...Object.fromEntries(chosen) };
  if (o.icon && !ICONS.includes(o.icon)) {
    throw new BadData(`no icon "${o.icon}"; use one of ${ICONS.join(", ")}`);
  }
  if (o.each && !/^0*[1-9]\d*$/.test(String(o.each))) {
    throw new BadData(`each is "${o.each}"; write a whole number from 1`);
  }
  for (const c of [o.ground, o.accent, o.mark]) if (c) rgb(c);
  return o;
}

function fromFileName(path: string): string {
  const name = basename(path, extname(path)).replace(/[-_]/g, " ");
  return name.charAt(0).toUpperCase() + name.slice(1).toLowerCase();
}

/** Draws at 1920x1080, and sizes the whole when the page is larger: `anim` and `shapes` are in plain px. */
function place(drawing: Drawing, page: CompBuilder): void {
  const { scale, designWidth, designHeight } = page.scaler;
  if (page.fps !== FPS || designWidth !== W || designHeight !== H) {
    throw new Error(`a chart is drawn on ${W}x${H} at ${FPS} fps, not ${designWidth}x${designHeight} at ${page.fps}`);
  }
  for (const [name, frame] of Object.entries(drawing.labels)) page.label(name, frame);
  if (scale === 1) {
    drawing.draw(page);
    return;
  }
  const flat = new CompBuilder({ name: page.name, scaler: new Scaler(1, W, H), fps: FPS, dur: `${drawing.frames}f` });
  drawing.draw(flat);
  page.pivot({ id: "chart", position: [0, 0], scale });
  for (const layer of flat.toCompDoc().layers) page.layer({ ...layer, parent: "chart" });
}
