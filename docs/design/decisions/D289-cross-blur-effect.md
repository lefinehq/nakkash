### D289. Cross-blur effect (`CS CrossBlur`)

**Context.** Projects using `CS CrossBlur` apply independent horizontal and vertical blurs and combine the two passes with a transfer mode to create cross-shaped light streaks.

**Decision.** Add the `cross-blur` effect with `radius-x`, `radius-y`, `transfer` (`blend`, `add`, `screen`, `multiply`, `lighten`, `darken`), and `edges` (`transparent`, `repeat`). Run two independent 1D Gaussian passes along X and Y and blend their outputs per pixel according to `transfer`. Map `CS CrossBlur` onto it.

**Consequences.** `CS CrossBlur` transitions and directional cross blooms render natively without unsupported gaps.
