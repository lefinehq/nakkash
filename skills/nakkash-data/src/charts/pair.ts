/** Before and after: the second block comes out of the first and falls, or grows, to its value. */

import type { ShapeItem } from "@nakkash/sdk";
import { clean, range } from "../format.ts";
import { type Line, numbers } from "../numbers.ts";
import { type Drawing, headline, LEFT, RIGHT, span, text } from "../page.ts";
import { BadData, decimals, labelValues, type Options, type Sheet, written } from "../table.ts";
import { appear, at, keys, mapped, type Point, type Track } from "../tracks.ts";
import { fit, mix, on, shorten, width, zeros } from "../type.ts";

export function pair(sheet: Sheet, o: Options): Drawing {
  const { columns, rows } = sheet;
  if (rows.length !== 2 || columns.length !== 2) {
    throw new BadData(
      `pair takes two rows, before and after, of a label and a number; this table has ${rows.length} rows of ${columns.length}`,
    );
  }
  const { names, values } = labelValues(sheet, "pair", 2);
  const [a, b] = values;
  if (a === 0) throw new BadData("the first value is 0, so there is no change in percent to state");
  const d = decimals(values);
  const top = Math.max(a, b);
  const less = b < a;
  const ground = o.ground || "#FF9150";
  const first = o.accent || "#8E1F14";
  const second = o.mark || "#FFF0D8";
  const pale = mix(ground, "#FFFFFF", 0.3);
  const ink = on(ground, ["#3A0E08"]);

  const gap = 32;
  const col = (RIGHT - LEFT - gap) / 2;
  const [xa, xb] = [LEFT, LEFT + col + gap];
  const base = 944;
  const room = base - 256;
  const [ha, hb] = [(a / top) * room, (b / top) * room];

  // The first grows; the second slides out of it; then it turns to its own value.
  const rise: Point = [20, 76];
  const across: Point = [100, 142];
  const turn: Point = [150, 224];
  const frames = turn[1] + 170;
  const grown: Track = [[rise[0], 0, "out-cubic"], [rise[1], ha]];
  const turned: Track = [[turn[0], ha, "in-out-cubic"], [turn[1], hb]];

  /** A block whose height follows a track, standing on the base. */
  const block = (x: number, heights: Track, fill: string): ShapeItem => {
    const seen = mapped(heights, (h) => Math.max(h, 0.5));
    const h = seen[0][1];
    return {
      group: [
        {
          rect: clean([col, h]),
          round: 26,
          position: clean([col / 2, -h / 2]),
          anim: { height: keys(seen), y: keys(mapped(seen, (h) => -h / 2)) },
        },
        { fill },
      ],
      position: clean([x, base]),
    };
  };
  const after: ShapeItem = {
    ...block(xa, turned, second),
    anim: { x: keys([[across[0], xa, "in-out-cubic"], [across[1], xb]]) },
  };
  // What was lost, or gained, stays as a paler block behind the smaller one.
  const gone = less ? block(xb, [[0, ha]], pale) : block(xa, turned, pale);

  // A value sits in its block under the top edge, or on top of a block too low to hold it.
  const size = fit([zeros(written(top, d))], col - 72, 230, 80);
  const inside = (h: number) => h >= size * 1.2;
  const over = (x: number, h: number, edge = h): Point => [x + 36, base - h + (inside(edge) ? size * 0.96 : -size * 0.2)];
  const seen = range(rise[0], rise[1] + 1).find((f) => at(grown, f) >= Math.min(size * 1.2, ha))!;
  const before: Line = {
    value: [[rise[0], 0, "out-cubic"], [rise[1], a]],
    d,
    show: appear(seen),
    fill: inside(ha) ? on(first, ["#FFF0D8"]) : ink,
    pos: [[rise[0], over(xa, 0, ha), "out-cubic"], [rise[1], over(xa, ha)]],
  };
  const now: Line = {
    value: [[turn[0], a, "in-out-cubic"], [turn[1], b]],
    d,
    show: appear(turn[0] + 6, 14),
    pos: [[turn[0], over(xb, ha), "in-out-cubic"], [turn[1], over(xb, hb)]],
  };
  const tag = fit(names, col - 20, 52, 28);
  const tags: Line[] = [
    { text: shorten(names[0], col, tag), pos: [xa, base + 66] },
    { text: shorten(names[1], col, tag), pos: [xb, base + 66], show: appear(across[1] - 6, 16) },
  ];

  const change = ((b - a) / a) * 100;
  const places = Math.abs(change - Math.round(change)) < 0.05 || Math.abs(change) >= 100 ? 0 : 1;
  const word = a === b ? "no change" : `${written(Math.abs(change), places)}% ${less ? "less" : "more"}`;
  // The change is said in the pale block, or beside the headline when that is too low.
  const big = Math.max(ha, hb);
  const small = Math.min(ha, hb);
  const free = big - small - (inside(small) ? 0 : size);
  const more = { span: span(turn[1] - 14, frames), in: "fade-up 30px 22f out-cubic" };
  const soft = mix(ink, ground, 0.08);
  let head = headline(o, ink, { soft });
  let say;
  if (free >= 120) {
    const s = Math.min(fit([word], col - 72, 150, 40), Math.floor(free * 0.5));
    const y = base - big + (free - s * 0.73) / 2 + s * 0.73;
    say = text("change", word, (less ? xb : xa) + 36, y, s, on(pale, [ink]), 700, more);
  } else {
    say = text("change", word, RIGHT, 158, 72, ink, 700, { align: "right", ...more });
    head = [headline(o, ink, { room: RIGHT - LEFT - width(word, 72) - 60 })[0], ...head.slice(1)];
  }
  const said = say;

  const [was, is] = values.map((v, i) => `${names[i]} ${written(v, d)}`);
  return {
    frames,
    ground,
    labels: { before: rise[1], after: turn[1] },
    moments: [[rise[1], was], [turn[1], `${was} | ${is} | ${word}`]],
    draw(page) {
      for (const line of head) page.text(line);
      if (a !== b) {
        page.shapes({ id: "gone", position: [0, 0], shapes: [gone], span: span(less ? across[1] : turn[0], frames) });
      }
      page.shapes({ id: "after", position: [0, 0], shapes: [after], span: span(across[0], frames) });
      page.shapes({ id: "before", position: [0, 0], shapes: [block(xa, grown, first)] });
      page.text(numbers("before-value", [before], size, ink));
      page.text(numbers("after-value", [now], size, on(second, [ink])));
      page.text(numbers("names", tags, tag, ink, 600));
      page.text(said);
    },
  };
}
