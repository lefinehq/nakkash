### D198. Noise spreads its amount across both sides

**Status:** accepted, 2026-12-16.

**Context.** `add-noise` moved each level by `amount` times a draw spread evenly from -1 to 1 ([D153](D153-noise-moves-each-level-by-a-hashed-draw-for-each-moment.md)), so a 7 % noise moved levels by up to 7 % either way, a spread 14 % wide. D153 marked that reading as derived: no reference frame had been compared. m556's ring carries a 7 % colour noise, and its whole area failed against the reference: inside the ring our levels varied with a standard deviation of about 10 (of 255) in a 16 × 16 patch, the reference's about 4.

**Decision.** A level moves by half `amount` times the draw: the moves spread `amount` wide in all, half of it up and half down. Grey and colour noise, the hashed draws, the seed and the clipping or wrapping are unchanged; a move is now at most a half, so one wrap still brings any level back.

**Why.** The reference is an H.264 encode at CRF 23 (`slow`, about 1.9 Mbit/s for 1080p at 59.94 fps), which smooths per-pixel noise, so our frames were measured through the same encoder: our frames 90–120 of m556 held at 59.94 fps and encoded with `-preset slow -crf 23`, then the same five patches measured.

| noise in our scene | std after encoding (mean of 5 patches) | bitrate |
| --- | --- | --- |
| 7 % moved ±7 % (D153) | 7.9 | 3.28 Mbit/s |
| ±4.5 % | 4.8 | 2.38 Mbit/s |
| ±3.5 % (this decision) | 3.6 | 2.01 Mbit/s |
| reference | 4.0 | 1.94 Mbit/s |

Both the remaining noise and the bits the encoder spends on it put the reference at about half the old spread. A spread as wide as the amount is also the plain reading of a percentage of the range.

**What is verified and what is derived.** Verified by the unit tests `the_moves_span_the_amount_half_up_and_half_down` (moves of a 0.2 amount fill ±0.1 with a uniform variance) and `levels_move_at_most_half_the_amount_and_alpha_is_kept`. Measured: the table above, on m556 only; against the ledger, all four corpus samples that use `add-noise` get closer. Derived: that the draw is uniform (the encoder hides the shape of the distribution), and that colour and grey noise, and amounts other than 6–12 %, scale the same way.

**Consequences.** Noise is half as strong for the same amount. Against the ledger (`m556 m559 m804`, with m558 unchanged since D196): m556 all 0.0235 → 0.0176 (settled 0.0279 → 0.0204), m559 0.0214 → 0.0135 (0.0214 → 0.0129), m804 0.0176 → 0.0126 (failing share 70.1 % → 23.1 %); no canary gets worse.
