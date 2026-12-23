### D364. Quality compares premultiplied channels and skips alpha cuts

**Status:** accepted, 2026-12-23.

**Context.** Four open `relation quality` repros from the fuzz campaign on `development` (`5c50500bdb25`, `c91cb24ac2e2`, `57c8586296e6`, `8e331f613eb1`) fail the 2-level `fast` vs `precise` rule ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md), [D341](D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md)) for two distinct causes:

- **Faint-alpha unpremultiplication (`5c50500bdb25`, `c91cb24ac2e2`):** a `stencil-luma` or `stencil-alpha` layer finish punches transparent pixels (`alpha = 0`) through the scene's opaque background, leaving translucent pixels (`alpha = 3` or `4` out of `255`) from a `0.01`-opacity rect or a masked anti-aliased edge in the final `Image`. In premultiplied space, `fast` and `precise` agree to **1 level** (`[2, 2, 1, 3]` vs `[3, 2, 1, 3]`; `[1, 2, 3, 4]` vs `[0, 2, 3, 4]`), which is invisible over any backdrop. Because `Image` stores straight RGBA8 (`r / a`), dividing that 1 premultiplied level by `3/255` or `4/255` amplifies it to 85 and 34 straight levels; no 8-bit premultiplied value can represent straight RGB at `alpha = 3` closer than steps of 85.
- **Binary `alpha >= 0.5` EDT/SDF cuts (`57c8586296e6`, `8e331f613eb1`):** `bevel` (`crates/nakkash-raster/src/light.rs`) and `extrude` (`crates/nakkash-raster/src/extrude.rs`) threshold pixel alpha at `0.5` before running an exact 2D Euclidean distance transform. Half a level of 8-bit rounding at `fast` flips an anti-aliased edge pixel across `0.5`, shifting the bevel slope or extruded wall by a full pixel (18 levels on `bevel 1`, 16 levels on `extrude 1`), the exact jump mechanism documented in [D341](D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md).

**Decision.**

1. Add `compare::distance_premultiplied` in `nakkash-fuzz`, comparing `[round(r · a / 255), round(g · a / 255), round(b · a / 255), a]`, and use it in `Ask::Compare` when `fast` is true (`quality`). Exact straight-byte `compare::distance` is unchanged for all other relations.
2. Add `bevel` and `extrude` to `transform::CUTS` alongside `time-displace` and `contour-strokes`.

**Why.** Premultiplied comparison is bit-identical to straight comparison on every opaque (`a = 255`) and transparent (`a = 0`) pixel, measures true visible error on translucent pixels, and keeps `quality` testing stencil, silhouette, and transparent-background scenes for real alpha or colour bugs instead of skipping them. Adding `bevel` and `extrude` to `CUTS` follows [D341](D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md): forcing float inputs for them at `fast` would pay a float painter for a single-pixel threshold flip a preview cannot distinguish from the reference.

**Consequences.** Rendering does not change at either quality, so the corpus is untouched. All four repros are added under `crates/nakkash-fuzz/tests/cases/` with status `fixed` (`relation-quality-5c50500bdb25`, `relation-quality-c91cb24ac2e2`, `relation-quality-57c8586296e6`, `relation-quality-8e331f613eb1`).
