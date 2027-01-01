### D530. Flashing is measured by its area, and red counts

- **Decision:** `flash` adds up the px that flash, and counts a red flash as well as a change in brightness.
  - **Area.** A frame is read in square cells, 64 along its longer side, where it was read in 4 × 4. The px of the cells that flash more than 3 times in a second are added up, and a quarter of the frame is the limit, as before.
  - **Together.** A cell's change counts only where a quarter of the frame changes the same way on the same frame: gets lighter, gets darker, goes into red or out of it.
  - **Red.** A cell also changes when it goes into a saturated red or out of one: 80 % or more of its linear light is red, and the other colour is more than 0.2 away on the CIE 1976 chromaticity diagram. These are the numbers of [WCAG 2.2](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html). Black has no chromaticity and is given white's, and a red less than 1/16 brighter than its green and blue is too dim to be told from black.
  - Cells are followed as the frames are drawn, in frame order, so the memory the rule takes no longer grows with the scene's length.
- **Why:**
  - A large cell averages what is in it. Halves of a cell that swap black and white cancel out, so bars that flash against each other over the whole frame passed. A block over the corner of four cells moved the mean of each by a tenth, so 3 % of the frame was reported as a quarter.
  - Words or a texture running past turn each cell many times a second, a few at a time. Without "together", two of the 41 professional templates it was tried on were reported, one of our own films with a camera moving through a picture, and a strip of digits racing past. WCAG counts flashes that happen concurrently for the same reason.
  - A red and a green of the same brightness were not a flash at all. Red is the colour known to set off seizures at lower contrast, and it has a threshold of its own for that.
- **Not chosen:**
  - A quarter of any 10 degrees of the viewer's sight, WCAG's own area. It depends on the screen and how far away it is, which a scene does not know. A quarter of the frame is what broadcasters test a programme by.
  - Counting changes a frame apart as one. It finds weak, slow pulses over an uneven picture a little earlier (4 a second, a quarter as light as white), and reports a push through a moving picture as flashing.
  - Cells of one px. Film grain and the texture of a moving photo then flash, which the thresholds leave out as a fine pattern.
