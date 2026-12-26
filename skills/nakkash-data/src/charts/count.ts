/** A number with the thing it counts, drawn in rows. */

import type { ShapeItem } from "@nakkash/sdk";
import { clean, path, range, roundTo, short, sum } from "../format.ts";
import { numbers } from "../numbers.ts";
import { type Drawing, LEFT, RIGHT, subline, text, W } from "../page.ts";
import { BadData, label, note, number, type Options, type Sheet, written } from "../table.ts";
import type { Track } from "../tracks.ts";
import { fit, mix, on, shorten } from "../type.ts";

interface Look {
  sky: string;
  land: string;
  body: string;
  light: string;
  dark: string;
  /** Its width as a share of its height. */
  wide: number;
  /** The picture `s` px tall, standing on 0, 0. The first item is on top. */
  draw: (s: number, body: string, light: string, dark: string) => ShapeItem[];
}

/** An outline and its paints, in sizes that are shares of `s`. */
function part(s: number, outline: ShapeItem, ...paints: ShapeItem[]): ShapeItem {
  const sized = Object.entries(outline).map(([k, v]) => [
    k,
    Array.isArray(v) ? v.map((x) => (x as number) * s) : typeof v === "number" ? v * s : v,
  ]);
  return { group: [Object.fromEntries(sized) as ShapeItem, ...paints] };
}

/** Path data whose numbers are shares of `s`. */
const scaled = (s: number, d: string): string => d.replace(/-?\d*\.?\d+/g, (n) => short(roundTo(Number(n) * s, 2)));

const LOOKS: Record<string, Look> = {
  tree: {
    sky: "#CBE9F2", land: "#8CC46B", body: "#1F7A4D", light: "#3C9A62", dark: "#6B4A2F", wide: 0.72,
    draw: (s, body, light, dark) => [
      part(s, { ellipse: [0.3, 0.26], position: [-0.1, -0.78] }, { fill: light }),
      part(s, { ellipse: [0.62, 0.66], position: [0, -0.67] }, { fill: body }),
      part(s, { rect: [0.075, 0.42], position: [0, -0.21], round: 0.03 }, { fill: dark }),
    ],
  },
  drop: {
    sky: "#FBE3C8", land: "#F0B98A", body: "#1E7FC2", light: "#8CCBF0", dark: "#0F4F80", wide: 0.72,
    draw: (s, body, light) => [
      part(s, { path: scaled(s, "M-0.17,-0.36 C-0.17,-0.24 -0.1,-0.16 0,-0.14") }, { stroke: light, width: 0.05 * s, cap: "round" }),
      part(s, {
        path: scaled(s, "M0,-1 C0.1,-0.78 0.31,-0.55 0.31,-0.32 C0.31,-0.14 0.17,0 0,0 C-0.17,0 -0.31,-0.14 -0.31,-0.32 C-0.31,-0.55 -0.1,-0.78 0,-1 Z"),
      }, { fill: body }),
    ],
  },
  house: {
    sky: "#FCE08A", land: "#7DB46C", body: "#FFF6E6", light: "#D9482B", dark: "#5A2A1D", wide: 0.96,
    draw: (s, body, light, dark) => [
      part(s, { rect: [0.17, 0.32], position: [0, -0.16], round: 0.03 }, { fill: dark }),
      part(s, { path: scaled(s, "M-0.45,-0.52 L0,-0.95 L0.45,-0.52 Z") }, { fill: light }, { stroke: light, width: 0.06 * s, join: "round" }),
      part(s, { rect: [0.7, 0.56], position: [0, -0.28], round: 0.03 }, { fill: body }),
    ],
  },
  book: {
    sky: "#F7C9BE", land: "#A8462F", body: "#F5E6C8", light: "#C98A2B", dark: "#5C2316", wide: 0.72,
    draw: (s, body, light, dark) => [
      part(s, { rect: [0.34, 0.09], position: [0.03, -0.7], round: 0.02 }, { fill: light }),
      part(s, { rect: [0.08, 0.96], position: [-0.27, -0.48], round: 0.03 }, { fill: dark }),
      part(s, { rect: [0.62, 0.96], position: [0, -0.48], round: 0.05 }, { fill: body }),
    ],
  },
  cup: {
    sky: "#F3D9B8", land: "#8A5636", body: "#FFF8EC", light: "#F0DEC2", dark: "#4A2A18", wide: 1,
    draw: (s, body, light, dark) => [
      part(s, { ellipse: [0.62, 0.13], position: [-0.06, -0.7] }, { fill: dark }),
      part(s, { path: scaled(s, "M-0.4,-0.7 L0.28,-0.7 C0.28,-0.2 0.16,0 -0.06,0 C-0.28,0 -0.4,-0.2 -0.4,-0.7 Z") }, { fill: body }),
      part(s, { ellipse: [0.3, 0.32], position: [0.27, -0.46] }, { stroke: light, width: 0.08 * s }),
    ],
  },
  box: {
    sky: "#CFE3DA", land: "#5F8F7F", body: "#D9A25F", light: "#F2D3A0", dark: "#B97F3E", wide: 0.98,
    draw: (s, body, light, dark) => [
      part(s, { rect: [0.16, 0.3], position: [0, -0.65] }, { fill: light }),
      part(s, { rect: [0.86, 0.2], position: [0, -0.7], round: 0.03 }, { fill: dark }),
      part(s, { rect: [0.8, 0.7], position: [0, -0.35], round: 0.04 }, { fill: body }),
    ],
  },
};

