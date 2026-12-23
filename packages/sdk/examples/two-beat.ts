/**
 * Minimal two-beat parametric scene built with core `@nakkash/sdk` primitives.
 *
 * Try:
 *   bun run examples/two-beat.ts                       # build + nakkash check
 *   bun run examples/two-beat.ts --scale 2             # 4K (3840x2160) build + check
 *   bun run examples/two-beat.ts --out /tmp/scene.mp4  # render MP4
 *   bun run examples/two-beat.ts --sheet 12,48,84,112 --out /tmp/sheet.png
 */

import {
  createScene,
  cubic,
  f,
  roundedRectPath,
  runCli,
} from "../src/index.ts";

export function buildTwoBeat(scale = 1) {
  const scene = createScene({
    width: 1920,
    height: 1080,
    scale,
    fps: 24,
    bg: "#0B0D12",
    shutter: "180 -90 8",
  });

  const tl = scene.timeline();

  tl.beat("intro", { dur: f(60) }, (b) => {
    b.shapes({
      id: "frame",
      anchor: [0, 0],
      position: [0, 0],
      check: { offscreen: "intended", unsafe: "intended" },
      shapes: [
        { path: roundedRectPath(240, 200, 1440, 680, 28, b.scaler) },
        { stroke: "#2E3A4D", width: b.px(2) },
      ],
    });

    b.text({
      id: "title",
      text: "Parametric scenes",
      fontSize: 112,
      weight: 700,
      fill: "#F4F5F7",
      at: ["center", 480],
      align: "center",
      tracking: -28,
      in: "fade-up 36px 12f out-expo",
    });

    b.text({
      id: "subtitle",
      text: "Same script at 1080p and 4K.",
      fontSize: 38,
      weight: 400,
      fill: "#B6C2D2",
      at: ["center", 595],
      align: "center",
      span: "10f-60f",
      offset: "10f",
      in: "fade-up 20px 10f out-cubic",
    });
  });

  tl.beat("outro", { dur: f(60), overlap: f(4) }, (b) => {
    b.rect({
      id: "bg",
      w: 1920,
      h: 1080,
      fill: "#0B0D12",
      at: "center center",
      check: { offscreen: "intended", unsafe: "intended" },
      in: "fade 4f out-cubic",
    });

    b.text({
      id: "mark",
      text: "nakkash",
      fontSize: 104,
      weight: 700,
      fill: "#F4F5F7",
      at: ["center", 510],
      align: "center",
      tracking: -24,
      span: "4f-60f",
      offset: "4f",
      anim: {
        scale: [
          [0, 1.32, cubic(0.16, 1, 0.3, 1)],
          [10, 1.0, "in-out-sine"],
          [56, 1.02],
        ],
      },
    });

    b.text({
      id: "detail",
      text: "JSON checked and rendered in Rust.",
      fontSize: 32,
      weight: 400,
      fill: "#9FB0C4",
      at: ["center", 615],
      align: "center",
      span: "10f-60f",
      offset: "10f",
      in: "fade 8f out-cubic",
    });
  });

  return scene;
}

if (import.meta.main) {
  process.exit(runCli(({ scale }) => buildTwoBeat(scale)));
}
