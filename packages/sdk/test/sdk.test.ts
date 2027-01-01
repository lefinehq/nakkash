import { describe, expect, test } from "bun:test";
import {
  Scaler,
  circleArcPath,
  createScene,
  cubic,
  f,
  localSpan,
  outBack,
  parseCheckJson,
  parseCheckOutput,
  parseDigests,
  parseFrameDigests,
  parseSheetSummary,
  roundedRectPath,
  roundNum,
  s,
  sampleCubicPath,
  solveCubicBezier,
  span,
  speed,
  spring,
  steps,
  toFrames,
  toSeconds,
} from "../src/index.ts";
import { buildTwoBeat } from "../examples/two-beat.ts";

describe("time helpers", () => {
  test("converts frames and seconds deterministically", () => {
    expect(f(24)).toBe("24f");
    expect(s(1.5)).toBe("1.5s");
    expect(span(0, f(48))).toBe("0f-48f");
    expect(toFrames("2s", 24)).toBe(48);
    expect(toFrames("12f", 24)).toBe(12);
    expect(toFrames(30, 30)).toBe(30);
    expect(toSeconds("12f", 24)).toBe(0.5);
    expect(roundNum(-0, 2)).toBe(0);
  });

  test("localSpan locks offset to span start", () => {
    const ls = localSpan("56f", "22f", 24);
    expect(ls.span).toBe("56f-78f");
    expect(ls.offset).toBe("56f");
    expect(ls.startFrame).toBe(56);
    expect(ls.endFrame).toBe(78);
  });
});

describe("curves and samplers", () => {
  test("validates curve builders", () => {
    expect(cubic(0.16, 1, 0.3, 1)).toBe("cubic(.16,1,.3,1)");
    expect(spring(0.3, "12f")).toBe("spring(.3,12f)");
    expect(steps(4, true)).toBe("steps(4,start)");
    expect(speed(0, 0.33, 0, 0.33)).toBe("speed(0,.33,0,.33)");
    expect(outBack(1.35)).toBe("out-back(1.35)");
    expect(() => cubic(-0.1, 0, 0.5, 1)).toThrow(RangeError);
    expect(() => spring(1)).toThrow(RangeError);
    expect(() => steps(0)).toThrow(RangeError);
  });

  test("cubic-Bezier solver matches linear identity and monotonic ease", () => {
    expect(solveCubicBezier(0, 0, 1, 1, 0)).toBe(0);
    expect(solveCubicBezier(0, 0, 1, 1, 0.5)).toBeCloseTo(0.5, 5);
    expect(solveCubicBezier(0, 0, 1, 1, 1)).toBe(1);
    expect(solveCubicBezier(0.16, 1, 0.3, 1, 0.25)).toBeGreaterThan(0.6);
  });
});

describe("Scaler and geometry", () => {
  test("scales 1080p design coordinates cleanly to 4K", () => {
    const s2 = new Scaler(2, 1920, 1080);
    expect(s2.sizeSpec).toBe("3840x2160");
    expect(s2.center).toEqual([1920, 1080]);
    expect(s2.px(12.5)).toBe(25);
    expect(s2.pt(960, 540)).toEqual([1920, 1080]);
    expect(s2.rect(300, 100, 16)).toBe("600x200 r32");
    expect(s2.font("Inter Variable", 48, 700)).toBe("Inter Variable 96 700");
    expect(s2.at("center", 420)).toBe("center 840");
    expect(s2.trackPx([[0, 10, "out-cubic"], [12, 50]])).toEqual([
      [0, 20, "out-cubic"],
      [12, 100],
    ]);
  });

  test("generates pure cubic rounded rects and arcs with no SVG A command", () => {
    const rectD = roundedRectPath(100, 100, 400, 200, 24);
    expect(rectD).not.toContain("A");
    expect(rectD).toContain("C");

    const arc = circleArcPath(500, 500, 120, 0, Math.PI);
    expect(arc.d).not.toContain("A");
    expect(arc.segments.length).toBe(2);

    const sampled = sampleCubicPath({
      segments: arc.segments,
      startFrame: 0,
      endFrame: 10,
      cubicEase: [0.16, 1, 0.3, 1],
    });
    expect(sampled.x.length).toBe(11);
    expect(sampled.x[0]).toEqual([0, 620]);
    expect(sampled.x[10]).toEqual([10, 380]);
  });
});