export const ICONS = Object.keys(LOOKS).sort();

/** How many one picture stands for: a round number that gives 24 to 90 pictures and leaves nothing over. */
function eachFor(n: number): number {
  if (n <= 90) return 1;
  const steps = range(0, 12).flatMap((k) => [10, 20, 25, 40, 50].map((s) => s * 10 ** k));
  return steps.find((s) => n % s === 0 && n / s >= 24 && n / s <= 90) ?? steps.find((s) => n / s <= 90)!;
}

/** The largest pictures whose rows, each smaller than the one in front, hold them all. */
function rowsFor(total: number, wide: number, field: number, shrink: number): { size: number; rows: number[] } {
  const room = 520;
  let best = { size: 0, holds: [] as number[] };
  for (const r of range(1, 10)) {
    const depth = sum(range(1, r).map((i) => shrink ** i));
    let size = Math.min(430, room / (1 + 0.5 * depth));
    let holds: number[] = [];
    while (size > 20) {
      holds = range(0, r).map((i) => Math.floor(field / (wide * size * shrink ** i * 1.04)));
      if (sum(holds) >= total) break;
      size *= 0.985;
    }
    if (size > best.size) best = { size, holds };
  }
  const { size, holds } = best;
  const upTo = holds.map((_, i) => roundTo((total * sum(holds.slice(0, i + 1))) / sum(holds)));
  return { size, rows: upTo.map((n, i) => n - (upTo[i - 1] ?? 0)).filter((n) => n) };
}

