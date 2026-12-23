### D366. Texts, masks and colours of a composition of nodes

- **Decision:** the import of [D361](D361-a-composition-of-nodes-imports-as-stacks-of-layers.md) also carries:
  - **Masks.** The rectangle, ellipse and polygon masks on a tool that draws a picture, or on a merge, become masks of its layer. Masks wired behind one another are several masks, the deepest first, each combined as its paint mode says: `Merge`, `Add` and `Maximum` add, `Subtract` takes away, `Minimum` and `Multiply` keep what both have. A mask that is only a line (`Solid` off) is a shape the layer is matted by. A merge's mask stands still while its foreground moves.
  - **Texts.** A `TextPlus` becomes a text layer with its words, font, colour and alignment. A keyed size scales the letters.
  - **Colours.** The gain and brightness of `BrightnessContrast` and `ColorCorrector` become one `levels` effect, whose black and white state `gain * x + brightness` exactly.
- **Evidence:**
  - A rectangle mask's height is a share of the picture's height: a macro makes a square by multiplying its width by the picture's ratio. An ellipse mask measures both sides in widths, and a polygon's points reach 0.5 either way on both axes. Corners, joins, caps and written-on lines are read as the shape tools' are.
  - The sides a text hangs from, -1 for left and top, are read from a title whose expressions place a bar beside its text.
  - **Not settled here**, and measured since ([D388](D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md)): the size of a text. The application's documentation says only that it is relative to the width of the picture. We take it as the font's em, with lines 1.2 em apart and capitals 0.7 em high. An outline in one file, sized as a share of `Size` times the width, agrees with the unit and not with the factor. Every text imported so is named in the report until an original frame measures it.
- **Left out, and named:** soft edges, blurs and glows. Nothing at hand says how far one unit of them reaches, and a wrong softness is harder to notice than none. B-spline and picture masks, and what a colour tool does besides, wait for the same reason.