describe("SceneBuilder and TimelineCursor", () => {
  test("chains overlapping beats with exact local offsets and auto duration", () => {
    const scene = createScene({ width: 1920, height: 1080, fps: 24, scale: 2 });
    const tl = scene.timeline();

    const h1 = tl.beat("intro", { dur: f(60) }, (b) => {
      b.text({
        id: "t1",
        text: "First",
        fontSize: 100,
        at: ["center", 540],
        in: "fade-up 40px 12f out-cubic",
      });
    });
    const h2 = tl.beat("body", { dur: f(48), overlap: f(4) }, (b) => {
      b.rect({ id: "r1", w: 200, h: 100, radius: 12, fill: "#FFFFFF", at: "center center" });
    });

    expect(h1).toEqual({ id: "intro", layerId: "beat-intro", startFrame: 0, endFrame: 60, durFrames: 60 });
    expect(h2).toEqual({ id: "body", layerId: "beat-body", startFrame: 56, endFrame: 104, durFrames: 48 });

    const doc = scene.toJSON();
    expect(doc.nakkash).toBe(1);
    expect(doc.size).toBe("3840x2160");
    expect(doc.dur).toBe("104f");
    expect(doc.labels).toEqual({ intro: "0f", body: "56f" });
    expect(doc.layers.map((l) => [l.id, l.span, l.offset])).toEqual([
      ["beat-intro", "0f-60f", "0f"],
      ["beat-body", "56f-104f", "56f"],
    ]);
    const introLayer = doc.comps?.intro?.layers[0];
    expect(introLayer?.font).toBe("Inter Variable 200");
    expect(introLayer?.at).toBe("center 1080");
    expect(introLayer?.in).toBe("fade-up 80px 12f out-cubic");
  });

  test("supports 3D camera, lights, spheres, pivots, and adjust layers", () => {
    const scene = createScene({ dur: f(48), scale: 2 });
    scene.camera({ id: "cam", position: [960, 540], z: -1500, zoom: 1500, target: [960, 540] });
    scene.light({ id: "key", light: "directional", color: "#FFFFFF", position: [400, -400], z: -800 });
    scene.pivot({ id: "piv", threeD: true, at: "center center" });
    scene.sphere({ id: "orb", radius: 100, color: "#4080FF", parent: "piv" });
    scene.adjust({ id: "fx", fx: [{ "gaussian-blur": 4 }] });

    const layers = scene.toJSON().layers;
    expect(layers[0]?.zoom).toBe(3000);
    expect(layers[0]?.z).toBe(-3000);
    expect(layers[3]?.sphere).toBe(200);
    expect(layers[4]?.adjust).toBe(true);
  });

  test("rejects duplicate layer ids in the same comp", () => {
    const scene = createScene({ dur: f(24) });
    scene.rect({ id: "dup", w: 100, h: 100, fill: "#FFFFFF" });
    expect(() => scene.rect({ id: "dup", w: 100, h: 100, fill: "#FFFFFF" })).toThrow(
      /duplicate layer id "dup"/,
    );
  });

  test("imageSequence handles 1-based ping-pong and remap indexing", () => {
    const scene = createScene({ dur: f(10) });
    scene.imageSequence({
      idPrefix: "pp",
      pattern: (n) => `f_${String(n).padStart(4, "0")}.png`,
      sourceCount: 3,
      durationFrames: 6,
      indexBase: 1,
      mode: "ping-pong",
    });
    const files = scene.toJSON().layers.map((l) => l.image);
    expect(files).toEqual([
      "f_0001.png",
      "f_0002.png",
      "f_0003.png",
      "f_0002.png",
      "f_0001.png",
      "f_0002.png",
    ]);
  });
});

