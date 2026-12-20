### D249. Scale wipe stretches pixels across a directed line

Adds the `scale-wipe` effect (`stretch` primary `0..=1000` resting at `0`, `center` in layer px, and `direction` in degrees clockwise from up resting at `0`).

Pixels behind the line through `center` perpendicular to `direction` (`d <= 0`) draw unchanged; pixels ahead of the line (`d > 0`) sample at `d / (1 + stretch)` along the axis so the content stretches smoothly outward along `direction` with zero seam at `d = 0`. At `stretch == 0`, the effect is a no-op.

The importer maps `CC Scale Wipe` (`-0001..=-0003`) to `scale-wipe`, clearing all 8 `CC Scale Wipe` unsupported gaps across `m573`, `m616`, and `m783`.
