### D280. Pixel-polly shatters a layer into ballistic polygonal or square grid shards

**Status:** Decided.

**Context.** Projects using grid-shatter polygon explosions (`CC Pixel Polly`) previously reported
the effect as unsupported.

**Decision.** Add the timed `pixel-polly` effect (`force`, `gravity`, `spinning`, `center`,
`direction-randomness`, `speed-randomness`, `grid-spacing`, `start-time`; setting `object`:
`textured-polygons`, `textured-squares`, `polygons`, `squares`) to `nakkash-format`, `nakkash-raster`
(`READS_TIME`), and `nakkash-import`. At layer times at or before `start-time`, the layer passes
through unchanged. After `start-time`, the layer's bounds are partitioned into `grid-spacing` cells
(split diagonally into alternating triangles for polygon modes or kept as quads for square modes),
each shard is launched radially from `center` with deterministic per-shard direction/speed/spin
hashes under constant downward `gravity`, and rasterized either textured via barycentric sampling
of the source layer or flat-shaded from the shard's centroid.

**Consequences.** `CC Pixel Polly` imports without unsupported gaps and renders deterministically
across frames and threads.