describe("runner parsers and example", () => {
  test("parseCheckOutput and parseDigests handle real CLI output", () => {
    expect(parseCheckOutput("OK 20\n")).toEqual({
      checkedCount: 20,
      errors: [],
      warnings: [],
      measurements: [],
    });
    const res = parseCheckOutput(
      'E title: contrast 2.1 below 3.0\n  fix: title fill=#FFFFFF\nW judder bar 10-20f 90px/f >11; fix: bar mblur=true\n',
    );
    expect(res.errors).toEqual([
      {
        severity: "E",
        line: "E title: contrast 2.1 below 3.0",
        fix: "title fill=#FFFFFF",
      },
    ]);
    expect(res.warnings).toEqual([
      {
        severity: "W",
        line: "W judder bar 10-20f 90px/f >11; fix: bar mblur=true",
        fix: "bar mblur=true",
      },
    ]);
    expect(
      parseDigests(
        "frame 20 1920x1080 sha256:23ccf58f53bbb515f61f3532b576d153b73bfbe9475c34c52a5a84abd7b42b6e\n",
      ),
    ).toEqual(["23ccf58f53bbb515f61f3532b576d153b73bfbe9475c34c52a5a84abd7b42b6e"]);
    expect(
      parseFrameDigests(
        "frame 20 1920x1080 sha256:23ccf58f53bbb515f61f3532b576d153b73bfbe9475c34c52a5a84abd7b42b6e\n",
      ),
    ).toEqual({
      20: "23ccf58f53bbb515f61f3532b576d153b73bfbe9475c34c52a5a84abd7b42b6e",
    });
    expect(
      parseSheetSummary(
        "sheet written to /tmp/qa.png (4 tiles, 1960x286, frames: 12, 36, 60, 84)\n",
      ),
    ).toEqual({ frames: [12, 36, 60, 84], width: 1960, height: 286 });

    const jsonParsed = parseCheckJson(
      JSON.stringify({
        ok: false,
        passed: 18,
        known: 1,
        applied_fixes: [],
        skipped_fixes: [],
        violations: [
          {
            severity: "E",
            code: "offscreen",
            layer: "card",
            first_frame: 0,
            last_frame: 10,
            measure: "+20px",
            value: 20,
            limit: 0,
            unit: "px",
            fix: 'card at="center 540"',
            line: 'E offscreen card 0-10f +20px; fix: card at="center 540"',
          },
        ],
      }),
    );
    expect(jsonParsed?.checkedCount).toBe(18);
    expect(jsonParsed?.knownCount).toBe(1);
    expect(jsonParsed?.errors[0]?.code).toBe("offscreen");
    expect(jsonParsed?.errors[0]?.layer).toBe("card");
    expect(jsonParsed?.errors[0]?.fix).toBe('card at="center 540"');
    expect(jsonParsed?.measured).toEqual({});

    const measured = parseCheckJson(
      JSON.stringify({
        ok: true,
        passed: 1,
        violations: [],
        measured: { offscreen: 1 },
        measurements: [
          {
            severity: "M",
            code: "offscreen",
            fix: 'card at="center 540"',
            line: 'M offscreen card 0-10f +20px; edit: card at="center 540"',
          },
        ],
      }),
    );
    expect(measured?.errors).toEqual([]);
    expect(measured?.measured).toEqual({ offscreen: 1 });
    expect(measured?.measurements[0]?.severity).toBe("M");

    const lines = parseCheckOutput(
      'M offscreen card 0-10f +20px; edit: card at="center 540"\nMEASURED 2: easing 2; list them with --measure\nOK 1\n',
    );
    expect(lines.checkedCount).toBe(1);
    expect(lines.errors.length + lines.warnings.length).toBe(0);
    expect(lines.measurements[0]?.fix).toBe('card at="center 540"');
  });

  test("two-beat example scales cleanly between 1x and 2x", () => {
    const hd = buildTwoBeat(1).toJSON();
    const uhd = buildTwoBeat(2).toJSON();
    expect(hd.size).toBe("1920x1080");
    expect(uhd.size).toBe("3840x2160");
    expect(hd.dur).toBe(uhd.dur);
    expect(Object.keys(hd.comps ?? {})).toEqual(["intro", "outro"]);
  });
});

test("a scene that says no frame rate has the format's", () => {
  expect(createScene({ dur: f(1) }).toJSON().fps).toBe(30);
});
