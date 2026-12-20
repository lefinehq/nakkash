### D303. `quality` leaves out what a level's rounding moves past its rule

**Status:** accepted, 2026-12-21.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 levels of it drawn `precise` ([D226](D226-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). `fast` draws in 8 bits, so each level it hands on is within half a level of the float `precise` keeps. [D274](D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md) left out an effect that multiplies that half level by a gain the user sets (`light-burst`, through `transform::GAINS` and one most gain of 32 for every effect). Three repros from the campaign at `8ad16523` break the rule the same way:

- `ef72afe2ceb6`: a sphere under `sharpen` 2938 % is up to 18 levels apart. `sharpen` moves each px from the mean of its four neighbours by `amount` / 100 of the difference. A level of rounding in the px and its neighbours then moves it by up to 1 + 2 × `amount` / 100 levels. Blurred text holds 2 levels at 150 % and reaches 3 at 200 %; a sphere holds 350 % and reaches 18 at 2938 %.
- `7b4db16e5bd6`: a sphere under `time-displace`, its map another sphere, has 2 px 255 levels apart. Each px is taken from the moment its map's luminance names, rounded to steps of 1/`resolution` s. Where the luminance sits on a step's edge, the `fast` and `precise` levels name different moments. Here the other one is past the layer, which draws nothing.
- `fe236afeb2ee`: `contour-strokes` on a 15 px sphere is up to 71 levels apart over 56 px. The effect traces where the layer's level crosses `threshold`. Where the level changes slowly, half a level moves the traced line by part of a px, and the anti-aliased stroke shows that move as tens of levels.

**Decision.**

1. `transform::GAINS` gives each effect the most of its parameter that `quality` compares, measured, in place of a gain per unit and one most gain for all. `light-burst` keeps the same bound: 2370 % `intensity`, a gain of 32. Its mean of 32 samples evens out much of the rounding. `sharpen` is added at 150 % `amount`: a gain of 4 on half a level is 2 levels.
2. A new table, `transform::CUTS`, lists the effects whose drawing jumps where a level read from pixels crosses a value: `time-displace`, and `contour-strokes` unless it follows a mask's outline (`source` `outline`), which reads no level. `quality` leaves out a scene that holds one.

**Why.** A gain is a setting, and one bound per effect follows from what the effect does to half a level. One most gain for all effects did not fit: `sharpen` breaks the rule at a gain of 5, `light-burst` holds it at 40. A jump cannot be bounded at all: a level on the edge goes to one side or the other, however close `fast` rounds it. In both cases the preview shows what the user asked for. Drawing these effects' input in floats at `fast` would cost every such layer a float painter to fix a difference the relation cannot tell from a bug.

**Consequences.** Rendering does not change at either quality, so the corpus does not change. `quality` no longer compares scenes with `sharpen` past 150 %, any `time-displace`, or `contour-strokes` that reads a level. The other relations still check them. The three repros are fuzz cases `relation-quality-<id>` with status `fixed`. Without the change each replays as open in an optimised build.
