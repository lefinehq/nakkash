### D459. Lens flare blends after clamping, scales radius with brightness, and models `prime-105` smoothly

**Status:** accepted, 2026-12-31.

**Context.** Auditing both active `lens-flare` templates in the corpus (`m563` and `m774`, all three `lens-flare` samples including hidden `m775` use `optic: "prime-105"`) exposed three generic defects in `crates/nakkash-raster/src/generate.rs` ([D260](D260-lens-flare-renders-optical-burst-and-coaxial-ghosts.md)):

1. **Pre-clamp `blend` attenuation:** multiplying the unclamped flare energy by `brightness * (1 - blend)` before clamping to `[0, 1]` prevented hot optical cores from saturating before mixing with the original layer. On `m774` (`brightness: 0.651894`, `blend: 0.72`, centered at `[964, 1052]`), the bottom flare core peaked too dim (`0.341` vs `0.542` red on `f0016`, `0.431` vs `0.656` green on `f0005`).
2. **Sublinear radius scaling:** scaling the flare radius by `sqrt(brightness)` left medium-brightness flares (`m774`, `0.65`) too wide relative to full-brightness flares (`m563`, `0.97`). Combined with the pre-clamp blend, `m774`'s outer bottom skirt (`y = 800..925`) stayed brighter than the reference while its core stayed darker.
3. **Hard-coded diffraction spikes and halo ring on `prime-105`:** the previous `prime-105` profile drew 12 radial diffraction spikes (`cos(theta * 6)^6 * 0.32`), a prominent chromatic halo ring at `rn = 0.55`, and rimmed coaxial ghost discs. Inverting the `m563` post-processing stack (`hue-saturation`, `brightness-contrast`, `curves`) on `f0004`–`f0006` shows the `prime-105` reference is an isotropic, monotonically decaying core and corona with neither spikes nor a ring at `rn = 0.55`.

**Decision.**

- Refactor `generate::lens_flare` onto data-driven `LensOptic` and `LensGhost` profiles while preserving `zoom-50-300` and `prime-35` parameters unchanged.
- Apply `blend` after clamping and screening: compute `fc = clamp(f * sqrt(brightness), 0, 1)`, `flared = screen(u, fc)`, and `out = lerp(u, flared, 1 - blend)`. Exit early when `brightness <= 1e-5` or `blend >= 1 - 1e-5`.
- Scale the flare and ghost radii linearly with `brightness.clamp(0.35, 2.5)` (minimum optical PSF floor `0.35`), skipping coaxial ghost evaluation when `center` coincides with the layer centre.
- Calibrate `prime-105` to a smooth two-exponential profile (`core: 1.45 * exp(-8.0 * rn) * [0.88, 0.95, 1.0]`, `corona: 0.70 * exp(-2.6 * rn) * [0.95, 0.90, 1.0]`, zero diffraction spikes, zero ring) with subtle rimless coaxial bokeh discs (`strength: 0.024..0.04`, `rim_strength: 0.0`).

**Why.** Blending after screening and clamping matches how optical lens-flare filters composite a clamped flare frame over the source image. Linear brightness-to-radius scaling with an amplitude factor of `sqrt(brightness)` reconciles both `m563` (`brightness: 0.25 -> 0.97`, `blend: 0`) and `m774` (`brightness: 0.65`, `blend: 0.72`) simultaneously under one formula. Moving optic parameters into `LensOptic` / `LensGhost` keeps profile tuning data-driven without per-sample logic.

**Measured locally (release build, single-frame renders against references; evidence `LF1`).**

- `m563` (`Render Me!`):
  - `f0004` (`fr=45`): full-frame MAE `0.01243 -> 0.01213` (`-0.00030`)
  - `f0005` (`fr=60`): full-frame MAE `0.01760 -> 0.01437` (`-0.00323`)
  - `f0006` (`fr=75`): full-frame MAE `0.00979 -> 0.00766` (`-0.00213`)
  - `f0007` (`fr=90`, flare opacity `0`): `0.00435 -> 0.00435` (`+0.00000`)
- `m774` (`Main composition`):
  - `f0002` (`fr=15`): MAE `0.04614 -> 0.04227` (`-0.00387`), bottom (`y>700, x=500..1420`) `0.05892 -> 0.04634` (`-0.01259`)
  - `f0005` (`fr=60`): MAE `0.02849 -> 0.02693` (`-0.00156`), bottom `0.03013 -> 0.02064` (`-0.00949`)
  - `f0008` (`fr=105`): MAE `0.02803 -> 0.02636` (`-0.00167`), bottom `0.02924 -> 0.01914` (`-0.01009`)
  - `f0012` (`fr=165`): MAE `0.03619 -> 0.03393` (`-0.00226`), bottom `0.03488 -> 0.02449` (`-0.01039`)
  - `f0016` (`fr=225`): MAE `0.02013 -> 0.01899` (`-0.00113`), bottom `0.02140 -> 0.01509` (`-0.00631`)

**Consequences.** The compatibility snapshot `compat__v1__lens-flare.snap` updates its pixel hashes (`e1575a88d464661f -> e328f9c4d5edf16d`) with unchanged layer bounds and transforms. `zoom-50-300` and `prime-35` retain their spikes, rings, and rimmed ghosts while inheriting post-clamp `blend` and linear brightness-to-radius scaling.
