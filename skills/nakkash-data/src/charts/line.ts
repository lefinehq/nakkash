/** A line that draws while both axes make room for it. */

import type { AnimTrack, ShapeItem } from "@nakkash/sdk";
import { clean, indexOfMax, path, range, roundTo, short, sum, ten } from "../format.ts";
import { type Line, numbers } from "../numbers.ts";
import { type Drawing, H, headline, RIGHT } from "../page.ts";
import { decimals, labelValues, type Options, type Sheet, written } from "../table.ts";
import { bake, ease, keys, mapped, type Point, type Track } from "../tracks.ts";
import { fit, mix, on, width, zeros } from "../type.ts";

/** The smallest of 1, 2, 5, 10 .. that puts at most `most` steps under `top`. */
function niceStep(top: number, most: number): number {
  const unit = ten(Math.floor(Math.log10(top / most)));
  return [1, 2, 5, 10, 20].map((s) => s * unit).find((s) => top / s <= most)!;
}

/** Slopes of a curve through the points that never overshoots them (x one apart). */
function smooth(points: number[]): number[] {
  const d = points.slice(1).map((b, i) => b - points[i]);
  const inner = d.slice(1).map((b, i) => (d[i] * b <= 0 ? 0 : (2 * d[i] * b) / (d[i] + b)));
  return [d[0], ...inner, d[d.length - 1]];
}

/** The cubic from a to b with slopes m and k. */
const cubic = (a: number, b: number, m: number, k: number, t: number): number =>
  a * (1 + 2 * t) * (1 - t) ** 2 + m * t * (1 - t) ** 2 + b * t * t * (3 - 2 * t) + k * t * t * (t - 1);

function curveAt(points: number[], slopes: number[], p: number): number {
  const i = Math.min(Math.floor(p), points.length - 2);
  return cubic(points[i], points[i + 1], slopes[i], slopes[i + 1], p - i);
}

/** The frame at which the line reaches each point: whole frames, so the count is exact on them. */
function pace(n: number, start: number): { reach: number[]; progress: (f: number) => number } {
  const length = Math.min(Math.max(34 * (n - 1), 190), 400);
  const eased = (t: number) => 0.25 * t + 0.75 * ease("in-out-sine", t);
  const reach = [start];
  let f = start;
  for (const i of range(1, n)) {
    while (eased((f - start) / length) < i / (n - 1) - 1e-9) f++;
    reach.push(Math.max(f, reach[i - 1] + 2));
  }
  const speed = reach.slice(1).map((b, i) => 1 / (b - reach[i]));
  const rate = [
    speed[0] * 0.4,
    ...speed.slice(1).map((b, i) => (2 * speed[i] * b) / (speed[i] + b)),
    speed[n - 2] * 0.25,
  ];
  const progress = (f: number) => {
    if (f <= start) return 0;
    const i = range(0, n - 1).find((i) => f <= reach[i + 1]);
    if (i === undefined) return n - 1;
    const h = reach[i + 1] - reach[i];
    return i + cubic(0, 1, rate[i] * h, rate[i + 1] * h, (f - reach[i]) / h);
  };
  return { reach, progress };
}

