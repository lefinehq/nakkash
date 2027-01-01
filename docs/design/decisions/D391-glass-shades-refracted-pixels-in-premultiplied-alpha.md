### D391. Glass shades refracted pixels in premultiplied alpha

**Status:** accepted, 2026-12-24.

**Context.** Fuzz repro `42f2f5164415` (`relation quality`: a `sphere` lit by an ambient `#C7C175` light under `glass: 1`) differed by up to 67 levels between `precise` and `fast` (162 pixels past the 2-level limit). Generalising the scene beyond spheres reproduced the same failure on plain compositions (`comp` holding a translucent rect: 93 levels; two blended rects: 207 levels; a softly blurred rect: 154 levels).

`blur::glass` (`crates/nakkash-raster/src/blur.rs`) had two defects:

1. **Unpremultiplied refraction re-multiplied by destination alpha:** it divided `refracted[0..3]` by `refracted[3].max(1e-5)` and re-multiplied the lit colour by the un-refracted destination pixel's alpha `a`. Near an opaque edge where refraction samples a faint `alpha = 1/255` pixel, 8-bit premultiplied rounding at `fast` was amplified by `a / ra = 255×`. Even at `precise`, pixels refracting past the layer's edge produced opaque black `[0, 0, 0, a]` halos and bright unpremultiplied rim speckles (48 speckles on a rounded `#C7C175` rectangle lit with ambient only).
2. **Unpremultiplied bump-height reading with an `a > 1e-5` cliff:** the height map manually divided by `a` above `1e-5` and jumped to `0` below it, introducing a discontinuous gradient across very faint blurred edges instead of using `Level::of(..., Reading::OverBlack)` as `light::blob` does.

**Decision.**

1. Read `glass` bump heights with `channel::Level::of(*p, Reading::OverBlack)` for all six `property` choices (`alpha`, `red`, `green`, `blue`, `luminance`, `lightness`).
2. Shade the refracted sample directly in premultiplied RGBA, outputting `refracted`'s clamped alpha `ra` (returning `[0.0; 4]` when `!ra.is_finite() || ra <= 0.0`), clamping each colour channel `rp` into `0.0..=ra`, and scaling the dielectric specular term by `ra` (`spec_tint = (1.0 - metal) * ra + metal * rp`).

**Why.** In premultiplied form, shading equals shading straight RGB and multiplying by `ra`, with no `1 / ra` singularity to amplify faint-alpha rounding or emit opaque black halos where refraction leaves the shape. Over-black height reading removes the arbitrary `a > 1e-5` discontinuity and reuses the shared `channel::Level` helper (`LUMA = [0.299, 0.587, 0.114]`).

**Consequences.**

- `42f2f5164415` and the three generalised `glass` composition scenes fall within the 2-level `quality` bound; `relation-quality-42f2f5164415` is added with status `fixed`.
- Opaque interior pixels with opaque refraction samples are unchanged; refracted edges lose their opaque black halos and unpremultiplied speckles, updating `compat__v1__glass.snap`.
- In the corpus, only excluded samples `m548` and `m608` use `glass`.
