### D207. Color Balance (HLS) maps to `hue-saturation`

**Status:** accepted, 2026-12-17.

**Context.** Four corpus templates (`m593`, `m782`, `m784`, and `m787`) use the legacy Color Balance (HLS) effect across `91` enabled instances. Its controls adjust global Hue (angle in degrees, resting at `0`), Lightness (slider `-100..=100`, resting at `0`), and Saturation (slider `-100..=100`, resting at `0`), with an optional GPU-rendering selector and built-in compositing options. Previously the importer left the effect unsupported even though `hue-saturation` already evaluates global hue rotation, saturation scaling, and lightness adjustment on both CPU and GPU.

**Decision.**

- Map the Color Balance (HLS) effect in `nakkash-import` onto `hue-saturation`:
  - `-0001` (`Hue`) maps to `hue` in degrees (`Missing::Parameter`).
  - `-0002` (`Lightness`) maps to `lightness` divided by `100` (`Percent`, `-1..=1`, `Missing::Parameter`).
  - `-0003` (`Saturation`) maps to `saturation` divided by `100` (`Percent`, `-1..=1`, `Missing::Parameter`).
  - `-0000` (layer input, its own) and the GPU-rendering selector are ignored; built-in compositing opacity (`mix`) continues to map through the shared effect-built-in handler.

**Why.** Reusing the existing generic `hue-saturation` item and its CPU/GPU implementation avoids adding a duplicate scene effect kind or separate pixel pass while keeping all parameters animatable and expression-bakable.

**What is verified and what is derived.**

- **Verified:** Unit test `color_balance_hls_maps_to_hue_saturation` verifies static defaults, omitted parameter defaults, built-in `mix` opacity, and animated keyframe scaling (`hue` in degrees, `lightness` and `saturation` divided by `100`). Measured on corpus template `m787` (`TV EFFECT` adjustment layer at `Lightness = -100`, `Saturation = -50`, layer `opacity = 0.23`), all-frames `content_error` improves from `0.2251` to `0.1846` and settled `content_error` improves from `0.2259` to `0.1855`, while all `91` Color Balance (HLS) occurrences across `m593`, `m782`, `m784`, and `m787` clear to `0` unsupported with zero scored regressions across those templates and the ten corpus canaries.
- **Derived:** Mapping intermediate `Lightness` and positive `Saturation` values onto `hue-saturation`'s existing `towards` adjustment curves; in the corpus `m787` exercises `Lightness = -100` and `Saturation = -50` on visible pixels, while `m593`/`m782`/`m784` exercise expression-driven `Hue` and `Saturation = 20`/`30` on unrendered video flare layers.

**Consequences.** Existing `hue-saturation` scenes and `Channel Range`-based imports draw unchanged. Any value edited on an imported Color Balance (HLS) effect round-trips back through `export.rs`'s inverse percent/number encoding.
