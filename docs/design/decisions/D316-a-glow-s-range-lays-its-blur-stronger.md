### D316. A glow's range lays its blur stronger

**Status:** accepted, 2026-12-21.

**Context.** An outer glow layer style is imported as a zero-distance `shadow` finish ([D278](D278-layer-styles-outer-glow-bevel-emboss-and-gradient-overlay-land-as-finishes.md)). The style also stores a range, 50 % unless the project changes it, and the import ignored it ("glow range uses Gaussian falloff"). m803 lays a white outer glow of size 124 at full opacity under its title and the four lines around it. In its reference the light behind the title is much stronger than ours: measured with the glow removed as the base, the glow's coverage across the title band is twice ours (0.13 → 0.26, 0.109 → 0.211, 0.069 → 0.141 on rows 60 px apart), and the reference's light reaches no further out than ours does.

**Decision.** The `shadow` finish has a `range`, a share from 0.01 to 1, at rest 1. Its blurred coverage is divided by `range` and capped at 1 before noise, opacity and knockout. The outer glow style's range is read as that share, and a glow that leaves it at its default gets 0.5. Drop shadows store no range and keep 1, which leaves them as they were.

**Why.** The original's range is the share of the glow's edge its contour is laid across: with the default straight contour that is the coverage over the range, capped. A range of 50 % doubles the faint tail and makes the inner half of the edge full, which is what the reference shows. Laying the glow twice (a stand-in for doubling) on m803 gives 0.0098; also widening its blur by 30 % or 60 % gives 0.0113 and 0.0132, so the size is right and the strength was missing.

**Consequences.** m803, the one corpus sample with an outer glow, goes from all content_error 0.0174 to 0.0096 and settled 0.0197 to 0.0105 (failing 25.70 % → 15.47 % over a floor of 10.22 %). Every other sample's scene is unchanged. The test `a_glows_range_lays_its_blurred_coverage_stronger` checks the doubled tail and the full inner edge, and the import test of the three styles checks the default and a stored range.
