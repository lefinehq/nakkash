### D319. An adjusting layer splits a run of 3D layers

**Status:** accepted, 2026-12-21.

**Context.** Layers draw in list order, except that each run of adjacent 3D layers draws back to front ([D58](D058-2-5d-layers-are-planes-projected-through-a-camera.md)). An adjusting layer applies its effects to what is drawn before it. A 3D adjusting layer was sorted by depth with the run around it, so one nearer the camera than the layers listed above it drew after them and adjusted them too.

m593's slides are this case. Four 3D "glass" adjusting layers (Gaussian blur 40, circles at z −1195) lie in the list below the slide's 3D title (z −700). We drew the glass last and blurred the title wherever a circle crossed it. The reference keeps the title sharp over the circles: they blur only the footage listed below them.

**Decision.** An adjusting layer, 3D or not, is a run of its own in the paint order. It keeps its place in the list, adjusts only what is listed below it, and the 3D runs on each side of it sort apart, as they do on each side of a flat layer.

**Why.** The motion-design tool these scenes come from works this way. Its 3D layers render in groups that a 2D layer or an adjustment layer separates, and an adjustment layer applies to the layers below it in stacking order. m593's reference shows it. The paint order already had the splitting rule for flat layers, and this adds one more kind of layer that splits.

**What is verified and what is derived.** Verified by the engine tests `an_adjusting_3d_layer_keeps_its_place_and_splits_the_run` (order) and `an_adjusting_3d_layer_leaves_a_layer_listed_above_it_alone` (pixels: a card listed above a nearer adjusting layer keeps its colour). Both fail without the change. Measured on m593 (with D320): all content_error 0.0272 → 0.0248. Slide frames f0009–f0012 drop by about a third (0.0105–0.0133 → 0.0072–0.0090) and f0017–f0019 by 10–18 %. The full corpus run is in the commit's event.

The motion-design tool also splits 3D groups at a 3D layer with a layer style and at a 3D precomposition with an effect, mask or matte, or without collapsed transformations. Those cases are not made here: m593 does not tell them apart (its titles are such precompositions, and they order the same either way), and nothing else in the corpus was measured for them.

**Consequences.** A 3D adjusting layer no longer adjusts 3D layers listed above it, wherever they sit in depth, and 3D layers on either side of it no longer sort past each other. Paint order now needs the canvas's layers as well as their states.
