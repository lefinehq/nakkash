### D277. Light layers import onto 3D scene lights

**Context.** Projects using 3D lights (`LayerKind::Light`, 11 unsupported gaps across `m648`,
`m775`, and `m787`) were previously imported as empty `pivot` layers and reported unsupported even
though `nakkash-format`, `nakkash-scene`, `nakkash-engine`, and `nakkash-raster` already support
ambient, directional, point, and spot lights ([D159](D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)).

**Decision.**
- Decode `ldta` offset `0x88` (`light_type`: `0` parallel → `"directional"`, `1` spot → `"spot"`,
  `2` point → `"point"`, `3` ambient → `"ambient"`) into `Layer::light_type: Option<LightType>`
  in `nakkash-import`.
- Map `LayerKind::Light` to `"light": "<kind>"` (implicitly 3D, using aimed transform rows for
  aimed `spot` and `directional` lights and non-aimed transform rows for `point` and `ambient`).
- Map `ADBE Light Options Group` in `map::light`: `ADBE Light Intensity` → `intensity` (percent,
  clamped `>= 0`), `ADBE Light Color` → `color`, `ADBE Light Cone Angle` → `cone` (`0..=180`),
  `ADBE Light Cone Feather 2` → `cone-feather` (`pct / 100 * cone / 2` degrees), `ADBE Light
  Falloff Type` → `falloff` (`smooth` / `inverse-square`), and `ADBE Light Falloff Distance` →
  `radius` (`>= 1`), ignoring options that do not apply to the light's kind.

**Consequences.** Clears all 11 `lights (drawn as nothing)` gaps across `m648`, `m775` (bringing
`m775` to zero unsupported items), and `m787`.
