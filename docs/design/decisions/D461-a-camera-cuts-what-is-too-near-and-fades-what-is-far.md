### D461. A camera cuts what is too near, and fades what comes near

- **Context:** the scenes of [D458](D458-scenes-of-letters-and-lights-in-space.md) fly their letters past the eye. The original cuts them at a distance before the eye and shows their inside there, and a tool may fade them before they reach it. A camera here cut nothing before itself, and a solid it stood in was not drawn.
- **Decision:** a camera has three more rows.
  - `near` is how far before it, in px along the way it looks, 3D layers start to show. A solid cut there shows the inside of its walls.
  - `opaque-at` and `clear-at` are the depths where a layer is whole and where it is gone. Between the two its alpha goes by a smooth step, px by px. Equal, as at rest, they fade nothing.
  - What is lit is cut to white after it has faded, so a highlight brighter than white fades later than the rest.
  - A solid that fades shows the inside of the walls behind its front. Its bevel shows nothing behind it.
- **In the import:** `PerspNearClip`, 0.05 units where the file says nothing, and `SoftClip`, whole at 1 unit and gone at 0.05.
