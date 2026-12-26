/** Stairs whose width is time: every step is one more reached, as wide as the wait for it. */

import type { LayerDoc, ShapeItem, TextLayerOptions } from "@nakkash/sdk";
import { clean, range, roundTo, ten } from "../format.ts";
import { digit, numbers, Sizes } from "../numbers.ts";
import { type Drawing, headline, LEFT, type Moment, RIGHT, span, text } from "../page.ts";
import { BadData, type Cell, checkRows, label, type Options, type Sheet, written } from "../table.ts";
import { appear, keys, mapped, type Track } from "../tracks.ts";
import { figureWidth, fit, mix, on, shorten, wrap, zeros } from "../type.ts";

type Unit = "year" | "day";

/** A year, or a date as 2024-05-31, as a count of years or of days. */
function moment(cell: Cell, row: number, column: string): { unit: Unit; at: number; raw: string } {
  const raw = String(cell ?? "").trim();
  if (/^\d{4}$/.test(raw)) return { unit: "year", at: Number(raw), raw };
  const parts = /^(\d{4})-(\d\d)-(\d\d)$/.exec(raw);
  if (!parts) {
    throw new BadData(`row ${row}, column "${column}" holds "${raw}"; write a year (1998) or a date (1998-05-31)`);
  }
  const day = new Date(`${raw}T00:00:00Z`);
  if (Number.isNaN(day.getTime()) || day.toISOString().slice(0, 10) !== raw || raw.startsWith("0000")) {
    throw new BadData(`row ${row}, column "${column}": ${raw} is not a date`);
  }
  return { unit: "day", at: day.getTime() / 86_400_000, raw };
}

