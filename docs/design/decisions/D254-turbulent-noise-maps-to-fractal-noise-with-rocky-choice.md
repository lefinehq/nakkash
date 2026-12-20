### D254. Add `rocky` fractal choice and map 3D turbulent noise onto `fractal-noise`

**Context:** Projects using the GPU-accelerated turbulent noise effect (`ADBE AIF Perlin Noise 3D`)
use the same octave-summing model and parameter layout as fractal noise, including the `rocky`
fractal type (code 14), but were previously unmapped.

**Decision:**
- Add `rocky` as a choice of `fractal-noise`'s `fractal` setting in `nakkash-format`, implementing
  ridged multifractal octaves (`(1 - |2n - 1|)^2`) identically on both CPU (`nakkash-raster`) and
  GPU (`nakkash-gpu/src/shaders/noise.wgsl`).
- Map `ADBE AIF Perlin Noise 3D` onto `fractal-noise` in `nakkash-import`, switching between
  uniform and split scale rows on `-0009` and mapping fractal type 14 to `rocky`.

**Consequences:** Both fractal and turbulent noise effects share the unified `fractal-noise` item
and GPU/CPU kernels, clearing 8 unsupported noise instances across the corpus.
