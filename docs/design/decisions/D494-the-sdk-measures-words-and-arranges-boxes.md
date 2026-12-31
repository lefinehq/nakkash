### D494. The SDK measures words and arranges boxes

- **Decision:** `@nakkash/sdk` says how large words are, and places things in rows and columns by it.
  - **Measuring.** `measureText` asks the binary (`nakkash at`) for the box of each text, so the size is the one the scene is drawn with. All new texts of a call are measured in one run, and what was measured is remembered. `fitText` finds the largest size several lines share in a given room, and `wrapText` breaks a line at a width.
  - **Arranging.** `row`, `column` and `stack` hold boxes, words and each other, with `gap`, `padding`, `align`, `justify` and `grow`. `arrange` measures the words and returns each thing's place by its id, which spreads into the layer that draws it.
  - **Cuts.** `renderCutSheet`, and `node film.ts --cuts`, draw the frames around every cut, a row a cut.
  - The scene keeps plain numbers. Nothing of a layout is stored in it, and the format does not change.
- **Why:**
  - A script had to guess how wide a line is. A button around it was too wide or too narrow, a longer translation ran out of its card, and an agent mended each by hand from pictures.
  - A sheet of each beat's middle shows no cut, and cuts are where a layer pops, a beat ends empty or a push does not meet its other half.
- **Not chosen:**
  - A text shaper in TypeScript. It would be a second opinion on widths, and wrong wherever it differs from the one that draws.
  - A layout in the scene format, solved on every frame. Motion here is written against places a designer can read; a layout that moves them on its own takes that away.
  - A full box model with wrapping rows and percentages. A film has a few things on screen; a row in a column covers them.
