/**
 * Boxes that know their size. Words are measured by nakkash itself, in the
 * font that draws them; rows and columns then say where each thing stands, so
 * a scene never guesses how wide a line is or adds up offsets by hand.
 *
 * Everything here is in design-space px, before a scene's `scale`.
 */

import { pieces } from "./pieces.ts";
import { roundNum } from "./time.ts";
import type { Point2D, SceneDoc, TextStyle } from "./types.ts";
import { type BinaryOptions, locate } from "./runner.ts";

/** Words as `comp.text(...)` sets them: what their size depends on. */
export interface TextSpec {
  text: string;
  /** Font family or PostScript name (default `"Inter Variable"`). */
  fontFamily?: string;
  /** Font size in px (default `48`). */
  fontSize?: number;
  weight?: number | string;
  /** Tracking in thousandths of an em. */
  tracking?: number;
  /** Leading in px, or `"auto"`. */
  leading?: number | "auto";
  align?: TextStyle["align"];
}

/** Where nakkash runs, and the fonts the words are measured in. */
export interface MeasureOptions extends BinaryOptions {
  /** The scene's `fonts`: font files and lock files, found from `cwd`. */
  fonts?: string[];
}

export interface Size {
  w: number;
  h: number;
}

const known = new Map<string, Size>();

function fontOf(spec: TextSpec): string {
  const base = `${spec.fontFamily ?? "Inter Variable"} ${spec.fontSize ?? 48}`;
  return spec.weight === undefined ? base : `${base} ${spec.weight}`;
}

/**
 * How large each text is when it is set, as `nakkash at` measures its box: the
 * lines' full height, ascenders to descenders. All that are not known yet are
 * measured in one run; a second call for the same words runs nothing.
 */
export function measureText(specs: TextSpec[], opts: MeasureOptions = {}): Size[] {
  const key = (spec: TextSpec) =>
    JSON.stringify([
      spec.text,
      fontOf(spec),
      spec.tracking ?? 0,
      spec.leading ?? "auto",
      spec.align ?? "",
      opts.fonts ?? [],
      opts.cwd ?? process.cwd(),
    ]);
  const missing = new Map<string, TextSpec>();
  for (const spec of specs) {
    // No line, no room: a scene does not take words that are not there.
    if (spec.text === "") known.set(key(spec), { w: 0, h: 0 });
    else if (!known.has(key(spec))) missing.set(key(spec), spec);
  }
  if (missing.size > 0) {
    const entries = [...missing];
    const doc: SceneDoc = {
      nakkash: 1,
      size: "1920x1080",
      fps: 30,
      dur: "2f",
      bg: "#000000",
      ...(opts.fonts?.length ? { fonts: opts.fonts } : {}),
      layers: entries.map(([, spec], i) => {
        const style: TextStyle = {
          ...(spec.tracking !== undefined ? { tracking: spec.tracking } : {}),
          ...(spec.leading !== undefined ? { leading: spec.leading } : {}),
          ...(spec.align !== undefined ? { align: spec.align } : {}),
        };
        return {
          id: `t${i}`,
          text: spec.text,
          font: fontOf(spec),
          fill: "#FFFFFF",
          at: "center center",
          ...(Object.keys(style).length > 0 ? { style } : {}),
        };
      }),
    };
    let found: ReturnType<typeof locate>;
    try {
      found = locate(doc, "0f", [], opts);
    } catch (error) {
      // The scene is ours: what is wrong is told of the words, not of it.
      const told = (error as Error).message
        .replace(/^error: /, "")
        .replace(/\bt(\d+)(\.\w+)?\b/, (all, i) => {
          const spec = entries[Number(i)]?.[1];
          return spec ? `"${spec.text}" in ${fontOf(spec)}` : all;
        });
      throw new Error(`cannot measure ${told}`);
    }
    const boxes = new Map(found.map((b) => [b.id, b]));
    entries.forEach(([k, spec], i) => {
      const box = boxes.get(`t${i}`);
      if (!box) throw new Error(`nakkash gave no size for "${spec.text}"`);
      known.set(k, { w: box.w, h: box.h });
    });
  }
  return specs.map((spec) => ({ ...known.get(key(spec))! }));
}

/**
 * The largest size, in whole px and at most each text's own, at which all of
 * `specs` fit `room`: one size for lines that stand together, or for the same
 * line in several languages.
 */
export function fitText(
  specs: TextSpec[],
  room: { w?: number; h?: number },
  opts: MeasureOptions = {},
): number {
  let size = Math.floor(Math.min(...specs.map((spec) => spec.fontSize ?? 48)));
  const over = () =>
    Math.max(
      ...measureText(
        // Leading given in px keeps its part of the size.
        specs.map((spec) => ({ ...spec, ...scaled(spec, size) })),
        opts,
      ).map((s) => Math.max(s.w / (room.w ?? Infinity), s.h / (room.h ?? Infinity))),
    );
  for (let u = over(); u > 1; u = over()) {
    const next = Math.min(size - 1, Math.floor(size / u));
    if (next < 1) {
      throw new Error(
        `no size fits ${specs.map((q) => `"${q.text}"`).join(", ")} into ${room.w ?? "any"} x ${room.h ?? "any"} px`,
      );
    }
    size = next;
  }
  return size;
}

