### D245. A shrinking move averages the area each pixel covers

**Status:** accepted, 2026-12-20.

**Context.** A `transform` effect moves a layer's pixels ([`Pixels::transformed`](../../../crates/nakkash-raster/src/pixels.rs)). Each output pixel was one bilinear sample of the source, taken where the move's inverse brings the pixel's centre. That is right for a move that keeps or grows the pixels. A shrinking move is different: one output pixel then spans several source pixels, and a single sample reads only one of every two or three. m635 is a lower third built at 4K. An adjustment layer with a `transform` effect shrinks it to 0.475 of its size, and the composition is then laid at half size. Its underline is 15 px wide at 4K, so it should cover 3.56 px in the output. Ours covered 3.86 to 3.92 px with hard edges, and its width varied with where the line fell between the samples. Our text strokes widened and thinned in the same way. The reference covers 3.6 px, starting 0.34 px into its first row as the geometry says, with soft edges.

**Decision.**
- `Pixels::transformed` takes `nx × ny` bilinear samples spread evenly over each output pixel's square and averages them. `nx` and `ny` come from `footprint`: on each output axis, the number of source pixels one output pixel spans, rounded up, between 1 and 16.
- A move that does not shrink still spans one pixel and keeps its single sample, at the same point as before. Translations, turns and enlargements draw exactly as before. That includes the shadow and contour moves that call `transformed`.
- The GPU kernel (`transform.wgsl`) takes the same two counts and averages the same samples, so CPU/GPU parity holds.

**Why.** The original filters a layer that a move shrinks over the area each pixel covers. A line keeps its cover however it falls between pixels, and a shrunken edge stays soft. Spread samples give that cover to within the bilinear blend's own error. They also need no second filter shape and no change to how reach is bounded: the samples stay within the pixel, and the reach box already allows two pixels around it.

**Consequences.** The corpus has 39 samples whose projects use a `transform` effect. They were measured on this Mac with the 10 canaries, both on the wave branch and with this change: no sample's `content_error` got worse. m635 all frames 0.0511 → 0.0232 (settled 0.0528 → 0.0220), and the excluded m598 0.4593 → 0.4592. Every other sample is unchanged, because their moves do not shrink. A shrinking move costs `nx × ny` samples a pixel, at most 256, and only for the pixels that can reach what is drawn ([D93](D093-glow-and-blurs-do-less-of-the-same-work.md)).
