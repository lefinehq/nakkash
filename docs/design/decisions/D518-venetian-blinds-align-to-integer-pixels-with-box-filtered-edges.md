### D518. Venetian blinds align to integer pixels with 2D box-filtered edges

**Status:** accepted, 2026-12-29.

**Context.** `venetian-blinds` previously evaluated stripe position in `crates/nakkash-raster/src/generate.rs` and `crates/nakkash-gpu/src/shaders/generate.wgsl` at `((x - cx) * cos + (y - cy) * sin).rem_euclid(width)` with a hard binary step whenever `feather <= 0`. Because `each_in_layer` supplies pixel centres `(col + 0.5, row + 0.5)`, this caused two defects mirroring `grid` before [D508](D508-grid-centres-lines-on-anchor-pixels-with-box-filtered-border-width.md):
1. **Half-pixel origin shift.** Evaluating at `(x, y)` without subtracting `0.5` displaced stripe edges `-0.5 * (cos + sin)` px from integer box centres `(cx, cy)`. In `m774` (`text-1-comp`: collapsed 3D `1920x1080`, `cx = 960`, `width = 10`, `completion = 0.9`, `direction = 360°`, `feather = 0`), the reference splits each 1 px visible stripe evenly across `x % 10 == 9` and `x % 10 == 0` (keeping pre-glow peaks below `glow-2`'s `0.50` threshold), whereas the previous code concentrated 100% alpha on `x % 10 == 9` and triggered `glow-2` across the frame. In `m736` (`blinds`: `1920x1080`, `cx = 960, cy = 540`, `width = 7`, `completion = 0.53`, `direction = -36°`, `edge = 3.71`), shifting to `(x - 0.5 - cx, y - 0.5 - cy)` aligns the 50% crossings with the reference within `0.02 px`.
2. **Unfiltered hard edges.** With `feather == 0`, the binary step aliased diagonal and subpixel stripes (127.5 levels of 2× supersampling error) and overstated `m736`'s 7 px stripe contrast.

**Decision.** Update `venetian-blinds` on CPU and GPU to anchor stripes on integer pixel coordinates and integrate coverage over each pixel's projected layer footprint and `feather` box:
- Add `VenetianBlinds::pixel_step`, projecting the inverse linear columns `(ia, ib)` and `(ic, id)` of `self.back.linear()` onto `self.across` in `f64` (`|ia*cos + ib*sin|`, `|ic*cos + id*sin|`), returning them sorted `[major, minor]` in `f32` (falling back to `[1.0, 0.0]` if non-finite).
- Evaluate `along = ((x - 0.5) - cx) * cos + ((y - 0.5) - cy) * sin`.
- Sort the three symmetric box widths `[sx, sy, feather.max(0.0)]` descending into `(w0, w1, w2)`:
  - When `w2 <= w0 * 1e-5`, compute the exact 2-box periodic coverage (`blinds_2box`): 1D interval overlap when `w1 <= w0 * 1e-5`, otherwise exact periodic reduction with the piecewise quadratic unit-step integral `step2d_unnorm` over `k in -1..=1` (sorting remainder half-widths `ha >= hb` and guarding `area` finiteness and `BLINDS_MAX_PERIODS = 16_777_216.0`).
  - When all three widths are active, periodically reduce `w2` (`m2, r2`) and integrate `blinds_2box` over `[-r2/2, r2/2]` via 2-point Gauss-Legendre quadrature (`GAUSS_LEGENDRE_2 = 0.288_675_13`), blending with `1 - completion` when `m2 > 0`.
- Mirror the same computation in `crates/nakkash-gpu/src/effects/generate.rs` (guarding `!blinds.back.is_finite()` and passing `[sx, sy]` in `spots[0].xy`) and `crates/nakkash-gpu/src/shaders/generate.wgsl` using `product`, `then`, `divided`, and `rem_euclid` for rounding parity.

**Why.** Subtracting `0.5` cancels the pixel-centre offset so integer box centres align directly with integer pixel indices, matching both `m774`'s 50/50 split on 1 px stripes and `m736`'s angled edge crossings. Exact 2-box integration handles hard edges at arbitrary angles and transforms with 0-level 2× supersampling error, and adding 2-point Gauss-Legendre quadrature over the periodically reduced smallest width keeps feathered angled stripes smooth without wrap jumps or precision loss.

**What is verified.**
- Unit tests in `crates/nakkash-raster/tests/unit/generate.rs` verify integer-pixel alignment and 50/50 splitting on `width = 10, completion = 0.9, direction = 360°, feather = 0` and 2× supersampled box-average equality across `[0°, -36°, 45°, 90°]` and feathers `[0, 0.25, 1.0, 4.5, 17.0]` (`nakkash-raster`: 1,292 passed).
- GPU parity tests in `crates/nakkash-gpu/tests/parity/generate.rs` add `(0.9, 360°, 10, 0)`, `(0.53, -36°, 7, 0)`, and `(0.53, 45°, 7, 0.25)` within `1e-6` (`nakkash-gpu --tests`: 170 passed).
- `fuzz calibrate` (`supersample` and `translate`, 100 seeds each): `violated 0`.
- `compat__v1__effects.snap` changes only `frame 11` and `frame 23`, the two frames with active `venetian-blinds`.
- Local frame verification:
  - `m774` MAE across `f0004`/`f0008`/`f0012`/`f0016` drops `0.032034 → 0.027095`, `0.035301 → 0.028032`, `0.044616 → 0.036190`, `0.022071 → 0.020126` (mean `0.033505 → 0.027861`, `-16.8%`). On `f0008` right-band `x % 10 = [8, 9, 0, 1]`, luma splits evenly (`[0.0047, 0.0741, 0.0787, 0.0051]`, max `0.545` / `0.545`, matching reference `[0.0083, 0.0413, 0.0460, 0.0141]`); `f0012` splits `[0.0074, 0.0787, 0.0809, 0.0083]` (max `0.583` / `0.591`, reference `[0.0121, 0.0681, 0.0671, 0.0130]`).
  - `m736` `f0005` (`fr=59`): MAE `0.499598 → 0.499522`, 9×9 high-pass correlation `0.10653 → 0.10792`, high-pass MAE `0.049004 → 0.044870`.
  - `m563` canary (`f0003`–`f0005`): mean `0.017663 → 0.017661` (`f0004`: `0.012435 → 0.012430`). `m550 f0008` (`0.047924`), `m786 f0010` (`0.000976`), and `m790 f0002` (`0.001893`) stay unchanged.

**Consequences.** `venetian-blinds` stripes shift `+0.5 * (cos + sin)` px onto integer pixel centres and anti-alias across pixel footprints on both CPU and GPU, preventing false glow threshold spikes in `m774` and aligning angled edges in `m736` without regressing feathered blinds such as `m563`.
