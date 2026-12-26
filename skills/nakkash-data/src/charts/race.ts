/** A ranking over time: bars that change places as their values cross. */

import type { ShapeItem } from "@nakkash/sdk";
import { clean, path, range, roundTo, sum } from "../format.ts";
import { digit, type Line, numbers } from "../numbers.ts";
import { type Drawing, headline, LEFT, RIGHT, text } from "../page.ts";
import {
  BadData, checkRows, decimals, label, number, type Options, type Sheet, someValue, unique, written,
} from "../table.ts";
import { at, bake, keys, mapped, type Point, type Track } from "../tracks.ts";
import { figureWidth, fit, mix, on, rgb, shorten, width } from "../type.ts";

const COLOURS = ["#8DBF5A", "#F0607F", "#FFA62B", "#6B3E2E", "#8E5AA8", "#2FA7A0", "#F4C542", "#D94A3A", "#5B7FC7", "#C98F5E"];

interface Results {
  names: string[];
  times: string[];
  /** The value of each runner at each time. */
  table: number[][];
}

function read({ columns, rows }: Sheet): Results {
  const names = columns.slice(1);
  if (names.length < 2) {
    throw new BadData(`race takes a time column and one column for each runner; this table has ${columns.length} column(s)`);
  }
  if (names.length > 10) {
    throw new BadData(`race has room for 10 bars and this table has ${names.length}; keep the 10 largest`);
  }
  checkRows(rows, "race", 12, 2);
  unique(names, "header");
  const blank = names.findIndex((c) => !c.trim());
  if (blank >= 0) throw new BadData(`column ${blank + 2} has no name in the header`);
  const times = rows.map((r, i) => label(r[0], i + 1, columns[0]));
  unique(times, columns[0]);
  if (times.every((t) => /^\d+$/.test(t)) && times.some((t, i) => i > 0 && Number(t) < Number(times[i - 1]))) {
    throw new BadData(`column "${columns[0]}" is out of order; sort the rows from first to last`);
  }
  const table = rows.map((r, i) => r.slice(1).map((c, j) => number(c, i + 1, names[j])));
  someValue(table.flat());
  return { names, times, table };
}

/** The place of each runner at each time: by value; a tie keeps the order before it. */
function ranking(table: number[][]): number[][] {
  let before = table[0].map((_, j) => j);
  return table.map((values) => {
    before = [...before].sort((a, b) => values[b] - values[a]);
    return values.map((_, j) => before.indexOf(j));
  });
}

