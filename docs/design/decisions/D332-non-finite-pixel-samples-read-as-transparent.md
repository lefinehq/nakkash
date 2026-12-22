### D332. Non-finite pixel samples read as transparent

**Status:** accepted, 2026-12-22.

**Context.** The fuzz campaign reduced `crash-ce74b6dd0e78`: a flat layer parented to a directional light looking at `[0, 0]`, carrying `lens-blur` reading another layer's alpha map followed by `light-burst`. Flattening the directional light's transform yields a singular 2D affine (`det == 0`), the same condition any layer with a zero scale axis creates.

Inverting that singular transform produced non-finite (`NaN` / `Inf`) sample coordinates on both CPU and GPU:
- On CPU, `Pixels::sample` passed non-finite or far out-of-grid coordinates straight to `floor`, turning transparent out-of-bounds pixels into `[NaN; 4]` (and risking integer overflow on huge finite values in debug builds).
- In `lens-blur`, `Level::Alpha` passed `NaN` through, `0.0 * NaN` stayed `NaN`, `r < 0.05` evaluated to `false` for `NaN`, `Iris::rows(NaN)` emitted a `NaN` row, and `weight <= 1e-9` evaluated to `false` for `NaN`, poisoning every pixel of the layer.
- In `set-matte`, inverting a singular transform produced non-finite map reads, and `Level::of` passed `NaN` straight through `clamp`.
- On GPU, `Gpu::lens` and `Gpu::set_matte` passed non-finite affine coefficients into `lens.wgsl` and `channel.wgsl`, writing `NaN` pixels back to the grid and crashing downstream CPU effects identically.
- Downstream effects (`light-burst` and `composite::held`) clamped channels against a potentially `NaN` alpha, panicking in `f32::clamp` (`min > max, or either was NaN. min = 0.0, max = NaN`).

**Decision.**
- Treat empty grids and coordinates outside `[-1.0, width) x [-1.0, height)` (including `NaN` and `±Inf`) as transparent `[0.0; 4]` in `Pixels::sample`, `light_burst`'s bilinear sampler, and `channel.wgsl`'s `set_matte` sampler.
- Return early from `Iris::rows` on non-finite or non-positive radii; guard `spread` (`!r.is_finite() || r < 0.05`, `!weight.is_finite() || weight <= 1e-9`) and `lens.wgsl` (`!(r >= 0.05)`, `!(weight > 1e-9)`); guard `Level::Alpha` and `channel::Level::of` against `NaN`.
- In `lens.rs::spread_plan` and `Gpu::lens`, when the inverse transform or map affine is non-finite, sample the transparent map level `[0.0; 4]` uniformly instead of evaluating non-finite map coordinates (and return early on non-finite/non-positive radii, or when an unmapped radius falls below `0.05` on GPU).
- In `channel.rs::set_matte` and `Gpu::set_matte`, when the inverse transform or map placement affine is non-finite, leave non-composite mattes unchanged and scale composite mattes by the level of `[0.0; 4]` (inverted when requested) using a finite out-of-bounds placement on GPU.
- Guard `light_burst` against non-finite centres and `NaN` alpha/channel clamps, and guard `composite::held` against `NaN` alpha/channel clamps.

**Consequences.** Singular transforms and non-finite coordinates or radii no longer poison pixel buffers or panic on either CPU or GPU; valid in-bounds coordinates keep their exact existing behaviour. `crash-ce74b6dd0e78` is now `fixed` on both CPU and GPU.

**Rejected.**
- Clamping only inside `light_burst`: leaves `Pixels::sample`, `lens-blur`, `set-matte`, and the GPU shaders poisoning buffers with `NaN` pixels for any downstream effect.
- Skipping `lens-blur` or `set-matte` wholesale when the transform is singular: diverges from evaluating the transparent out-of-bounds map level when `focal > 0` or `inverted` is enabled.
