### D446. Image and video layers interpret their alpha channel

- **Decision:** `image` and `video` layers accept an optional `alpha` key (`straight`, `premultiplied [#RGB|#RRGGBB]`, or `ignore`), defaulting to `straight`.
  - `straight` treats RGB as unpremultiplied against alpha, matching previous behaviour.
  - `premultiplied` treats RGB as already multiplied over the given opaque matte colour (black when omitted), converting directly into clamped black-matted premultiplied pixels (`rgb' = round(rgb - bg * (1 - a))`, clamped to `[0, a]`) with no division by alpha and no 8-bit double-premultiplication loss.
  - `ignore` discards the alpha channel and treats every pixel as opaque.
  - Vector footage ignores `alpha`, and caches key decoded pictures and sequence frames by `(path, alpha)` so two layers referencing the same file with different interpretations do not collide.
  - On video layers with a baked `cutout`, `ignore` forces clip alpha opaque before applying the matte, and `premultiplied` un-mattes into premultiplied pixels before multiplying all four channels by the matte.
  - `.aep` import reads `sspc` colour depth (`0x3E`), premultiplication flags (`0x45`), matte RGB (`0x46..0x48`), and alpha mode (`0x49`) on 4-channel file and sequence footage (`depth` in `32 | 64 | 128`), emitting `alpha` only when non-straight.
- **Why:**
  - QuickTime Animation (`rle `, 32-bit ARGB) clips can store premultiplied-on-black RGB. Treating them as straight premultiplies them a second time, producing dark halos around semi-transparent particles and bokeh.
  - Un-matting via a post-layer `remove-color-matting` effect loses precision at low alpha because `Picture` already premultiplied and rounded to 8-bit once before the effect ran (measured `mae = 0.00535`, `max = 0.04314` vs direct premultiplied on `m818` `particles.mov` frame 30; `44.34%` of semi-transparent pixels off by more than `1/255`). Converting inside `Picture` eliminates both double-premultiplication and division singularity at `a = 0`.
  - Restricting `sspc` alpha interpretation to 4-channel footage avoids emitting `alpha: "ignore"` on 24-bit RGB video/stills and 0-bit audio/placeholders that store `0x49 = 3`.
- **Not now:** inverted alpha flags and non-`.aep` project formats that store per-item alpha interpretation.
