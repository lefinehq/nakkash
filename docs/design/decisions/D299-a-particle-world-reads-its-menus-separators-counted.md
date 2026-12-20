### D299. A particle world reads its menus with their separators counted

**Status:** accepted, 2026-12-20.

**Context.** The import read `CC Particle World`'s `Animation`, `Particle Type` and `Color Map` ([D281](D281-particle-world-simulates-3d-particles-through-a-virtual-camera.md)) through code tables that did not follow the effect's menus. Every project holds the menus in its effect definition. `Animation` reads Explosive, Direction Axis, Cone Axis, a separator, Viscouse, Twirl, Twirly, Vortex, Fire, a separator, Jet Sideways, a separator, Fractal Omni, Fractal Uni. `Particle Type` has 26 entries, five of them separators. `Color Map` reads Custom, Birth to Death, Origin to Death, Birth to Origin, Origin Constant. Our tables read code 3 as twirl, 11 as fractal-omni and 3 as origin-constant. The other menus the import reads (the generators' blending modes, the solid composite, the radial blur's types) already count each separator as a code.

**Decision.** The three tables follow the menus, each separator taking a code:
- `animation`: 1 explosive, 2 direction-axis, 3 cone-axis, 5 viscous, 6 twirl, 7 twirly, 8 vortex, 9 fire, 11 jet-sideways, 13 fractal-omni.
- `shape`: 1 line, 2 star, 4 sphere, 5 faded-sphere, 7 bubble. The flat polygons are drawn as the polygon they show (9, 11, 15 tri-polygon; 10, 12 quad-polygon; 16 cube), the five lenses (18–22) as `lens`, and the textured shapes (14, 24–26) as `textured-quad`.
- `color-map`: 1 custom, 2 birth-to-death, 5 origin-constant.

Fractal Uni (14), Darken&Faded Sphere (6), Textured TriPolygon (13), Origin to Death (3) and Birth to Origin (4) are not established, so the import reports them rather than drawing something else.

**Why.** The corpus settles the counting. m804 and m826 store `Particle Type` 25 on layers that read a texture. Without separators the menu has 22 entries, so 25 is only a code when separators count, and then it is Textured Disc. By the same rule m816's two confetti cannons are Cone Axis (they were drawn as twirl), m829's snow is Twirly, m818's is Jet Sideways, and m826's flakes keep their texture's colour (Origin Constant, drawn before as birth to death).

**What is verified and what is derived.** Verified: the import test `a_particle_world_reads_its_menus_with_their_separators`. Fidelity on this Mac against a copy of the ledger, for the eight scored samples that use the effect (m549, m550, m786, m804, m816, m818, m826, m829) and the canaries: no content_error changes in the fourth decimal. The particles these samples draw are few, small or outside the frame, so the settings move too few pixels to show in the score.

Observed while measuring m818, not decided: its reference's snow fills the top half of the frame at full width. That is where the producer lies when one world unit is half the layer's width (x from −1 to 1 across the layer), not the whole width as D281 has it. Its flakes are 20–45 px in radius, three to five times ours. Drawing either change moves m818 slightly worse (all 0.0222 → 0.0223 at half the width, → 0.0229 with flakes twice as large), because the flakes cannot be placed where the reference's random ones are ([D110](D110-line-and-star-particles-and-the-particle-speed-read-off-m827.md)). So neither lands here.

**Consequences.** Scenes imported from a particle world now carry the motion, shape and colour map their project chose. A project that uses one of the five entries left out reports it.
