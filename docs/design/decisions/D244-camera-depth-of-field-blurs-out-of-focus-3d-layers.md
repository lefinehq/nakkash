### D244. Camera depth of field blurs out-of-focus 3D layers

A camera layer gains three animatable properties: `focus-distance` (in px, resting at the default zoom `width · 50/36`), `aperture` (lens opening in px, resting at `0`), and `blur-level` (multiplier, resting at `1`). All three are camera-only rows in `Prop::CAMERA`; animating them does not enable camera aim (`Prop::AIM`).

When a camera has `aperture > 0` and `blur-level > 0`, `View` carries `dof: Option<Dof>` into the composition (and through collapsed compositions via `joined`). For any 3D layer at camera-space depth `d > NEAR` (`focus_distance > NEAR`), its thin-lens circle of confusion is:

```text
coc = blur_level * aperture * (zoom / focus_distance) * |d - focus_distance| / d
```

During rendering, out-of-focus 3D layers (planes, spheres, and extruded solids; not adjustment layers, collapsed composition containers, or off-camera effect-input/echo reads) are wrapped in camera screen space with a `gaussian-blur` of `blurriness = (0.12 * coc).min(500.0)` when `blurriness > 0.1` (`sigma = 0.036 * coc`, calibrated across the corpus's depth-of-field scenes). When `aperture == 0` or `blur-level == 0`, no blur is applied and existing camera scenes remain unchanged.

The project importer maps `ADBE Camera Depth of Field` when statically enabled to `focus-distance`, `aperture`, and `blur-level` (converting percent to a multiplier), ignoring aperture iris-shape parameters, and leaves `aperture` at `0` when depth of field is off.
