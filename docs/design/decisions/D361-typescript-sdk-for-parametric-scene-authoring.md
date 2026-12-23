### D361. TypeScript SDK for parametric scene authoring

**Status:** proposed, 2026-12-23.

**Context.** Authoring multi-act flagship scenes directly in raw JSON requires hand-maintaining cumulative frame spans, local `offset` time shifts, resolution-dependent coordinates, and repetitive multi-layer effect stacks. In practice, agents and developers wrote 80–100 KB throwaway Python generators per video, repeatedly introducing local-time `offset` drift, anchor coordinate bugs, and polarity-broken additive glows on light grounds.

**Decision.** Add a zero-dependency TypeScript SDK under `packages/sdk/` (`@nakkash/sdk`), runnable directly under Bun (and Node 22+ ESM) without a build or package-install step:

- **Typed format mirror (`src/types.ts`):** TypeScript types aligned with `nakkash-format` (`SceneDoc`, `CompDoc`, `LayerDoc`, all 23 `BlendMode` values, `CheckRule`, `TextStyle`, `TextAnimatorItem`, `ShapeItem`, `EffectItem`, `CurveSpec`, and `PresetName`).
- **Beat and timeline builders (`src/scene.ts`, `src/time.ts`):** `scene.beat(...)` and `scene.timeline()` create one subcomp per beat and mount it on the root timeline with matching `span` and `offset`, keeping every beat's local tracks anchored at frame 0 while handling beat overlaps and automatic scene duration. Duplicate layer ids in a composition fail immediately at build time.
- **Parametric resolution scaling (`src/geometry.ts`, `src/curves.ts`):** `Scaler` scales design-space pixel quantities (coordinates, dimensions, font sizes, blur radii, camera focal lengths, pixel tracks, and `px` behaviour distances) by a single `scale` multiplier (`1` for 1080p, `2` for 4K) while leaving dimensionless values (`opacity`, `rotate`, `tracking`, `scale`, `stagger`) untouched. Pure cubic-Bezier rounded-rectangle and circular-arc path builders avoid SVG `A` arc issues during `trim` animations.
- **Reusable studio recipes (`src/recipes.ts`):** `cameraRig`, `thermalText` (polarity-aware `"add"` on dark vs `"normal"` on light), `opticalRim` (5-layer exponential bloom), `odometer` (slit-matted rolling digits with motion blur), `wipeMatte`, `progressBar`, `waveform`, `contrastScrim`, `filmGrain`, `irisBloom`, `defocusEnvelope`, and `whipGlideKeyframes`.
- **CLI runner (`src/runner.ts`):** `checkScene`, `renderScene`, `renderContactSheet`, and drop-in `runCli` wrap the `nakkash` binary, clean up temporary scene files in `finally` blocks, and parse `nakkash check` findings and `--digest` frame hashes.
- **Verified example and test suite (`examples/launch-reel.ts`, `test/`):** A 3-beat launch reel verified by Bun unit and live `nakkash` integration tests at both 1080p and 4K.

**Why.** TypeScript on Bun executes a full multi-beat scene generator in ~22 ms with zero virtual-environment setup, gives static checking before invoking `nakkash`, and meets developers and agents in a language both write reliably. Keeping the SDK zero-dependency and purely data-emitting preserves the Rust engine as the single renderer and check authority.

**Consequences.** Any new scene-format keys added in `crates/nakkash-format` should be reflected in `packages/sdk/src/types.ts` (and can later be code-generated directly from `nakkash-format` registries). The package is structured with standard ESM subpath exports (`.`, `./recipes`, `./runner`) ready for npm publishing when needed.
