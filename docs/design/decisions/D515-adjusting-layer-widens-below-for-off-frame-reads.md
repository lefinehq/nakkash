### D515. Adjusting layers widen their input canvas when effects read past the frame

**Status:** accepted, 2026-12-29.

**Context.** Normal flat layers widen their temporary working grid via `Painter::widened_grid` when their effects read pixels past the canvas edges, intersecting with the layer's extent so off-frame content is not clipped away. Adjusting layers (`Painter::filter`) always drew `below` strictly inside `0..width × 0..height`, so local spatial effects that read out-of-bounds pixels as transparent pulled black/transparent margins into the frame even when layers below extended past the edge.

Measured on `m839` (`TravelOpener.aep`):
- `travel1` places a 1.096× scaled video (`y = -52..1132`), a `1920×1080` pointwise colour-correction adjusting layer (`cc`), and a `displacement-map` (`vertical = 20`) adjusting layer (`control`). At `f0007` (`t = 3.00s`), the reference's top rows `y = 0..19` match the un-adjusted off-frame video at `y = -20..-1` to 0.89 levels (out of 255), whereas the unpadded canvas drew `[0, 0, 0]`. Padding `below` drops `f0007` top-22 MAE from `0.4363` to `0.0043` (full frame `0.01654` to `0.00772`) and `f0008` top-22 MAE from `0.4360` to `0.0039` (`0.01650` to `0.00758`).
- `travel2` places a 1.089× scaled video beneath a 1.074× scaled `displacement-map` (`vertical = 10`) adjusting layer (`glitch-control`). Padding `below` drops `f0018` top-22 MAE from `0.1000` to `0.0042`, bottom-22 from `0.0280` to `0.0172`, and full frame from `0.01228` to `0.01010`.

**Decision.** Add `Effect::reads_past_edges` in `crates/nakkash-raster/src/effect.rs` returning `Some(by)` when `mix > 0.0` for:
- every spilling effect (`Effect::spills()`), such as `glow`, `drop-shadow`, `directional-blur`, `matte-choker`, and transparent-edge `gaussian-blur`, `box-blur`, and `channel-blur`;
- local spatial distortions with `Reach::Within(by)` (`by > 0.0`) that sample outside the working grid as transparent: `displacement-map` (non-wrapping), `turbulent-displace`, `wave-warp`, `ripple`, and `roughen-edges`.

Pointwise effects (`Reach::Within(<= 0.0)`), edge-clamping effects (`edges: repeat`, `sharpen`, `minimax`, `lens-blur`), wrapping `displacement-map` (`Reach::Bounds`), and box-growing/moving effects (`motion-tile`, `transform`, `twirl`, `lens-distortion`) return `None`.

In `crates/nakkash-raster/src/render.rs`:
- `Painter::filter_widened_grid` walks a flat adjusting layer's effect list backwards from the canvas rectangle, inflating by `by * stretch` for each `reads_past_edges()` effect and passing pointwise effects through unchanged. Any other effect (edge-clamping, wrapping, growing, moving, pinning, echo, time-displace, or original-reading) returns `None` so the chain stays on the canvas grid. The required box is intersected with `projected::nodes_extent(below)` (inflated by 2 px) and unioned with the canvas, then padded by `ceil + 2` px up to `projected::MAX_SIDE` (8,192 px).
- When `filter_widened_grid` returns `Some([left, top, wide, high])`, `Painter::filter` draws `below` on a shifted child painter (`shift = translate(left, top)`, `sub.screen = self.screen.under(shift.inverse())`), runs the effects at `shift * transform`, and crops both `drawn` and `changed` back to `(self.width, self.height)` via `Painter::crop_surface` (using `finish::crop_pixels` on CPU and `Accelerator::project` with `Filter::Footprint` on GPU) before applying the filter's own region, masks, matte, opacity, and blend mode.

**Why.** A bounded adjusting layer below (like `travel1/cc`) naturally renders its `region` only over the canvas inside the widened grid, leaving off-frame pixels un-adjusted with no special cases. Excluding edge-clamping and growing/tiling effects avoids changing `edges: repeat` blurs, `sharpen`, `minimax`, and `motion-tile` adjustment chains. Keeping the GPU path on `Surface::Held` preserves zero-copy parity.

**What is verified.**
- Unit tests in `crates/nakkash-raster/tests/unit/render.rs` cover off-frame reads for `displacement-map`, stacked bounded pointwise + `displacement-map` adjusting layers, transparent-edge `gaussian-blur`, non-widening for repeat-edge `gaussian-blur` and wrapping `displacement-map`, scaled adjusting `displacement-map` map alignment, and in-bounds / oversized fallback safety.
- Engine test in `crates/nakkash-engine/tests/unit/render/effect.rs` verifies the stacked bounded adjusting-layer scene at both `Quality::Precise` and `Quality::Fast`.
- GPU parity test in `crates/nakkash-gpu/tests/parity/pins.rs` verifies CPU/GPU agreement for a flat adjusting `displacement-map` reading off-frame pixels below.

**Consequences.** Flat adjusting layers with transparent-reading local effects pull real off-frame content from layers below rather than transparent/black edges, without affecting edge-clamping blurs or tiling/transform adjustment chains.
