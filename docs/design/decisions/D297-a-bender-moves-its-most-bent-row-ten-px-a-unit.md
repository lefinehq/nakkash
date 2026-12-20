### D297. A bender moves its most bent row ten px a unit, and marilyn rests at both ends

**Status:** accepted, 2026-12-20.

**Context.** `bender` ([D261](D261-bender-bends-a-layer-laterally-along-a-spine.md)) moved each row of a layer sideways by `curve(t) · amount / 100 · len`, `len` being the spine's length from `base` to `top`, and its `marilyn` curve was `sin(πt)`. Both were first guesses. m750 showed them wrong: at 1.0 s four marilyn benders stack on its logo (spines of 261, 54, 54 and 17.5 px, amounts 8 to 12), and the reference smears the logo into long zigzag strokes while ours bent it by about 10 px.

Every row of the reference at that frame is the same row of our render without the benders, shifted sideways (the shift that fits each row leaves almost nothing over, and each row keeps its ink). The shifts are the sum of the four benders. Below the two short spines only the long one bends, and there its shift follows `sin²(πt)` to within a pixel over `t` = 0.07–0.28 (6, 10, 16, 24, 34, 52, 60 px; `sin(πt)` would rise twice as fast at the start). With that profile the remaining shifts give each bender's height at the middle of its spine: 102 px for the 261 px spine and 93 and 92 px for the two 54 px ones. The height does not follow the spine's length.

**Decision.**
- `marilyn` is `sin²(πt)` between `base` (`t` = 0) and `top` (`t` = 1) and 0 outside: the middle of the spine bends furthest and both ends stay at rest.
- One unit of `amount` moves the most bent row 10 px of the layer, whatever the spine's length.
- `proportional` now defaults to `off`. `on` scales the move by the spine's length over 100 px.

**Why.** The project drives each amount by `random(8,12)`, so the amounts the reference drew are not in the file. The heights measured (92–102 px) are those of amounts near 10 at 10 px a unit, while a rule by the spine's length would make the long spine's bend five times the short ones'. The project leaves the `Adjust To Distance` row out, so its default draws without the length, which is what `off` means. D261 came in earlier on this same unreleased wave, so moving the default changes no scene written by a release. The other three curves keep their shapes; they get the same scale because the amount means the same thing for all of them.

**Consequences.** m750 all-frames content 0.0704 → 0.0581 (its frame at 1.0 s now shows the reference's zigzag strokes; our shifts follow the reference's profile and are about 15 % smaller, from the keys the scene holds where the project uses random amounts). m751 uses the same four benders: all 0.0416 → 0.0392, settled 0.0327 → 0.0305. The raster tests `a_marilyn_bender_lifts_the_middle_of_its_spine_ten_px_a_unit_and_rests_at_its_ends` and `a_bender_moves_as_far_on_a_short_spine_unless_it_is_proportional` fail without the change. The format's defaults snapshot shows `bender proportional = "off"`.
