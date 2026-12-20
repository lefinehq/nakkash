### D185. Emboss shades each channel by its directional difference

- **Decision:** `emboss` (`relief`, `direction`, `contrast`, `blend`) maps the layer-space step vector `(sin(direction), -cos(direction)) * relief` through the linear part of the layer transform onto pixel coordinates, samples opposite sides `(x + dx, y + dy)` and `(x - dx, y - dy)` bilinearly with edge clamping, and updates each colour channel independently as `clamp(0.5 + contrast * (pos[c] - neg[c]), 0, 1) * a * (1 - blend) + orig[c] * blend`, preserving alpha `a` and leaving transparent pixels (`a == 0`) transparent.
- **Why:**
  - **Per-channel independent differences:** Measured reference boundaries between distinct hues under `overlay` blending (`m561` `f0014.png` cyan/dark-blue/pink) shift individual RGB channels differently depending on the sign of each channel's step gradient rather than converting to luminance first.
  - **Edge clamping without alpha spill:** Clamping sample coordinates to `[0, width - 1] × [0, height - 1]` avoids border artifacts on full-frame adjustment layers while keeping alpha unchanged (`spills()` is `None`).
  - **Linear transform mapping:** Transforming the step vector by the 2×2 linear part of `space.transform` matches `directional-blur` so scaled or mirrored layers turn and stretch relief consistently.
- **Consequences:** `emboss` runs on the CPU; the GPU path falls back to the CPU when running it ([D74](D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)).
