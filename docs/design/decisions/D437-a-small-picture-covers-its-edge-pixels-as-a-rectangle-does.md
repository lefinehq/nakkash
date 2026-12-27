### D437. A small picture covers its edge pixels as a rectangle does

- **Decision:** `Picture::on_grid` ([D324](D324-pictures-drawn-small-resample-onto-the-pixel-grid.md)) takes the tent mean over the picture's own pixels only, and multiplies it by how much of the target pixel the picture covers. D324 took what lies past the picture's sides as transparent, so its edges faded over two target pixels.
- **Why:**
  - `m811` draws a 9,060 px logo at 0.051 of its size, from column 727 to 1,193 exactly. The original's columns 726, 727 and 1,192, 1,193 are 0, 255 and 248, 0. Ours were 12 %, 88 % and 86 %, 11 % of the logo.
  - A photo that filled the frame was an eighth see-through along the frame's border, and let the background through.
  - A picture drawn at full size or larger already ended as a rectangle does.
- **Consequences:** the inside of a picture is as before. Edges inside the picture, such as those of a logo with clear space round it, do not change either.