export function race(sheet: Sheet, o: Options): Drawing {
  const { names, times, table } = read(sheet);
  const n = names.length;
  const runners = range(0, n);
  const flat = table.flat();
  const d = decimals(flat);
  const ground = o.ground || "#FFE1E4";
  const ink = on(ground, ["#4A1626"]);
  const colours = [...(o.colors ? o.colors.split(",") : []), ...COLOURS];
  colours.forEach(rgb);
  const ranks = ranking(table);

  // The frames each row stands still on. A change of leader gets longer.
  const few = times.length <= 7;
  const rest = few ? 10 : 6;
  const stands: Point[] = [[0, 48]];
  for (const i of range(1, times.length)) {
    const newLeader = ranks[i].indexOf(0) !== ranks[i - 1].indexOf(0);
    const f = stands[i - 1][1] + (few ? 56 : 34) + (newLeader ? (few ? 24 : 10) : 0);
    stands.push([f, f + rest]);
  }
  const end = stands[times.length - 1][0];
  const value = runners.map((j): Track =>
    stands
      .flatMap(([a, b], i): Track => [[a, table[i][j]], [b, table[i][j], "in-out-sine"]])
      .slice(1, -1),
  );

  const size = fit(names, 430, 46, 26);
  const shown = names.map((t) => shorten(t, 430, size));
  const x0 = LEFT + Math.max(...shown.map((t) => width(t, size))) + 28;
  const [roof, foot] = [268, 1026];
  const pitch = Math.min((foot - roof) / n, 200);
  const first = roof + (foot - roof - pitch * n) / 2;
  const thick = pitch * 0.8;
  const figure = Math.min(72, Math.floor(thick * 0.62));
  const long = RIGHT - x0 - Math.max(...flat.map((v) => figureWidth(written(v, d), figure))) - 30;
  const top = Math.max(...flat);
  // The frame follows the leader part of the way: it is always from zero, and bars still grow.
  const crown = (f: number) => 0.45 * top + 0.55 * Math.max(...value.map((v) => at(v, f)));
  const far = (j: number, f: number) => (at(value[j], f) / crown(f)) * long;
  const rowY = (place: number) => first + pitch * (place + 0.5);

  /** A runner's way from row to row; it starts where the values cross, so equal bars change places. */
  const moves = runners.map((j): Track => {
    const move: Track = [[0, rowY(ranks[0][j])]];
    for (const i of range(1, times.length)) {
      const [a, b] = [ranks[i - 1][j], ranks[i][j]];
      if (a === b) continue;
      const [t0, t1] = [stands[i - 1][1], stands[i][0]];
      const frames = range(t0, t1 + 1);
      const meet = runners
        .filter((k) => (ranks[i - 1][k] - a) * (ranks[i][k] - b) < 0)
        .map((k) => {
          const apart = frames.map((f) => Math.abs(at(value[j], f) - at(value[k], f)));
          return frames[apart.indexOf(Math.min(...apart))];
        });
      const half = Math.min(20, Math.floor((t1 - t0) / 2));
      const centre = meet.length ? sum(meet) / meet.length : (t0 + t1) / 2;
      const mid = Math.floor(Math.min(Math.max(centre, t0 + half), t1 - half));
      move.push([mid - half, rowY(a), "in-out-cubic"], [mid + half, rowY(b)]);
    }
    return move;
  });
  /** How many places a runner gains on the way: the one that climbs most is drawn in front. */
  const climb = runners.map((j) => sum(ranks.slice(1).map((r, i) => Math.max(ranks[i][j] - r[j], 0))));
  const front = [...runners].sort((a, b) => climb[b] - climb[a]);

  const knots = stands.flat().filter((f) => f <= end);
  const bar = (j: number): ShapeItem => {
    const wide = bake(0, end, (f) => far(j, f), 0.4, knots);
    const round = thick / 2;
    const w = Math.max(wide[0][1], 0.1);
    return {
      group: [
        {
          rect: clean([w + round, thick]),
          position: clean([(w - round) / 2, 0]),
          round: roundTo(round, 1),
          anim: {
            width: keys(mapped(wide, (w) => w + round)),
            x: keys(mapped(wide, (w) => (w - round) / 2)),
          },
        },
        { fill: colours[j] },
      ],
      position: clean([x0, moves[j][0][1]]),
      anim: moves[j].length > 1 ? { y: keys(moves[j]) } : {},
    };
  };

  // Where two bars pass, the words of the one behind go with it.
  const shows = runners.map((j): Track | undefined => {
    const ahead = front.slice(0, front.indexOf(j));
    const reach = Math.max(size, figure) * 0.95;
    const near = range(0, end + 1).map((f): number =>
      ahead.some((k) => Math.abs(at(moves[j], f) - at(moves[k], f)) < reach) ? 1 : 0,
    );
    if (!sum(near)) return undefined;
    const soft = near.map((_, f) => {
      const around = near.slice(Math.max(f - 4, 0), f + 5);
      return Math.max(0, 2 * (1 - sum(around) / around.length) - 1);
    });
    return bake(0, end, (f) => soft[f], 0.05);
  });
  const tags = runners.map((j): Line => ({
    text: shown[j],
    align: "right",
    show: shows[j],
    pos: mapped(moves[j], (y): Point => [x0 - 24, y + size * 0.36]),
  }));
  const counts = runners.map((j): Line => ({
    value: value[j],
    d,
    show: shows[j],
    pos: bake(0, end, (f): Point => [x0 + far(j, f) + 22, at(moves[j], f) + figure * 0.36], 0.5, knots),
  }));

  // The time turns halfway between two rows.
  const flips = [0, ...stands.slice(1).map(([b], i) => Math.floor((stands[i][1] + b) / 2))];
  let when;
  let room;
  if (times.every((t) => /^\d{4}$/.test(t))) {
    when = numbers("when", [{ text: "0000", align: "right", pos: [RIGHT - 16, 201] }], 150, ink, 700, -40);
    const turns = (i: number): Track => flips.map((f, k) => [f, Number(times[k][i]), "hold"]);
    when.animate = [...range(0, 4).map((i) => digit(i, turns(i))), ...when.animate!];
    room = RIGHT - LEFT - 460;
  } else {
    const clock = fit(times, 560, 110, 40);
    const words = flips.map((f, k): [number, string] => [f, times[k]]);
    when = text("when", times[0], RIGHT, 180, clock, ink, 700, { align: "right", anim: { text: words } });
    room = RIGHT - LEFT - Math.max(...times.map((t) => width(t, clock))) - 60;
  }
  const clock = when;
  const head = headline(o, ink, { room, soft: mix(ink, ground, 0.12) });
  const left = roundTo(x0, 1);

  const moments = times.map((t, i): [number, string] => {
    const order = range(0, n).map((place) => ranks[i].indexOf(place));
    const words = order.map((j) => `${names[j]} ${written(table[i][j], d)}`);
    return [i ? stands[i][0] : 0, `${t}: ${words.join(" | ")}`];
  });
  return {
    frames: end + 150,
    ground,
    labels: Object.fromEntries(moments.map(([f], i) => [`row_${i + 1}`, f])),
    moments,
    draw(page) {
      for (const line of head) page.text(line);
      page.shapes({
        id: "bars",
        position: [0, 0],
        shapes: front.map(bar),
        mask: [{ mask: path("M#,0 L1920,0 L1920,1080 L#,1080 Z", [left, left]) }],
      });
      page.text(numbers("names", tags, size, ink, 600));
      page.text(numbers("values", counts, figure, ink));
      page.text(clock);
    },
  };
}
