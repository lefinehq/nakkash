### D136. A trace is gated on its failure modes, and close colours are kept apart by their edge

- **Decision:** `nakkash trace --gate [FILE]` reports ([D125](D125-a-raster-picture-is-traced-into-shared-boundary-colour.md)) and exits 1 when a measure is past its limit: phase 4 of issue 426. The report gains the measure the failure modes have in common, **wrong**. Measuring those failure modes on synthetic pictures with a truth map found three faults, each fixed here: close colours drawn apart on purpose were joined, the antialiased rims of thin lines stayed colours of their own, and a light line in a dark fill was taken for faint ink. The failure modes are tests (`tests/failure_modes.rs`).
- **Wrong.** A pixel is wrong when it is drawn more than 10 off (CIEDE2000, over white) and the render is flat all round it: each of its eight neighbours within 2 levels of it on every channel. Its 8-connected pieces of 3 px or more count. An edge drawn a fraction of a pixel off has the render's own edge beside it, so it is never wrong. A region lost (a pin gone grey), recoloured (cloth gone black, a teal panel taken for ink) or a line dropped leaves the render flat where the picture is not. The report prints the wrong share of the picture, the pieces, and the largest.
- **The gate.** A `Gate` holds six limits, each with a default calibrated on drawings of about a megapixel:

  | Limit | Default | |
  |---|---|---|
  | `ink-iou` | 0.9 | the least ink IoU |
  | `fill-delta-e` | 2.5 | the most mean ΔE of the fills |
  | `fill-far` | 0.05 | the most share of fill pixels over 10 |
  | `wrong` | 0.002 | the most share drawn wrong |
  | `wrong-largest` | 64 | the largest wrong piece, px |
  | `junction-artefacts` | 0.15 | the most share of the ink's junctions that are artefacts |

  The junctions' share is held only from 20 junctions: over fewer, one artefact is a share of no meaning. A trace with no ink passes the ink's limits. A gate file is a JSON object whose keys are these names (serde, unknown keys refused); it sets the limits it names and keeps the rest. Breaches print one a line, or go under `gate.breaches` with `--json`.
