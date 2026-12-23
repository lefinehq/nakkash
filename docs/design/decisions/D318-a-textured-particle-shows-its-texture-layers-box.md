### D318. A textured particle shows its texture layer's box

**Status:** accepted, 2026-12-21.

**Context.** `particle-world`'s `textured-quad` shape draws each particle as a quad textured by the layer `texture` names. That layer is read as its drawing ([`Reads::Drawing`](../../../crates/nakkash-format/src/item.rs)): drawn on the frame's grid by the reading layer's transform, with its box (`bounds`) and where pixel `(0, 0)` lies (`origin`) passed beside it. The quad sampled the whole drawing instead, from `(0, 0)` to its width and height.

m804's particles are textured by `element-1` and `element-2`, 100 by 100 compositions holding a ring. Drawn on the 1920 by 1080 grid, the ring covers 0.5 % of the drawing, so each quad sampled almost nothing but transparency: the layer drew no particles at all, where the reference has rings floating over the whole frame.

**Decision.** A textured quad maps its unit square onto the texture layer's box as `displacement-map` reads its map layer: `translate(−origin) · transform · box`. A drawing without a box is still sampled whole.

**Why.** The texture is the layer's own picture, the same in any frame wherever that layer sits; only its box says where that picture is on the drawing. Displacement map already reads its map layer this way.

**What is verified and what is derived.** Verified by the unit tests `a_textured_quad_shows_its_texture_layers_box_not_the_whole_drawing` (which fails without the change) and `a_textured_quad_without_a_box_shows_the_whole_drawing`. Derived from the corpus: m804 is the only sample whose scene names a texture layer (m826 uses `textured-quad` with no texture and does not change). m804's rings now draw; its all-frames error stays at 0.0113 and its failing share goes 21.08 % → 21.07 %, because the rings it draws are still smaller and fewer than the reference's, and the reference's burst at 7 s comes from its 3D camera flying through the particles with motion blur, which `particle-world` does not model.

**Consequences.** Every textured particle shows the texture layer's picture. The particle size and count calibration against CC Particle World stays open.
