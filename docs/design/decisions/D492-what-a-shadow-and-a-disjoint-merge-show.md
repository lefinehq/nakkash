### D492. What a coloured shadow and a disjoint merge show

- **Decision:** three rules of [D463](D463-glows-a-key-of-light-and-the-tint-of-a-wheel.md) and [D456](D456-texts-of-a-composition-of-nodes-stand-in-space.md) follow the original.
  - A `Shadow` has the colour its `Red`, `Green` and `Blue` state, which `Alpha` does not weaken: one of 0.8 red at half its alpha over a red of 36 gives 222, not 120.
  - A `Shadow` whose light is at a distance (`LightDistance`) is left out: in the one case measured, at 0.5, the original shows none.
  - A `Disjoint` merge puts what is below into the room the picture above leaves (`alpha-add`), so an opaque picture hides it. It was added before, and the report said so.
- **Why:** the cases of one setting each were measured again after the last titles, and these showed otherwise than there.