function scaled(spec: TextSpec, fontSize: number): Partial<TextSpec> {
  const from = spec.fontSize ?? 48;
  return typeof spec.leading === "number"
    ? { fontSize, leading: roundNum((spec.leading * fontSize) / from, 2) }
    : { fontSize };
}

/**
 * `spec` broken into lines no wider than `width`, each as full as its words
 * let it. A line break of its own is kept; one word wider than `width` stands
 * alone and is wider.
 */
export function wrapText<T extends TextSpec>(
  spec: T,
  width: number,
  opts: MeasureOptions = {},
): T {
  const lines: string[] = [];
  for (const given of spec.text.split("\n")) {
    const words = pieces(given);
    let from = 0;
    while (from < words.length) {
      // Every length this line could have, measured in one run.
      const tries = words.slice(from).map((_, n) => words.slice(from, from + n + 1).join("").trimEnd());
      const sizes = measureText(
        tries.map((text) => ({ ...spec, text })),
        opts,
      );
      const fits = sizes.filter((s) => s.w <= width).length;
      const taken = Math.max(1, fits);
      lines.push(tries[taken - 1]!);
      from += taken;
    }
    if (words.length === 0) lines.push("");
  }
  return { ...spec, text: lines.join("\n") };
}

/** A thing of a layout: a box of a known size, words, or a row, column or stack of things. */
export type LayoutNode = BoxNode | WordsNode | GroupNode;

interface NodeOptions {
  /** The name it is found by in the result; a group without one is only arranged. */
  id?: string;
  /** Its share of the room a row or column of a fixed size has left. */
  grow?: number;
}

export interface BoxNode extends NodeOptions, Size {
  kind: "box";
}

export interface WordsNode extends NodeOptions, TextSpec {
  kind: "words";
  /** The widest a line may be: longer words are broken into more lines. */
  maxWidth?: number;
}

export interface GroupOptions extends NodeOptions {
  /** Room between its things. */
  gap?: number;
  /** Room around them: one number, `[across, down]`, or `[top, right, bottom, left]`. */
  padding?: number | [number, number] | [number, number, number, number];
  /** Where a thing stands across the direction they follow each other in (default `"center"`). */
  align?: "start" | "center" | "end" | "stretch";
  /** What is done with room left over along that direction (default `"start"`). */
  justify?: "start" | "center" | "end" | "between";
  /** A fixed width or height, padding included; as large as its things when not given. */
  w?: number;
  h?: number;
}

export interface GroupNode extends GroupOptions {
  kind: "row" | "column" | "stack";
  items: LayoutNode[];
}

/** A box of a known size, such as a picture or a button's ground. */
export const box = (id: string, w: number, h: number, opts: { grow?: number } = {}): BoxNode => ({
  kind: "box",
  id,
  w,
  h,
  ...opts,
});

/** Words, measured when the layout is made. */
export const words = (
  id: string,
  text: string,
  opts: Omit<TextSpec, "text"> & { maxWidth?: number; grow?: number } = {},
): WordsNode => ({ kind: "words", id, text, ...opts });

/** Things side by side, left to right. */
export const row = (opts: GroupOptions, items: LayoutNode[]): GroupNode => ({
  kind: "row",
  ...opts,
  items,
});

/** Things under each other, top to bottom. */
export const column = (opts: GroupOptions, items: LayoutNode[]): GroupNode => ({
  kind: "column",
  ...opts,
  items,
});

/** Things on top of each other, such as a label on its button. */
export const stack = (opts: GroupOptions, items: LayoutNode[]): GroupNode => ({
  kind: "stack",
  ...opts,
  items,
});

/**
 * Where a thing stands. It spreads into the layer that draws it, whose own
 * anchor is its middle: `comp.rect({ ...at("card"), fill })`,
 * `comp.text({ ...at("title"), fill })`.
 */
export interface Placed extends Size {
  id: string;
  /** The left and top edges. */
  x: number;
  y: number;
  /** The middle, as a layer's `position`. */
  position: Point2D;
}

/** A thing with words, which carry what they were measured with. */
export interface PlacedWords extends Placed, TextSpec {}

/** Finds a placed thing by its id; `at.all` lists them, outer before inner. */
export interface Arranged {
  (id: string): PlacedWords;
  all: Placed[];
}

/** Which point of the whole layout stands at `at`. */
export type LayoutAnchor =
  | "center"
  | "top-left"
  | "top"
  | "top-right"
  | "left"
  | "right"
  | "bottom-left"
  | "bottom"
  | "bottom-right";

type Sides = [number, number, number, number];

function sides(padding: GroupOptions["padding"]): Sides {
  if (padding === undefined) return [0, 0, 0, 0];
  if (typeof padding === "number") return [padding, padding, padding, padding];
  return padding.length === 2
    ? [padding[1], padding[0], padding[1], padding[0]]
    : padding;
}

