### D462. A 3D layer may be rolled round a cylinder

- **Context:** titles of [D457](D457-the-rest-of-the-titles-of-a-drp.md) wind a text round a cylinder that turns (`Shape3D`). A 3D layer here was a plane, a sphere or a solid.
- **Decision:** a 3D layer has a row `roll`, how many degrees round an upright cylinder its width goes; 0 leaves it a plane. It touches the cylinder along its middle, bends away from a camera that sees its front, and towards one with a `roll` below 0. The far side shows through what the near side leaves clear, and each px is lit on the normal of the cylinder there.
  - The layer's drawing is made no finer than its own px for this, since the part next to the camera may be seen as large as the frame.
  - `roll` is for a 3D `rect`, `image`, `video` or `comp` layer. On another layer, on a solid and with `collapse` it is an error.
- **Measured:** 15 of 19 cases of a turned, moved, lit and textured cylinder match the original's own frames.
- **Limits:** in the other four the original leaves the inside of a wall black where only its outside is lit. Here it is lit, as the inside of the walls of letters is.
