### D389. Blurs and soft edges of a composition of nodes

- **Decision:** a `Blur` is a `gaussian-blur` of the whole picture, and the `SoftEdge` of a mask is the feather of its outline, or a blur of the matte where the mask is a line. This carries over what [D366](D366-texts-masks-and-colours-of-a-composition-of-nodes.md) left out for want of a unit. With `w` the width of the picture in px:
  - **`SoftEdge`** is a size in widths of the picture. **`XBlurSize` and `YBlurSize`** are sizes in widths too, times 720. Both sides take the first where they are locked, as they are by default.
  - **A size `s`** spreads as a Gaussian whose standard deviation is `0.435 * s * w` px.
  - The blur runs on the frame's rows and columns, so a picture that has moved is blurred as it stands. A mask on a tool after it cuts the blur, not what is blurred.
- **Evidence:**
  - The 720, and that a size of 1 is as wide as the picture, are in the application's published guide for writing tools.
  - The 0.435 is measured in a screen recording of the original, corrected for its colours and the shape of its pixels. A soft edge of 0.065 fits a Gaussian of 0.44 best, or three boxes in a row of 0.425. Two texts blurred by 3.5, set beside one in the same frame that is not blurred, give 0.433 and 0.436. The error of the frame's middle, a green panel with both in it, is 4 levels of 255 where hard edges leave 20.
- **Not confirmed:**
  - The filters `Box`, `Bartlett` and `Multi-box`. They are drawn as a Gaussian of the same size and named in the report.
  - What a soft edge does where the mask reaches past the frame. Ours goes on past it.
- **Left out, and named:** a blur of some channels alone, or blended with the sharp picture; glows; a mask on the blur itself.