/** Every text of the tree with a `maxWidth` broken into lines. */
function broken(node: LayoutNode, opts: MeasureOptions): LayoutNode {
  if (node.kind === "words") {
    return node.maxWidth === undefined ? node : wrapText(node, node.maxWidth, opts);
  }
  return node.kind === "box"
    ? node
    : { ...node, items: node.items.map((item) => broken(item, opts)) };
}

function textsOf(node: LayoutNode): WordsNode[] {
  if (node.kind === "words") return [node];
  return node.kind === "box" ? [] : node.items.flatMap(textsOf);
}

/**
 * Measures the words of `node`, all in one run, and puts its `anchor` at
 * `at`. Ask the result for each thing by its id.
 */
export function arrange(
  node: LayoutNode,
  opts: MeasureOptions & { at: Point2D; anchor?: LayoutAnchor },
): Arranged {
  const tree = broken(node, opts);
  const texts = textsOf(tree);
  const sizes = new Map(measureText(texts, opts).map((s, i) => [texts[i]!, s]));

  const natural = (n: LayoutNode): Size => {
    if (n.kind === "words") return sizes.get(n)!;
    if (n.kind === "box") return { w: n.w, h: n.h };
    const [top, right, bottom, left] = sides(n.padding);
    const own = n.items.map(natural);
    const most = (k: "w" | "h") => Math.max(0, ...own.map((s) => s[k]));
    const sum = (k: "w" | "h") =>
      own.reduce((total, s) => total + s[k], 0) + (n.gap ?? 0) * Math.max(0, own.length - 1);
    return {
      w: n.w ?? left + right + (n.kind === "row" ? sum("w") : most("w")),
      h: n.h ?? top + bottom + (n.kind === "column" ? sum("h") : most("h")),
    };
  };

  const all: Placed[] = [];
  const put = (n: LayoutNode, x: number, y: number, size: Size): void => {
    if (n.id !== undefined) {
      if (all.some((q) => q.id === n.id)) {
        throw new Error(`two things of the layout are called "${n.id}"`);
      }
      const { kind: _kind, ...rest } = n;
      const own = n.kind === "words" ? rest : { id: n.id };
      const place = {
        x: roundNum(x),
        y: roundNum(y),
        w: roundNum(size.w),
        h: roundNum(size.h),
        position: [roundNum(x + size.w / 2), roundNum(y + size.h / 2)] as Point2D,
      };
      all.push({ ...own, ...place } as Placed);
    }
    if (n.kind === "words" || n.kind === "box") return;

    const [top, right, bottom, left] = sides(n.padding);
    const inner = { w: size.w - left - right, h: size.h - top - bottom };
    const [along, across] = n.kind === "column" ? (["h", "w"] as const) : (["w", "h"] as const);
    const own = n.items.map(natural);
    const stacked = n.kind === "stack";
    const gap = n.gap ?? 0;
    const used = own.reduce((t, s) => t + s[along], 0) + gap * Math.max(0, own.length - 1);
    const shares = n.items.reduce((t, item) => t + (item.grow ?? 0), 0);
    const spare = stacked ? 0 : inner[along] - used;
    const grown = !stacked && shares > 0 && spare > 0;
    const between =
      !grown && n.justify === "between" && own.length > 1 ? Math.max(0, spare) / (own.length - 1) : 0;
    const shift = (free: number, how: string | undefined) =>
      how === "end" ? free : how === "center" ? free / 2 : 0;
    let cursor =
      grown || between > 0 || n.justify === "between" ? 0 : shift(spare, n.justify);

    n.items.forEach((item, i) => {
      const s = { ...own[i]! };
      if (grown) s[along] += (spare * (item.grow ?? 0)) / shares;
      // Words keep the size they are drawn at.
      if (n.align === "stretch" && item.kind !== "words") {
        s[across] = inner[across];
        if (stacked) s[along] = inner[along];
      }
      const how = n.align === "stretch" ? "center" : (n.align ?? "center");
      const off = {
        [along]: stacked ? shift(inner[along] - s[along], how) : cursor,
        [across]: shift(inner[across] - s[across], how),
      } as { w: number; h: number };
      put(item, x + left + off.w, y + top + off.h, s);
      cursor += s[along] + gap + between;
    });
  };

  const whole = natural(tree);
  const anchor = opts.anchor ?? "center";
  const part = (near: string, far: string, length: number) =>
    anchor.includes(near) ? 0 : anchor.includes(far) ? length : length / 2;
  put(
    tree,
    opts.at[0] - part("left", "right", whole.w),
    opts.at[1] - part("top", "bottom", whole.h),
    whole,
  );

  const find = (id: string) => {
    const found = all.find((q) => q.id === id);
    if (!found) {
      throw new Error(
        `the layout has no "${id}"; it has ${all.map((q) => q.id).join(", ") || "nothing with an id"}`,
      );
    }
    return found as PlacedWords;
  };
  return Object.assign(find, { all });
}
