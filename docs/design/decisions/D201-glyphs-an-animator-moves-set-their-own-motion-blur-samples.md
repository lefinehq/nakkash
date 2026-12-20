### D201. Glyphs an animator moves set their own motion blur samples

**Status:** accepted, 2026-12-16.

**Context.** A layer with `mblur` takes its shutter's samples, or one per px its corners travel over the shutter when that is more, up to 8 times the setting ([D57](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)). The travel was the layer's box only: its corners at the moment the shutter opens and at the moment it closes. A text layer's animators move its glyphs, not the layer. On a 3D layer with per-character depth the glyphs can sweep across the frame while the box stays put.

m748 ("Text Bounce", `Minimal_Stomp`) is three still 3D text layers. An animator moves their glyphs 2000 px towards the camera and lets them fall back to the layer's plane, so at the first frame the outer letters streak about 400 px across the screen. The box travelled 19 px over the shutter, so the layer took 19 moments. Our frame showed the letters as a row of separate copies about 25 px apart. The reference blurs them smoothly: along one row through the first `T`, its brightness changes in steps of 1–2 levels nearly every pixel, while ours changed in 50 jumps of more than 3 levels.

**Decision.** The travel of a text layer is the larger of its box's travel and its glyphs' travel. Each glyph's box runs from its origin across its advance and up by its run's size. Its corners are moved by the glyph's state at each end of the shutter. On a 3D layer, a glyph with depth is then carried to its own plane where that moment's camera sees it (`View::in_depth`, as it is drawn). Last, the corners are projected like the layer's own. A glyph the plane cannot show at one end counts no travel. So does a glyph hidden at both ends. The cap is unchanged: at most 8 times the shutter's samples.

**Why.** The number of moments exists so that what moves leaves no gaps between its copies, as the original's adaptive sample limit does. What moves on a text layer under an animator is the glyphs. Measuring them where they are drawn is the same rule D57 states for the layer's corners, applied to the parts that move. It is generic: any animator property that places glyphs (position, scale, rotation, depth) is read through the glyph state the renderer already draws from.

**What is verified and what is derived.** Verified by the unit test `glyphs_an_animator_moves_in_depth_take_moments_by_their_own_travel`. A still 3D text whose animator leaves its glyphs in place takes the setting's 16 moments. With the glyphs flying at the camera, it takes more (24), while its box travels 0 px. Flat animators were already counted, because their moves reach the layer's bounds. Derived from m748's first frame: with the glyphs' travel counted, our row profile through the first `T` follows the reference's smooth ramp.

**Consequences.** Text layers whose animators move glyphs in depth blur smoothly, at the cost of up to 8 times the moments on the frames where they move fast. Against the ledger: m748 all 0.0098 → 0.0093 (failing 11.50 % → 10.45 %). On the full corpus (Mac, against a copy of the ledger), no scored sample's content error is worse.

**Not now.** m748's first frame still lands its fastest glyphs a few px to the right of the reference. That is a timing or placement question about the animator, not the number of samples.
