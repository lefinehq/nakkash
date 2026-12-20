### D286. Full fractal-noise types and centred sub-scaling

**Context.** `fractal-noise` supported seven of the seventeen fractal types in the source format (`basic`, `turbulent-*`, `smeary`, `swirly`, `rocky`) and rejected `center-subscale` (`ADBE Fractal Noise-0021`), leaving projects using `terrain`, `dynamic*`, `max`, `cloudy`, `subscale`, `small-bumps`, `strings`, `threads`, or centred sub-scaling with unsupported items.

**Decision.** Append the remaining ten fractal types (`dynamic`, `dynamic-progressive`, `dynamic-twist`, `max`, `cloudy`, `terrain`, `subscale`, `small-bumps`, `strings`, `threads`) and the `center-subscale` (`off`, `on`) setting to `fractal-noise`, preserving all existing indices and defaults. When `center-subscale` is `on`, each octave scales about the layer box centre in noise-cell space rather than the noise offset. Route new fractal modes and centred sub-scaling through the CPU path until GPU shader parity is added.

**Consequences.** Existing `fractal-noise` scenes render bit-for-bit identically on CPU and GPU; imported projects using any fractal type or centred sub-scaling import cleanly without unsupported gaps.
