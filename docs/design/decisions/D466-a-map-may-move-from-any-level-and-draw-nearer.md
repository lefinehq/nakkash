### D466. A map may move from any level and draw nearer

- **Context:** `displacement-map` moves nothing at mid grey. `Displace`, a tool of a composition of nodes, moves nothing at black, and by default it does not move pixels across or down but draws them nearer to a point.
- **Decision:** `horizontal-rest` and `vertical-rest` say which level of the map moves nothing; the default, 0.5, is what it was. `zoom` reads each pixel that share of its way nearer to `center` where the level of `zoom-from` is 1. `edges` may be `repeat`: a pixel of the layer's box that would read past the box reads its edge.
- **Measured:** the moves of 37 cases of one setting, both ways and by each channel. The share the original draws nearer is 0.512 times its `RefractionStrength`, and both ways it moves by the picture's width.
- **Consequence:** the kernels of the GPU do the plain map alone. A map with another level at rest, a zoom or a repeated edge is drawn on the processor.