export function stairs({ columns, rows }: Sheet, o: Options): Drawing {
  if (columns.length !== 2) {
    throw new BadData(`stairs takes two columns, what was reached and when; this table has ${columns.length}`);
  }
  checkRows(rows, "stairs", 10, 3);
  const names = rows.map((r, i) => label(r[0], i + 1, columns[0]));
  const dates = rows.map((r, i) => moment(r[1], i + 1, columns[1]));
  const { unit } = dates[0];
  if (dates.some((d) => d.unit !== unit)) {
    throw new BadData(`column "${columns[1]}" mixes years and dates; write all of them one way`);
  }
  const early = dates.findIndex((d, i) => i > 0 && d.at <= dates[i - 1].at);
  if (early > 0) throw new BadData(`row ${early + 1} (${names[early]}) is not later than the row above it`);

  const waits = dates.slice(1).map((d, i) => d.at - dates[i].at);
  const reached = names.slice(1);
  const n = waits.length;
  const whole = dates[n].at - dates[0].at;
  const wide = waits.map((w) => (w / whole) * (RIGHT - LEFT));
  const thin = wide.indexOf(Math.min(...wide));
  if (wide[thin] < 44) {
    throw new BadData(
      `the step to "${reached[thin]}" is ${waits[thin]} ${unit}(s) of ${whole}, too thin to label; drop a row`,
    );
  }
  const ground = o.ground || "#F7B7C5";
  const accent = o.accent || "#7C1C3B";
  const hot = o.mark || "#E8432E";
  const ink = on(ground, ["#4B0F24"]);
  const tones = range(0, n).map((i) => mix(accent, hot, (i / Math.max(n - 1, 1)) ** 1.6));

  const [base, roof, lift] = [1080, 270, 250];
  const rise = (base - lift - roof) / n;
  // The clock runs evenly: a long wait takes long to cross.
  const start = 50;
  const reach = dates.map((d) => start + roundTo(((d.at - dates[0].at) / whole) * 300));
  const end = reach[n];
  const frames = end + 180;

  const shapes: ShapeItem[] = [];
  const figures = new Sizes();
  const tops = new Sizes();
  let x = LEFT;
  range(0, n).forEach((i) => {
    const [t0, t1, w] = [reach[i], reach[i + 1], wide[i]];
    const h = lift + rise * (i + 1);
    const low = h - rise;
    // The floor runs on at the height reached, and steps up when the next is. Each rise is over
    // before the next begins, and the floor after it rises with it.
    const pop = i === n - 1 ? 18 : Math.min(18, reach[i + 2] - t1 - 1);
    const came: Track = i ? [[t0, low - rise, "out-back"], [t0 + Math.min(18, t1 - t0 - 1), low]] : [];
    const tall: Track = [...came, [t1, low, "out-back"], [t1 + pop, h]];
    const run = w - (i < n - 1 ? 3 : 0);
    shapes.push({
      group: [
        {
          rect: [1, 1],
          anim: {
            width: keys([[t0, 0.01], [t1, run]]),
            x: keys([[t0, 0], [t1, run / 2]]),
            height: keys(tall),
            y: keys(mapped(tall, (v) => -v / 2)),
          },
        },
        { fill: tones[i] },
      ],
      position: clean([x, base]),
    });

    const fill = on(tones[i], ["#FFE9E4"], 3.1);
    const wait = String(waits[i]);
    // The wait is set as large as its step is wide, and comes when the step is under it.
    const size = Math.max(26, Math.min(150, fit([zeros(wait)], w - 14, Math.floor(w * 0.5), 26)));
    const under = Math.min(0.5 + figureWidth(wait, size) / 2 / w + 0.04, 1);
    figures.add(size, {
      value: [[t0, 0], [t1, waits[i]]],
      fill,
      align: "center",
      show: appear(Math.min(t0 + Math.ceil((t1 - t0) * under), t1 - 4)),
      pos: [x + w / 2, base - 106],
    });
    let tag = 56;
    while (tag > 26 && !wrap(reached[i], w - 20, tag, 2)) tag--;
    const lines = wrap(reached[i], w - 20, tag, 2) ?? [shorten(reached[i], w - 14, tag)];
    lines.forEach((line, k) =>
      tops.add(tag, {
        text: line,
        align: "center",
        fill,
        pos: [x + w / 2, base - h + 22 + tag * (0.76 + 1.1 * k)],
        show: [[t1 + 8, 0, "out-quad"], [t1 + 20, 1]],
      }),
    );
    x += w;
  });

  let clock: TextLayerOptions;
  if (unit === "year") {
    // A year has no comma, so its four digits turn by themselves.
    const turned = (year: number, i: number) => roundTo((year + 0.5) / ten(3 - i) - 0.5, 9);
    const turns = (i: number): Track => [[start, turned(dates[0].at, i)], [end, turned(dates[n].at, i)]];
    clock = text("clock", "0000", LEFT, 486, 290, ink, 700, {
      tracking: -40,
      style: { kerning: "none" },
      animate: range(0, 4).map((i) => digit(i, turns(i), true)),
    });
  } else {
    const words = dates.map((d, i): [number, string] => [i ? reach[i] : 0, d.raw]);
    clock = text("clock", dates[0].raw, LEFT, 400, 150, ink, 700, { anim: { text: words } });
  }
  // As a plain layer, since a text layer keeps 2 decimals of a position and the wait above it has 4.
  const units: LayerDoc = {
    id: "unit",
    text: `${unit}s`,
    font: "Inter Variable 38 600",
    fill: on(tones[0], ["#FFE9E4"]),
    position: clean([LEFT + wide[0] / 2, base - 64]),
    anchor: [0, 0],
    style: { align: "center" },
    span: span(reach[0] + roundTo((reach[1] - reach[0]) * 0.72), frames),
    in: "fade 14f out-quad",
  };
  const head = headline(o, ink, { soft: mix(ink, ground, 0.1) });

  const waited = waits.map((w, i): Moment => [reach[i + 1], `${dates[i + 1].raw}, after ${written(w, 0)} ${unit}s`]);
  return {
    frames,
    ground,
    labels: { start, end },
    moments: [[start, dates[0].raw], ...waited, [end + 24, reached.map((name, i) => `${name}, ${waits[i]}`).join(" | ")]],
    draw(page) {
      for (const line of head) page.text(line);
      page.text(clock);
      page.shapes({ id: "stairs", position: [0, 0], shapes, check: { unsafe: "intended", offscreen: "intended" } });
      for (const [size, lines] of figures.each()) page.text(numbers(`waits-${size}`, lines, size, "#FFFFFF"));
      for (const [size, lines] of tops.each()) page.text(numbers(`reached-${size}`, lines, size, "#FFFFFF", 600));
      page.layer(units);
    },
  };
}
