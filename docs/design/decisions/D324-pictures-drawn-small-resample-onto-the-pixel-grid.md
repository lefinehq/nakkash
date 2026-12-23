### D324. Pictures drawn small resample onto the pixel grid

**Status:** accepted, 2026-12-22.

**Context.** `Picture::paint` drew a picture under half size from a mipmap level: the largest
2×2-box halving whose pixels still span one target pixel, sampled bilinearly. The box and the
bilinear tent add up to a footprint wider than one target pixel, so fine edges come out softer
than in the references. In corpus sample m811 the three small logos (drawn at 0.21–0.23×) and the
wordmark were 6.6–10.7 levels off the reference where codec noise is 2.3–3.0, while the large
logo and every placement matched. Filtering the same placement offline, a tent whose half-width is
one target pixel, taken straight from the full-resolution picture, matched best (logo-3 10.72 →
3.88 levels). A box, bicubic or Lanczos filter was worse, and so was the tent taken from a mip level.

**Decision.**

1. `Picture::on_grid` resamples a picture whose placement only scales, flips and moves it, and is
   under full size along at least one axis, straight onto the target's pixel grid. Along each axis
   on its own, target pixel `i` is the mean of the full picture's pixels weighted by a tent
   centred where `i + 0.5` lands. The tent's half-width is one target pixel, or one picture pixel
   where the picture is drawn larger on that axis. Weights are normalised over the whole tent, so
   past the picture's sides reads as transparent and its edges fade over one pixel, as a
   rectangle's coverage did. Only target pixels inside the target are made, from only the picture
   rows they read.
2. The renderer draws that result one to one (nearest sampling, identity transform, a
   pixel-aligned rectangle).
3. Turned, skewed and 3D placements, and pictures drawn at full size or larger, keep the mipmap and
   bilinear sampling.

**Why.** The tent is the filter whose output matched the references. It reads every picture pixel
under a target pixel, so a large picture drawn small does not alias, and nothing further away, so
lettering keeps its edges. It is one mechanism for every downscaled picture: footage frames,
still images and the layers built from them.

**Consequences.** Every picture drawn small without a turn changes slightly. m811 goes from all
`content_error` 0.0136 to 0.0085 (settled 0.0131 → 0.0082, 9 of 14 frames now pass over the
floor). The resampled pixels are made again on every draw, which costs time in proportion to the
picture rows a draw reads; no cache is kept yet.
