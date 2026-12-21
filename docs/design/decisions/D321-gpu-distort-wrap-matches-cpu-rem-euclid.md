### D321. GPU distortion wrapping matches CPU `rem_euclid` at the upper edge

**Status:** accepted, 2026-12-21.

**Context.** The GPU parity suite's `distort::displacement_maps_read_another_layer_as_on_the_cpu` test failed on Metal with a difference of `0.045789797` (limit `0.02`) on case `input 211x140 false [6, 9] 0 1 scaled`. Both CPU and GPU computed the exact same displaced source coordinate `source.x = -9.2983246e-6` at pixel `(3, 64)` over a box spanning `0..400`.

Because `-0.5 * ulp(400.0) < -9.2983246e-6 < 0.0`, Rust's `f32::rem_euclid(-9.2983246e-6, 400.0)` takes `r = -9.2983246e-6 < 0` and returns `r + 400.0 = 400.0`, staying on the transparent right edge of the box. In `crates/nakkash-gpu/src/shaders/distort.wgsl`, `wrapped(a, b)` computed `n = floor(a / b) = -1.0` and `r = fma(-n, b, a) = 400.0`, then hit `else if r >= b { r = r - b; }` and snapped `400.0` to `0.0`—jumping across the entire 400 px box and sampling the non-transparent left edge. The other GPU shaders (`channel.wgsl`, `colour.wgsl`, `generate.wgsl`) already use `trunc`-based `rem_euclid` without snapping a rounded upper-edge result back to zero.

**Decision.** Replace `wrapped(a, b)` in `crates/nakkash-gpu/src/shaders/distort.wgsl` with a quotient-stepped `trunc`/`fma` remainder matching Rust's `f32::rem_euclid`: compute `q = trunc(a / b)` and `r = fma(-q, b, a)`, step `q` only when the next exact multiple actually stays within sign bounds (`fma(-(q + 1.0), b, a) >= 0.0` for `a >= 0.0`, `fma(-(q - 1.0), b, a) <= 0.0` for `a < 0.0`), and add `b` when negative. Values just below a multiple of `b` whose remainder rounds up to `b` stay at `b` on the upper edge, matching the CPU. Add parity regression tests for tiny negative remainders (`wrap` and `displacement-map`) and shifted-origin map inputs ([D296](D296-unclipped-off-frame-input-surfaces-for-displacement-map-and-set-matte.md)).

**Why.** Stepping the quotient against `fma(-(q ± 1.0), b, a)` distinguishes genuine GPU division rounding across an integer boundary from a tiny negative remainder rounding up to `b`, matching `f32::rem_euclid` bit-for-bit across `±2` ULP division error.

**Consequences.** The CPU reference is unchanged. All GPU distortion kernels calling `wrapped` (`motion-tile`, `wrap`, `polar-coordinates`, `repeat-tile`, and `displacement-map`) agree with `f32::rem_euclid` at wrap seams, and the GPU parity suite passes cleanly on Metal.
