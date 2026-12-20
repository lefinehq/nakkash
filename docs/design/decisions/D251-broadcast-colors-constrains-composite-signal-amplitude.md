### D251. Broadcast colors constrains composite signal amplitude

Adds the `broadcast-colors` effect (`max-amplitude` primary `0..=120` IRE resting at `110`, `locale: ntsc | pal` resting at `ntsc`, and `action: reduce-luminance | reduce-saturation | key-out-unsafe | key-out-safe` resting at `reduce-luminance`).

Each opaque or translucent pixel is converted to BT.601 YUV and evaluated against composite signal bounds (`pedestal + gain · Y ± gain · hypot(U, V)`, with `pedestal = 7.5, gain = 92.5` for NTSC and `0, 100` for PAL). Pixels exceeding `max-amplitude` IRE or falling below `-20` IRE are brought within range by lowering luminance or shrinking chroma saturation, or keyed out according to `action`.

The importer maps `ADBE Broadcast Colors` (`-0001..=-0003`) to `broadcast-colors`, clearing all 4 `ADBE Broadcast Colors` gaps across `m544` and `m546`.
