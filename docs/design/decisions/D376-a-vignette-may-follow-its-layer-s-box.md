### D376. A vignette may follow its layer's box

- **Decision:** `vignette` ([D291](D291-optical-vignette-effect.md)) takes `falloff`: `lens`, the default and what it drew before, or `frame`. With `frame` the light falls by a smooth step across a band around the layer's middle, placed by `midpoint`, shaped by `roundness` and widened by `feather`. `amount` is the share of its levels a corner loses, or gains below 0: the effect multiplies levels, as it always has, not light. `center` and `angle-of-view` are not read; `pin-highlights` still is.
  - A point's distance is a share of the way from the middle to a corner of the layer's box. `roundness` 0 is the ellipse through that box, 1 a circle, -1 the box itself.
  - The middle of the band is at 0.4384 + 0.5374 × `midpoint` + 0.0679 × `feather`, and it reaches `feather` × (0.2843 + 0.519 × `midpoint`) either way.
- **Why:** the effect already multiplies colour by one minus a fall times `amount`; only the shape of the fall differs. One kind with two shapes keeps one name for one idea, and a scene that does not name `falloff` is drawn as before, to the bit. A lens's `cos^4` cannot stand in: it has no edge to move and no feather.
- **Evidence:** the closed form `mirage-hq/Tesseract-Converter` (MIT) publishes from 16 renders on flat grey, within 1.69 levels of them in the mean, and 4.1 at the brightest amount. The numbers above are that form in shares of the box. No code was copied.
- **What it does not settle:** no render at any `roundness` but 0 is published, so what 1 and -1 look like is ours.
