### D507. Anchor depth scales by source height

**Status:** accepted, 2026-12-27.

**Context.** On any layer that has a source (composition, footage/solid, or null/pivot), `.aep` files store `ADBE Anchor Point` as `[x / width, y / height, z / height]`. Layers without a source (shape or text) store anchor coordinates directly in px (`source_unit = [1, 1]`).

Three places previously treated the third component (`z`) as unscaled px:
- In `crates/nakkash-import/src/map/keys.rs`, `items.rs`, `expressions.rs`, and `export.rs`, `Convert::Depth` had no scale factor and always mapped `z` with factor `1.0`, even when `To::Split("anchor", "anchor-z")` used `Convert::Sized { size: source_unit, origin: [0, 0] }`.
- In `crates/nakkash-import/src/bake/host.rs`, `ADBE Anchor Point` on a sourced layer set `unit = [width, height, 1.0]` instead of `[width, height, height]`.
- In `crates/nakkash-import/src/motn/layers/place.rs`, synthetic `ADBE Anchor Point` depth negated raw `anchor[2]` without dividing by `unit[1]`.

Two corpus samples isolate the exact factor:
- `m795` (`Slideshow.aep`, `100x100` null `cam-control` parenting `camera-1` in both `scene-1` and `scene-2`): stores `z = 2.43`, which is `243 px / 100`. Treating it as `2.43 px` shifted every camera-projected depth plane (`z = 0`, `-300`, `-600`) across the frame.
- `m831` (`LoveSlideshow.aep`, excluded, `1920x1080` non-square comp layers `photo-placeholder..photo-placeholder-9` and `100x100` null `travel`): stores `0.181481 -> 196 px` (`196 / 1080`, distinguishing height `1080` from width `1920`) and `-0.24 -> -24 px` (`-24 / 100`).

The remaining corpus samples with non-zero `anchor-z` (`m648` and `m739`) are shape layers with `source_unit = [1, 1]` and are unaffected.

**Decision.** Carry the depth scale factor in `Convert::Depth(f64)` and scale `ADBE Anchor Point` depth by source height everywhere it crosses between project units and scene px:
- In `crates/nakkash-import/src/map/keys.rs`, change `Convert::Depth` to `Convert::Depth(f64)`, add `Convert::depth(self) -> Convert { Convert::Depth(self.factor(2)) }`, return `scale` from `Convert::factor`, multiply `z` by `scale` in `Convert::value`, and pass `convert.depth()` through `split` and `spatial_split`. In `Depth::Straight`, compute horizontal, depth, and 3D distances in scene units (`(to[d] - from[d]) * convert.factor(d)`) and multiply the depth speed share by `depth_factor * stretch`.
- In `crates/nakkash-import/src/map/items.rs`, pass `convert.depth()` in `put_mapped` and `put_default`, and match `Convert::Depth(_)` in `place_written`.
- In `crates/nakkash-import/src/map/expressions.rs`, convert baked depth tracks with `convert.depth()`.
- In `crates/nakkash-import/src/export.rs`, match `Convert::Depth(_)` in `project_value` so edited scene `anchor-z` divides back by `convert.factor(0)` (`source_unit[1]`).
- In `crates/nakkash-import/src/bake/host.rs`, set `unit = [width, height, height]` for `ADBE Anchor Point` on sourced layers.
- In `crates/nakkash-import/src/motn/layers/place.rs`, divide synthetic `ADBE Anchor Point` depth by `unit[1]` (`anchor[2].scaled(-1.0 / unit[1], 0.0)`).

- What writes such a point for another kind of file divides its depth by the height too: a picture rolled round a cylinder and a plane turned in space of a composition of nodes (`nodes/layers/scene.rs`, `nodes/layers/depth.rs`), and a Lottie layer in space (`lottie/layers.rs`). They wrote px, and stood as many times too deep as their picture is high: three of the 111 titles measured against the original drew nothing.

**Why.** `Convert::Sized { size, .. }` already computes `factor(2) = size[1]` (the source height), while `Convert::Point` and scale vectors keep `factor(2) = 1.0`. Carrying that factor in `Convert::Depth(f64)` keeps import, expression baking, spatial speed splitting, export round-tripping, and `.motn` lowering consistent through one rule with no layer-kind special cases.

**What is verified.** Unit tests cover:
- Static `anchor-z` scaling on a `1920x1080` sourced 3D layer (`196 / 1080 -> 196`), a `100x100` 3D null (`2.43 -> 243`), and a sourceless 3D layer (`121.5 -> 121.5`).
- Straight 3D motion-path splitting (`Depth::Straight`) scaling `anchor-z` values and `speed(...)` curves by source height.
- Expression host reading `transform.anchorPoint` depth in source height (`[960, 540, 196]`) and expression baking keeping depth in px (`value + [0, 0, 50] -> 246`).
- Export `project_value` dividing edited `anchor-z` back by `100` and `1080`.
- `.motn` sourced 3D layer preserving `anchor-z` in px after import (`-25`).

**Consequences.** Sourced 3D layers with non-zero anchor depth now import, bake expressions, and export round-trip in the original's coordinate scale. Sourceless layers, flat layers, cameras, and `position`/`scale` splits keep factor `1.0`.
