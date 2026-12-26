/** Colour, and how much room words take. */

import { roundTo } from "./format.ts";
import { BadData, note } from "./table.ts";

// --- colour -----------------------------------------------------------------

export function rgb(c: string): number[] {
  if (!/^#[0-9A-Fa-f]{6}$/.test(c)) throw new BadData(`"${c}" is not a colour; write it as #RRGGBB`);
  return [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
}

export function mix(a: string, b: string, t: number): string {
  const to = rgb(b);
  const parts = rgb(a).map((x, i) => roundTo(x + (to[i] - x) * t));
  return `#${parts.map((x) => x.toString(16).toUpperCase().padStart(2, "0")).join("")}`;
}

function light(c: string): number {
  const [r, g, b] = rgb(c)
    .map((x) => x / 255)
    .map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [dark, bright] = [light(a), light(b)].sort((x, y) => x - y);
  return (bright + 0.05) / (dark + 0.05);
}

/** The first choice that reads on the ground, else the one that reads best. */
export function on(ground: string, choices: string[], least = 4.6): string {
  const good = choices.find((c) => contrast(ground, c) >= least);
  if (good) return good;
  const all = [...choices, "#FFFFFF", "#14110F"];
  return all.reduce((best, c) => (contrast(ground, c) > contrast(ground, best) ? c : best));
}

// --- widths -----------------------------------------------------------------

/** Advances of Inter at weight 700 in thousandths of an em, from "!" to "~". */
const ADVANCE = [
  338, 552, 649, 589, 1016, 672, 339, 377, 377, 559, 679, 334, 468, 334, 388, 674, 431, 630, 646, 676, 622, 649, 582,
  651, 649, 334, 343, 679, 679, 679, 560, 1016, 747, 662, 740, 722, 607, 587, 750, 747, 281, 584, 719, 565, 932, 762,
  771, 648, 777, 657, 655, 667, 732, 747, 1038, 738, 731, 664, 377, 388, 377, 487, 476, 365, 581, 630, 588, 630, 596,
  398, 632, 623, 271, 271, 580, 271, 913, 623, 613, 630, 630, 407, 560, 366, 623, 600, 850, 580, 602, 573, 469, 372,
  469, 679,
];

/** Characters as the engine counts them. */
export const letters = (text: string): number => [...text].length;

/** The width of a line, a little over for weights under 700. */
export function width(text: string, size: number): number {
  let em = 0;
  for (const c of text) {
    const o = c.codePointAt(0)!;
    em += c === " " ? 237 : o >= 33 && o < 127 ? ADVANCE[o - 33] : o > 0x2e80 ? 1000 : 700;
  }
  return (em * size) / 1000;
}

/** A counted number with every digit a zero, which is the room it takes. */
export const zeros = (figure: string): string => figure.replace(/\d/g, "0");

export const figureWidth = (figure: string, size: number): number => width(zeros(figure), size);

/** The largest size up to `size` at which every text is at most `room` wide. */
export function fit(texts: string[], room: number, size: number, least: number): number {
  const widest = Math.max(...texts.map((t) => width(t, 1)));
  return Math.max(least, Math.floor(Math.min(size, room / widest)));
}

/** The text in at most `lines` lines, or nothing when it does not go. */
export function wrap(text: string, room: number, size: number, lines: number): string[] | undefined {
  const out = [""];
  for (const word of text.trim().split(/\s+/)) {
    const last = out.length - 1;
    const longer = `${out[last]} ${word}`.trim();
    if (width(longer, size) <= room) out[last] = longer;
    else if (!out[last] || out.length === lines || width(word, size) > room) return undefined;
    else out.push(word);
  }
  return out;
}

export function shorten(text: string, room: number, size: number): string {
  if (width(text, size) <= room) return text;
  const cut = [...text];
  while (cut.length && width(`${cut.join("")}\u2026`, size) > room) cut.pop();
  const kept = `${cut.join("").trimEnd()}\u2026`;
  note(`"${text}" is cut to "${kept}"; a shorter name reads better`);
  return kept;
}
