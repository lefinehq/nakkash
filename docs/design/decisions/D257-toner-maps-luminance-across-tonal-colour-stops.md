### D257. Add `toner` effect mapping luminance across 2, 3, or 5 tonal stops

**Context:** Projects using multi-stop tonal colour mapping (`CC Toner`) map luminance across
duotone (2 stops), tritone (3 stops), pentone (5 stops), or solid tint with a blend-with-original
control. `CC Toner` accounts for 10 unsupported effect instances in `m774`.

**Decision:**
- Add the `toner` effect to `nakkash-format` (`shadows`, `darktones`, `midtones`, `brights`,
  `highlights`, `blend`; setting `tones`: `tritone` | `duotone` | `pentone` | `solid`).
- Implement `colour::toner` in `nakkash-raster`, piecewise-linearly interpolating straight RGB
  along the active luminance stops and blending back with the source pixel by `blend`.
- Map `CC Toner` (`-0001..=-0007`) in `nakkash-import`.

**Consequences:** Clears all 10 `CC Toner` gaps in `m774` with a generic N-stop luma toner.
