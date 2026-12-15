### D177. `swivel-tilt` turns the layer plane before a default camera

**Status:** accepted, 2026-12-15.

**Context.** `ADBE Basic 3D` turns a layer's image in depth by a swivel and a tilt and draws it in perspective, inside the layer, before its own transform. Two corpus samples use it (`m843`, scored, where it is the one gap; `m580`, excluded), both at its default distance and without the specular highlight. A turned plane seen through a pinhole is a homography of the layer's box, which is the shape [D89](D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md)'s corner pin already lays a layer through, on CPU and GPU alike.

**Decision.**

- A new effect `swivel-tilt` with numbers `swivel` and `tilt`, in degrees, rest 0. It is a pin (`Apply::Pin`): its map is the homography that takes the corners of the layer's box (the box `corner-pin` rests on) to where they are seen.
- The box turns about its middle, first by `swivel` about the upright middle line, then by `tilt` about the level one. Both turns are right-handed with x right, y down and depth away from the eye: a positive swivel brings the right side nearer, a positive tilt the top.
- The eye sits in front of the box's middle at the default camera's distance for a canvas as wide as the box (`default_zoom(width)`, a 50 mm lens on 36 mm film), so an unturned box lies where it was.
- Edge-on (the corners make no quad), or with a corner at or behind the eye, the layer draws nothing, as a corner pin with no quad does. The effect's box grows to the box of the corners it lays, and a px.
- The import maps `ADBE Basic 3D-0001` (Swivel) to `swivel` and `-0002` (Tilt) to `tilt` unchanged. `-0003` (Distance to Image) and `-0004` (Specular Highlight) are read only at their rest, 0; other values are reported unsupported. `-0005` (Draw Preview Wireframe) and `ADBE Force CPU GPU` are ignored.

**Why.** A pin keeps one projective path for every effect that lays the plane in perspective, so motion blur moments, the GPU and the check's pin rule apply without new code. The right-handed turns are the ones the original's own X and Y rotations use, and the swivel's sign is measured on `m843`.

**What is verified and what is derived.** Measured on `m843` (swivel 22 → 0 over 0.21–1.41 s, visible from 0.45 s): with the swivel read as above, content error over all frames is 0.0015, against 0.0017 with the effect dropped and 0.0018 with the swivel's sign turned over. Derived, not measured: the tilt's sign (from the same right-handed convention; `m843`'s tilt is over before its logo shows), the order (swivel, then tilt), and the eye distance. `m843`'s logo is too small for its perspective to tell the distance apart from the default camera's.

**Consequences.** Projects with Basic 3D at its default distance import without a gap. A distance other than 0 and the specular highlight stay unsupported until a sample shows how they draw.
