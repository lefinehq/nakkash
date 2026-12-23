### D326. Text strokes follow the shaped outline

**Status:** accepted, 2026-12-22.

**Context.** Corpus samples m639 and m641 each show a word drawn only as a stroke, set at 93 % horizontal
scale; m641's also has faux italic. The renderer stroked each glyph first and then stretched and
slanted the result, so in m641 the bars were 12.67 px thick and the stems 11.78 px wide, a ratio of
0.93. The reference is as wide both ways: 11.7 px on the bars, and 11.87 px measured level across
stems that lean 10.5°, which is 11.7 px across them. Its sharpest corners are also cut off where ours ran to a point,
although the projects store a miter join and what appears to be a miter limit of 4.

**Decision.**

- A stroked `GlyphDraw` with a `glyph_transform` strokes the outline that transform gives
  (`nakkash-raster`, `glyph.rs`), so the stroke's width is in the layer's units whatever stretched, slanted or grew
  the glyph. This holds for faux bold's thickening stroke too. Fills, and strokes of glyphs with no transform, are
  drawn as before.
- A text stroke's miter limit is 2.4 (`STROKE_MITER_LIMIT` in `nakkash-engine`), in stroke widths:
  corners sharper than about 49° are bevelled. Shape strokes and faux bold's thickening keep theirs.

**Why 2.4.** A corner of angle θ reaches 1/sin(θ/2) stroke widths. Read off the references:

| Corner | Reach | Reference |
| --- | --- | --- |
| m641, middle of `M` | 2.08 | sharp |
| m567, arms of `X` and `K` | 2.17–2.19 | sharp |
| m774, leg of `k` | 2.29 | sharp |
| m774, crotch and arm of `k` | 2.53, 2.59 | cut |
| m774, counter of `A` | 2.61 | cut |
| m641, `N` | 2.85 | cut |
| m567, middle of `M` | 2.94 | cut |
| m639, counter of `A` | 2.96 | cut |

**What is measured and what is derived.** Measured: the widths and the table; any limit from 2.29 to 2.53 fits
it. Not explained: why the stored 4 acts as about 2.4. Every stroked text in the corpus stores 4 and a miter
join, so other stored limits and joins are not read. Not measured apart: faux bold's thickening stroke on
stretched or slanted text, which follows the same rule because it is drawn by the same call.

**Consequences.** Any scene with stroked text changes at its sharp corners, and stroked or faux bold text that is
stretched, faux italic or set in a CFF font (D325) changes in its stroke's width; the format does not change.
All-frames `content_error`: m639 0.0082 → 0.0067, m641 0.0067 → 0.0059, m774 0.0452 → 0.0450. m773's settled
value rises by 0.0001, within the ledger.
