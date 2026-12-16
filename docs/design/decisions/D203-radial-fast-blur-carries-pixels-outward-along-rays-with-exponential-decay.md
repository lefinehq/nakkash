### D203. Fast radial blur carries pixels outward along rays with exponential decay

**Status:** accepted, 2026-12-16.

**Context.** Five corpus templates (`m561`, `m563`, `m774`, `m827`, `m840`, `8` instances total) use the fast zoom-ray blur effect (`0..=100` `amount`, `center`, and `mode` across `standard`, `brightest`, `darkest`), which the import previously reported. Unlike [`radial-blur`](../scene-format.md#shapes-masks-effects-and-compositions) whose streak length is proportional to distance `r` from `center`, this effect carries pixels outward along rays from `center` with a radius-independent exponential falloff.

**Decision.** Add effect `radial-fast-blur`:

- Properties: `amount` (`0` to `100`, rest `50`, primary), `center` (`[0, 0]` at rest in layer coordinates).
- Setting: `mode` (`standard` default, `brightest`, `darkest`).
- Reach: `Reach::Anywhere` (`spills() == None`).
- Algorithm: for each ray running outward from the transformed `center` in steps of `1` canvas px (corresponding to `step_layer` px in layer coordinates via the inverse linear part of `space.transform`), compute the per-step carry factor:

  ```text
  alpha = (amount / 100) ^ (step_layer / 10)
  ```

  Rays sample with edge clamping (`Pixels::sample_repeating`) and initialize sample `0` at `first = floor(near)` to `x[0]` so uniform layers remain exact fixed points across all three modes (while canvases with transparent margins still start outside carry at `0`). Along the ray, update premultiplied RGBA sample `k` by `mode`:
  - `standard`: `y[k] = (1 - alpha) * x[k] + alpha * y[k - 1]`
  - `brightest`: `y[k] = max(x[k], alpha * y[k - 1])` (per channel)
  - `darkest`: `y_a[k] = max(x_a[k], alpha * y_a[k - 1])`, `d_in = max(x_a - x_rgb, 0)`, `d[k] = max(d_in, alpha * d[k - 1])`, `y_rgb[k] = clamp(y_a[k] - d[k], 0, y_a[k])`

  Pixels reconstruct bilinearly between adjacent rays and samples (streaming 2 rays at a time via `RayPair`). When `amount <= 1e-6`, the effect is a no-op. The GPU falls back to CPU (`Raster::filter`, [D74](D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)).

**Why.** Reference measurements across three templates establish both the radius-independent exponential decay scale (`10` layer px per decade of `amount / 100`) and the distinct `standard` vs `brightest` behaviors:

- **Radius independence (`m827`, `Amount = 50`, `Standard`):** Measuring outward ray trails from bright features at `r = 92 px`, `r = 195 px`, `r = 312 px`, and `r = 450 px` shows constant half-decay distances (`10..15` px at every radius, predicted `10 / (-ln 0.5) = 14.43` px) rather than proportional `r`-scaled streaks (`radial-blur` at `r = 450` vs `r = 92`).
- **Decay scale on `m561` (`Shadow`, `Amount = 72`, `Standard`, before 3-pass `box-blur` 13):** Sweeping `lambda` in the exponential IIR before the `box-blur` yields a sharp minimum right at `lambda = 30` px (`(0.72)^(1/30) -> 30.44` px predicted), cutting shadow bounding-box MAE `0.01119 -> 0.00436` and full-frame MAE `0.00302 -> 0.00179`, outperforming proportional `r`-scaled blurs (best `0.00530` box MAE with `radial-blur` `22` linear).
- **`brightest` mode on `m563` (`f0004`, `Amount = 70`, `Brightest`):** Rays outside `r = 180 px` decay with `lambda ~ 28.5` px across 15 clean directions (`10 / (-ln 0.70) = 28.04` px predicted), and per-channel `max(x, alpha * prev)` cuts ring MAE `0.04227 -> 0.03466` (`f0004`) and `0.11362 -> 0.10541` (`f0005`), keeping inner boundaries sharp whereas `standard` smears inward energy and stalls at `0.0407`.
- **`darkest` mode:** Formulated as the exact complement of `brightest` on opaque white (`1 - brightest(1 - x)`) while extending darkness absorption (`alpha - rgb`) into transparent regions so premultiplied RGBA bounds (`0 <= rgb <= a <= 1`) always hold.

**What is verified and what is derived.** Verified: targeted tests across `nakkash-format` (`905` unit + `3` integration + `1` doctest), `nakkash-raster` (`859` unit including `radial_fast_blur_zero_amount_is_identity`, `radial_fast_blur_uniform_layer_is_fixed_point_across_modes`, `radial_fast_blur_decays_exponentially_outward_and_scales_with_layer`, and `radial_fast_blur_darkest_is_dual_and_keeps_premultiplied_invariant`, plus `4 + 14 + 11 + 5` integration + `3` doctests), `nakkash-gpu` (`32` unit + `126` parity), `nakkash-import` (`497` unit including `cc_radial_fast_blur_maps_defaults_modes_and_animated_center` + `11 + 3` integration), and `nakkash-engine` (`2` compat + `14` `render::effect`), plus `cargo clippy --tests -- -D warnings`. Measured: radius-independent decay and `10 / (-ln(amount / 100))` scale on `m827`, `m561`, and `m563`; targeted `fidelity` across all `5` affected templates and `9` remaining canaries (`14` unique samples vs ledger copy) clears all `8` fast-radial-blur gaps and improves `m561` (`0.0042 -> 0.0026`, settled `0.0036 -> 0.0020`, now passing once settled), `m563` (`0.0175 -> 0.0156`), `m774` (`0.0508 -> 0.0491`, settled `0.0523 -> 0.0505`), `m827` (`0.0391 -> 0.0385`, settled `0.0386 -> 0.0378`, now `0` unsupported), and `m840` (`0.0043 -> 0.0039`) with zero scored `content_error` regressions. Derived: `darkest` alpha-complement formula (no corpus sample sets `darkest`).

**Consequences.** All `5` templates carrying the fast radial blur drop its unsupported diagnostic (`m827` reaches `0` unsupported items), with clear visual and numerical improvements on `m561` and `m563` and zero corpus regressions.
