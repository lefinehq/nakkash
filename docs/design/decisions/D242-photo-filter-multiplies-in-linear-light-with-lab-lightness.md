### D242. `photo-filter` multiplies in linear light and preserves CIE L\*a\*b\* lightness

**Status:** accepted, 2026-12-19.

**Context.** Corpus projects `m594` (Cooling Filter 80 `#006DFF`, density `20 %`) and `m595` (Warming Filter 85 `#EC8A00`, density `20 %`) apply `ADBE PhotoFilterPS` on full-frame top-level colour-correction adjustment layers, affecting every pixel of every frame.

**Decision.** Add the `photo-filter` effect to `nakkash-format` (`density` primary `0..=1` default `0.25`, `color` default `#EC8A00FF`, setting `preserve-luminosity: on | off` default `on`), implement it in `nakkash-raster`, and map `ADBE PhotoFilterPS` in `nakkash-import` (`-0001` filter preset mirrored in `-0002` `color`, `-0003` `density`, `-0004` `preserve-luminosity`).

For each non-transparent pixel, decode straight sRGB and the filter `color` to linear sRGB, multiply by `1 − density · (1 − filter_linear)`, and when `preserve-luminosity` is `on` convert both original and filtered linear RGB to CIE L\*a\*b\* (D65), copy `L*` from the original onto the filtered `(a*, b*)`, convert back to linear RGB, and encode to sRGB.

**Why.** An optical colour filter transmits light linearly; multiplying in gamma-encoded sRGB with Rec. 601 `set_lum` over-attenuated blue by ~3.7× on `m595` (raising `m595` error `0.0921 → 0.0930`). Multiplying in linear light and restoring CIE L\*a\*b\* lightness `L*` matches the reference RGB shift on both warming (`m595`: ref `[+0.0154, -0.0042, -0.0091]` vs ours `[+0.0164, -0.0046, -0.0100]`) and cooling (`m594`) filters.

**What is verified and what is derived.** Verified by unit tests in `nakkash-raster` (`photo_filter_tints_in_linear_light_and_preserves_lab_lightness`) and `nakkash-import` (`photo_filter_maps_color_density_and_preserve_luminosity`), compatibility scene `photo-filter.json`, and targeted fidelity on `m594` and `m595`:
- `m594`: `ADBE PhotoFilterPS` `1 → 0`, `all content_error 0.0438 → 0.0386` (`failing 76.97 % → 61.18 %`), `settled 0.0446 → 0.0388` (`failing 81.53 % → 64.68 %`).
- `m595`: `ADBE PhotoFilterPS` `1 → 0`, `all content_error 0.0921 → 0.0887` (`failing 74.92 % → 64.92 %`), `settled 0.1191 → 0.1153` (`failing 79.55 % → 69.87 %`).
- Zero regressions.
