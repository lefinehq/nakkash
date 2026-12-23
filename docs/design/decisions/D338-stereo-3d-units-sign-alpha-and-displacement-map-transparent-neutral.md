### D338. Fix `stereo-3d` units, swap sign, and anaglyph alpha, and `displacement-map` transparent neutral level

**Context.** Regression triage on `m779` (alongside `m574` and `m614`) after D296 uncovered two generic defects:

- `stereo-3d` (D263) ignored the units selector (`pixels` vs `% of Source`) and always divided `convergence` and `vertical` by 100 and multiplied by layer dimensions (turning a 19 px shift on a 3840 px layer into 730 px), inverted the horizontal `swap` sign, doubled the wrong factor (`convergence` instead of `2 * convergence` across both eyes), and took `max(l.a, r.a)` instead of `0.5 * (l.a + r.a)` for anaglyph alpha over transparency.
- `displacement-map` read colour channels straight from transparent pixels inside the map box (yielding level `0.0`, full negative displacement) instead of fading colour channels toward the neutral midpoint `0.5` (zero displacement) as map alpha drops, which D118 had left deferred.

**Decision.**

- Add a `units` setting (`percent` at rest, as scenes written before it mean, or `pixels`) to `stereo-3d` in `nakkash-format`, `nakkash-raster`, and `docs/design/scene-format.md`, widen `convergence` and `vertical` to `(-10000, 10000)`, and switch `nakkash-import` between raw numbers (`pixels`, code 1 or omitted, always written) and fractions (`percent`, code 2) based on `ADBE 3D Glasses2-0008`.
- In `distort::stereo_3d`, scale by layer `w`/`h` only when `units` is `percent`, apply `dx = sign * 2.0 * convergence * scale_x` and `dy = -sign * vertical * scale_y` with `sign = if swap { 1.0 } else { -1.0 }`, average left/right alpha (`0.5 * (l[3] + r[3])`) for anaglyph views (clamping RGB to `a`), and keep `l[3].max(r[3])` for `difference`.
- In `MapLevel::level` (CPU) and `distort.wgsl`'s `level` (GPU), fade colour channels (`Red`, `Green`, `Blue`, `Luminance`, `Hue`, `Lightness`, `Saturation`) toward `0.5` by clamped map alpha (`0.5 + (raw - 0.5) * alpha`) while leaving `Alpha` and constants (`Full`, `Half`, `Off`) unchanged.

**Verified.**

- Targeted tests pass: `nakkash-format` (912 unit + snapshot tests), `nakkash-raster` (928 unit tests including `stereo_3d_pixel_and_percent_units_swap_sign_and_anaglyph_alpha` and `displacement_map_blends_colour_levels_toward_neutral_by_alpha`), `nakkash-import` (530 unit tests including `stereo_3d_imports_convergence_and_vertical_according_to_units`), `nakkash-gpu` (32 unit + 127 parity tests including `displacement-map` and `displacement-map-straight`), and `clippy --tests -- -D warnings` on the five touched crates.
- `nakkash-engine --test compat`: `the_corpus_uses_every_name_the_format_knows` passes and the updated `compat__v1__effects.snap` and `compat__v1__stereo-3d.snap` match (two pre-existing stale snapshots, `bender` from D297 and `spotlight-vignette-cartoon-timecode` from D295, remain unchanged).
- Targeted 20-sample fidelity vs `0e4496f7` (`m568`, `m569`, `m574`, `m614`, `m750`, `m751`, `m779`, `m785`, `m820`, `m839`, plus 10 canaries):
  - `m574`: `all content_error 0.0644 -> 0.0554` (`union_error 0.0245 -> 0.0157`).
  - `m614` (excluded): `all content_error 0.3296 -> 0.3176`, `settled 0.3513 -> 0.3342`.
  - `m779`: `all content_error 0.0289 -> 0.0249` (`all content_failing 4.00% -> 3.33%`, below baseline `3.49%`), `settled 0.0250 -> 0.0245` (`+0.0041` vs pre-D296 `0.0204`).
  - `m839`: `all content_error 0.0104 -> 0.0103`, `content_failing 19.13% -> 19.02%`.
  - `m820`, `m750`, `m751`, `m785`, `m569`, and all 10 canaries (`m562 m563 m571 m573 m649 m650 m740 m759 m768 m783`) have zero regressions from D338.
  - `m568` is unchanged by D338 (`all 0.3512`, `settled 0.5663`); full-frame RGB L1 improved on every active frame after D287/D288 cleared its 4 unsupported gaps (11-frame mean `0.028595 -> 0.028064`).
