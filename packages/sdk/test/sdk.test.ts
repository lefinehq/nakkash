import { describe, expect, test } from "bun:test";
import {
  CURVES,
  Scaler,
  cameraRig,
  circleArcPath,
  contrastScrim,
  createScene,
  cubic,
  defocusEnvelope,
  f,
  filmGrain,
  irisBloom,
  localSpan,
  odometer,
  opticalRim,
  outBack,
  parseCheckOutput,
  parseDigests,
  progressBar,
  proportionalTracking,
  roundedRectPath,
  roundNum,
  s,
  sampleTrimBead,
  solveCubicBezier,
  span,
  speed,
  spring,
  steps,
  thermalText,
  toFrames,
  toSeconds,
  waveform,
  whipGlideKeyframes,
  whipProgress,
  wipeMatte,
} from "../src/index.ts";
import { buildLaunchReel } from "../examples/launch-reel.ts";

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
    // Out-expo-like cubic(.16, 1, .3, 1) rises fast early.
    expect(solveCubicBezier(0.16, 1, 0.3, 1, 0.25)).toBeGreaterThan(0.6);
  });

  test("whipProgress hits 0.36 at split and 1 at end", () => {
    expect(whipProgress(0)).toBe(0);
    expect(whipProgress(0.28)).toBeCloseTo(0.36, 5);
    expect(whipProgress(1)).toBe(1);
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

    const bead = sampleTrimBead({
      segments: arc.segments,
      startFrame: 0,
      endFrame: 10,
      cubicEase: [0.16, 1, 0.3, 1],
    });
    expect(bead.x.length).toBe(11);
    expect(bead.x[0]).toEqual([0, 620]);
    expect(bead.x[10]).toEqual([10, 380]);
  });

  test("proportionalTracking scales negative tracking with display size", () => {
    expect(proportionalTracking(200)).toBe(-70);
    expect(proportionalTracking(128)).toBe(-38);
    expect(proportionalTracking(32)).toBe(-14);
    expect(proportionalTracking(16)).toBe(-4);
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
    // Verify 4K scaling propagated to subcomp text font, position, and behaviour distance
    const introLayer = doc.comps?.intro?.layers[0];
    expect(introLayer?.font).toBe("Inter Variable 200");
    expect(introLayer?.at).toBe("center 1080");
    expect(introLayer?.in).toBe("fade-up 80px 12f out-cubic");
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

describe("studio recipes", () => {
  test("thermalText switches glow blend mode by ground polarity", () => {
    const dark = createScene({ dur: f(48) });
    thermalText(dark, { id: "d", text: "Dark", fontSize: 80, theme: "dark" });
    const darkLayers = dark.toJSON().layers;
    expect(darkLayers[0]?.blend).toBe("add");
    expect(darkLayers[1]?.blend).toBe("add");

    const light = createScene({ dur: f(48), bg: "#FBFAF7" });
    thermalText(light, { id: "l", text: "Light", fontSize: 80, theme: "light" });
    const lightLayers = light.toJSON().layers;
    expect(lightLayers[0]?.blend).toBe("normal");
    expect(lightLayers[1]?.blend).toBe("normal");
  });

  test("all studio recipes emit structurally valid layers", () => {
    const scene = createScene({ dur: f(60), fps: 24 });
    const rig = cameraRig(scene);
    expect(rig.cameraId).toBe("cam");
    expect(rig.pivotId).toBe("piv");

    const rimIds = opticalRim(scene, {
      idPrefix: "rim",
      path: roundedRectPath(200, 200, 1520, 680, 24),
    });
    expect(rimIds.length).toBe(5);

    const odo = odometer(scene, { id: "odo", value: "0.8s", center: [960, 540] });
    expect(odo.layerIds.length).toBe(4);

    const matteId = wipeMatte(scene, {
      id: "wipe",
      direction: "left",
      startFrame: 0,
      durFrames: 12,
    });
    expect(matteId).toBe("wipe");

    const bar = progressBar(scene, {
      id: "bar",
      center: [960, 700],
      w: 600,
      h: 8,
      fill: "#4FF0C2",
      trackFill: "#1A2230",
      startFrame: 0,
      durFrames: 24,
    });
    expect(bar.trackId).toBe("bar-track");
    const barLayer = scene.toJSON().layers.find((l) => l.id === "bar");
    expect(barLayer?.anchor).toEqual([0, 4]);
    expect(barLayer?.position).toEqual([660, 700]);

    const waveIds = waveform(scene, {
      idPrefix: "wf",
      count: 8,
      center: [960, 820],
      width: 400,
      maxHeight: 60,
      unplayedColor: "#222B3A",
      playedColor: "#4FF0C2",
      playStart: 4,
      playEnd: 40,
    });
    expect(waveIds.length).toBe(16);

    contrastScrim(scene, { gradient: { from: "#000000", to: "#000000" } });
    irisBloom(scene, { idPrefix: "ib", startFrame: 20, fillColor: "#FFFFFF", ringColor: "#4FF0C2" });
    filmGrain(scene);

    const defocus = defocusEnvelope({ inStart: 0, outStart: 40 });
    expect(defocus.opacity.length).toBe(4);
    expect(defocus.blurriness.length).toBe(4);

    const whip = whipGlideKeyframes({
      startFrame: 10,
      durFrames: 12,
      from: [960, 540],
      to: [1920, 540],
    });
    expect(whip.x.length).toBe(13);
    expect(whip.scale[6]![1]).toBeLessThan(0.85);
  });

  test("parseCheckOutput extracts OK count, errors, warnings, and fix lines", () => {
    expect(parseCheckOutput("OK 20\n")).toEqual({
      checkedCount: 20,
      errors: [],
      warnings: [],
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
  });

  test("launch-reel example scales cleanly between 1x and 2x", () => {
    const hd = buildLaunchReel(1).toJSON();
    const uhd = buildLaunchReel(2).toJSON();
    expect(hd.size).toBe("1920x1080");
    expect(uhd.size).toBe("3840x2160");
    expect(hd.dur).toBe(uhd.dur);
    expect(Object.keys(hd.comps ?? {})).toEqual(["hook", "proof", "close"]);
  });
});