- **Colours kept apart by their edge** (`split`). The palette joins colours closer than `--merge` (8), as grain and antialiasing would otherwise each be colours. But black ink on a #26262A fill is 7.8 apart, CIEDE2000's lightness being coarsest at the dark end, and a dark teal shading on a teal panel about as much. What tells them from grain is where they lie. After the palette is assigned, each colour is tried for a split in two by 2-means in Lab over its pixels in the smoothed picture (seeds: the pixel farthest from the mean, then the one farthest from it; 12 rounds). The split holds when:
  - the halves are 4 or more apart;
  - each half is coherent: 90 % or more of its pixels lie in 4-connected pieces of the minimum area, where grain makes pieces of a pixel or two;
  - they meet at a crisp edge: across the cracks where the halves touch (at least the minimum area's count of them), the median step in the smoothed picture is a quarter or more of the halves' distance. A soft gradient cut into bands steps by its slope.

  A half that splits is tried again; a split never passes `--colors`. The pairs split apart are held, and the join after the clean-up leaves them apart. A fixed palette is never split. Measured, deliberate splits score 0.59 to 0.84 crisp with coherence 1.0. A gradient scores 0.03 to 0.06, and grain's halves have coherence near 0.
- **Rims of thin lines.** A fringe (D125) was tried only against neighbours that are not thin themselves. A line 2 px wide is thin too, so the rim between it and a fill found no side, stayed a colour, and broke into dozens of paths. Now, after the first pass, the thin regions left are tried against every neighbour that is not a fringe and is not itself a mix of its neighbours. A fringe's pixels go only to the two colours it is a mix of, the pair whose line it lies nearest. Before, they went to whichever neighbour was closest, a mix colour included.
- **Light lines in a dark fill.** A thin band whose colour lies between the ink and the colour beyond it was faint ink (D125), and inside a dark fill the colour beyond is the far side of the fill. A band 90 % or more of whose border is the ink's colour lies in a dark fill: it is a light line drawn on it (a highlight in black hair), and stays a fill. A faint line beside an ink line shares only one side with it, so it is still ink.
- **Why:**
  - **One measure for the failure modes, not one each.** Each failure mode is a region drawn a colour it is not, where the drawing has no edge. Measured on the render against the picture, it needs no truth, so the gate runs on any picture.
  - **An edge decides, not a lower merge.** Lowering `--merge` for every picture splits grain and gradients too. Coherence and crispness are what make two colours deliberate, so the split asks for both, and only below the merge distance.
  - **Split after the palette, not a finer palette joined back.** A finer palette changes every k-means and so every trace. A split changes a trace only where the picture holds two colours apart.
- **Rejected:**
  - **A truth-based gate** (ink and region maps drawn with the picture). Only synthetic pictures have one. They are the tests, and the gate is for pictures that come without one.
  - **Eroding the far pixels to drop edges** instead of the flat test. It also drops every lost line under 3 px wide.
  - **A gate on paths per megapixel** for grain. Path counts differ tenfold between drawings of one size. Grain is tested instead, on fixtures (no paths added at grain 8 and 14).
- **Measured.** Synthetic pictures, development against this:
  - **Black lines in a #26262A fill:** kept 0.000 → 0.970 of their pixels within 6 of their colour.
  - **A blazer with a pin, collar and dot:** paths 95 → 10, colours 9 → 7, its true count.
  - **Teal and purple panels:** paths 108 → 9. The dark teal shading's mean ΔE went 5.2 → 0.0, and no teal or purple pixel is drawn as ink.
  - **Dark-grey cloth** at L\* 20, 26 and 32 with grain, and **grain** at 8 and 14 levels: unchanged (cloth 0.999 kept, no paths added).
  - **The local pictures D125 measured** (ink as D125 measures it, mean absolute difference in levels, and wrong as above measured in Lab ΔE76 > 10 for both):

  | | Ten drawings, about 1 MP | Seven small crops |
  |---|---|---|
  | Ink IoU | 0.9437 → 0.9438 | 0.8981 → 0.8982 |
  | Mean absolute difference | 2.27 → 2.26 | 4.11 → 3.73 |
  | Fill ΔE2000 | 0.93 → 0.93 | 0.99 → 0.90 |
  | Paths (fill, ink, strokes) | 2582 → 2481 | 2497 → 2444 |
  | Trap paths | 575 → 520 | 1076 → 1029 |
  | Wrong share | 0.00039 → 0.00029 | 0.00239 → 0.00197 |
  | Largest wrong piece, px | 348 → 301 | 1065 → 203 |

  - **One crop** had two large greens 4.7 apart joined into one; split, its mean difference is 5.11 → 2.34.
  - **A grey line inside a black fill** in one drawing was dropped. It is drawn grey now, though 18 levels dark.
  - **The gate**, defaults: all ten drawings pass. One crop of seven passes; the six others fail on ink IoU (0.80 to 0.90), the thin lines of small pictures D126 measured, and two also on a wrong piece or junctions.
  - **The leaf example:** ink IoU 0.8815 → 0.9008, regions 13 → 5, paths 34 → 18, its fill ΔE unchanged (0.11). The mug example is unchanged to the byte.
  - **Cost:** a 1 MP drawing traces in 1.10 s of CPU against 0.93, at the same 96 MB peak.
- **Determinism and memory.** The split is D125's: one thread, raster order, ties to the first, square roots through `libm`. It holds the class's pixel list and a grid of halves and its labels, under D125's 96 bytes a pixel, which the peak above confirms.
- **Not now:**
  - **Parts for a rig** (phase 3), the last phase of issue 426.
  - **Light lines touching the ink outside a fill.** A grey line half in a black fill and half on another colour is still faint ink; one drawing has one.
  - **Close colours with a soft edge** (a tint airbrushed in) stay joined by design; `--merge` lowered keeps them.
  - **A tiny square** (16 px) is drawn rounder than its pixels, its colour right: the fit's corners need four points a side.
