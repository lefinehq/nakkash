### D421. Masks made of pictures, and lines, join others

- **Decision:** a mask made of a picture (`BitmapMask`) is read by its alpha, red, green, blue or luminance. A colour is measured with the picture over black, as these files keep it multiplied by its alpha. What lies between `Low` and `High` is spread from nothing to all. The channel becomes the alpha of a matte.
  - Where such a mask, or one that is only a line, is wired with others, each is drawn white on its own and they are joined as their paint modes say: laid over one another, cut to one another, or cut out. The result is one matte.
  - Masks that are all filled outlines stay masks of the layer, which can be edited as outlines ([D407](D407-masks-of-a-composition-of-nodes-move-and-may-be-lines.md)).
  - A soft edge on a mask made of a picture, one turned inside out that is also faded, and the paint mode `Invert` over a picture are still named and not done.
- **Why:** one mask without an outline in a chain dropped the whole chain, and the layer covered everything below it.
- **Not confirmed by an original:** the weights of the luminance, which are the scene's own.
