### D463. Glows, a key of light, and the tint of a wheel

- **Context:** the import of a composition of nodes named `Glow`, `SoftGlow`, `Shadow`, `LumaKeyer` and the wheels of `ColorCorrector`, and left them out.
- **Decision:** each becomes layers and effects there were. The rules are read from the original's own frames of one setting each.
  - **`Glow`:** the picture, colours and alpha, blurred and divided by `1 − Glow`, stops at 1, and `Blend` says how much of that stands in for the picture. Its blur has a deviation of 0.435 times its size in widths of the picture.
  - **`SoftGlow`:** what is brighter than `Threshold`, times `Gain`, blurred, is laid over the picture as light.
  - **`Shadow`:** a black copy, moved by `ShadowOffset` from the middle and blurred by `Softness`, lies under the picture.
  - **`LumaKeyer`:** the light of a colour, between `Low` and `High`, is its alpha.
  - **`ColorCorrector`:** a wheel gives a colour of light `Y` the colour `Y + 2·min(Y, 1 − Y)·(hue − light of the hue)`, and its length is the share of that. The hue counts in turns from red.
- **Limits:** a shadow of another colour is black, a glow wider than high is as high as wide, a glow above 0.99 is one of 0.99, and a wheel for shadows, midtones or highlights alone is left out. The import says so.
