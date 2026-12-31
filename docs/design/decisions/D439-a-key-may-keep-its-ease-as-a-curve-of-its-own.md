### D439. A key may keep its ease as a curve of its own

- **Decision:** a keyframe of the shared model holds either speeds and influences, as `.aep` keeps them, or `progress`: for each dimension a cubic of how much of the way is done over how much of the time. The mapper writes such a cubic to the scene as it is, `cubic(0.3,0,0.6,1)`, and the bake of expressions reads the same curve.
- **Why:**
  - Some formats keep the ease as this cubic. As a speed it would be divided by the way from one key to the next and multiplied back later, which loses digits, and where the two keys are equal it has no value at all.
  - The scene's own eases are such cubics ([D31](D031-typed-values-and-value-space-keys.md)), so nothing is converted.
- **Consequence:** where the dimensions of one key have different cubics, the property is split into its sides, as with speeds that differ.
- **Not chosen:** keys at every frame. They cost far more text, and nobody can change the motion afterwards.
