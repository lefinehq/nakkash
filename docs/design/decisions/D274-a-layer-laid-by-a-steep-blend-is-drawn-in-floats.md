### D274. A layer laid by a steep blend is drawn in floats

**Status:** accepted, 2026-12-20.

**Context.** `--quality fast` draws layers in 8 bits, premultiplied, where `precise` keeps floats. The fuzz relation `quality` holds the two within 2 levels ([D226](D226-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). Two new repros from the campaign at `93bc2ec1` break it.

- `3516d7d3e703`: a fill at 59 % opacity, laid by `linear-light` over black, is up to 3 levels brighter `fast` at its anti-aliased edges. `linear-light` is laid by the float canvas at either quality, from the layer drawn alone. That layer is drawn in 8 bits `fast`. The canvas divides its colour by its alpha and lays `b + 2s − 1`, which moves twice as far as `s` moves. A premultiplied colour rounded to a level, and an alpha rounded to a level, give `s` an error the blend then doubles. The same scene with the layer at full opacity, or with any blend of slope 1 (`subtract`, normal), is within a level.
- `afc00c36bd54`: text under `light-burst` at an intensity of 24464 % is 9 levels apart. The effect adds the mean of 32 samples along each ray times `intensity / 100`. The text it reads is drawn in 8 bits `fast`, so the effect multiplies that rounding by 244 as well. Rays of 4000 % stay within 2 levels, 8000 % reach 4.

**Decision.**

1. A blend mode carries the most it moves what is laid per move of the layer's colour: its slope. `linear-light` has 2, every other mode 1. A mode with a slope above 1 is steep (`BlendMode::steep`). A layer laid by a steep mode is drawn alone in floats at either quality, as the moments of a shutter already are.
2. The fuzz relation `quality` leaves out a scene with an effect of `transform::GAINS` whose gain is above `transform::MOST_GAIN` (32) at any of its keys. `GAINS` lists each such effect with the parameter that sets its gain and the most gain one unit gives: `light-burst`, `intensity`, 0.0135 (`intensity / 100`, times up to 1.35 with `halo`).

**Why.** A steep blend makes rounding that is within a level elsewhere show as 3 levels. Drawing the layer in floats costs a float painter for that layer alone, and `linear-light` layers are few. A preview that shows a different colour does not do its job. An effect's gain is different: it is the user's setting, and any gain above about 40 makes the 8-bit rounding show however carefully it rounds. No change to the rounding can hold the relation there. The only way would be to draw every layer with an effect in floats, which would take away what `fast` is for. So the relation says where its promise stops, as `supersample` does with `ON_THE_GRID`.

**Consequences.** `precise` draws exactly as before: its painters are already float, so the corpus does not change. At `fast`, a `linear-light` layer is drawn as `precise` draws it. Both repros are fuzz cases `relation-quality-<id>` with status `fixed`. Without the change the first replays as open, and the second replays as open without the relation's leave-out. The raster test `a_layer_a_steep_blend_lays_draws_the_same_at_either_quality` sweeps a faint `linear-light` edge over 64 coverages and fails without the change. Another effect that multiplies its layer by a gain can join `GAINS` when the fuzz finds one.
