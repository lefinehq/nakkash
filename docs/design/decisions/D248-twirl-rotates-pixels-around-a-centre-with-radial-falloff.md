### D248. Twirl rotates pixels around a centre with radial falloff

Adds the `twirl` effect (`angle` primary in degrees resting at `0`, `radius` `0..=100` % of the layer's half-diagonal resting at `20`, and `center` in layer px).

Inside the circle of radius `(radius / 100) · 0.5 · hypot(width, height)` around `center`, pixels are inverse-rotated by `-angle · (1 - dist / max_r)^2`, producing a smooth `C^1` vortex twist that vanishes at the boundary. At `angle == 0` or `radius == 0`, the effect is a no-op.

The importer maps `ADBE Twirl` (`-0001..=-0003`) to `twirl`, clearing all four `ADBE Twirl` unsupported gaps in the corpus (`m566`, `m573`, `m610`, `m783`).
