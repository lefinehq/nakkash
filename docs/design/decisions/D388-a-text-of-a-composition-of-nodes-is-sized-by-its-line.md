### D388. A text of a composition of nodes is sized by its line

- **Decision:** `Size` of a `TextPlus` states how high a line is, not how large the font's em is. This replaces the reading of [D366](D366-texts-masks-and-colours-of-a-composition-of-nodes.md), which made texts about 1.6 times too large. With `w` the width of the picture in px:
  - **A line** of any font is `0.8 * Size * w` px high, and that height is the font's ascent and descent together. So the em is `0.8 * Size * w / (ascent + descent)`, by the font's own `hhea` table, without its line gap.
  - **Lines** stand `0.8 * Size * w * LineSpacing` px apart, the same in every font.
  - **Tracking** puts `(CharacterSpacing - 1) * Size * w` px between two letters, the same in every font, on top of the font's kerning.
  - **At its bottom** (`VerticalTopCenterBottom` 1) a text stands with the foot of its last line on its centre. At its right it ends there with its last letter's advance, without the space that tracking adds after it.
- **How:** the import does not know fonts, and one may be replaced by another. The project keeps the height of the line ([`TextSize::Line`](https://github.com/lefinehq/nakkash/blob/main/crates/nakkash-import/src/format.rs)), and the step that gives a scene its fonts then writes the em of each (`Import::size_by_line`). A stand-in for a missing font so keeps the height of the line, as in the original application.
- **Evidence:** a screen recording of the original application, in which its user changes one text's font, size, tracking and line spacing while the panel shows the numbers. Outlines of the fonts were fitted to the frames by their size, place and tracking.
  - The recording's pixels are not square: it states 1.047 as their width, and a box of known size in the picture gives 1.048. Widths are corrected by it. Frames in which the picture had not caught up with the panel yet are left out.
  - **Size:** `em / (Size * w) * (ascent + descent)` is 0.798, 0.803, 0.801, 0.795, 0.798, 0.799 and 0.799 in seven fonts whose ascent and descent add up to 1.00, 1.00, 1.19, 1.20, 1.22, 1.00 and 1.00 em. A share of the em alone would be 0.65 to 0.80 among them. The other metrics are ruled out: one font states 0.51 and 0.57 em in its two `OS/2` pairs and a line gap of 0.29 em, others a gap of 0.5 em. In one font at five sizes from 0.10 to 0.21 it is 0.793 to 0.801.
  - **Lines:** 0.798 to 0.802 of `Size * w` for one unit of spacing, at five spacings from 1 to 2.74.
  - **Tracking:** 0.99 to 1.02 of the rule at seven settings, 0.88 and 1.26 to 1.61; closer to 1 the space is about a pixel of the recording, too little to measure. The letters' ends stay within 0.3 px of the recording of the text's right side.
  - **Bottom:** the foot of the last line is within 0.4 px of the recording, a thousandth of the picture's height, in every font, size and spacing.
- **Not confirmed:**
  - Where a text stands that hangs from its middle or its top. It is still placed by its capitals, taken as 0.7 em of a line of 1.2, and named in the report.
  - Fonts whose `hhea` and `OS/2` metrics differ, on a system that reads the latter: the recording is from macOS.
