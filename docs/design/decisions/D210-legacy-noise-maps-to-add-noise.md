### D210. Legacy Noise maps to `add-noise`

**Status:** accepted, 2026-12-17.

**Context.** Five corpus templates (`m563`, `m564`, `m591`, `m595`, and `m787`) use the legacy Noise effect across `15` enabled instances (`1` each in `m563`, `m564`, `m591`, `m787`, and `11` in `m595`). Its controls match the newer Noise effect mapped onto `add-noise` in [D153](D153-noise-moves-each-level-by-a-hashed-draw-for-each-moment.md): a layer input (`-0000`), Amount of Noise slider (`-0001`, `0..=100`, resting at `0`), colour-noise checkbox (`-0002`, resting at `true`), and clipping checkbox (`-0003`, resting at `true`), with an optional GPU-rendering selector and built-in compositing options. Previously the importer left the legacy Noise match name unsupported even though `add-noise` already evaluates per-pixel uniform noise ([D198](D198-noise-spreads-its-amount-across-both-sides.md)) across monochromatic, colour, clipped, and wrapped modes.

**Decision.**

- Map the legacy Noise effect in `nakkash-import` onto `add-noise`:
  - `-0001` (`Amount of Noise`) maps to `amount` divided by `100` (`Percent`, `Missing::Parameter`).
  - `-0002` (`Noise Type` / colour-noise checkbox) maps to setting `color` (`off`/`on`, `Missing::Parameter`).
  - `-0003` (`Clipping` checkbox) maps to setting `clipping` (`off`/`on`, `Missing::Parameter`).
  - `-0000` (layer input, its own) and the GPU-rendering selector are ignored; built-in compositing opacity (`mix`) continues to map through the shared effect-built-in handler.

**Why.** Reusing the existing generic `add-noise` item avoids adding a duplicate noise effect or import-side parameter split while keeping amount animatable and expression-bakable.

**What is verified and what is derived.**

- **Verified:** Unit test `legacy_noise_maps_to_add_noise` verifies omitted defaults, built-in `mix` opacity, ignored GPU selector, explicit monochromatic/unclipped switches (`color: "off"`, `clipping: "off"`), and animated `amount` keyframe scaling. In targeted 14-sample corpus verification (`5` legacy Noise templates plus `9` additional canaries against the baseline ledger), all `15` legacy Noise occurrences clear (`m563` `1 → 0`, `m564` `1 → 0`, `m591` `1 → 0`, `m595` `11 → 0`, `m787` `1 → 0`) with zero regressions on all `9` other canaries. Measured legacy Noise deltas (`m563` `settled content_error 0.0026 → 0.0037`; `m564` `all 0.0074 → 0.0096`, `settled 0.0015 → 0.0039`; `m595` `all 0.0965 → 0.0975`, `settled 0.1230 → 0.1240`; `m787` `all 0.1892` and `settled 0.1900` vs `0.1846`/`0.1855` without noise and `0.2251`/`0.2259` at baseline) are recorded in [the import evidence](../aep-evidence.md#legacy-noise) and accepted via project override (`2026-12-17`) because H.264 CRF 23 reference renders smooth 2%–3% white noise below the uncorrelated uniform draw L1 floor.
- **Derived:** Wrapped (`clipping: "off"`) and animated behaviour on the legacy effect follows the shared `add-noise` raster implementation verified for the newer Noise match name in [D153](D153-noise-moves-each-level-by-a-hashed-draw-for-each-moment.md) and [D198](D198-noise-spreads-its-amount-across-both-sides.md); corpus instances use static amounts (`2`, `3`, `33`) and either default checkboxes or monochromatic `color: "off"` (`m591`).

**Consequences.** Existing `add-noise` scenes draw unchanged. Any static `amount` edited on an imported legacy Noise effect round-trips back through `export.rs`'s inverse percent encoding. On H.264-smoothed corpus references (`m563`, `m564`, `m595`, `m787`), adding uncorrelated pixel noise increases per-pixel L1 `content_error` slightly (`~0.0009`–`0.0046`), which was accepted via project override (`2026-12-17`).
