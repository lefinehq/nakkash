### D394. `quality` leaves out `glass` past its rounding gain

**Status:** accepted, 2026-12-24.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 premultiplied levels of `precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md), [D364](D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md)). [D274](D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md), [D309](D309-quality-leaves-out-lights-that-multiply-a-level-past-its-rule.md), [D341](D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md), and [D375](D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md) leave out effects and lights whose user-configured gain multiplies half a level of 8-bit input rounding past 2 levels. Repro `d09ee1cb8f54` from the campaign at `3db23459` (`text: "A"`, `animate: [{"animator": [], "blur": [0, 1]}]`, `fx: [{"glass": -591}]`) breaks the rule by 6 levels (12 px past 2, mean 0.000047).

The blurred glyph renders in a child layer that lands onto the parent text layer's 8-bit buffer at `fast` (versus floats at `precise`). `blur::glass` — already shading refracted samples in premultiplied alpha ([D391](D391-glass-shades-refracted-pixels-in-premultiplied-alpha.md)) — takes central differences of the smoothed bump height map scaled by `height * 0.25`, refracts by `normal * displacement * 0.25` px, and applies ambient, diffuse, and Blinn-Phong specular lighting (`shininess` up to `256` at default `roughness = 0.05`). Half a level of input rounding therefore propagates through height slope, refractive displacement, and specular shading across blurred text, compositions, and adjustment layers:

- At default `softness = 20, displacement = 100`: `height = 1..3` stays within 1 level across `blur: [0.5, 0.5]` text, `blur: [2, 2]` text, and a 2-rect composition (`height = 1` on `42f2f5164415` is 1 level; `height = 4` on `blur: [0.5, 0.5]` text is 1); `height = 5` reaches 2; `height = 8` reaches 3; default `height = 20` reaches 3–4 (3 on `blur: [0.5, 0.5]` text and 2-rect comp, 4 on `blur: [2, 2]` text); `height = -591` reaches 6 on `d09ee1cb8f54`, 8 on a blurred composition and adjustment layer, 9 on a rotated composition, and 11 on `blur: [2, 2]` text.
- At `softness = 0`: `height = 1` already reaches 3 on `blur: [0.5, 0.5]` text, `blur: [2, 2]` text, and the 2-rect composition; `height = 20` reaches 33–52; `height = -591` reaches 182 on a blurred composition and 227 on `d09ee1cb8f54`.
- With `displacement = 0, softness = 0`: `height = 10` (`roughness = 1`) reaches 3; `height = 15` (`specular = 0`) reaches 3; `height = 20` (default specular) reaches 11; `height = -591` reaches 42.
- At `height = 0` on dark `#080808`: `ambient = 5` reaches 3 (`10` reaches 5), `diffuse = 8` reaches 3 (`10` reaches 4), and `light-intensity = 10` reaches 3 (`100` reaches 11).
- On a wide blurred ramp beside a sharp edge (`gaussian-blur: 50`): `height = 50, softness = 50` reaches 3, `height = 100, softness = 50` reaches 5, and `height = 200, softness = 100` reaches 3, consistent with smoothing attenuation of `1 / (1 + 1.25 * sigma)` along straight edges.

**Decision.** `transform::fast` (`crates/nakkash-fuzz/src/relation/transform.rs`) adds `steep_glass`, inspecting only `glass` objects inside `fx` arrays (never composition names). For each `glass` effect it reads worst-case written and animated extrema via `values_of`, falling back to `nakkash_format::item::GLASS` rest defaults when omitted:

- `height = max_abs("height", 20.0)`, `softness = min_clamped("softness", 20.0, 0.0, 500.0)`, `displacement = max_abs("displacement", 100.0)`
- `light_intensity = max_pos("light-intensity", 1.0)`, `ambient = max_pos("ambient", 0.2)`, `diffuse = max_pos("diffuse", 0.8)`, `specular = max_pos("specular", 0.4)`, `roughness = min_clamped("roughness", 0.05, 0.005, 1.0)`

It leaves the scene out when the combined rounding bound exceeds 2 levels:

```text
direct_levels      = 0.5 * (ambient + (diffuse + specular) * light_intensity)
sigma              = softness * 0.35 * 0.3
normal_step        = height * 0.25 / (1.0 + 1.25 * sigma)
shininess          = (2.0 / (roughness * roughness)).clamp(2.0, 256.0)
refract_levels     = 0.5 * normal_step * displacement * 0.25
shade_slope_levels = normal_step * (diffuse + specular * sqrt(shininess / e)) * light_intensity
direct_levels + refract_levels + shade_slope_levels > 2.0
```

**Why.** Like `GAINS` and `MOST_LIGHT_GAIN`, the excess comes from user-configured slope, refraction, and lighting gains multiplying half a level of 8-bit input rounding. Forcing float painters across text children, compositions, and adjustment-layer backdrops would defeat what `fast` is for. Bounding the combined gain leaves out steep settings while keeping gentle `glass` scenes — including `relation-quality-42f2f5164415` (`{"glass": 1}`, bound `1.88 <= 2.0`) — actively compared by `quality`.

**Consequences.** Rendering does not change at either quality, so the corpus does not change. `quality` leaves out `glass` effects past this rounding bound while the other relations still check them. `relation-quality-d09ee1cb8f54` is added with status `fixed` (reproducing as `open` before this change in release mode), and `relation-quality-42f2f5164415` stays compared and passing.
