### D309. `quality` leaves out lights that multiply a level past its rule

**Status:** accepted, 2026-12-21.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 levels of it drawn `precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). [D341](D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md) left out effects whose gain multiplies the half level `fast` rounds to. Repro `bdbe318f1703` from the campaign at `18f8e017` breaks the rule through a light: stroked 3D text under an ambient light whose intensity is keyed to 21 is up to 10 levels apart on 5 faint edge px.

A light shades a plane px by px ([D159](D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)): the px's straight colour, its level over its alpha, times `ambient` × the ambient lights' intensity plus `diffuse` × the other lights' intensity and angle, clamped to 1. On a faint edge px the two qualities' levels are 1 apart (unlit: `(1, 1, 1)` against `(1, 1, 0)`), so the light hands on that level times its gain. Measured on the repro's text: with no light or a light of 1 the qualities are 1 level apart; a gain of 2 (one ambient light of 2, a point light of 2, an ambient and a point light of 1) is 2 levels; a gain of 3 is 3 levels, whether it comes from one ambient light of 3, two of 1.5, a point light of 3 or `ambient` 3 on the layer; 4 is 4 and 8 is 8. Past 8 the clamp caps it (21 gives 10).

**Decision.** `transform::MOST_LIGHT_GAIN` is 2. `quality` leaves out a scene whose lights' intensities, summed over the root and every composition at the largest value any key gives them, times the largest `ambient` or `diffuse` of a layer that is not a light, are past it. A light's colour is at most 1 per channel and is not counted.

**Why.** It is the same as a `GAINS` effect: the user sets a gain, and the preview shows the rounding it multiplies. Summing over the whole scene bounds what reaches each layer without following which lights reach which layer through collapsed compositions. It leaves out a few more scenes than it has to, which the other relations still check. Shading a faint px from floats at `fast` would cost every lit plane a float buffer to fix a difference the relation cannot tell from a bug.

**Consequences.** Rendering does not change at either quality, so the corpus does not change. `quality` no longer compares scenes whose lights give a gain past 2. The repro is fuzz case `relation-quality-bdbe318f1703` with status `fixed`.
