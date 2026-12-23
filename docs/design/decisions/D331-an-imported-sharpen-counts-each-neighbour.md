### D331. An imported sharpen counts each neighbour

**Status:** withdrawn, 2026-12-22, the day it was accepted. The import passes the amount through unchanged again.

**Why withdrawn.** On the full corpus the factor raised the content error of two samples, m594 (0.0386 to 0.0390) and
m782 (0.0066 to 0.0071, and 3 to 1 of its 14 frames pass). Gains elsewhere do not offset that. By the table below,
every factor above 1 raises both, so no smaller factor helps. The evidence for a stronger sharpen stands, and the rest
of this record is kept as it was written, for when a reference settles the factor.

**Context.** `sharpen` moves each pixel away from the mean of its four side neighbours by `amount` percent of the
difference. The import passed the original's amount through as that percentage, which no reference had been measured
for. In the corpus the previews keep more fine detail than our frames where a project sharpens its footage.

**Decision.** The import multiplies the original's amount by 4: `ADBE Sharpen` at 20 becomes `sharpen: 80`. That is the
plain Laplacian kernel, which adds the amount times the difference from each of the four neighbours instead of from
their mean. The effect itself and the meaning of `amount` in a scene do not change. The range of `amount` ends at 16,000
instead of 4,000, so that the original's most of 4,000 still fits.

**Measured.** The factor was fitted, and 4 was then chosen inside the range the fits allow.

- *Detail that both pictures share.* How much of our unsharpened frame's detail the preview holds, by spatial frequency
  (0.10 to 0.34 cycles a pixel), gives the factor that reaches the same amount. This is only reliable in m593, whose
  preview has 12 to 14 Mbit/s and whose fine detail agrees with ours (coherence above 0.9). Frames as drawn give a lower
  bound, since the preview's encoder took detail away; frames encoded again at the preview's bytes give a rough upper
  bound.

  | m593, scene frames | Lower | Upper |
  | --- | --- | --- |
  | 215 to 230 | 5.1 to 5.8 | 5.8 or more |
  | 245 to 260 | 3.7 to 4.1 | 4.2 to 4.6 |
  | 275 to 290 | 4.6 to 4.9 | 5.4 to 5.6 |

- *Content error over all frames, by factor:*

  | Sample | 1 (before) | 2 | 3 | 4 | 5 | 6 |
  | --- | --- | --- | --- | --- | --- | --- |
  | m593 | 0.01390 | 0.01372 | 0.01368 | **0.01368** | 0.01388 | 0.01420 |
  | m595 | 0.02265 | 0.02255 | 0.02251 | **0.02251** | 0.02256 | 0.02265 |
  | m544 | 0.00751 | 0.00752 | 0.00752 | 0.00754 | 0.00757 | 0.00760 |
  | m592 | 0.00416 | 0.00417 | 0.00419 | 0.00420 | 0.00421 | 0.00423 |
  | m594 | 0.03868 | 0.03873 | 0.03883 | 0.03902 | 0.03928 | 0.03964 |
  | m782 | 0.00656 | 0.00669 | 0.00686 | 0.00710 | 0.00737 | 0.00759 |

- m593 and m595 are the two samples whose fine detail agrees with ours (coherence 0.9 or more), and both are best at 3
  to 4. In m782 the footage is grainy and the preview's encoder replaced the grain (coherence below 0.25 in the finest
  band), so any stronger grain adds error there whether or not the original had it. Two of its frames stop passing.
- m544 sharpens flat text by 5. After the same encode, a factor of 1 leaves too little overshoot along slanted edges.

**Rejected.**

- Weight on the four corners as well. A first fit on amplitude alone was no better with corners than without.
- A factor of 6, which that fit gave. It counted the encoder's own noise in the preview as detail.
- The factor inside the effect. Scenes written by hand would change for no reason of their own.

**Not known.** The exact factor: 5 is within the range m593 allows. No sample sharpens by more than 20, so large amounts
are untested. A still picture sharpened by a large amount in the original would settle both.
