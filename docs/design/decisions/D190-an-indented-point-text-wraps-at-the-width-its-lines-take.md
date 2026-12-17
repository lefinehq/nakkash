### D190. An indented point text wraps at the width its lines take

**Status:** accepted, 2026-12-16.

**Context.** A text slot's point text gets a `fit` from the size its lines cover as written ([D77](D077-every-imported-template-names-what-a-designer-would-vary.md)): `wrap <width>x<height>` for several lines, measured from the layout's bounds, so the text as written fits at scale 1 and only a longer replacement wraps or shrinks. The typesetter broke a wrapped point text's lines at that width less the paragraph's start and end indents, as it does for a box. The bounds it was measured from do not hold the indents: a point line's indent only moves it ([D111](D111-text-lines-are-placed-as-the-layouts-after-effects-stores.md)). So an indented text, as written, wrapped narrower than its own lines, came out with more lines than its height holds, and shrank. m641's body (`Minimalism / titles and cool / clean design / new trend`, Montserrat Medium 52, indents of 53 px each side, `fit: wrap 455.02x201.39`) was drawn at about 80 % of its size with tighter lines; the fidelity run reported it 96 px off its stored layout.

**Decision.** Point text breaks its lines at the fit's width itself. Its indents still move each line as D111 places it. Box text keeps breaking at its box's width less its indents.

**Why.** `Fit::Wrap`'s width is defined as where the lines break, and the fit checks it against the lines' bounds, so breaking and checking now measure the same thing. A box's indents are inside the box, so they narrow the lines there; a point text has no box for them to be inside.

**What is verified and what is derived.** Verified by a test: an indented point text wrapped at its own written size lays out exactly as written, and 1 px narrower it wraps and shrinks (`nakkash-text` `indented_point_lines_wrap_at_the_width_they_take_as_written`; it fails without the change). Measured: m641's body without its `fit` lands on the reference's lines; with the fit, after this change, the same. m639, m640 (the other corpus texts with 53 px indents) and the canaries are checked against the ledger.

**Consequences.** Indented point texts that a template fills keep their designed size until a replacement is wider or taller than the original. A first-line indent still narrows the first line, as Parley sets it, and the bounds include it.
