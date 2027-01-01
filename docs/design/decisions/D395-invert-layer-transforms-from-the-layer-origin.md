### D395. Invert layer transforms from the layer origin

**Status:** accepted, 2026-12-25.

**Context.** Fuzz repro `7b7292af6ef1` (`relation translate`, a `313x1` rectangle at `scale-x: -0.44` with `repeat-tile: "brick"` on a `314x230` frame) differed by `128` levels (`mean 0.318578`, `past 0.002494` across `166,000` channels) when shifted by `(3, 2)` px.

Spatial effects across `nakkash-raster` and `nakkash-gpu` inverted the layer-to-grid map via `kurbo::Affine::inverse()`, which pre-multiplies the inverse linear matrix by the forward translation (`ity = (b * tx - a * ty) / det`). When X has a non-binary scale (`-0.44`) and Y is unscaled (`1.0`), `ty = 114.5` is multiplied and divided by `-0.44`, yielding `ity = -114.50000000000001`. At pixel row `114` (`y = 114.5`), the mapped layer Y coordinate is `-1.42e-14` (outside `[0, 1)`), whereas shifted by `(3, 2)` (`ty = 116.5`), `ity = -116.5` is exact and row `116` maps to `0.0` (inside `[0, 1)`). That drops a half-pixel-aligned edge row by a full pixel and flips tile parity.

Probing sibling spatial effects on the same geometry (`rect 313x1`, `scale [-0.44, 1]`, `314x230`) showed the same `Affine::inverse()` rounding shift breaks `translate` across `repeat-tile` (`brick`, `repeat`, `none`: `128`), `mirror` (`128`), `polar-coordinates` (`97`), `lens-distortion` (`128`), `card-wipe` (`128`), `block-dissolve` (`128`), `mosaic` (`17`), `grain` (`128`), and `add-noise` (`63`), as well as `rect 1x313 scale [1, -0.44]` (`128`) and `rect 313x10 scale [-0.44, 0.3]` (`128`).

**Decision.** Add `ToLayer` (`crates/nakkash-raster/src/to_layer.rs`, exposed via `Space::to_layer()`), storing the forward origin `[tx, ty]` separately and subtracting it before inverting the linear part:

- `Linear::Axis([a, d])` when `b == 0.0 && c == 0.0`: divides `(x - tx) / a` and `(y - ty) / d` independently with zero cross-axis rounding.
- `Linear::Swap([b, c])` when `a == 0.0 && d == 0.0`: divides `(y - ty) / b` and `(x - tx) / c` independently.
- `Linear::General([ia, ib, ic, id])` otherwise: applies the inverse linear matrix to `(x - tx, y - ty)`.

`ToLayer::is_finite()` checks forward scales alongside `origin` and `linear()` (so `1.0 / inf == 0.0` is rejected). `column(x)` and `row(y)` provide exact separable components shared by `nakkash-gpu` (`effects/distort.rs`, `effects/generate.rs`) without changing WGSL shaders. All spatial effect consumers in `nakkash-raster` (`distort`, `generate`, `mosaic`, `colour`, `channel`, `composite`, `grain`, `roughen`, `noise`, `stylize`, `light_sweep`, `contour`, `pen`, `stroke`, `echo`) and `nakkash-gpu` (`effects/distort`, `effects/generate`, `effects/colour`, `kernels`) use `ToLayer`. `Mosaic` and `Cells` retain the forward `transform` instead of inverting twice for `center_pixel`.

**Why.** Subtracting the origin before inverting removes cross-axis floating-point contamination at the source for every spatial effect on CPU and GPU alike, making grid-to-layer coordinates exactly invariant under integer translations for axis-aligned and quarter-turned layers without epsilon tolerances or per-effect workarounds.

**Consequences.** `relation-translate-7b7292af6ef1` is added with status `fixed` (reproducing as `open` before this change), alongside unit tests in `crates/nakkash-raster/tests/unit/to_layer.rs` and `crates/nakkash-raster/tests/unit/distort.rs` and a GPU parity test in `crates/nakkash-gpu/tests/parity/distort.rs`. `nakkash probe` reports `largest: 0` on `7b7292af6ef1` and all probed sibling cases. General non-axis-aligned transforms keep exact affine-linear precision via `General`, and `nakkash-gpu` matches CPU coordinate tables identically.
