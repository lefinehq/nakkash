### D441. Grid centres lines on anchor pixels with box-filtered border width

**Status:** accepted, 2026-12-28.

**Context.** `grid` previously computed line coverage in `crates/nakkash-raster/src/generate.rs` and `crates/nakkash-gpu/src/shaders/generate.wgsl` as:

```rust
let off = (at / step).rem_euclid(1.0) * step;
let distance = off.min(step - off);
(border / 2.0 - distance + 0.5).clamp(0.0, 1.0)
```

evaluated at `x - anchor[0]` and `y - anchor[1]` where `each_in_layer` passes pixel centres `(col + 0.5, row + 0.5)`. That introduced two defects against the reference renders:
1. **Half-pixel origin shift.** Evaluating at `row + 0.5` without subtracting `0.5` centred grid lines half a pixel before `anchor`. For `step.y = 2` and `anchor.y = 1`, even and odd rows sat equidistant (`0.5` px) from the anchor line and could not separate.
2. **Border overshoot.** Adding `0.5` caused `border = 0` to draw half-alpha lines, turned `border = 2, step = 2` into solid white everywhere, and drew lines 1 px wider than the references.

Reference measurements isolate both behaviours:
- `m750` `stripes-map-04` and `m751` `stripes-map-04` (`anchor = [-4.625, 1]`, `corner = [1960, 3]`, `step.y = 2`, `border = 2`): references (`f0004` in `m750`, `f0001` and `f0011` in `m751`) contain alternating 1 px stripes—odd rows (`row ≡ 1 mod 2`) at `1.0` (`-62 px` displacement) and even rows at `0.0` (`+62 px` displacement).
- `m750` `stripes-map-05` (`anchor = [-4.625, 1]`, `corner = [1960, 7]`, `step.y = 6`, `border = 4`): forms 3 px white / 3 px black stripes (`width = 3 = border - 1`).
- `m788` `white-solid-2` (`anchor.y = 960`, `corner.y = 1152`, `step.y = 192`, `border = 12`): luma profiles across horizontal grid lines in `f0007` centre on the integer anchor rows (`y0 + 0.005` mean centroid across six clean lines, not `y0 - 0.5`) with integrated widths of `10.7–11.1 px` (`border - 1 = 11`, covering `y0 - 5..=y0 + 5`).

**Decision.** Update `grid` on CPU and GPU to centre lines on integer `anchor` pixels, derive the effective geometric line width as `border - 1` (`border / 2` below 2, clamped at 0), and integrate exact 2D box-filtered coverage over each pixel's layer footprint:
- Add `GridLines::line_width` returning `(self.border - 1.0).max(0.5 * self.border).max(0.0)` and `GridLines::pixel_step` returning `[ia.hypot(ic), ib.hypot(id)]` floored at `1e-6` (defaulting to `1.0` if non-finite).
- Evaluate `(x - 0.5) - anchor[0]` and `(y - 0.5) - anchor[1]` against periodic stripe width `w = width.min(step)` over the pixel's layer interval `px`, returning exact interval overlap `(periods * w + o1 + o2) / px` clamped to `[0, 1]`.
- Combine orthogonal axes with the exact 2D union `lx + ly - lx * ly` instead of `max(lx, ly)`.
- Mirror the same computation in `crates/nakkash-gpu/src/effects/generate.rs` (guarding `!lines.back.is_finite()` and passing `[width, opacity, px_x, px_y]`) and `crates/nakkash-gpu/src/shaders/generate.wgsl` (`line` and `grid` kernels using `product`, `then`, and `divided` for bit-aligned rounding).

**Why.** Subtracting `0.5` cancels the pixel-centre offset so integer anchors land directly on integer pixel indices. Using `width = border - 1` for `border >= 2` reproduces `(border / 2 - d).clamp(0, 1)` to `1e-14` at 1× pixel pitch while eliminating the `border = 0` leak and matching the 1 px, 3 px, and 11 px reference widths. Exact periodic box integration with `lx + ly - lx * ly` yields 0-level invariance under 2× supersampling across arbitrary fractional anchors, borders, and steps instead of aliasing at intersections.

**What is verified.**
- Unit tests in `crates/nakkash-raster/tests/unit/generate.rs` check `border = 0` (empty), `border = 1` (0.5 alpha on anchor pixel), `border = 2 / step = 2` (alternating odd/even rows), `border = 4 / step = 6` (3 px bands), `border = 12 / step = 192` (11 rows centred on row 20), and 2× supersampled box-average equality across `border` in `[1.0, 2.0, 2.8, 5.0]` with fractional anchors and cell sizes.
- GPU parity tests in `crates/nakkash-gpu/tests/parity/generate.rs` cover `border` in `[0.0, 1.0, 2.0, 3.3, 40.0]` and the narrow 2 px alternating-row grid (`anchor = [-4.625, 1]`, `corner = [1960, 3]`, `border = 2`).

**Consequences.** `grid` lines now align on integer anchor pixels with reference-matching effective widths on both CPU and GPU, restoring alternating-row displacement maps in `m750` and `m751` and exact 2× supersampling invariance. Existing scenes using `grid` shift line centres by `+0.5 px` and narrow lines by `1 px` (for `border >= 2`; `border = 0` becomes empty).
