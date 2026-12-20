### D292. Cartoon cel-shading and ink-edge effect (`ADBE Cartoonify`)

**Context.** Projects using `ADBE Cartoonify` simplify layer detail into posterised shading bands and/or draw dark ink outlines along detected edges.

**Decision.** Add the `cartoon` effect with `detail-radius`, `detail-threshold`, `shading-steps`, `shading-smoothness`, `edge-threshold`, `edge-width`, `edge-softness`, `edge-opacity`, `edge-enhancement`, `edge-black-level`, `edge-contrast`, and `render` (`fill-and-edges`, `fill`, `edges`). Apply Gaussian pre-smoothing, soft luminance band quantisation, and Sobel gradient ink outlines, and map `ADBE Cartoonify` onto it.

**Consequences.** Cartoon-stylised footage and edge-only overlays render cleanly without unsupported gaps.
