### D328. Light burst keeps only its rays

**Status:** accepted, 2026-12-22. Refines [D252](D252-light-burst-casts-volumetric-radial-light-rays.md),
[D285](D285-extended-particle-animations-shapes-and-inherit-velocity.md) and
[D113](D113-a-hue-saturation-effect-draws-with-its-channel-range-data.md).

**Context.** m563 opens with two comets of light, each a particle system through curves, a light burst, a radial fast
blur, a glow, a colourising hue/saturation and brightness/contrast. The references show saturated blue and magenta
streaks with round, soft heads. Ours were nearly white, had the particles sharp at their heads, and hung about 60 px too
low. D252 and D285 cleared these effects as unsupported gaps without measuring them against a reference. The 60 fps
preview gives every composition frame of the comets, so each stage could be fitted on five of them (0.4 s to 1.2 s).

**Decision.**

- **`light-burst` draws only the rays**, not the layer under them.
- **Every step along a ray adds the same light**, whichever way `burst` weighs it. The weights of `fade` and `center`
  add up to half the steps and those of `straight` to all of them, so `straight` is twice as bright.
- **`intensity` scales the colour of the rays, not their alpha.** `intensity` 0 still leaves the layer as it is.
- **`colorize-lightness` moves the HSL lightness** the colour is built at, so a lighter colour keeps its saturation. It
  used to fade the finished colour towards white. Lightness in `adjust` is unchanged.
- **A `vortex` particle rises** at 0.8 times `velocity`, and `extra` adds its swirl. With `extra` 0 it goes straight up.

**Measured** (mean error and shape correlation of the brightness over the five preview frames of m563):

| Step | Error | Correlation |
| --- | --- | --- |
| Before | 0.0311 | 0.745 |
| Vortex rises | 0.0210 | 0.855 |
| Rays only, one light a step, intensity on both | 0.0176 | 0.905 |
| Intensity on the colour only | 0.0156 | 0.915 |
| Lightness in HSL | 0.0153 | 0.915 |

- Over the corpus, m563 goes from 0.0102 to 0.0071 (settled 0.0034, unchanged) and m774 from 0.0450 to 0.0434. No other
  sample has a light burst, a vortex or a `colorize-lightness`.
- The factor of two follows from the weights and is also where the fit has its minimum: colour gains of 1.6 and 2.4 in
  its place give 0.0170 and 0.0193.
- Where the left comet is 0.76 blue, its red and green are 0.33 and 0.39; the reference has 0.37 and 0.43, and ours had
  0.64 and 0.66.
- m774 bears out the rays on their own: its light burst (`fade`, intensity 100) takes the sample from 0.0449 to 0.0433.
- Rises of 0.6, 0.75, 0.9 and 1 times `velocity` give 0.0168, 0.0153, 0.0154 and 0.0164. Any sideways speed or turning
  added to the rise makes it worse, and so does gravity alone, at up to 30 times its unit (0.0185).

**Consequences.** Scenes with a `light-burst`, a `vortex` or a `colorize-lightness` draw differently. A scene that wants
the layer over its rays draws it again on top. In the compat scene `light-burst`, a second burst colours the rays from
their alpha, so the first one's animated `intensity` no longer shows.

**Rejected.**

- More particles or larger ones instead of the factor of two: eight times the births gives 0.0212.
- `Set Color` on by default, as m563 stores a grey: its checkbox rests at off and the project shows the colour disabled.

**Not known.** The vortex's rise and `colorize-lightness` rest on m563 alone, the only corpus sample with either. How far
`extra` swirls a vortex is not measured; it keeps D285's speed and turn. A ray may end sooner than `ray-length` says: 0.8
to 0.9 of it fits the comets better far from the centre and worse near it.
