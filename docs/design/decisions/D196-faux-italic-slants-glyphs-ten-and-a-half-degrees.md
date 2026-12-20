### D196. Faux italic slants glyphs 10.5 degrees

**Status:** accepted, 2026-12-16.

**Context.** A character style's `faux-italic` slants every glyph about its own origin on the baseline: tops lean right, the baseline stays put. The angle was 12°, the one FreeType's synthetic oblique uses, never checked against the corpus. m558's two big words (Bebas Neue Bold 312 at scale 2.9, faux italic) sat 4–5 px to the right of the reference where the reference shows them near their baseline and 12–13 px to the right where it shows their tops. Their stored line starts and widths matched to 0.01 px, so the layout was right and the drawing was not. Row by row, the horizontal offset grows by 0.025–0.032 px per pixel above the baseline in both words and is zero near each baseline: a shear, not a move. tan 12° = 0.213, less 0.029, is tan 10.4°.

**Decision.** Faux italic slants glyphs by 10.5°, `ITALIC_SLANT_DEGREES` in `nakkash-engine`'s text rendering. The origin and direction of the slant do not change.

**Why.** The angle is a property of the program that drew the references, not of the font, so one constant serves every face. Measured over the twelve corpus samples that use faux italic, with the angle swept from 9° to 12°: the sum of their all-frames content errors is 0.5339 at 12°, 0.4895 at 11°, 0.4838 at 10.75°, 0.4831 at 10.5°, 0.4897 at 10.25°, 0.4995 at 10°. Single samples prefer 10° to 11° (m557 and m560 lower, m641 and m554 higher), within the spread of the other differences each carries; 10.5° agrees with the stem measurement on m558.

**What is verified and what is derived.** Verified by the unit test `faux_italic_slants_each_glyph_about_its_origin` (a point 10 px above the baseline leans tan 10.5° × 10 px) and by the `faux` golden image and the `text` and `text-scale` compat snapshots, renewed for the new angle. Measured: the angle from m558's rows, the sweep above against the ledger. Derived: that the reference program uses one angle for every face and size.

**Consequences.** Faux italic text leans less. Against the ledger: m558 all 0.0326 → 0.0124, m641 0.0485 → 0.0272, m557 0.0094 → 0.0062, m560 0.0088 → 0.0058, m559 0.0214 → 0.0199; no faux italic sample gets worse.
