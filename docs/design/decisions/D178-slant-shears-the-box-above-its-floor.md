### D178. `slant` shears the box above its floor

**Status:** accepted, 2026-12-15.

**Context.** `CC Slant` leans a layer's image sideways: rows move further the higher they stand above a floor line, so a rectangle becomes a parallelogram. One corpus sample uses it (`m618`, scored, where it is the one gap): twelve instances on full-frame shape layers, slant `±22` and `±23`, every other parameter at its rest. A shear is an affine map of the layer's box, the shape [D89](D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md)'s corner pin already lays a layer through, on CPU and GPU alike.

**Decision.**

- A new effect `slant` with numbers `lean`, rest 0, and `floor`, rest 1. It is a pin (`Apply::Pin`): its map takes the corners of the layer's box to the parallelogram where each row has moved right by `lean` px for each px it stands above the floor line. A row below the floor moves left.
- `floor` places the line that stays put as a share of the box's height from its top: 1 is the bottom edge, 0.5 the middle.
- The effect's box grows to the box of the corners it lays, and a px.
- The import maps `CC Slant-0001` (Slant) to `lean` as a share (`/100`). `CC Slant-0000` (the layer input) and `ADBE Force CPU GPU` are ignored. The effect's other parameters (stretching, height, floor) are not mapped: no sample stores them, so their indices and units are unknown, and a project that stores one reports it unsupported.

**Why.** A pin keeps one path for every effect that lays the plane through a map, so motion blur, the GPU and the check's pin rule apply without new code. The share and the floor are measured, not assumed.

**What is verified and what is derived.** Measured on `m618` at 3.0 s, where the left panel's slanted edge (slant `-23`) crosses the frame: the reference edge lies at x = 923, 945, 991, 1046, 1106, 1152, 1169 on rows 5, 100, 300, 540, 800, 1000, 1075, a lean of 0.2299 px a row with the bottom edge unmoved. The rendered edge with this decision lies on the same pixels on every one of those rows. Content error on `m618`, all frames 0.0798 → 0.0627, settled 0.0791 → 0.0610; the rest of its error is product images the reference fills in. Derived, not measured: the sign for a positive slant (the opposite lean, by symmetry), and a floor away from the bottom.

**Consequences.** Projects with CC Slant at its rest parameters import without a gap. Stretching, height and a moved floor stay unsupported until a sample stores them.