export function count({ columns, rows }: Sheet, o: Options): Drawing {
  if (columns.length !== 2 || rows.length !== 1) {
    throw new BadData(
      `count takes one row of two cells, what is counted and how many; this table has ${rows.length} rows of ${columns.length} (use bars to compare rows)`,
    );
  }
  const what = label(rows[0][0], 1, columns[0]);
  const n = number(rows[0][1], 1, columns[1]);
  if (!Number.isInteger(n) || n < 1) {
    throw new BadData(`count counts whole things from 1 up, and ${short(n)} is not one`);
  }
  const kind = o.icon || "box";
  const each = Number(o.each || eachFor(n));
  const total = Math.floor(n / each);
  if (!total || total > 400) {
    throw new BadData(
      `${each} for each picture gives ${total} pictures; take --each between ${Math.ceil(n / 400)} and ${n}`,
    );
  }
  if (n % each) {
    note(`${n} is not a multiple of ${each}: ${total} pictures stand for ${written(total * each, 0)}`);
  }
  const look = LOOKS[kind];
  const { land, light, dark, wide } = look;
  const sky = o.ground || look.sky;
  const body = o.accent || look.body;
  const ink = on(sky, [kind === "tree" ? "#16302A" : mix(dark, "#000000", 0.45)]);

  const field = 1700;
  const shrink = 0.84;
  const { size, rows: counts } = rowsFor(total, wide, field, shrink);

  // The rows fill from the front; the number passes through what each row brings.
  const start = 22;
  const pop = 20;
  const length = total < 12 ? 60 : 170;
  const when = (c: number) => start + length * (0.55 * (c / total) + 0.45 * (c / total) ** 2.2);
  const groups: ShapeItem[] = [];
  const track: Track = [[start + 6, 0]];
  let done = 0;
  let y = 1004;
  let s = size;
  counts.forEach((c, r) => {
    s = size * shrink ** r;
    const haze = (0.42 * r) / Math.max(counts.length, 4);
    const [t0, t1] = [when(done), when(done + c)];
    const gap = Math.min(field / c, wide * s * 1.5);
    const picture: ShapeItem = {
      group: [
        ...look.draw(s, mix(body, land, haze), mix(light, land, haze), mix(dark, land, haze)),
        { group: [{ ellipse: [wide * s * 0.95, 0.1 * s] }, { fill: "#000000", opacity: 0.12 }] },
      ],
      anim: { scale: [[roundTo(t0, 2), 0, "out-back"], [roundTo(t0 + pop, 2), 1]] },
    };
    const more: ShapeItem = { repeater: c, position: [roundTo(gap, 2), 0], stagger: roundTo((t1 - t0) / c, 3) };
    const slack = field - gap * (c - 1) - wide * s;
    const aside = (c > 2 ? Math.min(gap / 4, slack / 2) : 0) * (r % 2 ? 1 : -1);
    const x = W / 2 - (gap * (c - 1)) / 2 + aside;
    groups.push({ group: c > 1 ? [picture, more] : [picture], position: clean([x, y]) });
    y -= 0.5 * s * shrink;
    done += c;
    track.push([roundTo(t1) + 6, done < total ? done * each : n]);
  });
  const end = track[track.length - 1][0];
  const horizon = y + 0.18 * s;
  const hill = path(
    "M0,# C420,# 760,# 1080,# C1420,# 1700,# 1920,# L1920,1080 L0,1080 Z",
    [26, -24, -34, -8, 18, 10, -18].map((bump) => horizon + bump),
  );

  const top = horizon - 0.5 * size * shrink ** counts.length;
  const big = fit([written(n, 0)], 1500, Math.min(320, (top - 200) / 1.2), 110);
  const base = 58 + big * 0.97;
  const small = fit([what], RIGHT - LEFT, 62, 34);
  const under = base + big * 0.235 + small * 0.85;
  const sub = subline(o, each > 1 ? `Each ${kind} is ${written(each, 0)}` : "");
  return {
    frames: end + 150,
    ground: sky,
    labels: { landed: end },
    moments: [[end, `${written(n, 0)} ${what}`]],
    draw(page) {
      page.shapes({ id: "land", position: [0, 0], check: { unsafe: "intended" }, shapes: [{ path: hill }, { fill: land }] });
      page.shapes({ id: "field", position: [0, 0], shapes: groups });
      page.text(numbers("number", [{ value: track, pos: [LEFT, base] }], big, ink, 700, -40));
      page.text(text("what", shorten(what, RIGHT - LEFT, small), LEFT, under, small, ink));
      if (sub) page.text(text("source", sub, LEFT, under + 54, fit([sub], 1700, 32, 24), ink, 500));
    },
  };
}
