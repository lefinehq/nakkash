### D208. Legacy Noise maps to `add-noise`

**Status:** accepted, 2026-12-17.

**Context.** Five corpus templates (`m563`, `m564`, `m591`, `m595`, and `m787`) carry `15` enabled instances of the legacy Noise effect alongside newer projects using the modern Noise effect ([D153](D153-noise-moves-each-level-by-a-hashed-draw-for-each-moment.md)). Decoded `.aep` effect definitions across all five templates show the exact same four parameter slots and defaults as modern Noise (`-0000` layer input, `-0001` Amount of Noise `0..=100` resting at `0`, `-0002` Noise Type / Use Color Noise checkbox resting on `true`, `-0003` Clipping checkbox resting on `true`), in two variants (with and without built-in compositing options). Previously the importer mapped only the modern Noise effect and reported the legacy effect unsupported.

**Decision.**

- Share one data-driven row table (`noise_rows!`) in `nakkash-import` between modern and legacy Noise, mapping legacy Noise onto `add-noise`:
  - `-0001` (`Amount of Noise`) maps to `amount` (`Percent`, `0..=1`, `Missing::Parameter`).
  - `-0002` (`Noise Type` / Use Color Noise) maps to setting `color` (`0 => off`, `1 => on`, `Missing::Parameter`).
  - `-0003` (`Clipping`) maps to setting `clipping` (`0 => off`, `1 => on`, `Missing::Parameter`).
  - `-0000` (layer input, its own) and the GPU-rendering selector are ignored; built-in compositing (`mix`, [D167](D167-an-effect-may-mix-its-result-with-what-came-before-it.md)) continues to map through the shared effect built-in group handler.

**Why.** Both project effects share identical parameter indices, bounds, defaults, and percentage-of-range semantics ([D198](D198-noise-spreads-its-amount-across-both-sides.md)), so sharing one `noise_rows!` row definition onto `add-noise` eliminates all `15` unsupported findings without adding a duplicate scene item or special-casing raster behavior.

**What is verified and what is derived.**

- **Verified:** Unit test `legacy_noise_maps_to_add_noise` verifies Variant #0 (omitted checkboxes keeping definition defaults `on`), Variant #1 (monochrome `color: "off"`, unclipped `clipping: "off"`, built-in `mix`, and ignored GPU switch), animated keyframes (`0 -> 33` scaled to `0 -> 0.33`), omitted amount defaults, zero unsupported findings, and static `export::plan` patch planning back to `0..=100` units.
- **Derived:** Legacy Noise's `Amount of Noise` (`0..=100`) and checkbox polarity match modern Noise (`D153`, `D198`) based on the decoded `.aep` parameter definitions and observed template settings (`2%`–`33%`); corpus fidelity measurements on `m563`, `m564`, `m591`, `m595`, and `m787` remain to be measured on a local corpus run.

**Consequences.** Modern Noise scenes and imports are unchanged (the GPU-rendering selector is also safely ignored on modern Noise if present). Static `Amount of Noise` edits on imported legacy Noise effects round-trip through `export.rs`'s inverse percent conversion.
