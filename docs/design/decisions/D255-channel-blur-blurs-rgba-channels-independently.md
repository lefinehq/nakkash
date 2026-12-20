### D255. Add `channel-blur` effect blurring RGBA channels independently

**Context:** Projects using per-channel blur (`ADBE Channel Blur`, commonly used for chromatic
aberration glitch passes) blur red, green, blue, and alpha with independent radii, edge behavior,
and blur dimensions.

**Decision:**
- Add the `channel-blur` effect to `nakkash-format` (`red`, `green`, `blue`, `alpha` blurriness in
  px; `edges`: `transparent` | `repeat`; `dimensions`: `both` | `horizontal` | `vertical`).
- Implement `blur::channel_blur` in `nakkash-raster`, reusing the existing separable Gaussian blur
  kernel (`blur::blur`) per unique non-zero channel blurriness and expanding layer bounds by the
  widest channel's Gaussian reach when `edges` is `transparent`.
- Map `ADBE Channel Blur` (`-0001..=-0006`) in `nakkash-import`.

**Consequences:** Clears all 4 `ADBE Channel Blur` gaps in the corpus, bringing `m566` to zero
unsupported items.