export function line(sheet: Sheet, o: Options): Drawing {
  const { names, values } = labelValues(sheet, "line", 40, 3);
  const n = names.length;
  const d = decimals(values);
  const top = Math.max(...values);
  const ground = o.ground || "#FFD9C2";
  const accent = o.accent || "#0E7C8B";
  const deep = mix(accent, "#052F3F", 0.45);
  const ink = on(ground, ["#0B3B47"]);
  const slopes = smooth(values);

  const start = 40;
  const { reach, progress } = pace(n, start);
  const end = reach[n - 1];
  const stop = end + 40;

  // What the frame holds: the points so far, and the highest of them with room made ahead of time.
  const [x0, x1, base, roof] = [236, 1580, 930, 316];
  const first = Math.min(2, n - 1);
  const p = range(0, end + 60).map(progress);
  const seen = p.map((q) => (n - 1 <= first ? first : (Math.max(q, 0.01) ** 7 + first ** 7) ** (1 / 7)));
  const floor = Math.max(...values.slice(0, first), top * 0.02) * 0.9;
  let highest = floor;
  const level = p.map((q) => {
    highest = Math.max(highest, ...range(0, 21).map((s) => curveAt(values, slopes, (q * s) / 20)));
    return highest;
  });
  const crown = level.map((v, i) => {
    const near = range(-14, 23).map((j) => level[Math.min(Math.max(i + j, 0), level.length - 1)]);
    return Math.max(sum(near) / near.length, v);
  });
  const sx = (f: number) => (x1 - x0) / seen[f];
  const sy = (f: number) => (base - roof) / crown[f];
  const now = (f: number) => curveAt(values, slopes, p[f]);
  const headX = (f: number) => x0 + p[f] * sx(f);
  const headY = (f: number) => base - now(f) * sy(f);

  // The curve, 100 px to a step and 1000 px high, sized by the two axes.
  const unit = 1000 / top;
  const point = (i: number, v: number) => path("#,#", [i * 100, -v * unit]);
  const pieces = range(0, n - 1).map((i) => {
    const out = point(i + 1 / 3, values[i] + slopes[i] / 3);
    const into = point(i + 2 / 3, values[i + 1] - slopes[i + 1] / 3);
    return ` C${out} ${into} ${point(i + 1, values[i + 1])}`;
  });
  const curve = `M${point(0, values[0])}${pieces.join("")}`;
  const sized = {
    "scale-x": keys(bake(0, stop, (f) => sx(f) / 100, 0.002)),
    "scale-y": keys(bake(0, stop, (f) => sy(f) / unit, 0.0006)),
  };
  const crest: ShapeItem = {
    group: [
      { group: [{ path: curve }], anim: sized },
      { stroke: mix(accent, "#FFFFFF", 0.82), width: 12, join: "round" },
    ],
    position: [x0, base],
  };
  const water: ShapeItem = {
    group: [
      { group: [{ path: `${curve} L${point(n - 1, 0)} L0,0 Z` }], anim: sized },
      {
        "gradient-fill": [{ stop: mix(accent, "#FFFFFF", 0.12) }, { stop: deep, offset: 1 }],
        start: [0, roof - base],
        end: [0, 0],
      },
    ],
    position: [x0, base],
  };
  // Both are cut at the head of the line.
  const cut = (x: number) => {
    const edge = short(roundTo(x - 1, 1));
    return `M0,-200 L${edge},-200 L${edge},1300 L0,1300 Z`;
  };
  const edge = mapped(bake(0, stop, headX, 0.5, reach), cut);

  // Scale lines: the step follows the height of the frame, and its lines ride down as the frame grows.
  const marks: Line[] = [];
  const lines: ShapeItem[] = [];
  const steps = crown.map((c) => niceStep(c, 4.2));
  const under = (s: number) => range(1, Math.floor(Math.max(...crown) / s) + 1).map((i) => roundTo(s * i, 9));
  const ticks = [...new Set([...new Set(steps)].flatMap(under))].sort((a, b) => a - b);
  const tickDecimals = ticks.length ? decimals(ticks) : 0;
  for (const v of ticks) {
    const there = crown.map((c, i): number => {
      const times = v / steps[i];
      return v <= c && Math.abs(times - Math.round(times)) < 1e-6 ? 1 : 0;
    });
    if (sum(there) < 24) continue;
    const soft = there.map((_, i) => {
      const near = there.slice(Math.max(i - 9, 0), i + 10);
      return ease("in-out-quad", sum(near) / near.length);
    });
    const show = bake(0, stop, (f) => soft[f], 0.04);
    const ride = bake(0, stop, (f) => Math.max(base - v * sy(f), roof - 46), 0.4);
    const long = x1 + 60 - x0;
    lines.push({
      group: [{ rect: [long, 2], position: [long / 2, 0] }, { fill: ink, opacity: 0.16 }],
      position: clean([x0, ride[0][1]]),
      anim: { y: keys(ride), opacity: keys(show) },
    });
    marks.push({
      text: written(v, tickDecimals),
      align: "right",
      show,
      pos: mapped(ride, (y): Point => [x0 - 26, y + 10]),
    });
  }
  marks.push({ text: "0", align: "right", pos: [x0 - 26, base - 10] });

  // Labels in equal steps, with both ends labelled where a step does that.
  const tag = 34;
  const widest = Math.max(...names.map((t) => width(t, tag)));
  const least = Math.max(1, Math.ceil((widest + 26) / ((x1 - x0) / (n - 1))));
  const every = range(least, 2 * least + 1).find((e) => (n - 1) % e === 0) ?? least;
  const labelled = (i: number) => (n - 1 - i) % every === 0;
  for (const i of range(0, n).reverse().filter(labelled)) {
    const t = reach[i];
    marks.push({
      text: names[i],
      align: "center",
      fill: on(deep, ["#FFF4EA"]),
      show: i < 1 ? [[0, 1]] : [[Math.max(t - 16, 0), 0, "out-quad"], [t, 1]],
      pos: mapped(bake(0, stop, (f) => x0 + i * sx(f), 0.4), (x): Point => [x, base + 64]),
    });
  }

  const figure = written(top, d);
  const size = fit([zeros(figure)], RIGHT - x1 - 48, 92, 40);
  const counted: Track = bake(start, end, now, top * 0.002, reach);
  const beside = bake(0, stop, (f): Point => [headX(f) + 46, Math.min(headY(f) + 14, base - 22)], 0.5, reach);
  const at = bake(0, stop, (f): Point => [headX(f), headY(f)], 0.4, reach);
  const high = indexOfMax(values);
  const peaked = high < n - 1 && n - 1 - high >= Math.max(1, (n - 1) * 0.12);
  const head = headline(o, ink, { soft: mix(ink, ground, 0.15) });

  return {
    frames: end + 150,
    ground,
    labels: { start, end },
    moments: reach.map((f, i) => [
      f,
      written(values[i], d) + (labelled(i) ? ` at ${names[i]}` : " (its label is left out for room)"),
    ]),
    draw(page) {
      for (const words of head) page.text(words);
      page.shapes({ id: "scale", position: [0, 0], shapes: lines });
      page.shapes({
        id: "water",
        position: [0, 0],
        shapes: [crest, water],
        mask: [{ mask: cut(headX(0)), anim: { path: keys(edge) as AnimTrack } }],
      });
      page.rect({
        id: "floor",
        w: 1920,
        h: H - base,
        at: [960, (H + base) / 2],
        fill: deep,
        check: { unsafe: "intended" },
      });
      page.shapes({
        id: "buoy",
        position: [0, 0],
        shapes: [
          {
            group: [{ ellipse: [22, 22] }, { fill: "#FFFFFF" }, { ellipse: [52, 52] }, { fill: o.mark || "#F2542D" }],
            position: clean([headX(0), headY(0)]),
            anim: { position: keys(at) },
          },
        ],
      });
      page.text(numbers("marks", marks, tag, ink, 500));
      page.text(numbers("value", [{ value: counted, d, pos: beside }], size, ink));
      if (peaked) {
        const t = reach[high] + 22;
        const pos = bake(0, stop, (f): Point => [x0 + high * sx(f), base - top * sy(f) - 26], 0.4);
        const show: Track = [[t, 0, "out-quad"], [t + 16, 1]];
        page.text(numbers("peak", [{ text: figure, align: "center", pos, show }], 48, ink));
      }
    },
  };
}
