### D325. CFF outlines are drawn slightly larger than their advances

**Status:** accepted, 2026-12-22.

**Context.** In corpus samples m639, m640 and m641 every letter of the big titles was off the
reference along its top and right edges, while the letters' origins, the advances and the
baselines matched to 0.1 px. Edge by edge in m640 (Montserrat Black 182, drawn at 0.9 and at 1.0),
the offset grows in proportion to the distance from the glyph's origin on both axes: 0.82 px over
a 114.7 px capital height and 0.94 px over 127.4 px. The reference draws each glyph about 0.7 %
larger about its own origin and advances it as the font says. The font's own data does not explain
it: its `FontMatrix` is 0.001 at 1000 units per em, and version 9 of the family has the same
outlines and advances as the version 7.2 the samples use.

**Decision.** The glyphs of a font with a `CFF ` table are drawn 1.007 times their design size about
their origins (`CFF_OUTLINE_SCALE`, `GlyphRun::outline_scale` in `nakkash-text`), before the
vertical stretch and the faux italic slant. `GlyphRun::inks` gives the boxes as drawn. Advances, line
heights and the rest of the layout do not change. TrueType (`glyf`) and `CFF2` fonts are drawn at
their design size.

**Why.** The least-squares scale of large text, by region:

| Text | Outlines | Best scale |
| --- | --- | --- |
| m641, 666 px | CFF | 1.0059 |
| m641, 250 px | CFF | 1.0067 |
| m639, 260 px | CFF | 1.0071 |
| m640, 182 px (two scales) | CFF | 1.0075 |
| m826, 61 px | CFF | 1.0087 |
| m592 (Poppins) | TrueType | 0.998 |
| m715 (Montserrat 9) | TrueType | 1.001 |

m826 has both kinds in one frame: its TrueType title keeps its size and its CFF line does not. Swept
over single frames of 13 samples that show CFF text, 1.007 has the lowest summed error of
1.0, 1.006, 1.0065, 1.007, 1.0075 and 1.008.

**What is measured and what is derived.** Measured: the table and the sweep. Derived: that the format
of the outlines decides it. Every CFF font in the corpus is a Montserrat (versions 3.1, 4 and 7.2, Light to
Black), so another CFF family has not been checked. Not explained: why the reference program does
this, and why the best scale falls from 1.0087 to 1.0059 as the size grows; one constant leaves up to
0.0017 of that, and no size law is fitted to so few sizes.

**Consequences.** Every scene that sets text in a static `.otf` font draws its letters 0.7 % larger, whether
or not it was imported. All-frames `content_error` on the 40 scored samples with a CFF font: m639 0.0268 → 0.0082,
m641 0.0180 → 0.0067, m640 0.0091 → 0.0043, m544 0.0091 → 0.0075, m634 0.0162 → 0.0149, m772 0.0081 →
0.0068, and smaller gains in most of the others. m774 rises by 0.0003 and m795 by 0.0001; both stay
within the ledger.
