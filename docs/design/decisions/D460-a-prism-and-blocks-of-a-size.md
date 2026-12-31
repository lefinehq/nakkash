### D460. A prism, and blocks of a size

- **Context:** titles of [D457](D457-the-rest-of-the-titles-of-a-drp.md) draw their light out in the colours of a prism, and show their picture in blocks. `mosaic` took only a number of columns and rows, so its blocks could not have a size that stays as the layer grows.
- **Decision:**
  - The effect `prism` draws a layer's light out along rays from a point, each colour as far as a prism throws it: blue at the picture, then red and green, then blue again. `distance` is how far in per cent of the way to `center`, `strength` how much of the light goes, and `softness` blurs what comes out.
  - `mosaic` takes `block`, the side of its blocks in px, in place of a number of columns and rows. The blocks are counted from the layer's top left corner, and those at its far sides are cut.
  - A mask of a node cuts what comes after an effect that moves px (a blur, a prism, blocks, sliding rows, erosion), since the original masks the result of a tool and not what goes in.
  - An erosion (`ErodeDilate` with a square filter) is `minimax`: `XAmount` widths of the picture, a part of a px included.
- **Measured:** the cases of one setting each match the original's own frames.
- **Limits:** a round erosion is drawn as a square one, and the import says so.
