/** Bars that grow while their values count: columns, or rows when the labels are long. */

import type { ShapeItem } from "@nakkash/sdk";
import { clean, indexOfMax } from "../format.ts";
import { type Line, numbers } from "../numbers.ts";
import { type Drawing, headline, LEFT, RIGHT, roundedTop, W } from "../page.ts";
import { BadData, decimals, labelValues, note, type Options, type Sheet, written } from "../table.ts";
import { appear } from "../tracks.ts";
import { figureWidth, fit, letters, mix, on, shorten, width, wrap, zeros } from "../type.ts";

export function bars(sheet: Sheet, o: Options): Drawing {
  const { names, values } = labelValues(sheet, "bars", 12);
  const n = names.length;
  const top = Math.max(...values);
  // Small numbers share their decimals; large ones are written each as it is.
  let d = values.map((v) => decimals([v]));
  if (top < 1000) d = d.map(() => Math.max(...d));
  if (o.highlight && !names.includes(o.highlight)) {
    throw new BadData(`highlight "${o.highlight}" is not one of: ${names.join(", ")}`);
  }
  const star = o.highlight ? names.indexOf(o.highlight) : indexOfMax(values);
  const ground = o.ground || "#FFD23F";
  const accent = o.accent || "#14593F";
  const plain = o.mark || mix(ground, "#FFFFFF", 0.62);
  const ink = on(ground, ["#2B2205"]);
  if (top / Math.min(...values.filter((v) => v)) > 400) {
    note("the smallest bar is under 1/400 of the largest and will not be visible; the values say it");
  }

  const grow = 54;
  const starts = names.map((_, i) => 30 + (n > 7 ? 6 : 9) * i);
  const last = starts[n - 1] + grow;
  const flip = last + 14;
  const head = headline(o, ink, { soft: mix(ink, ground, 0.12) });

  /** A bar that grows up from 0, 0; the one to point at is then filled from its foot. */
  const bar = (i: number, across: number, along: number, radius: number): ShapeItem[] => {
    const full = roundedTop(across, along, radius);
    const grown: ShapeItem = {
      group: [
        { group: [{ path: full }], anim: { "scale-y": [[starts[i], 0, "out-cubic"], [starts[i] + grow, 1]] } },
        { fill: plain },
      ],
    };
    if (i !== star) return [grown];
    const low = roundedTop(across, Math.max(radius * 1.2, 1), radius);
    const filled: ShapeItem = {
      group: [
        { path: low, anim: { path: [[flip, low, "in-out-cubic"], [flip + 34, full]] } },
        { fill: accent, anim: { opacity: [[flip - 1, 0, "hold"], [flip, 1]] } },
      ],
    };
    return [filled, grown];
  };

  const figures = values.map((v, i) => written(v, d[i]));
  const shapes: ShapeItem[] = [];
  const counts: Line[] = [];
  const tags: Line[] = [];
  /** The value of a bar, riding from the bar's foot to its end. */
  const ride = (i: number, from: [number, number], to: [number, number], align: Line["align"]) =>
    counts.push({
      value: [[starts[i], 0, "out-cubic"], [starts[i] + grow, values[i]]],
      d: d[i],
      align,
      show: appear(starts[i]),
      pos: [[starts[i], from, "out-cubic"], [starts[i] + grow, to]],
    });

  const gap = n <= 7 ? 20 : 12;
  const col = Math.min((RIGHT - LEFT - gap * (n - 1)) / n, 520);
  let nameSize = n <= 7 ? 44 : n <= 9 ? 34 : 28;
  let size: number;
  const wrapped = names.map((t) => wrap(t, col + gap - 14, nameSize, 2) ?? []);
  const upright =
    wrapped.every((w) => w.length) && Math.max(...figures.map((t) => figureWidth(t, 34))) <= col + gap - 8;

  if (upright) {
    const base = 1004 - Math.max(...wrapped.map((w) => w.length)) * nameSize * 1.2;
    size = fit(figures.map(zeros), col, 104, 26);
    const tall = base - 256 - size;
    let x = W / 2 - (n * col + gap * (n - 1)) / 2;
    values.forEach((v, i) => {
      const high = (v / top) * tall;
      const mid = x + col / 2;
      const over = base - size * 0.26;
      if (v) shapes.push({ group: bar(i, col, high, Math.min(24, col / 4, high / 2)), position: clean([x, base]) });
      ride(i, [mid, over], [mid, base - high - size * 0.26], "center");
      wrapped[i].forEach((line, j) =>
        tags.push({ text: line, align: "center", pos: [mid, base + nameSize * (1.35 + 1.15 * j)] }),
      );
      x += col + gap;
    });
  } else {
    const [roof, foot, room] = [262, 1020, 640];
    const pitch = Math.min((foot - roof) / n, 190);
    const first = roof + (foot - roof - pitch * n) / 2;
    const thick = pitch * 0.74;
    nameSize = Math.min(44, Math.max(26, Math.floor(pitch * 0.5)));
    // One line when it fits at a fair size, else two.
    const deep = fit(names, room, nameSize, 1) >= 30 ? 1 : 2;
    nameSize = Math.min(nameSize, Math.floor(thick / (1.2 * deep)) + 2);
    while (nameSize > 24 && !names.every((t) => wrap(t, room, nameSize, deep))) nameSize--;
    const shown = names.map((t) => wrap(t, room, nameSize, deep) ?? [shorten(t, room, nameSize)]);
    const x0 = LEFT + Math.max(...shown.flat().map((l) => width(l, nameSize))) + 30;
    size = Math.min(84, Math.floor(thick * 0.78));
    const long = RIGHT - x0 - Math.max(...figures.map((t) => figureWidth(t, size))) - 24;
    values.forEach((v, i) => {
      const y = first + pitch * (i + 0.5);
      const far = (v / top) * long;
      if (v) {
        const radius = Math.min(18, thick / 4, far / 2);
        shapes.push({ group: bar(i, thick, far, radius), rotate: 90, position: clean([x0, y - thick / 2]) });
      }
      const down = y + size * 0.36;
      ride(i, [x0 + 20, down], [x0 + far + 20, down], "left");
      shown[i].forEach((line, j) => {
        const from = j - (shown[i].length - 1) / 2;
        tags.push({ text: line, align: "right", pos: [x0 - 24, y + nameSize * (0.36 + 1.15 * from)] });
      });
    });
  }

  return {
    // Many words need a longer look: about 20 characters a second.
    frames: Math.max(last + 192, Math.min(600, 3 * letters(names.join("")) + 6)),
    ground,
    labels: { grown: last, point: flip },
    moments: [[last, names.map((name, i) => `${name} ${figures[i]}`).join(" | ")]],
    draw(page) {
      for (const line of head) page.text(line);
      page.shapes({ id: "bars", position: [0, 0], shapes });
      page.text(numbers("names", tags, nameSize, ink, 600));
      page.text(numbers("values", counts, size, ink));
    },
  };
}
