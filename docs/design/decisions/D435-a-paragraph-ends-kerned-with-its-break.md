### D435. A paragraph ends kerned with its break

- **Decision:** under `kerning: font`, the last character of a paragraph is kerned with the break that ends it, whose glyph is a space: where the font sets a space closer to a `T`, a line that ends in a `T` is that much narrower.
  - Only the line's width changes, so centred and right-aligned text moves by half or all of the kern. The letters keep their places among each other, and flush left text does not move.
  - A line that wrapped has no break, a line that ends in white space has no such kern, and `none` and `optical` add nothing. Right-to-left text is left as it was: no project of the corpus measures it.
- **Why:** every imported line whose last pair the font kerns was off by it: `MIXKIT` in `m712` stood 16 px to the side at its full size. Projects store the narrower width (evidence `N3`).
- **Why for every scene, not only imports:** a key for it would have to be explained and set, and the difference is a few thousandths of the type's size. Most fonts, the built-in one among them, do not kern a space at all.
