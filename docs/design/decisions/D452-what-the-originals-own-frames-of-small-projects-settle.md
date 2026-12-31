### D452. What the original's own frames of small projects settle

- **Context:** the [Lottie test files](https://github.com/LottieFiles/test-files) hold 80 layered projects of 80 x 80 px, one feature each, under the MIT licence. Beside each lie the original's own frames, 143 in all, as lossless pictures with their opacity, and a Lottie file of the same drawing. The larger samples have videos: many features at once, behind a codec.
- **Decision:** the import follows these frames where they show it was wrong:
  - **The direction of a shape counts though it is stored hidden.** Its buttons stand beside the shape's name, so the project marks the property hidden, and the import left it out as one that does not apply. Trims started at the wrong end, and `nonzero` fills cut no holes. A `path` takes a `direction` too now, `forward` or `reversed`: its data stays as it was drawn, so its keys and its way back into the project do.
  - **A skew axis turns the other way.** The import writes its opposite, for groups and for text animators.
  - **A gradient mixes colour and opacity apart** ([D447](D447-a-gradient-may-mix-colour-and-opacity-apart.md)): an import says `mix: straight` where the stops are not equally opaque.
  - **A gradient's midpoint** `m` below a half mixes `1 − (1 − t)^p` at `t` of the span, where `p` takes `1 − m` to a half. Above a half it is the same turned round, `t^p`. It was `t^p` on both sides. The colours along the one span with a midpoint, of 20 %, are within a level of 255 of this.
  - **A zigzag without a stored size** has one of 5 px, not 10.
  - **The corners of a zigzag** turn with the outline: a vertex moves across the line from the vertex before it to the one after it, and its smooth handles reach half a step into the segment on their side. Before, both followed the segment that leaves it.
  - **A rounded corner** of a star or a polygon has handles of `κ/2` of the way straight to the next point of its circle, not of a quarter of the arc to it. The two are within 1 % at four points and 5 % apart at six.
  - **A layer that names no matte layer has no matte** in a file that can name one. The kind of a matte that was taken off stays in the file, and the import then matted the layer by the one above it.
- **Limits:** a midpoint above a half is not among the frames; it follows from a gradient turned round being the same gradient. The axis of a text animator is not either; it follows the group's, as in the Lottie player.
