### D446. A blur may average light

- **Decision:** `gaussian-blur` takes `space`: `gamma` (the default) averages the values as they are, `linear` decodes sRGB first and encodes it again after. The import of a Lottie file writes `linear`.
- **Why:** the filters of an SVG work on light unless told otherwise, and the original player does not tell them. Where a blur mixes two colours, the values are off by up to 15 levels otherwise: red to blue goes through a brighter purple. Measured on a blurred gradient against the player, 77,989 of 159,900 pixels were past 4 levels, and 4,291 with light averaged.
- **How:** a plan of its own, which the GPU kernels do not run, so the CPU draws it ([D74](D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)).
- **Not chosen:** blending the whole composition in light. The player does that to its filters only.
