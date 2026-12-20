### D202. Ramp scatter dithers each pixel's gradient position with a layer-space hash

**Status:** accepted, 2026-12-16.

**Context.** `ramp` interpolates smoothly between `start-color` and `end-color` along the line or circle from `start` to `end`. Nine corpus templates (`m544`, `m546`, `m552`, `m563`, `m648`, `m775`, `m790`, `m797`, `m840`) store non-zero values (from `1.8` to `450` out of `512`) in the gradient ramp's `scatter` slider, which the import previously reported as `ramp scatter, a dither of the gradient`.

**Decision.** `ramp` adds a `scatter` property (`0` to `512`, default `0`). Before clamping the normalized ramp coordinate `t` to `[0, 1]`, when `scatter > 0`, each covered pixel adds a static layer-space uniform draw `±(scatter / 65_536)` to `t`:

```text
cell = [floor(x), floor(y), 0]
draw = 2 * lattice(cell, RAMP_SCATTER_SEED) - 1   // uniform in [-1, 1)
t    = clamp(t_raw + draw * (scatter / 65536), 0, 1)
```

Because `cell` uses the layer's own coordinates (`[x, y]`), the dither pattern stays anchored to the layer across frames and transforms, requires no time evaluation (`timed: false`), perturbs pixels strictly along the gradient axis `end-color - start-color`, and leaves saturated ends (`t_raw` well outside `0..1`) and uniform ramps (`start-color == end-color`) untouched. Both CPU (`generate.rs`) and GPU (`generate.wgsl`, reading exact per-pixel layer coordinates when `scatter > 0` on turned layers) share the same `lattice` hash and `65_536` divisor.

**Why.** Reference measurements across the corpus show static, gradient-axis-correlated sub-step dithering rather than RGB channel noise or coarse pixel scattering:

- **Static and anchored:** Background frames `f0007..f0011` of `m563` (`scatter = 450`), `f0006..f0009` of `m546` (`79.7`), and `f0003..f0004` of `m546` (`155.2`) exhibit `0.00` temporal frame-to-frame difference in clean ramp regions.
- **Gradient-axis correlated:** On `m546` `f0003` (`scatter = 155.2`, `start-color = [1, 0.234, 0.390]`, `end-color = [0.094, 0.416, 1]`, slope `dC = (-231, +46, +155)` / 255), high-pass spatial residuals between `R` and `G` correlate negatively (`r = -0.58`) while `B` varies independently of `R - G` and flat-solid regions (`m797` corners past `t = 1`) have zero residual noise (`std = 0.00`).
- **Amplitude scale `scatter / 65_536`:** At `16`-bit quantization (`1 / 65_536`), `scatter = 128` spans `±0.5` of an `8`-bit step (`256 / 65_536`), matching the 8-bit H.264/PNG reference standard deviations (`0.23..0.72` across `scatter = 1.8..450`). Coarser divisors (`scatter / 16_384`, `scatter / 4_096`, or `scatter / (2 * L)`) introduce grain larger than the H.264-encoded references and raise `content_error` on `m563` (`+0.0003` to `+0.0073`), `m775`, and `m790`.

| scale tested (`t ± Δt`) | `m563` (`scatter=450`) top `content_error` | `m775` (`100`) | `m790` (`35`) |
| --- | --- | --- | --- |
| `0` (undithered baseline) | `0.002261` | `0.007466` | `0.001710` |
| `±scatter / 65536` (this decision) | `0.002261` (`+0.000000`) | `0.007466` (`+0.000000`) | `0.001710` (`+0.000000`) |
| `±scatter / 16384` | `0.002561` (`+0.000300`) | `0.007544` (`+0.000078`) | `0.001898` (`+0.000188`) |
| `±scatter / 4096` | `0.004421` (`+0.002160`) | `0.010995` (`+0.003529`) | `0.004198` (`+0.002488`) |
| `±scatter / (2 * L)` (px displacement) | `0.009526` (`+0.007265`) | `0.008784` (`+0.001319`) | `0.004498` (`+0.002788`) |

**What is verified and what is derived.** Verified: CPU unit test `ramp_scatter_dithers_along_gradient_deterministically_and_moves_with_layer`, GPU parity across `scatter = 0` and `200` (linear and radial, upright, turned, far, unboxed, and 4K), and `.aep` import mapping test `ramp_scatter_maps_static_default_and_animated_values`. Measured: static temporal behavior, gradient-axis residual correlation, and `content_error` sensitivity bounds on `m546`, `m563`, `m775`, `m790`, and `m797`. Derived: using the hashed uniform `±scatter / 65_536` jitter on `t` rather than an unspecified internal PRNG sequence, and clamping `t` after scatter rather than before.

**Consequences.** The nine corpus templates using ramp scatter drop all `15` `ramp scatter, a dither of the gradient` unsupported entries (`m552` and `m797` reach `0` unsupported items), with bit-exact CPU/GPU parity and zero corpus regressions.
