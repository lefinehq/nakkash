/** One whole that fills the frame, then opens into its parts. */

import type { ShapeItem, TextLayerOptions } from "@nakkash/sdk";
import { clean, roundTo, sum } from "../format.ts";
import { numbers, Sizes } from "../numbers.ts";
import { type Drawing, H, headline, LEFT, RIGHT, span, subline, text, W } from "../page.ts";
import { BadData, decimals, labelValues, note, type Options, type Sheet, written } from "../table.ts";
import { keys, type Track } from "../tracks.ts";
import { figureWidth, fit, letters, mix, on, shorten, width, wrap, zeros } from "../type.ts";

const COLOURS = ["#E9B72F", "#3F8F4F", "#C8602E", "#8FBF4D", "#7A5230", "#2F6B5E", "#D9A05B", "#5E7F2F"];

export function share(sheet: Sheet, o: Options): Drawing {
  const { names, values } = labelValues(sheet, "share", 8);
  if (values.includes(0)) {
    throw new BadData(`"${names[values.indexOf(0)]}" is 0 and has no part of the whole; drop the row`);
  }
  const n = names.length;
  const total = sum(values);
  const parts = values.map((v) => (v / total) * 100);
  const partDecimals = parts.every((q) => Math.abs(q - Math.round(q)) < 1e-6) ? 0 : 1;
  const added = sum(parts.map((q) => Number(written(q, partDecimals))));
  if (Math.abs(added - 100) > 0.01) {
    note(`the shares are rounded and add to ${roundTo(added, 1)}, not 100`);
  }
  const d = decimals(values);
  const ground = o.ground || "#F4EBCF";
  const ink = on(ground, ["#2E2A12"]);
  const colours = [...(o.colors ? o.colors.split(",") : []), ...COLOURS];
  const whole = o.accent || mix(colours[0], "#3F8F4F", 0.45);

  const [gap, top, foot] = [14, 262, 1010];
  const tall = foot - top;
  const middle = (top + foot) / 2;
  // Widths are exact shares of what the gaps leave.
  const room = RIGHT - LEFT - gap * (n - 1);
  // It shrinks from the frame to its box, then splits.
  const [open, box, split] = [48, 88, 96];

  // One sheet lies behind the parts until they open, so no seam shows between them.
  const cover: ShapeItem = {
    group: [
      {
        rect: [W + 4, H + 4],
        anim: {
          width: keys([[open, W + 4, "in-out-cubic"], [box, RIGHT - LEFT]]),
          height: keys([[open, H + 4, "in-out-cubic"], [box, tall]]),
        },
      },
      { fill: whole, anim: { opacity: [[split - 1, 1, "hold"], [split, 0]] } },
    ],
    position: [W / 2, H / 2],
    anim: { y: keys([[open, H / 2, "in-out-cubic"], [box, middle]]) },
  };

  const shapes: ShapeItem[] = [];
  const shares = new Sizes();
  const words = new Sizes();
  const sides: TextLayerOptions[] = [];
  const told: string[] = [];
  let x = LEFT;
  let before = 0;
  let counted = 0;
  values.forEach((v, i) => {
    const w = (v / total) * room;
    const fullX = before * W;
    const fullW = (w / room) * W;
    before += w / room;
    const boxX = LEFT + (fullX / W) * (RIGHT - LEFT);
    const boxW = (fullW / W) * (RIGHT - LEFT);
    const t = Math.floor(split + 5 * Math.abs(i - (n - 1) / 2));

    // Furrows: a quiet texture that grows up the part once it has its place.
    const lanes = Math.floor((w - 24) / 36);
    if (lanes > 0) {
      const furrow: ShapeItem = {
        group: [
          { rect: [14, tall - 56], round: 7, position: [0, -(tall - 56) / 2] },
          { fill: mix(colours[i], "#000000", 0.05) },
        ],
        anim: { "scale-y": [[t + 14, 0, "out-cubic"], [t + 60, 1]] },
      };
      const more: ShapeItem = { repeater: lanes, position: [36, 0], stagger: roundTo(18 / lanes, 2) };
      shapes.push({
        group: lanes > 1 ? [furrow, more] : [furrow],
        position: clean([x + w / 2 - (36 * (lanes - 1)) / 2, foot - 28]),
      });
    }

    const centre: Track = [
      [open, fullX + fullW / 2, "in-out-cubic"], [box, boxX + boxW / 2], [t, boxX + boxW / 2, "out-quart"], [t + 34, x + w / 2],
    ];
    const wide: Track = [[open, fullW + 3, "in-out-cubic"], [box, boxW + 3], [t, boxW + 3, "out-quart"], [t + 34, w]];
    shapes.push({
      group: [
        {
          rect: clean([fullW + 3, H + 2]),
          round: 0,
          anim: {
            width: keys(wide),
            height: keys([[open, H + 2, "in-out-cubic"], [box, tall]]),
            round: [[t, 0, "out-quart"], [t + 34, Math.min(20, w / 3)]],
          },
        },
        { fill: whole, anim: { color: [[t, whole, "in-out-quad"], [t + 26, colours[i]]] } },
      ],
      position: clean([fullX + fullW / 2, H / 2]),
      anim: { x: keys(centre), y: keys([[open, H / 2, "in-out-cubic"], [box, middle]]) },
    });

    const [from, to] = [t + 8, t + 56];
    counted = Math.max(counted, to);
    const fill = on(colours[i], ["#FFFFFF", ink], 3.5);
    const show: Track = [[from, 0, "out-quad"], [from + 14, 1]];
    const part = `${written(parts[i], partDecimals)}%`;
    const amount = written(v, d);
    const pad = w > 170 ? 26 : 12;
    const inner = w - 2 * pad;
    const longest = names[i].split(/\s+/).reduce((a, b) => (letters(b) > letters(a) ? b : a));
    const least = Math.max(figureWidth(part, 44), Math.min(width(names[i], 30), width(longest, 30)));
    if (inner >= least) {
      const size = fit([zeros(part)], inner, 190, 44);
      shares.add(size, {
        value: [[from, 0, "out-cubic"], [to, parts[i]]],
        d: partDecimals,
        post: "%",
        show,
        fill,
        pos: [x + pad, top + pad + size * 0.78],
      });
      const nameSize = [60, 44].find((z) => wrap(names[i], inner, z, 2)) ?? 30;
      const lines = wrap(names[i], inner, nameSize, 3) ?? [shorten(names[i], inner, nameSize)];
      const y = foot - pad - 8;
      words.add(nameSize > 30 ? 44 : 34, { text: amount, show, fill, pos: [x + pad, y] });
      [...lines].reverse().forEach((line, k) =>
        words.add(nameSize, { text: line, show, fill, pos: [x + pad, y - 58 - k * nameSize * 1.15] }),
      );
      told.push(`${names[i]} ${part} (${amount})`);
    } else {
      // Too narrow for a line across: the words run up the strip.
      let size = Math.min(60, Math.max(24, Math.floor(w * 0.56)));
      while (size > 24 && width(`${names[i]}  ${part}`, size) > tall - 60) size--;
      const line = `${shorten(names[i], tall - 60 - width(`  ${part}`, size), size)}  ${part}`;
      if (w < 30) {
        throw new BadData(`"${names[i]}" is ${part} of the whole, too thin to label; sum the small rows as "Other"`);
      }
      const more = { rotate: -90, anim: { opacity: keys(show) } };
      sides.push(text(`side-${i + 1}`, line, x + w / 2 + size * 0.36, foot - 24, size, fill, 600, more));
      told.push(`${names[i]} ${part}`);
    }
    x += w + gap;
  });

  const frames = counted + 170;
  const amount = written(total, decimals([total]));
  const all = amount + (o.unit ? ` ${o.unit}` : "");
  const allSize = fit([all], 1500, 230, 80);
  const head = headline(o, ink, { sub: subline(o, o.unit ? "" : `${amount} in all`), soft: mix(ink, ground, 0.12) });
  // The unit is said with the sum, so the line under the headline starts with both.
  if (o.unit) head[head.length - 1].text = subline({ source: o.source }, `${all} in all`);
  const sayWhole = text("whole", all, W / 2, H / 2 + allSize * 0.36, allSize, on(whole, ["#FFFFFF", ink], 3), 700, {
    align: "center",
    span: span(0, open + 24),
    in: "rise 40px 24f out-quart",
    anim: { opacity: [[open + 8, 1, "in-quad"], [open + 23, 0]] },
  });

  return {
    frames,
    ground,
    labels: { split, counted },
    moments: [[counted, told.join(" | ")]],
    draw(page) {
      page.shapes({ id: "field", position: [0, 0], shapes: [...shapes, cover], check: { unsafe: "intended" } });
      for (const line of head) page.text({ ...line, span: span(open + 26, frames) });
      page.text(sayWhole);
      for (const [size, lines] of shares.each()) page.text(numbers(`shares-${size}`, lines, size, ink));
      for (const [size, lines] of words.each()) page.text(numbers(`names-${size}`, lines, size, ink, 600));
      for (const side of sides) page.text(side);
    },
  };
}
