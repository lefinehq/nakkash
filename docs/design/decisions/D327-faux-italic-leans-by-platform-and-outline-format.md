### D327. Faux italic leans by platform and outline format

**Status:** accepted, 2026-12-22. Refines [D196](D196-faux-italic-slants-glyphs-ten-and-a-half-degrees.md) and
[D325](D325-cff-outlines-are-drawn-slightly-larger-than-their-advances.md).

**Context.** D196 drew every faux italic at 10.5°, the best single angle over twelve corpus samples, and noted that
single samples preferred 10° to 11°. Fitted glyph by glyph, with position left free, the references do not scatter about
one angle. They sit on a few:

| Sample | Font, as the project stores it | Platform | Angle |
| --- | --- | --- | --- |
| m557, m560 | Arial, Arial Black, TrueType | Windows | 10.00° |
| m594 | Montserrat Medium, TrueType | Windows | 10.0° (spread 0.3°) |
| m556 | Roboto Bold, TrueType | Windows | 9.9° (spread 0.3°) |
| m559 | Montserrat Light, CFF | Windows | 10.31° |
| m558 | Bebas Neue Bold, CFF | Windows | 10.3–10.5° by letter, 10.35° by error |
| m557 | Bebas Neue Book, CFF | Windows | 10.47° |
| m554 | Lato Black Italic, TrueType | Mac | 11.00° |
| m821 | Alfa Slab One, TrueType | Mac | 10.97° |
| m847 | Montserrat, CFF | Mac | 11.2° (spread 0.15°) |
| m573 | Bebas Neue Book, CFF, with faux bold | Mac | 11.1° (spread 0.3°) |
| m641 | Montserrat Black and Medium, CFF, at 93 % width | Mac | 10.39° seen, 11.15° before the width |

Two stored facts sort them all: the platform that saved the project, in the build bits of its `head` record, and the
format of the font's outlines, in the text's font table. m641 fits only if the slant comes before the horizontal scale.

The same font table shows that several fonts the corpus holds as TrueType files were CFF fonts where the projects were
made: Bebas Neue, Poppins and some of the Montserrats. Their references have the 0.7 % larger glyphs of D325, and ours,
judged by the file at hand, did not.

**Decision.**

- `faux-italic` takes an angle from 0 to 45 degrees as well as `true` and `false`. `true` stays 10.5°.
- The import writes the angle: 10° for TrueType and 10.35° for CFF outlines in a project saved on Windows, 11° and 11.15°
  in one saved on a Mac. Where either fact is not known it writes `true`.
- A glyph is slanted first, then grown (D325) and scaled, so a horizontal or vertical scale changes the angle seen.
- A new character key, `outlines`, says which format the glyphs are drawn as: `font` (the default: the font's own),
  `cff` or `truetype`. The import writes the stored format, and `GlyphRun::outline_scale` follows it.
- When another font stands in for a missing one, its `outlines` is dropped: the format describes the missing font. A
  font found under another name of the same face keeps it.

**What is measured and what is derived.** Measured: the table. With D325's growth on, m558's error is lowest at 10.35° of
the 10°, 10.2°, 10.35° and 10.5° tried (0.0077), and at 10.35° lowest at a growth of 1.007 of the five tried from 1 to
1.0085. Derived: that the platform which last saved a project also rendered its reference; it holds for every sample above.
The two CFF angles
are each one value for fonts that measured up to 0.16° apart; the Bebas Neue Book angles were read before its glyphs were
grown. Projects saved on a Mac with an ARM
processor are read as Mac; no faux italic sample checks that. Not explained: why the angles differ.

**Consequences.** The format gains a key and a form; scenes that use neither draw as before, except faux italic text
with a horizontal or vertical scale, whose angle now follows the scale (the `text-scale` compatibility scene changes).
All-frames `content_error` over the full corpus: m558 0.0123 → 0.0077 (2 → 11 of 11 frames pass), m641 0.0059 → 0.0034
(5 → 11 of 14), m557 0.0061 → 0.0052 (4 → 9 of 10), m560 0.0058 → 0.0049, m748 0.0093 → 0.0081, m570 0.0352 → 0.0324, m567
0.0915 → 0.0897, and gains of 0.0002 or less in others. No scored sample rises; m815, which is excluded, rises by 0.0002.
