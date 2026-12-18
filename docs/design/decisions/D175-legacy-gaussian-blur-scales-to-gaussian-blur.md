### D175. Legacy Gaussian blur scales to `gaussian-blur`

**Status:** accepted, 2026-12-15.

**Context.** Projects from older `.aep` versions store `ADBE Gaussian Blur` ("Gaussian Blur (Legacy)") alongside or instead of `ADBE Gaussian Blur 2` and `ADBE Fast Blur`. The import mapped `ADBE Gaussian Blur 2` and `ADBE Fast Blur` to `gaussian-blur`, leaving `ADBE Gaussian Blur` unsupported (two corpus samples, including one-gap `m551`), even though `gaussian-blur` already renders the same separable Gaussian filter with `SIGMA_PER_BLURRINESS = 0.3`.

**Decision.**

- The import maps `ADBE Gaussian Blur` to `gaussian-blur`:
  - `ADBE Gaussian Blur-0001` (`Blurriness`) maps to `blurriness` through `Convert::Times(4.0 / 3.0)` so both static values and animated keyframe values and speeds scale by `4 / 3`.
  - `ADBE Gaussian Blur-0002` (`Blur Dimensions`) maps to `dimensions` (`1 => both`, `2 => horizontal`, `3 => vertical`), and `ADBE Gaussian Blur-0003` maps to `edges` (`0 => transparent`, `1 => repeat`), both matching `ADBE Gaussian Blur 2` and `ADBE Fast Blur`.
  - `ADBE Gaussian Blur-0000` (layer input, its own) and `ADBE Force CPU GPU` are ignored.

**Why.** Measured against the reference frames of `m551` (at `0 s`, where `Blurriness = 30`), `gaussian-blur` blurs with `sigma = 0.3 * blurriness`, while legacy `ADBE Gaussian Blur` blurs ~33% wider (`sigma ≈ 0.4 * blurriness`, giving a factor of `4 / 3`). Keeping the conversion in the import's `Convert::Times` table preserves the single `gaussian-blur` scene item and `SIGMA_PER_BLURRINESS = 0.3` constant across CPU and GPU while inverting cleanly on export.

**What is verified and what is derived.** Measured against corpus reference renders: mapping `ADBE Gaussian Blur` at `4 / 3` clears `ADBE Gaussian Blur` from both `m551` (now `0` unsupported) and `m790` and lowers content error and failing pixel share on both templates. Derived: mapping `ADBE Gaussian Blur-0002` (`dimensions`) and `ADBE Gaussian Blur-0003` (`edges`, absent in both templates so `edges` rests at `"transparent"`) to the same choice tables as `ADBE Gaussian Blur 2` and `ADBE Fast Blur`, backed by the binary `pdnm` option order `Horizontal and Vertical|Horizontal|Vertical`.

**Consequences.** Existing `ADBE Gaussian Blur 2` and `ADBE Fast Blur` scenes draw unchanged; edits to an imported legacy blur's `blurriness` round-trip back through `export.rs`'s inverse factor (`1 / (4 / 3)`).
