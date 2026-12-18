### D188. A dash pattern finer than a pixel is drawn as the share of the line it covers

**Status:** accepted, 2026-12-16.

**Context.** A dashed stroke (D096) is cut into its dashes before it is stroked: the rasteriser strokes each dash as a line of its own, and a tapered stroke (D124) tapers each dash along its own length. The number of dashes is the line's length over the pattern's. A pattern of a dash of 0 and a gap of 0.01 on a gradient stroke, in a layer scaled up seven times, cut a few thousand px of outline into about three million dashes. One frame of a 214 × 158 scene then held 8.2 GB and took 4 s to draw, and the scene fuzzer stopped the case at its time limit (finding `70890c59239d`). A gap of 0.1 still held 704 MiB. Nothing bounded the work by what the frame can show.

**Decision.**

- A stroke whose dash pattern repeats in less than `FINEST_DASH_PERIOD` (1 px), measured where it is drawn, is drawn as its solid stroke: the same width, caps and joins, with no dashes and no taper. Its paint is faded by the share of that solid stroke the dashes cover on average (`StrokeStyle::dash_cover`). A share of 0 draws nothing. The length is measured by the largest stretch of the leaf's transform onto the painter's grid for a stroke in the layer's units, and in px of the frame for one measured on the screen (D128).
- The share is averaged over lines across the stroke, from its centre to its edge. On each line, each dash's body covers its length where the dash is at least that wide. An untapered dash is full width; a tapered one is as wide as its taper makes it along its own length, as `taper::outline` draws it. Each gap is closed from its two ends as far as the caps reach on that line: nothing for butt caps, the cap's radius for square ones, the circle's half chord for round ones. A cap is taken to reach no further than across its own gap.
- A solid's outline (D161) is the solid stroke when the pattern is finer than the tolerance the outline is cut to, and nothing when the share is 0.

**Why.** Below one px a pattern puts more than one dash on a pixel. The pixel grid cannot show where each dash lies, only how much of the pixel they cover, which is the share. Drawing them one by one costs work and memory in proportion to the line's length over the pattern, which can be any size. Drawn as the solid stroke, the work is bounded by the line itself. For butt caps without a taper the share is exact (dash over period), so the faded solid stroke has the same mean coverage as the dashes. The cap terms are the exact union of a dash and its caps along each line across, as long as no cap reaches past the next dash. A pattern from 1 px up is drawn dash by dash as before, so a visible dash never changes.

**What is verified and what is derived.** Verified by tests (`nakkash-raster` `style`):

- The share is exact for butt and square caps (1 of 4 and 2 of 4), within 1e-3 of π/4 for round ones, 0 for dashes of no length with butt caps, and the whole line for round dots wider than their gaps.
- A dash that narrows to nothing along its length covers half of it.
- Only a pattern finer than a px is seen solid; scaled to 3 px it is dashed again.
- A 3000 px zigzag dashed every 0.01 px draws the same bytes as the solid stroke at a quarter of the alpha, and draws nothing with dashes of no length.

Measured on the fuzzer's repro: frame 10 went from 4.0 s and 8.2 GB to 0.41 s and 0.8 GB. What is left is the reach of a glow and a turbulent displace on another layer, held by D187's cut. Derived: a corpus scene with a dash pattern under a px would change from dashes that alias to their mean. The canaries and the full corpus are measured at landing.

**Consequences.** A dashed stroke costs no more than its solid stroke once its pattern is finer than the frame can show. A fine pattern no longer shows the aliasing beats of its dashes against the pixel grid. Vector output (PDF, EPS) still writes the dash pattern as it is.
