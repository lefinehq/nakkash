/** Text that counts. */

import type { TextAnimatorItem, TextLayerOptions, TextStyle } from "@nakkash/sdk";
import { decimalComma, range, roundTo, ten } from "./format.ts";
import { at, type Key, mapped, type Point, setOrMove, type Track } from "./tracks.ts";
import { letters, width } from "./type.ts";

/** One line: fixed words, or a value that counts. */
export interface Line {
  /** Where its baseline starts, ends or centres, by `align`. */
  pos: Point | Track<Point>;
  align?: "left" | "center" | "right";
  fill?: string;
  /** Its opacity. */
  show?: Track;
  text?: string;
  value?: Track;
  /** Decimals of a value. */
  d?: number;
  /** Words after a value. */
  post?: string;
}

/** Characters `from` up to `to` of the layer's text, line breaks not counted. */
const chars = (from: number, to: number) => ({ range: "char" as const, units: "index", start: from, end: to });

/**
 * One text layer that holds several lines, each placed and counted on its own.
 *
 * A counted line is set as zeros, and each zero is moved on by `char-offset`: the
 * digit at 10^k is the value over 10^k, so two keys count exactly and every digit
 * keeps the room of a zero, which is what tabular figures are for.
 */
export function numbers(
  id: string,
  lines: Line[],
  size: number,
  fill: string,
  weight = 700,
  tracking = size >= 60 ? -20 : 0,
): TextLayerOptions {
  const animate: TextAnimatorItem[] = [];
  const texts: string[] = [];
  let base = 0;
  lines.forEach((line, i) => {
    let text = line.text ?? "";
    const moves: Track<Point>[] = [
      // Every line of the text sits 1 px under the last; `pos` is from the first.
      mapped(isTrack(line.pos) ? line.pos : [[0, line.pos]], ([x, y]): Point => [x, y - i]),
    ];
    if (line.value) {
      const counted = count(line.value, line.d ?? 0, line.align ?? "left", base, size, tracking);
      text = counted.zeros + (line.post ?? "");
      animate.push(...counted.animate);
      if (counted.move) moves.push(counted.move);
    }
    const length = letters(text);
    for (const move of moves) {
      const only = { range: "line" as const, units: "index", start: i, end: i + 1 };
      animate.push({ animator: [only], by: "line", ...setOrMove("position", move) });
    }
    if (line.show) {
      const hide = setOrMove("amount", mapped(line.show, (v) => 1 - v));
      animate.push({ animator: [{ ...chars(base, base + length), ...hide }], opacity: 0 });
    }
    texts.push(text);
    base += length;
  });

  const runs: TextStyle[] = [];
  let start = 0;
  texts.forEach((text, i) => {
    const { fill } = lines[i];
    if (fill) runs.push({ range: [start, start + letters(text)], fill });
    start += letters(text) + 1;
  });
  return {
    id,
    text: texts.join("\n"),
    fontSize: size,
    weight,
    fill,
    position: [0, 0],
    anchor: [0, 0],
    style: { leading: 1, kerning: "none", ...(tracking ? { tracking } : {}) },
    paragraphs: lines.map((l) => ({ align: l.align ?? "left" })),
    animate,
    ...(runs.length ? { runs } : {}),
  };
}

const isTrack = (pos: Point | Track<Point>): pos is Track<Point> => Array.isArray(pos[0]);

function count(
  track: Track,
  d: number,
  align: NonNullable<Line["align"]>,
  base: number,
  size: number,
  tracking: number,
): { zeros: string; animate: TextAnimatorItem[]; move?: Track<Point> } {
  const top = Math.max(...track.map(([, v]) => v));
  const digits = String(Math.floor(top * ten(d) + 0.5)).length - d;
  const whole = decimalComma(ten(Math.max(digits, 1)) - 1, 0).replaceAll("9", "0");
  const zeros = whole + (d ? `.${"0".repeat(d)}` : "");
  const animate: TextAnimatorItem[] = [];
  let place = zeros.replace(/[,.]/g, "").length;
  [...zeros].forEach((c, j) => {
    if (c !== "0") return;
    const unit = ten(--place);
    // Half a unit off, since the engine rounds an offset and a digit is cut.
    const turns = mapped(track, (v) => roundTo((v * ten(d) + 0.5) / unit - 0.5, 12));
    animate.push(digit(base + j, turns, true));
  });

  // A leading zero, and the comma after it, is not there until the count reaches it.
  const hidden = hiddenHeads(track, d, whole);
  if (!hidden.some(([, h]) => h)) return { zeros, animate };
  const end = hidden.map(([f, h]): Key => [f, base + h, "hold"]);
  animate.push({
    animator: [{ range: "char", units: "index", start: base, ...setOrMove("end", end) }],
    opacity: 0,
  });
  const share = { left: 1, center: 0.5, right: 0 }[align];
  if (!share) return { zeros, animate };
  const room = (h: number) => width(whole.slice(0, h), size) + ((tracking * size) / 1000) * h;
  return { zeros, animate, move: slide(hidden, (h) => [-room(h) * share, 0]) };
}

/** The animator that turns the zero at one place into other digits. */
export function digit(place: number, turns: Track, exact = false): TextAnimatorItem {
  return { animator: [chars(place, place + 1)], "char-align": "center", ...setOrMove("char-offset", turns, exact) };
}

/** Each frame at which the number of characters hidden at the front changes, with that number. */
function hiddenHeads(track: Track, d: number, whole: string): Track {
  const out: Track = [];
  for (const f of range(track[0][0], track[track.length - 1][0] + 1)) {
    const n = Math.floor(Math.floor(at(track, f) * ten(d) + 0.5) / ten(d));
    const h = whole.length - decimalComma(n, 0).length;
    if (!out.length || out[out.length - 1][1] !== h) out.push([f, h]);
  }
  return out;
}

/** Steps as an eased move: room is made before a digit comes, and closed after one goes. */
function slide(steps: Track, place: (h: number) => Point, over = 7): Track<Point> {
  const out: Track<Point> = [[steps[0][0], place(steps[0][1]), "in-out-quad"]];
  for (let i = 1; i < steps.length; i++) {
    const [f, h] = steps[i];
    const [from, to] = h < steps[i - 1][1] ? [f - over, f] : [f, f + over];
    const last = out[out.length - 1];
    if (from > last[0]) out.push([from, last[1], "in-out-quad"]);
    out.push([Math.max(to, out[out.length - 1][0] + 1), place(h), "in-out-quad"]);
  }
  return out;
}

/** Lines kept by their size, since a text layer has one. */
export class Sizes {
  private readonly lines = new Map<number, Line[]>();

  add(size: number, line: Line): void {
    this.lines.set(size, [...(this.lines.get(size) ?? []), line]);
  }

  /** From small to large. */
  each(): [number, Line[]][] {
    return [...this.lines].sort(([a], [b]) => a - b);
  }
}
