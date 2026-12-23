### D390. Trim runs backwards when start is after end

**Status:** accepted, 2026-12-23.

**Context.** `crates/nakkash-scene/src/trim.rs` previously swapped `start` and `end` whenever `start > end` and emitted segments forward, and treated any `|end - start| >= 1.0` as an unconditional no-op. In `m574` and `m779`, `shape-layer-25` chains a first trim (`start: 0 -> 1`, `end: 0`, `offset: 65° -> 181°`) into a second trim (`end: 0.44`) on a 45°-rotated `832x832` rectangle (`m715` `face/half-circle-1` also chains a `start > end` trim). Swapping forward made the second trim read the wrong end of the square: at `m574 f0002` and `m779 f0011` it drew the top corner instead of the bottom corner, and at `f0003` (`start: 1`, `end: 0`, `offset: 181°`) leaving a full-length trim untouched discarded both the reversal and the seam offset.

**Decision.**

1. When `start > end`, `trim` emits segments backwards from `start` toward `end` (reversing both segment order and each segment's direction). On a wrapped open stretch, the order of the two emitted pieces reverses as well; on a single closed outline, the wrapped stretch remains one continuous open path.
2. When `|end - start| >= 1.0`:
   - If the outline is a single closed subpath (including `joined` with empty sibling paths), `offset` rotates where the path starts and `start > end` reverses its direction, keeping the path closed.
   - Otherwise, `start > end` reverses each outline's subpath order, segment order, and segment direction in place (materializing implicit `ClosePath` closing lines and keeping closed subpaths closed) without splitting open outlines at `offset`.
   - Only `!reversed && from == 0.0` (with non-finite or rounding-edge `wrap_unit` values normalized into `[0, 1)`) takes the identity fast path.
3. Degenerate subsegments with `t1 <= t0` are skipped.

**Why.** Preserving direction when `start > end` keeps chained trims, dashes, and tapers anchored to `start` and maintains continuity as `|end - start| -> 1.0` on a closed outline, while keeping full-length outlines closed and avoiding spurious splits on open outlines.

**Evidence.**

- `m574 f0002` and `m779 f0002`/`f0011`: reversing `shape-layer-25`'s first trim moves the `0..0.44` chevron from the top corner to the bottom corner shown in the reference.
- `m574 f0003` and `m779 f0003` (`start = 1`, `end = 0`, `offset = 181°` followed by `trim 0.44`): comparing exclusive endpoint pixels against hiding `shape-layer-25` shows the unrotated forward tip (`0.00..0.44`) worsens error (`m574`: `0.6070` vs `0.0901`, `+0.5169`; `m779`: `0.2050` vs `0.0900`, `+0.1150`), whereas the rotated reversed tip (`0.0628..0.5028`) lowers error (`m574`: `0.2563` vs `0.4414`, `-0.1852`; `m779`: `0.1972` vs `0.2460`, `-0.0488`).

**Consequences.** Existing scenes where `start > end` or a full-length closed trim carries a non-zero `offset` now preserve direction and starting seam; `m574` and `m779` match `shape-layer-25`'s corner and endpoints. Outlines with `start <= end` and `offset == 0` take the unchanged identity path. In the compatibility corpus, only `compat__v1__trims.snap` moved on frame 23 (`26ddd038df3ce8a8 -> a0afe49371a15f70`), where `ring` reaches `end = 1` with `offset = 86.25°`, splitting its top-right quarter cubic within the rasteriser's `0.25 px` flattening tolerance (`307 px`, max `41` levels).
