### D295. Periodic venetian-blinds feather, horizontal vignette angle of view, and spotlight base illumination

**Context.** Measuring pixel accuracy on `m787` (`all 0.1290`, `settled 0.1313`) against its reference frames revealed three independent rasterizer inaccuracies:

1. `venetian-blinds` evaluated `feather` with a single-edge ramp `((along - edge) / feather + 0.5).clamp(0, 1)`. Whenever `feather > width` (for example `width = 5`, `feather = 232`, `completion = 0.15`), that ramp converged to `~0.50` regardless of `completion` (even at `0%` or `100%`) and still left a hard wrap-around jump at `along = 0`.
2. `vignette` derived focal length from half the layer diagonal instead of half the layer width, under-darkening the edges across `r = 25..1100` (`MAE 0.0381` vs `0.0117` with horizontal field of view).
3. `spotlight` in its default `light-shadow` mode multiplied pixels by `cone * lambert * intensity`, zeroing areas outside the cone to black rather than preserving ambient base illumination and adding modulated cone light.

**Decision.**

1. Evaluate `venetian-blinds` feathering on both CPU (`crates/nakkash-raster/src/generate.rs`) and GPU (`crates/nakkash-gpu/src/shaders/generate.wgsl`) as the exact 1D periodic box-filter average of width `feather` over the periodic stripe of period `width` and hidden share `completion.clamp(0, 1)`. At `completion = 0` or `1`, alpha is strictly `1` or `0` for any `feather`; for `feather << width`, the ramp matches the local edge smoothly on both sides; for `feather >> width`, alpha converges smoothly to `1 - completion` without periodic wrap discontinuities.
2. Compute `vignette`'s focal length from horizontal half-width `0.5 * bounds.width() / tan(fov / 2)`.
3. In `spotlight`, centre the soft transition band on `cone-angle` (`[half_cone * (1 - 0.5 * softness), half_cone * (1 + 0.5 * softness)]`), scale cone gain by `2 * intensity`, and preserve base illumination in `light-shadow` while adding modulated cone light inside the cone.

**Verified.** Unit tests `venetian_blinds_feather_averages_periodically_without_wrap_jumps`, `spotlight_lights_the_cone_target_brighter_than_outside`, and `vignette_darkens_corners_more_than_center` pass; GPU `venetian-blinds` parity passes within `1e-6`. On `m787`, `all` content error drops from `0.1290` to `0.0465` (`settled 0.1313 -> 0.0538`; logo box MAE on `f0008` drops `0.1598 -> 0.0451`); `m563` (feathered blinds) improves `0.0104 -> 0.0102`, while `m790` (`0.0086`) and `m799` (`0.0087`) are unchanged.
