### D305. `extrude` looks at the layer's box or its canvas, not its ink

**Status:** accepted, 2026-12-21.

**Context.** `extrude` ([D191](D191-extrude-casts-a-layers-alpha-outline-into-a-lit-solid.md)) views the layer through a camera centred on a point of the layer, with a default `zoom` taken from a width. Both came from the layer's box when it has one. A layer without one (text, a shape group) fell back to the box of the ink on the grid the effect runs on. The grid cuts that ink where the layer leaves it, so the camera moved with the cut. The fuzz relation `translate` found it: text that runs off the right edge, drawn in a composition shown 3 px across and 2 down, is cut 3 px earlier in the layer's own coordinates. The ink centre then moves 1.5 px and the box narrows by 3 px, which tilts every wall of the solid (`3682f9ce3478`: 4 levels at 21 % opacity, 16 at full opacity; `4a506a784aec` the same under `simple-choker`).

**Decision.** `extrude` takes its centre and its default `zoom` width from `distort::layer_box`, the box the distortions already meet: the layer's own box, else the canvas it sits on (`Space::frame`), else the grid seen from the layer. The ink still bounds where rays are cast.

**Why.** A layer's camera is a property of the layer and its canvas, not of how much of it a grid shows. Every other effect that needs a box for a layer without one meets the canvas ([D209](D209-a-layer-without-a-box-meets-the-canvas-it-sits-on.md) and the distortions through `layer_box`). Keeping the ink but measuring it uncut would still move the camera as text is edited, which a box does not.

**Consequences.** `extrude` on a layer without a box now looks at the centre of its canvas, so off-centre text shows its walls on the side away from the canvas centre instead of around its own centre. No corpus sample uses `extrude`, so the corpus does not change. The two repros are fuzz cases `relation-translate-<id>` with status `fixed`, and each replays as open without the change.
