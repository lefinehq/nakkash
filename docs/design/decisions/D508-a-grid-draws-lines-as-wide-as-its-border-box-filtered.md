### D508. A grid draws lines as wide as its border, box-filtered

**Status:** accepted, 2026-12-28; the conversion of a project's border stated once, 2026-12-31.

**Context.** `grid` computed how much of a pixel a line covers as `(border / 2 - distance + 0.5).clamp(0, 1)`, on both axes, and took the larger of the two. For a line 1 px wide or wider that is the exact share of the pixel. For a thinner one it is not: `border` 0 drew a line half seen. Where the layer is drawn at another size than its own, the edge stayed one of the layer's px wide rather than one of the picture's, and where two lines cross, the larger of two shares is not the share of both.

The references say how a project's own numbers are meant. `m750` and `m751` (`stripes-map-04`: a border of 2 on cells 2 px high) show rows lit in turn, so a border of 2 is a line of 1 px. `m750` (`stripes-map-05`: 4 on cells of 6) shows 3 px lit and 3 px empty, and `m788` (`white-solid-2`: 12 on cells of 192) 11 rows about the row the anchor names. So a project's line is 1 px thinner than its border and stands about the middle of the px its points name.

This was first put right in two places at once. The import wrote the border 1 px less and the points half a px further, and `grid` did both once more for every scene, so the lines of an imported grid came out 1 px too thin and half a px too far: `m750` measured 0.0711 instead of 0.0426, `m751` 0.0438 instead of 0.0315.

**Decision.** The scene means what it says, and the import translates:

- `grid` draws lines `border` px wide, none at 0, about `anchor`, a place in the layer's own coordinates. A whole number is the edge between two px, a half the middle of one.
- The share of a pixel is exact: the overlap of the pixel, at the size it has in the layer (`GridLines::pixel_step`), with stripes repeating every cell. Two crossing lines cover `lx + ly - lx * ly`.
- The import writes a project's border less 1 px, but never less than half of it (`Convert::Less`), so a border of 1 is half a px wide and half seen, as the references' formula gives it, and 0 is none. Its points go to the middle of the px they name (`Convert::PixelMiddle`). The export undoes both.
- The processor and the graphics card compute the same steps.

**Why.** A correction that belongs to one format's numbers does not belong in the renderer: a scene written by hand would have to add 1 to every line and take half a px from every place, and one that worked before would draw otherwise.

**What is verified.** Unit tests cover a border of 0, half a px and 1 px on a px and between two, the three measured grids, and that a grid drawn at twice the size averages to the grid at its own. Parity tests cover the graphics card for borders from 0 to 40 px, every size, every mode and the grid of single rows. An import test covers borders of 0, 1, 2 and 5. `m750` and `m751` are measured with the corpus.

**Consequences.** A scene's lines of 1 px or more draw where and as wide as before. Thinner ones are now as thin as they say, and none at 0. Edges stay one px of the picture soft at any size.
