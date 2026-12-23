/**
 * Multi-beat launch reel built with `@nakkash/sdk` (~120 lines of TypeScript).
 *
 * Try:
 *   bun run examples/launch-reel.ts                       # build + nakkash check
 *   bun run examples/launch-reel.ts --scale 2             # 4K (3840x2160) build + check
 *   bun run examples/launch-reel.ts --out /tmp/reel.mp4   # render MP4
 *   bun run examples/launch-reel.ts --sheet 12,48,92,138 --out /tmp/sheet.png
 */

import {
  CURVES,
  cameraRig,
  contrastScrim,
  createScene,
  f,
  filmGrain,
  odometer,
  opticalRim,
  progressBar,
  roundedRectPath,
  runCli,
  thermalText,
  waveform,
} from "../src/index.ts";

export function buildLaunchReel(scale = 1) {
  const scene = createScene({
    width: 1920,
    height: 1080,
    scale,
    fps: 24,
    bg: "#07090D",
    shutter: "180 -90 8",
  });

  const tl = scene.timeline();

  // Beat 1: Hero hook with 5-layer optical rim + cooling thermal typography
  tl.beat("hook", { dur: f(64) }, (b) => {
    const { pivotId } = cameraRig(b, {
      pivotAnim: {
        scale: [
          [0, 1.0, CURVES.livingDrift],
          [64, 1.024],
        ],
      },
    });

    // Subtle radial atmosphere (zero Gaussian blob clutter)
    b.shapes({
      id: "hook-atmo",
      at: "center center",
      check: { offscreen: "intended", unsafe: "intended" },
      shapes: [
        { ellipse: b.pt(1600, 1000) },
        {
          "gradient-fill": [
            { stop: "#12243B", opacity: 0.45, offset: 0 },
            { stop: "#07090D", opacity: 0, offset: 1 },
          ],
          type: "radial",
          start: [0, 0],
          end: [b.px(800), 0],
        },
      ],
    });

    const framePath = roundedRectPath(-740, -360, 1480, 720, 32, b.scaler);
    opticalRim(b, {
      idPrefix: "hook-rim",
      path: framePath,
      intensity: 0.72,
      parent: pivotId,
    });

    contrastScrim(b, { color: "#05070B", opacity: 0.32 });

    thermalText(b, {
      id: "hook-title",
      text: "Pure Rust Video",
      fontSize: 132,
      weight: 700,
      position: [0, -70],
      align: "center",
      startFrame: 2,
      stagger: 0.22,
      parent: pivotId,
    });

    b.text({
      id: "hook-sub",
      text: "Typed scenes. Zero browser.",
      fontSize: 38,
      weight: 400,
      fill: "#C4D0DF",
      position: [0, 70],
      align: "center",
      tracking: "auto",
      parent: pivotId,
      span: "10f-64f",
      offset: "10f",
      in: "fade-up 24px 12f out-expo",
      out: "fade 5f in-quad",
    });
  });

  // Beat 2: Measured speed proof — rolling odometer + dual-layer waveform + bar
  tl.beat("proof", { dur: f(64), overlap: f(4) }, (b) => {
    b.rect({
      id: "proof-bg",
      w: 1920,
      h: 1080,
      fill: "#090B10",
      at: "center center",
      check: { offscreen: "intended", unsafe: "intended" },
      in: "fade 4f out-cubic",
    });

    b.text({
      id: "proof-label",
      text: "1080p render time",
      fontSize: 32,
      weight: 500,
      fill: "#9FB2C8",
      at: ["center", 300],
      align: "center",
      span: "4f-64f",
      offset: "4f",
      in: "fade-up 18px 10f out-expo",
    });

    odometer(b, {
      id: "proof-speed",
      value: "0.8s",
      center: [960, 460],
      fontSize: 164,
      weight: 800,
      fill: "#F4F7FB",
      span: "4f-64f",
      offset: "4f",
      startFrame: 0,
      rollFrames: 14,
      columnStagger: 3,
    });

    waveform(b, {
      idPrefix: "proof-wave",
      count: 28,
      center: [960, 680],
      width: 820,
      maxHeight: 84,
      barWidth: 10,
      unplayedColor: "#253042",
      playedColor: "#4FF0C2",
      playStart: 8,
      playEnd: 52,
    });

    progressBar(b, {
      id: "proof-bar",
      center: [960, 790],
      w: 820,
      h: 6,
      radius: 3,
      trackFill: "#1A2230",
      fill: "#4FF0C2",
      startFrame: 8,
      durFrames: 44,
      curve: CURVES.opticalGlide,
    });
  });

  // Beat 3: Quiet monochrome closing lockup
  tl.beat("close", { dur: f(56), overlap: f(4) }, (b) => {
    b.rect({
      id: "close-bg",
      w: 1920,
      h: 1080,
      fill: "#07090D",
      at: "center center",
      check: { offscreen: "intended", unsafe: "intended" },
      in: "fade 4f out-cubic",
    });

    b.text({
      id: "close-mark",
      text: "nakkash",
      fontSize: 118,
      weight: 700,
      fill: "#F4F5F7",
      at: ["center", 500],
      align: "center",
      tracking: "auto",
      span: "4f-56f",
      offset: "4f",
      anim: {
        scale: [
          [0, 1.42, CURVES.monumentalSlam],
          [10, 1.0, CURVES.livingDrift],
          [52, 1.022],
        ],
      },
    });

    b.text({
      id: "close-url",
      text: "github.com/lefinehq/nakkash",
      fontSize: 30,
      weight: 400,
      fill: "#9FB2C8",
      at: ["center", 615],
      align: "center",
      span: "8f-56f",
      offset: "8f",
      in: "fade 8f out-cubic",
    });
  });

  filmGrain(scene, { seed: 42 });
  return scene;
}

if (import.meta.main) {
  const code = runCli(({ scale }) => buildLaunchReel(scale));
  process.exit(code);
}
