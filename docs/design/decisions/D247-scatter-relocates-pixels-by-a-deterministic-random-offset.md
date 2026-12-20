### D247. Scatter relocates pixels by a deterministic random offset

Adds the `pixel-scatter` effect (`amount` primary `0..=1000` px resting at `0`, `dimensions: both | horizontal | vertical` resting at `both`, and `randomize: off | on` resting at `off`; named `pixel-scatter` to avoid colliding with `ramp`'s `scatter` property).

When `amount > 0`, each pixel in layer coordinates `(floor(x), floor(y))` is deterministically hashed (splitmix64) into uniform offsets in `[-amount, amount]` rounded to whole layer pixels along the selected `dimensions` axes. When `randomize` is `on`, the layer's time seeds the hash so each frame scatters freshly (`pixel-scatter` is listed in `READS_TIME`). At `amount == 0`, the effect is a no-op with zero reach.

The importer maps `ADBE Scatter` (`-0001..=-0003`) to `pixel-scatter`, clearing the sole remaining unsupported gap on `m769` and the `ADBE Scatter` gap on `m647`.
