# `@nakkash/sdk`

Zero-dependency TypeScript scene builder and CLI runner for the [`nakkash`](https://github.com/lefinehq/nakkash) video engine, runnable directly under **Bun** and **Node 22+**.

New here? Start with the guide, [Films in TypeScript](https://github.com/lefinehq/nakkash/blob/development/docs/guide/sdk.md).

## Install

```bash
bun add @nakkash/sdk
# or
npm install @nakkash/sdk
```

Requires the `nakkash` binary on `PATH` (or `NAKKASH_BIN`): `cargo install --locked nakkash`.

Describe typed beats, parametric layouts, and curves in TypeScript and run `nakkash check` or `nakkash render` directly:

```bash
# Build JSON + run `nakkash check`
bun run examples/two-beat.ts

# Scale the exact same 1080p script to 4K (3840x2160)
bun run examples/two-beat.ts --scale 2

# Render a full MP4
bun run examples/two-beat.ts --out /tmp/two-beat.mp4

# Single-command verify: structured check + native labeled contact sheet (no ffmpeg)
bun run examples/two-beat.ts --verify --out /tmp/verify.png --state /tmp/state.json

# Render a native labeled contact sheet (auto-sampled from beats or explicit frames)
bun run examples/two-beat.ts --sheet auto --out /tmp/sheet.png
bun run examples/two-beat.ts --sheet 12,48,84,112 --out /tmp/sheet.png

# Preview one named beat at half resolution
bun run examples/two-beat.ts --beat intro --fast --render-scale 0.5 -o /tmp/intro.mp4
```

## What is included

- **Format types (`src/types.ts`):** TypeScript definitions aligned with `crates/nakkash-format` (`SceneDoc`, `CompDoc`, `LayerDoc`, all 23 blend modes, check rule overrides, text styles/animators, shape items, effects, curves, and presets).
- **Beat & timeline builders (`src/scene.ts`, `src/time.ts`):** `scene.beat(...)` and `scene.timeline()` create one subcomp per beat and mount it with matching `span` and `offset`, keeping each beat's local timeline anchored at frame 0 and computing overlaps and total duration automatically.
- **Parametric scaling & geometry (`src/geometry.ts`, `src/curves.ts`):** `Scaler` scales design-space pixel coordinates, dimensions, font sizes, focal lengths, pixel tracks, and `px` behaviour distances by a single multiplier (`1` for 1080p, `2` for 4K) while leaving dimensionless values (`opacity`, `rotate`, `tracking`, `scale`) untouched. Includes validated curve builders (`cubic`, `spring`, `steps`, `speed`, `outBack`), a cubic-Bezier solver, and pure cubic rounded-rectangle and circular-arc paths.
- **CLI runner (`src/runner.ts`):** `checkScene`, `verifyScene`, `renderScene`, `renderContactSheet`, and drop-in `runCli` invoke `nakkash` natively (using `check --json`, `render --sheet`, `--beat`, `--scale`, and digest change tracking with zero external `ffmpeg` dependency) and clean up temporary files in `finally` blocks.

## Quick start

```ts
import { createScene, cubic, f, runCli } from "@nakkash/sdk";

export function buildScene(scale = 1) {
  const scene = createScene({
    width: 1920,
    height: 1080,
    scale,
    fps: 24,
    bg: "#0B0D12",
  });

  const tl = scene.timeline();

  tl.beat("open", { dur: f(60) }, (b) => {
    b.text({
      id: "headline",
      text: "Hello, nakkash.",
      fontSize: 112,
      weight: 700,
      at: ["center", 540],
      align: "center",
      in: "fade-up 36px 12f out-expo",
    });
  });

  tl.beat("close", { dur: f(48), overlap: f(4) }, (b) => {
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
      id: "url",
      text: "lefinehq/nakkash",
      fontSize: 48,
      weight: 600,
      at: "center center",
      align: "center",
      span: "4f-48f",
      offset: "4f",
      anim: {
        scale: [
          [0, 1.15, cubic(0.16, 1, 0.3, 1)],
          [10, 1.0],
        ],
      },
    });
  });

  return scene;
}

if (import.meta.main) {
  process.exit(runCli(({ scale }) => buildScene(scale)));
}
```

## Subpath exports

- `@nakkash/sdk` — full public API (types, time, curves, geometry, scene builder, runner)
- `@nakkash/sdk/runner` — CLI bridge (`checkScene`, `renderScene`, `renderContactSheet`, `runCli`)

## Running tests

```bash
cd packages/sdk
bun test
```

Integration tests invoke `nakkash` when available on `PATH` (or via `NAKKASH_BIN`) to verify emitted scenes pass `nakkash check` and render deterministically at 1080p and 4K.
