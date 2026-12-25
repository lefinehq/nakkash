### D404. The film grain of a composition of nodes

- **Decision:** a `FilmGrain` that states its strength is the `grain` effect ([D148](D148-grain-is-seeded-white-noise-on-cells-of-the-layer.md)) on the whole picture:

  | Input | In `grain` |
  |---|---|
  | `MasterStrength` | `amount`, the standard deviation in levels from 0 to 1; its keys stay keys |
  | `Monochrome` | `chroma` 0 where it is on, else 1 |
  | nothing | `size` 1 px, `softness` 0, `shadows` and `highlights` 1 |
  | the rate of the composition | `rate`, so each frame has a grain of its own |

- **The engine needed no change.** Its grain is seeded, so every render of a frame has the same one.
- **What is assumed:** that the strength is a standard deviation, that a cell is a pixel, and that the grain is new at every frame. No original frame at hand settles any of them, and the report of every import that draws a grain says so.
- **How far that can be wrong:** the ten files at hand all state a strength of 0.0045, one colour and no `LogProcessing`. That is a deviation of about one level of 255, put over gradients so that they do not band. Twice or half as much would be as hard to see.
- **Left out, and named:** `LogProcessing` where it is on, and every other input, such as a size, by its name. A tool that states no strength leaves its input as it is and is named whole, since no file at hand shows the default.
