### D278. Layer styles outer glow, bevel and emboss, and gradient overlay land as finishes

**Status:** Decided.

**Context.** Layer finishes ([D99](D099-layer-finishes-draw-where-the-layer-lands.md),
[D171](D171-layer-finish-shadows-render-where-the-layer-lands.md)) draw where a layer lands in its
composition, after masks, effects, transforms, and 3D projection. Projects frequently apply three
additional layer styles that were previously reported as unsupported: outer glow, bevel and emboss,
and gradient overlay.

**Decision.**

1. **Outer glow** imports onto the existing `shadow` finish with `distance` set to `0`, `knockout`
   kept `on`, default `mode` set to `screen`, and default colour `#FFFFBE`, reusing the existing
   spread, Gaussian blur, and noise pipeline without adding a redundant finish kind.
2. **`bevel-emboss`** is added to `FINISH` (`Role::Over`, primary `size`). It computes an exact 2D
   Euclidean distance field from the landed alpha silhouette, shapes the height map according to
   `style` (`inner-bevel`, `outer-bevel`, `emboss`, `pillow-emboss`), softens it by `soften`,
   derives surface normals via Sobel gradients scaled by `depth` and `direction` (`up`/`down`),
   and blends directional highlight and shadow shading relative to the flat-surface lighting baseline
   so flat interiors remain untouched.
3. **`gradient-overlay`** is added to `FINISH` (`Role::Over`, primary stop items). It aligns a
   `linear`, `radial`, `angle`, `reflected`, or `diamond` ramp to the tight landed non-transparent
   bounding box scaled by `scale` and shifted by `offset`, evaluates the sorted colour stops
   (optionally reversed), and blends over the layer by `mode` while preserving the layer's alpha.
4. Over-finishes (`gradient-overlay`, `bevel-emboss`) apply to the landed body buffer before the
   layer composites onto the canvas with its `blend` and `opacity`, while under-finishes (`shadow`)
   composite underneath first.

**Consequences.** Projects using outer glow, bevel and emboss, or gradient overlay layer styles
import and render without unsupported gaps. `vary::look` guards its `Role::Over` colour rewriter
by checking that the primary property has type `Color`, leaving `bevel-emboss` and
`gradient-overlay` intact.
