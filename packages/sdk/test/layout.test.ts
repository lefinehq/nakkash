import { describe, expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import {
  arrange,
  box,
  column,
  createScene,
  cutFrames,
  fitText,
  locate,
  measureText,
  row,
  stack,
  words,
  wrapText,
} from "../src/index.ts";
import { pieces } from "../src/pieces.ts";

const bin = process.env.NAKKASH_BIN ?? "nakkash";
const hasNakkash = spawnSync(bin, ["--version"], { encoding: "utf8" }).status === 0;

// Boxes only: nothing is measured, so no `nakkash` runs (this one does not exist).
const at = { at: [500, 400] as [number, number], bin: "/no/such/nakkash" };
const edges = (q: { x: number; y: number; w: number; h: number }) => [q.x, q.y, q.w, q.h];

describe("arrange", () => {
  test("a row is as wide as its things, their gaps and its padding", () => {
    const got = arrange(
      row({ id: "bar", gap: 10, padding: [20, 5] }, [box("a", 100, 40), box("b", 50, 80)]),
      at,
    );
    expect(edges(got("bar"))).toEqual([400, 355, 200, 90]);
    expect(edges(got("a"))).toEqual([420, 380, 100, 40]);
    expect(edges(got("b"))).toEqual([530, 360, 50, 80]);
    expect(got("b").position).toEqual([555, 400]);
  });

  test("a column stacks downwards and lines up as told", () => {
    const items = [box("a", 100, 40), box("b", 60, 20)];
    const left = arrange(column({ gap: 10, align: "start" }, items), at);
    expect(edges(left("b"))).toEqual([450, 415, 60, 20]);
    const right = arrange(column({ gap: 10, align: "end" }, items), at);
    expect(edges(right("b"))).toEqual([490, 415, 60, 20]);
  });

  test("room left over goes between, to the end, or to what grows", () => {
    const items = [box("a", 100, 40), box("b", 100, 40)];
    const x = (o: object, list = items) => {
      const got = arrange(row({ w: 400, ...o }, list), at);
      return [got("a").x, got("b").x, got("b").w];
    };
    expect(x({ justify: "between" })).toEqual([300, 600, 100]);
    expect(x({ justify: "end" })).toEqual([500, 600, 100]);
    expect(x({ justify: "center" })).toEqual([400, 500, 100]);
    expect(x({}, [items[0]!, box("b", 100, 40, { grow: 1 })])).toEqual([300, 400, 300]);
  });

  test("a stack puts things on top of each other, and stretch fills it", () => {
    const got = arrange(
      stack({ id: "s", w: 300, h: 200, align: "stretch" }, [box("ground", 1, 1)]),
      at,
    );
    expect(edges(got("ground"))).toEqual(edges(got("s")));
  });

  test("the anchor says which point stands at `at`", () => {
    const one = box("a", 100, 40);
    expect(edges(arrange(one, { ...at, anchor: "top-left" })("a"))).toEqual([500, 400, 100, 40]);
    expect(edges(arrange(one, { ...at, anchor: "bottom" })("a"))).toEqual([450, 360, 100, 40]);
    expect(edges(arrange(one, { ...at, anchor: "right" })("a"))).toEqual([400, 380, 100, 40]);
  });

  test("a wrong or repeated id is told by name", () => {
    expect(() => arrange(box("a", 1, 1), at)("b")).toThrow('no "b"; it has a');
    expect(() => arrange(row({}, [box("a", 1, 1), box("a", 1, 1)]), at)).toThrow('called "a"');
  });
});

describe("cutFrames", () => {
  test("a cut is where a beat after the first starts", () => {
    const scene = createScene({ fps: 30 });
    for (const [id, start] of [["a", "0f"], ["b", "2s"], ["c", "90f"]] as const) {
      scene.beat(id, { start, dur: "30f" }, (b) => {
        b.rect({ id: "r", w: 10, h: 10, fill: "#FFFFFF", at: "center center" });
      });
    }
    expect(cutFrames(scene)).toEqual([60, 90]);
  });

  test("a span against labels is read from them", () => {
    expect(
      cutFrames({
        nakkash: 1,
        size: "640x360",
        fps: 30,
        dur: "3s",
        labels: { punch: "1s", end: "3s" },
        layers: [
          { id: "a", comp: "x", span: "0s-punch" },
          { id: "b", comp: "x", span: "punch-end" },
        ],
      }),
    ).toEqual([30]);
  });
});

describe.if(hasNakkash)("measured by nakkash", () => {
  const opts = { bin };
  const line = { text: "Launch Week", fontSize: 100, weight: 700 };

  test("a text is measured as the scene that draws it sets it", () => {
    const [size] = measureText([line], opts);
    const scene = createScene({ fps: 30, dur: "10f" });
    scene.text({ id: "title", ...line, at: "center center" });
    const [drawn] = locate(scene, "0f", ["title"], opts);
    expect([size!.w, size!.h]).toEqual([drawn!.w, drawn!.h]);
    expect(size!.w).toBeGreaterThan(300);
  });

  test("one size is found at which every line fits, and one px more does not", () => {
    const lines = [line, { ...line, text: "A much longer line of words" }];
    const size = fitText(lines, { w: 700 }, opts);
    const widest = (fontSize: number) =>
      Math.max(...measureText(lines.map((l) => ({ ...l, fontSize })), opts).map((s) => s.w));
    expect(widest(size)).toBeLessThanOrEqual(700);
    expect(widest(size + 2)).toBeGreaterThan(700);
    expect(fitText([line], { w: 5000 }, opts)).toBe(100);
  });

  test("words break into lines no wider than asked, and none is lost", () => {
    const spec = { ...line, text: "one two three four five six seven eight" };
    const broken = wrapText(spec, 700, opts);
    const lines = broken.text.split("\n");
    expect(lines.length).toBeGreaterThan(1);
    for (const s of measureText(lines.map((text) => ({ ...spec, text })), opts)) {
      expect(s.w).toBeLessThanOrEqual(700);
    }
    expect(lines.join(" ")).toBe(spec.text);
  });

  test("a button is as wide as its words and their padding", () => {
    const got = arrange(
      stack({ id: "button", padding: [30, 12] }, [words("label", "Start free", { fontSize: 40 })]),
      { at: [960, 540], ...opts },
    );
    const label = got("label");
    expect(got("button").w).toBeCloseTo(label.w + 60, 1);
    expect(label.position).toEqual([960, 540]);
    expect(label.text).toBe("Start free");
    expect(label.fontSize).toBe(40);
  });

  test("a font that is not there is told with the words, not the scene", () => {
    expect(() =>
      measureText([{ text: "Hi", fontFamily: "No Such Face Anywhere" }], opts),
    ).toThrow(/cannot measure .*No Such Face Anywhere/);
  });
});

test("a script without spaces breaks between its words", () => {
  const parts = pieces("你好，世界。「好」 ok สวัสดีชาวโลก");
  expect(parts.join("")).toBe("你好，世界。「好」 ok สวัสดีชาวโลก");
  expect(parts).toContain("你好，");
  expect(parts).toContain("「好」 ");
  expect(parts).toContain("สวัสดี");
  expect(pieces("well-known  fact")).toEqual(["well-known ", "fact"]);
});
