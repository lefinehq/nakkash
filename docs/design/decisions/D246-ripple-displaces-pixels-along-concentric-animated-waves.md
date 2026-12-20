### D246. Ripple displaces pixels along concentric animated waves

Adds the `ripple` effect (`radius` primary `0..=100` resting at `0`, `center` in layer px, `wave-speed` cycles/s resting at `1`, `wave-width` `0.1..=100` resting at `20`, `wave-height` `0..=400` px resting at `20`, `phase` degrees resting at `0`, and `conversion: asymmetric | symmetric` resting at `asymmetric`).

When `radius > 0` and `wave-height > 0`, pixels within `radius / 100` of the layer's half-diagonal from `center` are displaced with linear radial falloff and animated phase `2π · wave_speed · t` (so `ripple` is listed in `READS_TIME` and `timed: true`). In `symmetric` mode, displacement acts radially along concentric rings; in `asymmetric` mode, orthogonal sinusoidal wave components displace along both axes. When `radius == 0`, the effect is a no-op with zero reach.

The importer maps `ADBE Ripple` (`-0001..=-0007`) directly to `ripple`, clearing the sole remaining unsupported gap on `m819`.
