# `@nakkash/sdk`

Zero-dependency TypeScript scene builder, motion recipe library, and CLI runner for the [`nakkash`](../../README.md) video engine, designed for instant execution under **Bun** (and Node 22+).

Instead of hand-writing large JSON files or one-off Python generators, describe beats, parametric layouts, and studio recipes in typed TypeScript and validate or render directly through `nakkash`:

```bash
# Build JSON + run `nakkash check` in ~20ms
bun run examples/launch-reel.ts

# Scale the exact same 1080p script to 4K (3840x2160)
bun run examples/launch-reel.ts --scale 2

# Render a full MP4
bun run examples/launch-reel.ts --out /tmp/launch-reel.mp4

# Render a tiled milestone contact sheet PNG
bun run examples/launch-reel.ts --sheet 12,48,92,138 --out /tmp/sheet.png
```

## Why this exists

- **No local-time `offset` drift:** `scene.beat(...)` and `scene.timeline()` create one subcomp per beat and mount it with matching `span` and `offset`, so every beat animates on local `0..dur` frames and overlaps adjust automatically.
- **One script for 1080p and 4K:** Pass `scale: 1` or `scale: 2` (`--scale 2`) to `createScene`; all design-space coordinates, fonts, corner radii, blur radii, camera focal lengths, and pixel tracks scale together while dimensionless properties (`opacity`, `rotate`, `tracking`, `scale`) stay untouched.
- **Type-checked against `nakkash-format`:** Blend modes, check rule overrides, curve syntax, text style keys, and layer properties mirror `crates/nakkash-format`.
- **Reusable studio recipes (`@nakkash/sdk/recipes`):** `cameraRig`, `thermalText`, `odometer`, `opticalRim`, `wipeMatte`, `progressBar`, `waveform`, `contrastScrim`, `filmGrain`, `irisBloom`, `defocusEnvelope`, and `whipGlideKeyframes`.
- **Clean CLI loop (`@nakkash/sdk/runner`):** `checkScene`, `renderScene`, `renderContactSheet`, and `runCli` manage temporary files cleanly and parse `nakkash check` findings and `--digest` frame hashes.

## Quick start

```ts
import {
  CURVES,
  createScene,
  f,
  runCli,
  thermalText,
} from "@nakkash/sdk";

export function buildIntro(scale = 1) {
  const scene = createScene({
    width: 1920,
    height: 1080,
    scale,
    fps: 24,
    bg: "#090A0B",
    shutter: "180 -90 8",
  });

  const tl = scene.timeline();

  tl.beat("open", { dur: f(60) }, (b) => {
    thermalText(b, {
      id: "headline",
      text: "Hello, nakkash.",
      fontSize: 128,
      weight: 700,
      at: ["center", 540],
      align: "center",
      startFrame: 2,
    });
  });

  tl.beat("close", { dur: f(48), overlap: f(4) }, (b) => {
    b.text({
      id: "url",
      text: "lefinehq/nakkash",
      fontSize: 48,
      weight: 600,
      at: "center center",
      align: "center",
      in: "fade-up 24px 12f out-expo",
      anim: {
        scale: [
          [12, 1.0, CURVES.livingDrift],
          [48, 1.02],
        ],
      },
    });
  });

  return scene;
}

if (import.meta.main) {
  process.exit(runCli(({ scale }) => buildIntro(scale)));
}
```

## Subpath exports

- `@nakkash/sdk` — full public API (builders, types, time, curves, geometry, recipes, runner)
- `@nakkash/sdk/recipes` — studio motion recipes only
- `@nakkash/sdk/runner` — CLI bridge (`checkScene`, `renderScene`, `renderContactSheet`, `runCli`)

## Running tests

```bash
cd packages/sdk
bun test
```

Integration tests automatically invoke `nakkash` when available on `PATH` (or via `NAKKASH_BIN`) to prove emitted scenes pass `nakkash check` and render deterministically at both 1080p and 4K.
