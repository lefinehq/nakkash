### D362. TypeScript SDK for parametric scene authoring

**Status:** proposed, 2026-12-23.

**Context.** Authoring multi-beat scenes directly in raw JSON requires hand-maintaining cumulative frame spans, local `offset` time shifts, and resolution-dependent coordinates. In practice, scripts frequently introduce local-time `offset` drift, duplicate layer ids, or unscaled coordinates when switching between 1080p and 4K.

**Decision.** Add a zero-dependency TypeScript SDK under `packages/sdk/` (`@nakkash/sdk`), runnable directly under Bun (and Node 22+ ESM) without a build or package-install step, limited strictly to generic engine primitives:

- **Typed format mirror (`src/types.ts`):** TypeScript types aligned with `nakkash-format` (`SceneDoc`, `CompDoc`, `LayerDoc`, all 23 `BlendMode` values, `CheckRule`, `TextStyle`, `TextAnimatorItem`, `ShapeItem`, `EffectItem`, `CurveSpec`, and `PresetName`).
- **Beat and timeline builders (`src/scene.ts`, `src/time.ts`):** `scene.beat(...)` and `scene.timeline()` create one subcomp per beat and mount it on the root timeline with matching `span` and `offset`, keeping every beat's local tracks anchored at frame 0 while handling beat overlaps and automatic scene duration. Duplicate layer ids in a composition fail immediately at build time.
- **Parametric resolution scaling and path geometry (`src/geometry.ts`, `src/curves.ts`):** `Scaler` scales design-space pixel quantities (coordinates, dimensions, font sizes, camera focal lengths, pixel tracks, and `px` behaviour distances) by a single `scale` multiplier (`1` for 1080p, `2` for 4K) while leaving dimensionless values (`opacity`, `rotate`, `tracking`, `scale`) untouched. Validated curve builders (`cubic`, `spring`, `steps`, `speed`, `outBack`), a cubic-Bezier solver, and pure cubic rounded-rectangle and circular-arc path helpers stay format-generic.
- **CLI runner (`src/runner.ts`):** `checkScene`, `renderScene`, `renderContactSheet`, and drop-in `runCli` wrap the `nakkash` binary, clean up temporary scene files in `finally` blocks, and parse `nakkash check` findings and `--digest` frame hashes.
- **Example and test suite (`examples/two-beat.ts`, `test/`):** A minimal two-beat example verified by Bun unit and live `nakkash` integration tests at both 1080p and 4K.

**Why.** TypeScript on Bun executes a scene generator in ~20 ms with zero virtual-environment setup and static type checking before invoking `nakkash`. Keeping the SDK strictly generic avoids baking stylistic templates from any single production into the core API and preserves the Rust engine as the single renderer and check authority.

**Consequences.** Any new scene-format keys added in `crates/nakkash-format` should be reflected in `packages/sdk/src/types.ts` (and can later be generated directly from `nakkash-format` registries). The package uses standard ESM subpath exports (`.`, `./runner`) ready for npm publishing.
