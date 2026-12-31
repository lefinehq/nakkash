Status: Living · 2026-11-17

# What we know about `.aep` by inference

Most of what the decoder reads is either documented or follows from the file's own structure. This page lists what it reads by inference instead: what we believe a field means, and the check that holds that belief over every local sample ([hardening plan, H4](../plans/2026-11-14-hardening.md#h4-evidence-for-inferred-format-knowledge)). When a sample breaks a belief, the belief is wrong. We fix the belief, then the code.

The checks run in the local sweep:

```text
NAKKASH_AEP_SAMPLES=~/aep-samples cargo nextest run -p nakkash-import --run-ignored only
```

## The composed-line cache

A text document stores the lines it was last laid out in (`/2` of the document's engine data). The text geometry check holds our layout against them, so these beliefs carry its numbers.

| Belief | Check | Held, 2026-11-14 |
|---|---|---|
| B1. A line's origin (`/L /0`) sits on its baseline (`/L /10`) | equal within 0.001 px | 113 lines of 47 layouts |
| B2. A segment's `/15 /0` counts UTF-16 code units, and every paragraph's end counts as one: a document's lines together count its text plus one | equal | 47 of 47 |
| B3. In point text, a segment's origin (`/S /0`) is where its line starts: `0`, `-w/2` or `-w` for left, centred and right lines. Here `w` is the segment's glyph run width (`/G /1`) less the tracking after the last character | within 0.01 px | 83 lines |
| B4. Box text's lines are stored from its box's top-left corner, not in the layer's coordinates: a line's origin and baseline are measured from the box's left and top | 41 of the 64 box texts whose first line we hold (22 samples) start that line within 0.25 px of where ours starts in the box; the others are centred or justified lines whose widths differ. Read in the layer's coordinates, every one was off by the box's corner, hundreds of pixels | 64 box texts, 2026-11-20 |

Other fields we read by inference, without a check yet:
- the glyph ids of a glyph run (`/G /5`), which the check does not use;
- a segment's cumulative advances (`/15 /7`). No local sample stores them, so the check compares them only where present.

### What the beliefs taught us

- **B3, first version, was wrong.** It took the centre as `-w/2`. A sample with tracking 200 at 30 px starts 3 px right of that: alignment leaves out the tracking after the last character, while the stored width includes it. Our layout aligned tracked text including that tracking, so a tracked, centred line sat half a tracking step left of where it should. It now aligns without it: a centred 376 px title with tracking 40 in a local template sat 7.52 px (half of 15.04 px of tracking) left of its stored start and now sits on it, and lines within 0.25 px of their stored layout went from 234 to 356 of 998 over the corpus, none moving further away.
- **Faux bold is not tracking.** The faux bold title of the first sample is centred on its full stored width, the extra space after its last character included. So faux bold's extra advance (`FAUX_BOLD_TRACKING`) is aligned like an advance, not like tracking.

## Cameras

The import reads a camera's rig and fills in what the project leaves out ([depth plan](../plans/2026-11-21-depth.md), step 5). These beliefs were measured once, by hand, over the 241 local projects and the corpus's reference frames; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-15 |
|---|---|---|
| C1. Bit 6 of `ldta` flags B (0x40) is a camera's two-node switch: it turns towards its point of interest, its anchor point. | The format notes measured a new two-node camera writing 0x44 and one with auto-orient off writing 0x04. | All 95 cameras set it, so no local sample shows a one-node camera. All 95 store their point of interest. |
| C2. A camera that leaves out `ADBE Camera Zoom` has a zoom of 2,666.6666666 px in a composition 1,920 px wide: a 50 mm lens on 36 mm film, `width · 50/36`. | A new camera sits at minus its zoom from its point of interest. | Of the 70 cameras that leave the zoom out, 57 store a still position and point of interest: 52 sit exactly 2,666.6666666 px in front of it, and 5 that much plus a whole number of px, moved by hand. Of the 18 that store a zoom and a still position, 13 sit exactly their zoom in front, and 5 were moved. |
| C3. A camera that leaves out `ADBE Position` sits at the composition's centre, at minus the default zoom (C2). The default does not follow the camera's own zoom. | m811 leaves out its position and zoom; once its turn about X has settled, its 3D layer at depth 0 matches the reference as a flat layer would, with a drawn error of 0.015. m800 leaves out its position and keys its zoom from 2,666.67 to 25,000. At 1.5 s the reference shows its text 1.5 times as wide as the flat drawing, which does not grow: the camera stays where it is while it zooms. | 11 cameras leave their position out, 7 of them in compositions 3,840 px wide. |

What is left open:
- **Other widths.** C2 is measured at 1,920 px only. The seven cameras in compositions 3,840 px wide leave out both their zoom and their position. With both at their defaults, the plane at depth 0 shows at 100 % whatever the zoom, so their frames show the zoom only through perspective, which is not measured yet. The import takes `width · 50/36` for every width, as the scene's default camera does.
- **The point of interest.** Every camera stores it, so its default is unmeasured. The import takes it as an anchor point's default: the origin, as for a layer without a source.

## Stars and polygons

A star group (`ADBE Vector Shape - Star`) becomes a `star` item ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its geometry was measured once, by hand, against the corpus's reference frames: one property of every star in an imported sample is changed by a factor, each variant is drawn, and each is compared with the reference only at the pixels the factor moves. The mean error there is lowest where the belief holds. The sweep does not check these beliefs yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| S1. The corners stand at equal angles around the position, the first straight up from it at rotation 0, and run on clockwise. `Rotation` turns them clockwise, in degrees. | m713 draws 6-corner polygons without rotation. Turned by 0°, 10° and 30° more, they err by 0.034, 0.340 and 0.594 (frame 2). m619 turns a 4-corner polygon by 138.43°: as stored it errs by 0.024, turned the other way by 0.246 (frame 8). | 26 polygons of m713, 9 of m619 |
| S2. A rounded corner's handles run along the circle through it, both ways, each `roundness · κ/2 · 2 r sin(π / n)` long for `n` points of radius `r`, `κ` the 0.5523 of a circle's quarter ([D452](decisions/D452-what-the-originals-own-frames-of-small-projects-settle.md)). | m619: `n = 4`, `r = 588.35`, roundness 67 %. Factors 0.5, 0.75, 0.9, 1, 1.1, 1.25, 1.5 and 2 on the handles err by 0.177, 0.108, 0.064, **0.013**, 0.066, 0.106, 0.168 and 0.295 (frames 8 and 12). Finer, at frame 8: 0.96, 0.98, 1, 1.02 and 1.04 err by 0.177, 0.094, **0.059**, 0.128 and 0.215. m620: `r = 560.35`, roundness 44 %. Factors 0.5, 0.9, 0.96, 1, 1.04, 1.1 and 2 err by 0.227, 0.049, 0.022, **0.007**, 0.024, 0.052 and 0.457 (frames 6, 10 and 14). These factors are on `2π r / (4 n)`, of which the rule is 0.994 at `n = 4`. A small project of six points at 30 % tells the two apart: 1.055 of it leaves 44 edge pixels off, 1 leaves 286. | 9 polygons of m619, 7 of m620, within 2 % |
| S3. `ADBE Vector Star Type` is 1 for a star and 2 for a polygon, and a star group that leaves it out is a star of 5 points, outer radius 100 and inner radius 50. | Of the 172 star groups in the 206 local projects, the 96 that store a type store 2 and are drawn as polygons. The 76 that store none, among them those of m573, m625, m647 and m769, all have 3 points and an inner radius half the outer: as stars, each inner corner lies on a side and they draw triangles, which the references show. m647 stores its radii. Scaling its inner radius by 0.8, 0.9, 1, 1.1 and 1.2 errs by 0.220, 0.182, **0.146**, 0.152 and 0.167 (frames 4 and 8). m625 stores 3 points and nothing else, and its 62 triangles need the defaults 100 and 50 to be triangles. | 172 groups |

Other things we take without evidence:
- **A star's roundness.** No local project rounds the corners of a type-1 star: the 96 groups that store an inner roundness store 0, and the 38 that store an outer one other than 0 are polygons. A star takes S2 for its points and for its inner corners, each on its own circle, with `n` its number of points, as a polygon does. A rule of `2π r / (2 n)`, a quarter of the arc between two neighbouring corners of the polygon counted twice, would make the handles twice as long; on the polygons above, twice errs by 0.295 against 0.013.
- **Direction.** No star group stores `ADBE Vector Shape Direction`. Among the other shapes, 96 store 2 and 6 store 3; none of them is drawn in a sample. The import maps 1 to `clockwise` and 3 to `counterclockwise`, which runs the same corners from the same first one the other way round, and reports 2, whose meaning is not known.
- **Fractional points.** Every stored point count is a whole number and none is animated in the corpus; the `Benchmark` and `Star` fixtures animate it (5 to 6, 6 to 8) but have no reference frames. The scene counts the whole part of `points`, so a star animating from 5 to 6 points gains its sixth at the last key.
- **Ranges.** The project stores 0 to 100 as the bounds of the point count, the radii and the roundnesses, yet m619 stores an outer radius of 588: these are the bounds of the slider, not of the value. The scene takes 0 to 100 points (m562 stores 100), radii from 0 and roundness of any sign and size.
- **m625, m778 and m801.** Their stars are the only thing the import reported, but their references show other compositions: m778 and m801 show the title of the root composition `Neon Title 03`, not the three hexagons of the root composition `Frames` the manifest picks, and m625 shows a promotional reel, not `Pano 2`. Drawing the stars therefore makes them err more, not less, until the manifest picks the composition the preview shows.

## Text selectors

A range selector (`ADBE Text Selector`) becomes a `range` selector ([scene format](scene-format.md#text-animators)). Its ease was measured once, by hand, against the corpus's reference frames: the imported scene is drawn as imported, with `ease-high` and `ease-low` swapped and with neither, at the reference's own times, and each is compared with the reference only at the pixels where the three differ. The sweep does not check this belief yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| T1. A selector's choice from its shape, 0 to 1, passes through the cubic from (0, 0) to (1, 1) whose first handle is (low, 0), or (0, -low) when low is negative, and whose second is (1 - high, 1), or (1, 1 + high), before the amount; high is `ADBE Text Levels Max Ease`, low `ADBE Text Levels Min Ease`, in percent. | m788 eases low by 100 only (a square `Start` and a ramp-up `Offset`). Mean error at frames 8, 11 and 12: as stored 0.185, 0.045, 0.057; swapped 0.500, 0.520, 0.504; without ease 0.358, 0.412, 0.100. m773 eases high by 100 only (a ramp-up `Start`). At frames 12 and 13: as stored 0.017, 0.008; swapped 0.314, 0.307; without ease 0.185, 0.168. | 2 samples, 5 frames, 116,000 px |

What is left open:
- **Random order.** `ADBE Text Randomize Order` is still reported, and the order is not known. The open renderers do not record it: one shuffles with a generator seeded by a fixed number, ignoring `ADBE Text Random Seed`, and another draws from an unseeded generator, so neither repeats from one run to the next of the original. Four texts in three samples give the order the original draws, each read from its preview, frame by frame, as the turn at which each part of the text moves or appears:

  | Sample | Seed | Parts | How the turns show | Parts by turn, turn 0 first |
  |---|---|---|---|---|
  | m569 | 17 | 9, `GLITCH UP` | a ramp moves each part by its turn | 2, 6, 7, 1, 3, 4, 0, 8, 5 |
  | m569 | 17 | 11, `GLITCH DOWN` | as above | 3, 7, 8, 1, 4, 5, 0, 9, 6, 10, 2 |
  | m638 | 20 | 9, a site name with no space | `Start` rises from 0 to 100 and each part appears at its turn | 4, 3, 1, 7, 5, 0, 6, 2, 8 |
  | m838 | 20 | 5, `BEACH` | `End` falls from 100 to 0, so the last turn appears first | 2, 1, 0, 4, 3 |
  | m594 | 30 | 16, `Natalie & Anthon` | `Start` rises from 0 to 100; the two spaces cannot be seen | 8, 13, 3, 0, 2, 5, 12, 6, 4, 15, 10, 1, 11, 14, the spaces 7 and 9 somewhere among them |

  Parts count from 0 and include spaces. Both texts of each seed agree as if the selector drew one number per turn, in turn order, from a sequence the seed alone fixes, and gave the part with index `i` the turn whose number ranks `i`-th: the first 9 turns of seed 17's 11 rank their parts as its 9 turns do, and the first 5 turns of seed 20's 9 in m638 rank theirs as m838's 5 turns do, in another project, layer and font. A shuffle of the parts themselves would not keep that agreement, and the chance of it is 1 in 9! and 1 in 5! for the two pairs.

  Nothing tried gives these orders. Tested on all five texts, and counted only when two texts or more match: about fifty generators (the C libraries' `rand` and `random` on three platforms, the minimal standard with both multipliers and with a shuffle table, the Mersenne twister in 32 and 64 bits seeded as integers and as arrays, the 48-bit generator, xorshift in 32, 64 and 128 bits, xoroshiro, xoshiro, splitmix, a permuted congruential generator, a combined Tausworthe, KISS, the subtractive generator, Wichmann-Hill and twenty published LCGs, taken whole and by their high bits); the seed as stored, offset by -3 to 12345, multiplied, xored with common constants or combined with the number of parts; 0 to 11 numbers dropped first, and every number or every other one used; the parts ranked by the numbers either way, a forward or backward swap shuffle, and an insertion of each turn at a place the number picks, which keeps the agreement above. Numbers drawn apart for each turn, by hashing the seed and the turn (eight integer and sine hashes, and the first numbers of each generator above, over twenty ways of combining the two), do not give them either. The selector therefore keeps the order of the parts and reports `random order`. 118 of the corpus's 149 selectors in random order store a seed of 0, which is documented as taken from the animator group.

## Text options of the whole text

A text layer's `ADBE Text More Options` holds what applies to the whole text: whose anchor each character takes (`ADBE Text Anchor Point Option`), how far the anchors move (`ADBE Text Anchor Point Align`), how fills and strokes stack across characters (`ADBE Text Render Order`) and how characters blend with each other (`ADBE Text Character Blend Mode`). They become the text-level `style` keys `anchor-by`, `anchor-align` and `paint-across` ([scene format](scene-format.md#text-animators)). These beliefs were checked once, by hand, over every local sample: 29 projects hold the group, on 118 text layers.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| M1. Anchor grouping 1 is each character's own anchor, the default; 2, 3 and 4 are the word's, the line's and the whole text's. | Values found: 2 on 30 layers of m618, m619, m735, m809 and the excluded m637; 3 on 5 layers of m566; 4 on 4 layers of m716. None of the scored layers with 2, 3 or 4 scales, turns or skews its characters, so no reference frame shows the anchor; drawn with each value, those samples draw the same. | Taken without evidence beyond the order of the choices |
| M2. Grouping alignment is two percentages that move every anchor from the middle of its baseline: the first of the part's width, the second of the size of its font. | 7 scored samples move it: m565 `[0, -29]`, m735 and m839 `[0, -30]`, m802, m815 and m816 `[0, -31]`, m791 `[-25, 0]`. The vertical values sit near half the cap height of their fonts, as a centre for turning and flipping capitals would. Drawn with the second percentage taken of the font's size, of the line's ascent, of each glyph's height above its baseline and of each glyph's ink box, m565, m791, m802, m815, m816 and m839 differ by at most 0.0007 in content error and 0.01 points of failing share: their scaled characters enter under a random order or blur that the scene does not draw yet. m839, whose characters flip about the moved anchor, shows the flip only after the reference's last frame. | The unit of the vertical percentage is open |
| M3. Render order 1 keeps each character's own paint order, 2 draws every fill over every stroke, 3 every stroke over every fill. | Values found: 1 on 41 layers (m567, m568, m569, m570, m617, m748, m768, m826, m847, and the excluded m614, m615, m631), always with blend mode 1; 2 on m595 and the excluded m591; 3 on m735 and the excluded m637 and m638. m768 passes every reference frame over its floor with 1. Of the scored layers with 2 or 3, only m595's `Gaze` title is stroked (26 px over 200 px type, where the order would show), in a composition its reference does not show. | 1: 1 sample. 2 and 3: taken without evidence |
| M4. Blend mode 1 blends nothing: each character is drawn over the ones before it. | Every layer that stores the blend mode stores 1, 41 layers in 12 projects, m768 among them. | 41 of 41 layers; other values are reported |

Before, the import reported the group as `text anchor grouping and render order` wherever it held a property: 85 times in 23 scored samples. Now none is reported, and no other value is. Over all frames of those 23 samples, the drawing changes only in m815 (99.85 % → 99.84 % failing, content error 0.2623 → 0.2630) and m816 (62.96 % → 62.95 %); every other sample, and every other text sample measured (60 in all), draws the same to the fourth decimal.

## Scaled characters

A character style's horizontal and vertical scale (`horizontal_scale` and `vertical_scale` in the document's style) become the `horizontal-scale` and `vertical-scale` style keys ([scene format](scene-format.md#text)). The first belief was measured once against the stored layouts (the [composed-line cache](#the-composed-line-cache)) of 13 samples: m562, m571, m619, m620, m634, m639, m640, m641, m647, m651, m738, m769 and m809, imported with their manifest's fonts. The sweep does not check it yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| S1. A horizontal scale multiplies every advance and the tracking after it: a line is set as if at its size times the scale. | Set unscaled, the stored width over ours is exactly the scale for lines of one style, with or without tracking: m641's `NEW` (666 px, tracking 50, scale 0.93) is 1748.49 px stored against 1880.12 ours (0.9300), m640's `THE` 360.69 against 387.84, m620's `PRICE: $ 700.000.000` 657.83 against 707.36. Tracking kept unscaled would leave m641's `NEW` 1752.4 px wide. Set at the scaled size, ours is 1748.51. Over the 13 samples' texts, lines within the check's 0.25 px of their stored start, width and baseline go from 26 to 56 of 129, and whole texts from 20 to 30 of 83. | Every line of one scaled style whose font we have, in 9 samples |
| S2. A scale leaves the distance from one baseline to the next as it is: automatic leading stays a multiple of the unscaled size. | m640's two-line texts (182 px, scale 0.93) keep their stored baselines 0 and 143, and m641's four lines (52 px) keep 0, 46, 92 and 138. | 6 multi-line texts |

Other things we take without evidence:
- **Vertical scale.** Two scored samples hold one, m562 (1.04) and m651 (0.98), on texts of one line. The glyphs are drawn taller from their baseline, and the line's ascent grows with them. No reference shows it apart from other changes.
- **What else the line's other lines leave.** Lines that end in a space store a width that includes it, as for unscaled text (m619's `YOUR IMAGE `), which is open. Box text's first baseline, which looked about 141 px off in m620, was the check reading box text's stored lines in the layer's coordinates (B4) and our first line sitting a font ascent down ([box text's first baseline](#box-texts-first-baseline)); neither came from the scale.

Before, the import reported `scaled characters` 47 times in 12 scored samples and set them unscaled. Over all frames:

| Sample | Failing | Content error | Frames passing over the floor |
|---|---|---|---|
| m640 | 17.20 % → 10.08 % | 0.0892 → 0.0140 | 9 → 9 of 20 |
| m641 | 44.96 % → 29.36 % | 0.2737 → 0.1186 | 2 → 2 of 14 |
| m634 | 44.65 % → 40.80 % | 0.3452 → 0.2955 | 6 → 7 of 20 |
| m620 | 33.66 % → 32.97 % | 0.1892 → 0.1827 | 6 → 6 of 20 |
| m639 | 56.31 % → 64.50 % | 0.4172 → 0.4509 | 2 → 2 of 16 |
| m619, m647, m651, m769 | within 0.07 points | within 0.0005 | unchanged |
| m562, m738, m809 | unchanged | unchanged | unchanged |

m639's six stacked `CREATION` titles are skewed in the reference, which the scene does not draw yet. Set at their right width, their unskewed letters cover less of the reference's slanted ones than the wider letters did. Its stored layouts come closer (worst line 100.55 → 51.33 px).

## Box text's first baseline

Box text's first line sits below the box's top by the height of its font's lowercase `d` ([scene format](scene-format.md#text), `crates/nakkash-text/src/first.rs`). Before, it sat a font ascent down, so every box text was drawn low: by 0.31 em in Open Sans, whose ascent is 1.069 em and whose `d` is 0.760, and by 0.24 em in Lato. EffectCraft measured the rule on reference renders (case 818, `crates/text/src/layout.rs` and its tests); we take it and re-check it on the corpus's stored layouts ([composed-line cache](#the-composed-line-cache), B4). The sweep does not check these beliefs yet.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| F1. The first baseline sits the top of the face's `d` outline, in whole thousandths of an em, times the size written, below the box's top. | EffectCraft, case 818: 69.50 px for Times New Roman at 100 px and 71.60 for Arial, half that at 50 px. Our stored layouts, set in the manifest's fonts: of the 37 box texts of one style whose font we measured, 30 store a first baseline within 0.25 px of `d` × size (in m557, m558, m618, m622, m627, m628, m629, m796, m803 and m804; Lato, Montserrat, Open Sans, Playfair Display and Roboto) and none within 0.25 px of ascent × size; the other 7 are faux bold (F2). m622's `NEW CURATED CONTENT` (Open Sans Bold 70) stores 53.20, `d` × size 53.20, the ascent 74.82. | 30 of 37 box texts |
| F2. Faux bold lowers it by half the space it adds after each character, 13.5 thousandths of an em, added after the rounding. | Every faux bold box text off by more than 0.25 px under F1 is off by 0.0135 em: m624's and m808's `title` (Open Sans Bold 54) store 41.77 against `d` × size 41.04 and F2's 41.77, m813's and m624's Open Sans Regular 53 store 40.99 against F2's 41.00, m623's Open Sans Bold 31 23.98 against 23.98, m778's Roboto Black 143 109.18 against 109.18. | 7 faux bold box texts in 5 samples |
| F3. Of a first line of several styles, the tallest sets it. | EffectCraft takes the largest of the line's styles. No local box text's first line mixes sizes in a way the stored layouts tell apart. | Taken from EffectCraft |
| F4. A face whose `d` is missing, or shorter than 0.3 of its ascent, sits the line's ascent down, with vertical scale applied. | EffectCraft's guard for symbol and icon faces, whose `d` is not a lowercase ascender. No local box text is set in one. | Taken from EffectCraft |

Other things we take without evidence:
- **The size written.** The `d` is taken at the style's size, without its horizontal or vertical scale or small capitals, as EffectCraft takes it. m620's scaled Lato (horizontal scale 0.93) stores 31.21 at 42 px, `d` × size 31.21, so a horizontal scale does not move it; no box text is scaled upright.
- **Superscript.** EffectCraft measured that superscript keeps the line where normal text puts it. The scene has no superscript yet (the import reports it), so nothing here needs it.
- **Faux italic.** m557's and m558's Roboto at 20 px (faux italic) store 15.24 against `d` × size 15.00: within the check's 0.25 px, but 0.012 em more, which is open, perhaps the project's Roboto against the manifest's.
- **Faux bold's thickening.** F2 says the original thickens a glyph by 0.0135 em on each side; the renderer's faux bold stroke grows it by 1/64 of the size from 36 px, 0.0156 em. Not changed here.

Measured on the Linux render machine, before (development at d3c77df9) and after on the same machine, over all frames, on the 22 samples with box text. Four of them name system fonts by their paths on the reference machine and are not measured there: m557, m619, m791 and m809. Set in substituted fonts on that machine: m546, m558, m627, m629, m636 and m773.

| Sample | Failing | Content error | Frames passing over the floor |
|---|---|---|---|
| m808 | 72.89 % → 62.88 % | 0.2940 → 0.2155 | 1 → 1 of 14 |
| m813 | 72.01 % → 62.49 % | 0.2900 → 0.2574 | 1 → 1 of 14 |
| m618 | 19.27 % → 18.01 % | 0.0931 → 0.0839 | 1 → 1 of 20 |
| m620 | 32.97 % → 32.38 % | 0.1827 → 0.1770 | 6 → 6 of 20 |
| m636 | 62.85 % → 62.34 % | 0.3947 → 0.3846 | 4 → 4 of 13 |
| m803 | 97.28 % → 97.26 % | 0.1739 → 0.1672 | 0 → 0 of 20 |
| m624 | 71.82 % → 73.83 % | 0.4299 → 0.4107 | 1 → 1 of 20 |
| m622 | 77.01 % → 89.85 % | 0.3383 → 0.3623 | 1 → 1 of 20 |
| m546, m558, m623, m627, m628, m629, m773, m778, m796, m804 | within 0.1 points | within 0.0009 | unchanged |

Of the 92 texts in the 18 measured samples, 35 are now within 0.25 px of their stored layout, against 19 before; m622's, m623's, m624's, m778's, m796's, m803's and m808's box texts all are, and their worst lines go from hundreds of pixels to at most 1.01 px. m622 and m624 draw their titles in a solid colour the reference fills them with (the layer style `solidFill`, which the scene does not draw yet). Before, our white titles sat beside the reference's coloured ones; now they cover them, and every glyph still differs in colour. The measure's content shrinks to the glyphs, so its failing share rises while the layout is right: the error images show the doubled, offset titles of before as single ones. m624's content error falls.

## Ranges in parts

A range selector stores its range twice, in percent (`ADBE Text Percent Start`, `End`, `Offset`) and in parts (`ADBE Text Index Start`, `End`, `Offset`), and `ADBE Text Range Units` says which it uses. The `range` selector's `units` setting keeps the choice ([scene format](scene-format.md#text-animators)). The belief was measured once against the corpus's reference frames; the sweep does not check it yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| R1. Range units 2 take start, end and offset from the index properties, as numbers of parts; 1 takes them from the percent properties. Each selector reads only the triple its units name. | 10 selectors in 6 samples (m566, m795, m802, m815, m816, m839) use units 2. Each stores both triples, its percent triple at the full range (0, 100, 0), so read as percent they chose every part all the time. Read as parts: m566's `BOXED` and `titles` (start 50, end 0, offset 25, subtracting) now leave their letters in place, and its failing share over all frames goes from 81.66 % to 75.58 % (content error 0.2498 → 0.1643). m795, m802, m815 and m816, whose ranges sweep their letters from an offset of 29 down to -17 parts, each err less: 82.95 % → 82.80 %, 86.01 % → 85.93 %, 99.85 % → 99.84 % and 62.96 % → 62.76 %. Their letters also enter in a random order, which the scene does not draw yet. | 6 of 6 samples err less; m839's selector moves only after its reference ends |

What is left open:
- **Line breaks.** A part counts characters other than line breaks, as `char` counts for percent ranges. m802's `Wedding` and `Slideshow` (16 characters on two lines) end their range at 17, past the last character either way. No sample tells whether the original counts the break.
- **A triple left out.** Every local selector in parts stores all three index properties, so what a missing one defaults to is not known. The import then leaves the scene's own default.

## Tracking type

A text animator's `ADBE Text Track Type` says on which side of each character its tracking adds space. The scene adds it after each part ([scene format](scene-format.md#text-animators)) and has no other side. These beliefs were checked once, by hand, over every local sample.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| K1. The tracking type changes nothing while the animator's tracking amount is 0 all the time or left out. | 359 animators store a tracking type. Every one whose type is not 1 has a tracking amount of 0: m639, m640 and m641 (type 2) among the scored samples. The 200 animators whose tracking is ever not 0 all hold type 1, some of them as a single key (m574, m575, m779). | 359 of 359 |

What is left open:
- **Type 1.** Whether type 1, the one the corpus tracks with, adds its space after each part (as the scene draws it), splits it before and after, or adds it on both sides, is not settled. The readings differ by under 0.2 points of failing share over all frames of m566, m567, m570, m574, m575 and m748, and no reading is ahead on all six. At the pixels where they differ in five reference frames of m566, adding the space on both sides errs least (0.4127 against 0.4210 after, at 0.5 s). The text there is off by about 0.4 for other reasons, so this does not settle it either.

Before, the import reported `tracking before and after` 17 times in 6 scored samples: wherever the type was not 1 (all with no tracking), and wherever the type was keyed, even with one key at 1. Now it reports a type only where the animator tracks; no local sample does. A property keyed with one value throughout counts as that value for every row that reads a setting or a default.

## Blurred characters

An animator's blur (`ADBE Text Blur`) becomes the animator's `blur` ([scene format](scene-format.md#text-animators)), across and down apart. The corpus holds 16 in 9 scored samples, none animated and none under an expression: 114 or 113 both ways in m648, m760, m802, m815 and m816, 19 or 20 in m760 and m795, 5 in m826, 90 down only in m793, 0 in m565. In every one the selectors move the amount, so the blur runs out as each part settles. These beliefs were measured once with `nakkash fidelity` on those samples, over all frames. The sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| B1. The blur is drawn: each chosen part blurs by the blur times how strongly it is chosen. | Drawn with the `gaussian-blur` effect's blurriness against left out, the mean content error falls on 5 of the 8 samples with a blur above 0 and rises on none (m793, m795 and m826 hold to the fourth decimal): m802 0.1169 → 0.1163, m815 0.2623 → 0.2620, m816 0.0922 → 0.0916, m648 0.0482 → 0.0481, m760 0.0180 → 0.0179. | 8 samples |
| B2. The two numbers blur across and down apart. | m793's blur of 0 across and 90 down is the corpus's only one that differs; the score does not tell it from a blur both ways, the parts being small and blurred only while they enter. | Not measured apart |

Other things we take without evidence:
- **How far a unit blurs.** We take the blur in the unit of the `gaussian-blur` effect's blurriness (a standard deviation of 0.3 of it). Measured at 1, 1.667 and 3.333 times that, the mean content error keeps falling on the samples blurred by 113 (m815 0.2620, 0.2619, 0.2613; m816 0.0916, 0.0914, 0.0912), while the failing share rises on m816 (63.29 %, 63.41 %, 63.54 %), m793 and m826. Neither is decisive, so the unit is the effect's until a reference frame is measured at the pixels a blur alone moves.
- **What a blurred part is blurred with.** Each group of glyphs that shares a state is blurred in a buffer of its own, so neighbouring parts blurred alike do not bleed into one another's blur. The references do not show the difference at these sizes.

## Kerning

A character style's kerning (`kerning` in the document's style: metrics, optical or none) becomes the `kerning` style key ([scene format](scene-format.md#text)): metrics as `font`, none as `none`. Measured once against the stored layouts (the [composed-line cache](#the-composed-line-cache)) of the 11 samples that hold a kerning other than metrics, imported with their manifest's fonts. The sweep does not check it yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| N1. Without kerning, each character advances by its own width: the font's kerning pairs are not applied. | The corpus's one text without kerning, m604's `mixkit.co` (6 character styles in one text), stores a line 231.45 px wide. Set with the font's kerning it is 230.80 px, without it 231.45 px, its start within 0.01 px. | 1 text |
| N2. Optical kerning is not the font's kerning scaled: it respaces each pair by itself. | Set with the font's kerning, the lines of the texts that hold optical kerning store widths 0.95 to 1.01 times ours, a different factor on each line of one text: m713 0.956 to 1.004 (median 0.971), m714 0.951 to 1.000, m715 0.947 to 1.000, m716 0.964 to 1.009. No line of m713 to m716 falls within 0.25 px. | 84 character styles in 11 samples |
| N3. Under metric kerning (`kerning: "font"`), hard line endings (paragraph breaks and `\u{2028}` separators, excluding full-width justified lines and lines already ending in whitespace) kern their closing glyph against the font's space glyph ([D435](decisions/D435-a-paragraph-ends-kerned-with-its-break.md), [D524](decisions/D524-paragraph-end-glyphs-kern-against-space.md)). | 17 stored lines end in a character their font kerns with a space across exact-font samples (`m551`, `m552`, `m554`, `m557`, `m566`, `m618`, `m712`, `m737`, `m739`, `m802`, `m826`, `m837`), dropping from `dw +0.72..+6.00 px` (`ds -0.45..-2.10 px`) to `<= 0.0113 px` (`0.0581 px` on variable-font `Raleway[wght].ttf` at `wght=800`); single-frame renders drop `m712 f0003` full MAE `0.008734 -> 0.006545` (`mae_ch 0.0338 -> 0.0095`), `m740 f0008` `KEEP` band `mae_ch 0.4168 -> 0.1169`, `m618 f0018` `lorem-ipsum` `mae_ch 0.1255 -> 0.0482`, and `m566 f0006` `0.000331 -> 0.000330`. | 17 lines, 2026-12-31 |

Optical kerning therefore stays reported, now as `optical kerning (the font's kerning pairs are kept)`, and is set with the font's kerning, as before. A kerning the reader does not know is reported as `a kerning the scene does not have (the font's is kept)`; the corpus holds none. Over all frames, m604 and the 9 scored samples with optical kerning (m565, m595, m596, m647, m713, m714, m715, m716, m769) draw the same to the fourth decimal: `mixkit.co` moves by under 1 px.

## Skewed characters

An animator's skew and skew axis (`ADBE Text Skew`, `ADBE Text Skew Axis`) become the animator's `skew` and `skew-axis` ([scene format](scene-format.md#text-animators)). The corpus holds 17 of each in 5 scored samples (m752, m756, m791, m800, m805). All store 0, and only m756's two animators move theirs, by expressions whose bake gives a skew of 70 degrees and axes of -234 and 120 degrees. Measured once with `nakkash fidelity` on the five, over all frames. The sweep does not check it yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| W1. A positive skew along an axis of 0 leans a part's top forward, and the axis turns the slant with it. | Drawn this way, m756's mean content error goes 0.0985 → 0.0982 and its failing share 73.68 % → 73.67 %. With the lean the other way, the error goes 0.0985 → 0.0989. The other four samples draw the same to the fourth decimal. | 1 sample, 2 animators |
| W2. A project's skew axis turns the slant axis counter-clockwise: `R(−axis) · skewX(−tan skew) · R(axis)`, as the transform effect's shear does (SK1). `skew-axis` counts clockwise, so the import writes the opposite ([D520](decisions/D520-the-skew-axis-of-a-group-and-of-letters-stays-clockwise.md)). | Right angles (`0°` and `90°`) cannot tell the two conjugation senses apart; `m756`'s entrance (stored `−234°`) and exit (`+120°`) animators do. Local RGB content MAE (`max > 0.02`) before → after: `f0002` `0.09156 → 0.02809`, `f0003` `0.02684 → 0.02286`, `f0010` `0.08072 → 0.03000`; 11-frame mean `0.02979 → 0.01905`. Applying `R · slant(skew, axis) · S` (`0.02809 / 0.03000`) also beats `slant(skew, axis) · R · S` (`0.05591 / 0.05923`). | 1 sample, 2 animators |

Other things we take without evidence:
- **Order.** On `m756`, `R · slant(skew, axis) · S` beats `slant · R · S` (`0.02809 / 0.03000` vs `0.05591 / 0.05923`), confirming scale → slant → turn for text animators. Shape groups share the same transform order.
- **The limit.** The skew is held within -85 and 85 degrees, where its slant stays finite. No project holds more.

## Expression selectors

An expression selector (`ADBE Text Expressible Selector`) becomes a `parts` selector ([D64](decisions/D064-a-selector-may-choose-each-part-by-its-own-amount.md)): its amount's expression is evaluated once per part. These beliefs were measured once, by hand: two scenes are drawn at the reference's own times and compared with the reference only at the pixels where they differ. The sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| E1. `textIndex` counts the parts from 1, and `textTotal` is how many there are; the expression's amount, in percent, chooses its part. | Every part given the amount of the one before it, as an index from 0 would give: m554 errs 0.666 against 0.315 as baked (32,000 px), m805 0.390 against 0.094 (159,000 px). Against the selector left out, as before: m805 0.067 against 0.427 (424,000 px). | 2 samples |

What is left open:
- **One number.** An expression that gives one number, such as `if (textIndex == n) {100} else {0}`, chooses its part by it along every axis, as an open renderer reads it. The samples measured give two or three numbers, so this is taken without evidence.
- **Axes.** The amount holds three numbers. The scene takes the first for every value of one number (opacity, rotation, colours, tracking) and each axis its own for offsets and scales, as an open renderer does. On m618, whose keyed amounts run from `[100, 100, 100]` to `[-100, 0, 100]` under a position and an opacity, giving every value the second number errs less at the pixels it moves (0.205 against 0.224, base 0.208), and the first number everywhere much more (0.351). One sample does not settle it.
- **After other selectors.** In m619 and m809 the expression selector follows a range selector, whose choice it replaces and reads as `selectorValue`. These stay reported.
## Merging outlines

A merge paths group (`ADBE Vector Filter - Merge`) becomes a `merge` item ([D65](decisions/D065-a-merge-replaces-the-outlines-above-it-by-one.md)). The 14 corpus samples that use one hold 132 such groups. These beliefs were measured once, by hand: each variant is drawn from the same imported scene and compared with the reference frame only at the pixels where the variants differ (the mean of the largest channel difference, 0 to 255). The sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| M1. `ADBE Vector Merge Type` is 1 for merge, 2 add, 3 subtract, 4 intersect and 5 exclude intersections, the order of the editor's menu; a group that stores none has mode 1. | A menu property at its default is not stored: in the dumps of the 14 samples, `Fill Rule`, `Stroke Line Cap`, `Stroke Line Join`, `Star Type`, `Shape Direction` and `Composite Order` never store 1, while `Merge Type` stores 2 (3 times), 3 (56), 4 (30) and 5 (1), and never 1. m619's YouTube logos cut letters made by inner merges that store none: read as mode 1, the counter of the `o` errs by 6.3 at the 126 pixels the two readings change, read as 2 by 132.0 (frames 13 to 20). | 132 groups; 31 store none |
| M2. A merge takes every outline above it in its group, those of inner groups through their transforms; the paints listed before it, in its group or in those groups, no longer draw them. | m712's matte is two filled ellipse groups, a subtracting merge and a fill. With the fills above it drawing nothing, m712 fails on 4.73 % over all frames; with them drawing, on 13.64 %, as before merges were read. At frames 11 to 13, where the two differ, they err by 2.2 to 7.0 against 217.8 to 230.8. m817's cloud is 10 or 11 ellipse groups, each stroked and filled, then a merge that adds them, a stroke and a fill: frames 3 to 7 err by 14.5 to 21.8 against 41.2 to 110.4 where the inner strokes still draw. | 4 groups of m712, 3 of m817; m817's frame 2 errs by 26.1 against 22.8 |
| M3. The first outline is the one the others combine with: `subtract` keeps what the first covers and no later one does, `intersect` what all cover. | m712's ring keeps the first ellipse less the second (above). The intersecting merges of m594, m618 and m651 bring them closer: 79.62 % to 79.35 %, 20.56 % to 19.28 % and 97.00 % to 96.96 % failing over all frames. | 4 groups of m712, 30 intersections |

Other things we take without evidence:
- **How an outline is read.** Each outline a combining mode takes is read by the nonzero rule, whatever the fill after it says, and the result is simple contours, so the fill's rule no longer matters. This follows the open-source players that draw merges; no check against the corpus tells the two rules apart yet.
- **Trims.** No group of the corpus holds both a trim and a merge. A trim before a merge cuts what it takes, and one after cuts what it leaves, by list order like any modifier; the merged contours start where the boolean sweep starts them.
- **Exclude with more than two outlines.** The one exclusion of the corpus, m648's, has two outlines, and its reference is drawn by an extruding 3D renderer the scene does not have. With more, `exclude` combines in turn, so a point inside three outlines is kept; "the union less where they overlap" would drop it.
- **m631, m642 and m809.** m631's 38 half circles are an ellipse less a rectangle, but its reference shows other footage at those moments. m642 fills its merge with a gradient the scene does not draw yet. m809's merges change no pixel at the sampled frames.

## Round corners

A round corners group (`ADBE Vector Filter - RC`) becomes a `round-corners` item ([D66](decisions/D066-round-corners-cut-sharp-corners-back-along-their-sides.md)). The 3 corpus samples that use one, m548, m550 and m594, hold 17 such groups; the corners the measurements below cover all meet square. The beliefs were measured as those on merging outlines were: variants of one imported scene, compared with the reference at the pixels where they differ.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| R1. A group that stores no `ADBE Vector RoundCorner Radius` has radius 10. | m550's audio bars store none. Drawn with radius 10 they err by 22.7 to 24.9 at the 413 to 426 pixels the radius changes, with 0 by 61.2 to 65.9, with 5 by 49.4 to 52.7 and with 20 by 85.1 to 90.5 (frames 4 to 9). | 2 groups of m550 |
| R2. The stored radius cuts each square corner back by that many px along both sides, at most half of each side, and the cut points are joined by a quarter circle. | m548's bars store 4 and 10. As stored they err by 32.9 to 37.9 at the 494 to 533 pixels the radius changes, sharp by 50.1 to 53.0 and doubled by 60.4 to 74.5 (frames 5 to 12); at frame 4, on 136 pixels, doubled errs least (35.4 against 46.7), and the share of those pixels past 25 is lower sharp (49 to 51 %) than as stored (61 to 71 %). | 6 groups of m548 |

Other things we take without evidence:
- **Corners that do not meet square.** Every rounded corner measured here is a right angle, where cutting back by the radius and drawing a circle of that radius are the same. The scene cuts back by the radius whatever the angle, so a sharp corner gets a shorter arc than a circle of that radius would.
- **Which vertices count as corners.** Only a vertex with no handle on either side is rounded. m594 rounds the tip of a heart whose neighbours each have one handle; its hearts are not on screen at the sampled frames.
- **The handle length.** 0.5519 of the cut, against the 0.5523 a quarter circle needs: the two differ by less than a hundredth of a pixel at these radii.

## Anchor points

A layer's anchor point is where its own space is pinned to its position, and its children's positions are measured in that space. These beliefs were measured once, by hand, over the 198 corpus projects and their reference frames; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| A1. A layer with a source (a composition, footage, a solid or a null) stores its anchor point in fractions of its source's size, as it stores its masks; a layer without one (shape, text, camera) stores it in px. | The fixture `HamburgerArrow.aep` stores `[0.5, 0.5]` for a null over a 120 by 120 solid, and an export of the same project made through the host's scripting API reads `[60, 60]`. m650 stores `[0.5, 0.5]` on two nested nulls over 100 by 100 solids; read as px, its logo sits 98.5 and 99 px right and down of the reference and its text 49 and 50 px; read as fractions, the failing content falls from 3.16 % to 0.96 %. m640 stores `[6.12, 3.45]` on a null: as fractions, its frame moves onto the reference's (36.54 % to 17.20 % failing). Templates that drive such a null's anchor by an expression write `[50, 50]` over a stored `[0.5, 0.5]`: the same point. | 694 stored anchors on layers with a source, in 64 projects: none beyond 8.25 in x or y. 2,547 on layers without one: 2,434 beyond 10. |
| A2. A null that leaves its anchor out rests it at its top-left corner; another layer with a source, at its middle. | The null half: see the change of 2026-11-15 in the changelog (10 samples closer). The middle: 7,005 layers over compositions leave it out, and the corpus's passing samples draw them centred. | |

What is left open:
- **Depth.** A 3D layer with a source stores its anchor's depth too. Only one template family stores one that is not 0 (`Null 33`, `[-3.33, 8.25, -1.32]`, in m571 to m575, m779 and m783), so its unit is unmeasured; the import keeps the depth in px.


## Fractal types

A fractal noise effect's fractal type (`ADBE Fractal Noise-0001`) is a menu. The effect definition a project carries stores the menu's names in order, and separators take a code: `Basic`, a separator, three turbulent types, a separator, three dynamic types, a separator, then ten named types.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| F1. Codes 12 and 13 are the types the menu calls smeary and swirly. | The stored menu of a local template, counted with its separators; its codes 1, 3, 4 and 5 are the types the import already reads as basic and turbulent, which every corpus sample that uses them agrees with. | 1 template, 4 effects |
| F2. Both build octaves as basic noise does, and move each octave after the first by the noise before it: smeary drags detail across, swirly curls it. | Unmeasured. No corpus sample uses either type (m569 uses 16 and m591 uses 8, both still reported), so the displacement (a cell across for smeary, half a cell turning for swirly) is our model of what the names describe, not a measured one. | none |

## Distortions

Distortion effects keep no formula in the project, only their parameters. These beliefs say how each moves the layer's pixels. They were measured once, by hand, against the corpus's reference frames; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| D1. `ADBE Mirror` reflects across the line through its `Reflection Center` (`-0001`, a point in fractions of the layer's effect space) turned by its `Reflection Angle` (`-0002`, degrees clockwise). At 0° the line is upright, the left side stays and the right side shows it reflected; what falls outside the layer's box does not show. | m611 draws two spectra from 0.32 to 0.50 of its 1,080 px width, left of a centre stored as `[0.5, 0.5]`. Its reference frames 10 and 16 show their white from x = 338 to 741, centred on 539.5. Folding that ink about x = 540 leaves 0.42 and 0.38 of it unmatched, about 535 or 545 between 0.72 and 0.87. Had the right side stayed, which these layers leave empty, nothing would show. | 15 mirrors in m611, m612, m621 and m812. All store the centre `[0.5, 0.5]` and none stores an angle. |
| D2. `ADBE Polar Coordinates` with `Type of Conversion` 1 (the definition lists `Rect to Polar`, `Polar to Rect`, default 2) shows, at the point at angle φ counterclockwise from straight up of the layer's middle and `r` px from it, the layer φ/2π of the way across its box and √2·`r` px below its top. Each pixel goes `Interpolation` (`-0001`, a share from 0 to 1) of the way from itself towards that point. | m799 draws a spectrum along the middle row of a 1,920 by 1,080 solid and converts it at 0.806. Its reference ring (frame 12) is a circle of radius 381 px, between 377 and 389 px in every 10° away from its loud bands, about a point 49 px above the layer's middle, with the loud bands (x 520 to 910 in our drawing of the spectrum) as long spokes from 100° to 170° counterclockwise from up. We drew our spectrum through the belief and its variants and compared the ink with the reference's, outside the logo (overlap of both, each grown by 3 px, over either): √2·`r` overlaps 0.30, 1.3·`r` 0.15 and 1.5·`r` 0.23; columns running clockwise 0.09. The ring the belief draws has radius 382 px. | 1 effect, in m799. |
| D3. `CC RepeTile` grows the layer's box by `Expand Right`, `Left`, `Down` and `Up` (`-0001` to `-0004`, px of the layer) and fills what it adds with copies of the box, aligned with it. `Tiling` 1 (`Repeat`, the definition's default) copies it as it is. On a collapsed composition the box is that composition's canvas where it lands, not the canvas it draws into. | m583 scrolls the 443 by 44 composition `Text01_LT03` (`MIXKIT` bold, then thin) through a window, collapsed, expanding it 743 px right and 741 left. Reference frames 5 and 8 show the words repeating at the composition's width, through the layer's scale. With the composition's canvas as the box, our tiles show the same words in the same order and phase. With the canvas it draws into as the box, which the engine gave collapsed layers before, the tile is 1,920 px wide and the strip ends after one copy. | 1 collapsed layer (m583). The 12 other corpus samples that put a distortion on a collapsed layer (m565, m576 to m580, m591, m597, m598, m600, m601, m785) draw the same with the new box, to the fourth decimal, except m565 settled (0.1364 → 0.1365). |
| D4. `Tiling` 17 (`Brick`) shifts every other row of tiles by half a tile. The row of the box itself is not shifted. | m713 tiles the 230 by 120 composition `Line_Particle`, a dash, as bricks. In reference frame 4, the dashes away from the hexagon (pixels darker than 248) overlap ours by 0.938 (both, over either) with `brick`, and by 0.442 with `repeat` or `unfold`. | 7 brick tilings, in m549, m613, m713, m715 and m716. |
| D5. `Tiling` 11 (`None`) grows the box with nothing in it. | m587 to m590 name such an effect "Extend text box" and set it just before a beam that draws in the grown box. With text layers collapsed, `repeat-tile` establishing the tight ink box on unbounded layers, and `beam` capping its ends round, all four templates draw crisp padded callout boxes behind their text. | 9 in m587 to m590. |
| D6. `ADBE Optics Compensation` with `Reverse Lens Distortion` (`-0002`) on draws, at the point `r` px from its `View Center`, what the layer shows `r / √(1 + (r/f)²)` px from it on the same ray: it undoes a lens that draws a ray at angle φ from its axis f·sin φ from it, where a pinhole draws it f·tan φ away. The focal length f is the half span over tan(FOV/2), `Field Of View` (`-0001`) in degrees. | m802 bends a video with FOV 52.5, `FOV Orientation` 3 and `View Center` `[0.498, 1]`, keyed from 118.4 to 52.5 over its first second, on an adjustment layer over 1,920 by 1,080. Over reference frames 4 to 9 (1.5 to 4.0 s), against our unbent frames, both high-passed: we fitted the scale `r_read / r` per 60 px ring about the centre (1.00 near it, 0.97 at 570 px, 0.925 at 930, 0.905 at 1,050), then four lens forms with a free f. All four fit as well (mean error 0.0087 to 0.0088 against 0.0195 unbent), at f = 2,240 for the form above, 1,800 for f·φ, 1,920 for 2f·sin(φ/2) and 1,560 for 2f·tan(φ/2). Only the first lands on the f the stored values give, 1,101 / tan 26.25° = 2,233.5 (0.3 % off), with no free number. | 4 lenses in m802, all with the same values. |
| D7. The lens's axis is the `View Center` (`-0004`), a point of the layer's effect space. | In the fit of D6, the centre at the stored point (y 1,080) errs 0.0087, 1,040 or 1,120 0.0136 and 0.0143, the layer's middle 0.0214. | m802 |
| D8. `FOV Orientation` (`-0003`, `Horizontal`, `Vertical`, `Diagonal`, default 1) says which span of the layer's box the field of view covers: its width, its height or its diagonal, from one end to the other, so the half span is half of it. | m802's diagonal: half its 2,203 px diagonal gives the f that D6 holds to 0.3 %; the distance from its axis to the far corner, 1,447 px, would give 2,934. | m802; the width and height by analogy. |
| D9. `ADBE BEZMESH` stores its twelve points (`-0001` to `-0012`: the top-left vertex, the top side's two tangents, the right-top vertex, the right side's two, the bottom-right vertex, the bottom side's two from the right, the left-bottom vertex, the left side's two from the bottom) as positions in fractions of the layer's effect space, not as offsets from their vertices. The four sides are cubic curves from vertex to vertex through their two tangents. | The definition's defaults put each tangent a third of the way along its side, absolute in the box (`[0.3333, 0]`, `[0.6666, 0]`, `[1, 0.3333]`, ...), which leaves the layer as it is. m817 bends twelve rope layers by keying only the tangents of their top and bottom sides; drawn so, it fails on 25.39% → 22.84% of its content over all frames (content error 0.0307 → 0.0154). | 13 warps in m597 and m817. |

What is left open:
- **The angle.** No local sample turns the line, so the angle is taken clockwise, as the project's other angles turn, without a measurement. At 90° the bottom shows the top.
- **Where the mirrors are drawn.** The four samples draw their mirrors on audio spectra. m612 and m812 draw theirs along a mask ([E1](#effects-that-follow-a-mask)), and m611's reference shows a background and a title placement its imported frame does not, so mirroring moves their error little.
- **Polar interpolation.** The overlap peaks a little past the stored share: 0.297 at 0.81, 0.314 at 0.83 and 0.307 at 0.85. The ring's centre sits 49 px above the layer's middle in the reference and 64 px with the share as stored, which 0.85 would match. The scene takes the share as stored.
- **Polar coordinates on other shapes of layer.** One 16:9 layer cannot tell whether the radius scale follows the height, the width or neither: √2·`r` with the columns across the width is what it shows, and the scene takes that for every box.
- **Polar to rect** is taken as the inverse, unmeasured: no local sample uses it.
- **m799's dashes** are settled by [D197](decisions/D197-venetian-blinds-stand-upright-at-zero-from-the-box-centre.md): the blinds stand upright at 0°, so the ring breaks into spokes. **VB1 (`venetian-blinds` pixel origin and footprint filtering):** in `m774` (`text-1-comp`: `cx = 960`, `width = 10`, `completion = 0.9`, `direction = 360°`, `feather = 0`), the reference splits every 1 px visible stripe evenly across `x % 10 == 9` and `x % 10 == 0` instead of concentrating it on `x % 10 == 9`, and in `m736` (`blinds`: `cx = 960, cy = 540`, `width = 7`, `completion = 0.53`, `direction = -36°`), subtracting `0.5` from pixel centres aligns the 50% crossings with the reference within `0.02 px` while 2D box filtering softens diagonal hard edges ([D518](decisions/D518-venetian-blinds-align-to-integer-pixels-with-box-filtered-edges.md)). What stays open in `m736`: the reference still shows its 7 px stripes shallower than the scene draws them, likely from encoder softening or a weaker cut.
- **RepeTile unfold** (`Tiling` 4) is taken as every other column flipped across and every other row upside down, as `motion-tile` mirrors. Its two samples do not show it: m595 tiles on adjustment layers a few px wide, and m819 inside a matte.
- **The other 12 RepeTile tilings**, from `Checker Flip H` to `Slide`, are not set in any local project and are reported. So is `Blend Borders` (`-0006`) other than 0, which none sets.
- **m713's dashes** needed its `Fill` effect drawn opaque for D4: the project's fill colour stores alpha 0 (from a colour control) and the reference draws the dashes grey. The import now writes colours opaque ([C1](#colours)), and they show.
- **m583's text colour.** The reference draws the words white where the project's colour control stores black, so its error does not fall with the tiles.
- **The lens without reverse.** No local sample turns `Reverse Lens Distortion` off. The scene takes it as the inverse of D6: the point `r` px from the axis shows the layer's `r / √(1 − (r/f)²)` px out, and nothing from f out, where the lens would need rays at a right angle or wider.
- **The lens's width and height.** Only the diagonal is measured (D8). m567's and m735's lenses span the width, by default, and neither can be measured (below).
- **Resize** (`-0006`: `Off`, `Max 2X`, `Max 4X`, `Unlimited`, default 1) is taken as growing the layer's box to hold all the lens draws of it, but no more than twice or four times its width and height about its middle. No local reference shows a grown lens. `Unlimited` is reported: a lens whose field reaches a right angle from its axis draws its corners out to infinity.
- **`-0005`**, a checkbox the definition leaves unnamed and projects call Optimal Pixels, is set by no local project and is reported when on.
- **m735's lens** bends text for a quarter second at 10.4 s, between its reference frames; m567's is off.
- **The warp's inside.** The scene fills between the four sides by a Coons patch, which follows every side exactly; m817's ropes are a few px thick, so their references show the sides and not how the inside is filled.
- **Warp `Quality`** (`-0014`, 1 to 10, default 8) is taken as how finely the warp is cut into flat pieces, which only shows as facets at low values; the scene draws the warp smooth and ignores it. Every local warp sets 10.
- **Folds.** No local warp folds over itself; the scene shows the part nearer the bottom right on top.

## Radial blurs

`CC Radial Blur` and `ADBE Radial Blur` both become the `radial-blur` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)): a mean along rays out from a centre or rings round it. Their parameters by match name: `CC Radial Blur-0001` Type, a popup the definition lists as `Straight Zoom`, `Fading Zoom`, `Centered Zoom`, a separator, `Rotate`, `Scratch` and `Rotate Fading` (codes 1 to 7, the separator taking 4, default 6); `-0002` Amount, -250 to 250; `-0003` Quality, 10 to 100; `-0004` Center, an effect point. `ADBE Radial Blur-0001` Amount, 0 to 1,000 (default 10); `-0002` Center; `-0003` Type, `Spin` or `Zoom` (codes 1 and 2, default 1); `-0004` Antialiasing, `Low` or `High` (default 1); `-0005` a value-less control of the effect's own panel. The three corpus samples holding the first (m563, m565, m819) all use `Fading Zoom`; the one holding the second (m774) uses `Zoom`. `CC Radial Blur` keeps `edges` `transparent`: R1 was fitted that way, and nothing says its edges repeat.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| R1. `Fading Zoom` takes each pixel's mean along its ray back towards the centre, the pixels weighing from all at the pixel to none at the far end; with Amount 100 the stretch is about half the pixel's distance from the centre, so the scene's `amount` is Amount / 2. | m819 lays a copy of its title under itself with Amount 100 about the frame's middle and fades the copy to 0 at 3 s and back to 0.35 at 4 s. Its reference frame at 4 s less the one at 3 s is that copy's streaks alone, up to the moving background. We modelled the copy from the 3 s frame's title, drew the mean along each ray with stretches from 0.3 to 1.2 of the distance, flat, fading straight and fading squared, and fitted the streaks outside the title: the straight fade fits best at 0.5 (r² 0.311; 0.4 gives 0.289, 0.7 0.285, 0.85 0.251), and its fitted strength, 0.33, is the copy's opacity, 0.35. A flat stretch fits best at 0.4 (0.306), a squared fade at 0.7 (0.306): the fit tells the streaks' mean length better than the fade's shape. Drawn by the engine over the whole frame, the 0.5 s and 4 s frames fail on 65.1 % and 27.7 % of their content with a straight fade at 0.5, 69.6 % and 33.4 % flat at 0.4, 79.7 % and 55.3 % with a straight fade at 1, and 79.2 % and 33.3 % without the copy blurred. | 1 sample measured; m563 and m565 (Amount 2) draw no closer or farther. |
| R2. The streaks are smooth at Quality 50 and 62.8: no separate copies show along them. The scene takes the mean over the whole stretch, which more samples approach, and ignores Quality; it ignores the other blur's Antialiasing the same way. | m819's reference streaks (Quality 50) and m563's (62.8), seen at full size. | 2 samples |
| R3. `ADBE Radial Blur` reads the layer's edge pixels repeated where its samples fall outside the layer, rather than nothing: a flat layer stays flat and opaque up to its edges. The scene's `edges` `repeat` reads the frame's edge pixels there, as the other blurs' `repeat` does; for an adjustment layer over the frame, as in the one sample, they are the layer's. | EffectCraft measured the original on a flat grey 960 × 540 solid zoomed by 20 about (600, 300), which stays flat and opaque to its edges (case 713, `crates/effects/src/misc.rs`, `radial_blur_keeps_the_layer_edges_as_after_effects`), and on a full-frame horizontal ramp zoomed by 20 about its middle, whose middle row reads 2/255 at x = 2 and 253/255 at x = 1,917, opaque (case 829). Fading to nothing, the ramp's end pixels would be about half transparent. | EffectCraft's 2 cases; no corpus sample can tell (m774, below) |
| R4. The zoom's samples spread evenly over 1 ± s/2 of each pixel's distance from the centre, s = Amount / 100: the scene's `amount` is Amount, `stretch` `across`, `fade` `none`. | EffectCraft's model of the same two cases (`crates/raster/src/blur.rs`, `radial_blur_zoom_scale`). On the ramp of case 829 the scene draws 3.4/255 at x = 2 and 251.6/255 at x = 1,917, where the original drew 2 and 253: within 1.4 of a step. The one ramp point does not settle the weights: a straight fade over the same spread would draw 2.3 there, an even spread over half of it 1.8. | EffectCraft's case 829; m774 (below) |

Other things we take without evidence:
- **The other types.** `Straight Zoom` is taken as `Fading Zoom` without the fade, at the same scale; `Centered Zoom` as a stretch half either side of the pixel; `Rotate` as a spin half either side, and `Rotate Fading` as a fading spin behind the pixel, both with Amount / 2 as degrees. No corpus sample sets them. `Scratch` is a spin half either side at Amount × 1.5 degrees, measured on the Gradient Backgrounds help video ([D157](decisions/D157-cc-radial-blur-scratch-is-a-spin-and-settings-follow-their-expressions.md)).
- **Negative amounts and amounts past 200.** A negative Amount runs the stretch away from the centre, so the streaks run inwards; a zoom's stretch ends at the centre rather than crossing it.
- **The second blur's zoom in the corpus.** m774 applies `Zoom` to an adjustment layer whose result `CC Composite` (not drawn) puts back over its input, so its reference cannot tell the amount's scale, and any scale we tried drew farther from it: over its first four frames, 48.6 % failing undrawn, 56.4 % as a stretch half either side of 0.14 of the distance at Amount 55, 62.9 % at 0.28, 73.4 % at 0.55. The import reported that zoom and drew no blur for it until R3 and R4 were taken from EffectCraft's measurements; the import now draws it, Amount 55 at its keys as a spread of 0.55 half either side, edges repeated. Over all 20 frames the share failing holds at 49.94 % and the content error moves from 0.0505 to 0.0520: without `CC Composite` (Composite Original 13) the streaked copy replaces the text it should be laid over, so the sample cannot show whether the zoom is right. Repeating the edges is what kept the share from rising: at a spread of 0.55 the earlier transparent edges failed 73.4 % of the first four frames.
- **The second blur's spin.** `Spin` is taken as Amount degrees, half either side of the pixel, and its edges repeat as the zoom's do (R3): the same effect, unmeasured. No sample sets it.
- **Past Amount 200.** A zoom's spread would reach past the centre; the scene ends it at the centre, so the pixels spread evenly from the centre out to 1 + s/2 of the distance, as EffectCraft takes it. Unmeasured.

## Vector blur

`CC Vector Blur` becomes the `vector-blur` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters by match name: `-0001` Type, `Natural`, `Constant Length`, `Perpendicular`, `Direction Center`, `Direction Fading` (codes 1 to 5, default 1); `-0002` Amount, -500 to 500; `-0003` Angle Offset, degrees; `-0004` Ridge Smoothness, 0 to 100 (default 1); `-0005` Vector Map, a layer, its own when none; `-0006` Property, `Red`, `Green`, `Blue`, `Alpha`, `Luminance`, `Lightness`, `Hue`, `Saturation` (codes 1 to 8, default 6); `-0007` Map Softness, 0 to 500 (default 15). No corpus sample holds the effect, so nothing below is measured: the parameters are taken as their names and general image processing describe them, and checked on synthetic maps by the unit tests.

Taken without evidence:
- **The field.** The map's level, softened by Map Softness as a blurriness (a Gaussian of 0.3 of it), and its slope at every pixel; the slope softened again by Ridge Smoothness as a blurriness, so that along a ridge or a valley, where the slope points two ways, it shortens instead of flipping.
- **The streaks.** Straight through each pixel, turned Angle Offset clockwise from the slope: `Natural` both ways, Amount px long at the map's steepest slope and shorter where it is gentler; `Constant Length` always Amount px; `Perpendicular` across the slope; `Direction Center` behind the pixel only, down the slope; `Direction Fading` the same, fading. A streak is read a sample a px, at most 96.

## Lens blur

`ADBE Camera Lens Blur` becomes the `lens-blur` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters by match name: `-0001` Blur Radius, 0 to 500 (default 5); `-0003` Shape, `Triangle` to `Decagon` (codes 1 to 8, default 4, a hexagon); `-0004` Roundness, a percentage; `-0005` Aspect Ratio; `-0006` Rotation, degrees; `-0007` Diffraction Fringe, 0 to 500 (default 100); `-0010` the blur map's layer, `-0011` its channel (`Luminance`, `Red`, `Green`, `Blue`, `Alpha`), `-0012` its placement (`Center Map`, `Stretch Map to Fit`), `-0013` Blur Focal Distance, 0 to 1, `-0014` Invert Blur Map; `-0017` to `-0019` the highlights' Gain (default 0), Threshold and Saturation; `-0021` Edge Behavior, a checkbox, off by default; `-0022` an unnamed checkbox, on by default. `-0002`, `-0008`, `-0009`, `-0015`, `-0016` and `-0020` open and close groups. Seven corpus samples hold 30 lens blurs, all with the hexagon, Roundness 0, Rotation 0, Diffraction Fringe 100 and no gain; m817's set Aspect Ratio 1.06; m593's, m782's, m784's and m591's set Edge Behavior on and read a blur map.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| L1. Blur Radius is in px of the layer: the iris's corners lie that far from its middle. | m817 blurs its background clouds at 13. Over its frames at 2 to 3 s, its content fails on 32.52 % with the clouds sharp, 32.46 % at half the radius, 32.38 % at the radius and 32.54 % at one and a half times it. m795 blurs a background photograph at 34, whose reference shows another photograph, so its numbers barely tell: 84.30 % failing sharp, 84.29 % at half, 84.49 % at the radius, 84.78 % at one and a half times (content error 0.1808, 0.1777, 0.1745, 0.1717). | 2 samples, weakly |

Other things we take without evidence:
- **The iris.** A regular polygon with a corner straight up before Rotation turns it clockwise, its sides bowed towards the circle through its corners by Roundness, Aspect Ratio times as wide as it is high. No corpus sample shows a lone highlight, where the shape would show.
- **Edge Behavior.** On, the edge pixels repeat beyond the frame's edges, as the other blurs' `repeat`; off, nothing lies beyond them.
- **The blur map.** Each pixel spreads by the radius times how far its level of the map (from 1 when inverted) is from Blur Focal Distance; the map lies centred on the layer or stretched over it. Without a map every pixel spreads by the radius. m593, m782 and m784 read maps in their light-flare transitions, the radius keyed from 0 to 130 and back and the focal distance from 0 to 1 at the peak, but none of their scored frames moves with the blur drawn, so they do not tell the model; m591, which reads one too, is left out of the scoreboard.
- **Reported:** a gain on the highlights (with it, Threshold and Saturation, which only a gain uses), a Diffraction Fringe other than 100, and the unnamed `-0022` switched off. No sample shows what they change.

## What `sourceRectAtTime` reads

An expression reads the rectangle a layer's content covers, `{left, top, width, height}` in the layer's own space, by `sourceRectAtTime(t, includeExtents)`. The import measures it in the scene it writes, with the code that draws: the text set in its fonts, the shapes drawn (`nakkash_engine::measure_layouts`, `nakkash_scene::content_rects`). The sources disagree on what it is. The editor's expression reference takes a time (default the current one) and `includeExtents` (default false), which applies only to shape layers, whose bounds grow to take in their strokes, and to box text, which then gives its box. An open-source web player of exported animations measures the element it has drawn at the frame it is on (the browser's box of the text as rendered, animators and all), ignores both arguments, and does not measure shape layers at all (it answers a fixed 100 by 100); the community reference of that export format lists no arguments. These beliefs were measured once, by hand, against the corpus's reference frames, by setting the boxes our render draws beside the reference's; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| R1. Text covers the outlines of its glyphs: not the font's ascent and descent, nor the advance of a trailing space. Tracking counts where it moves glyphs. | m543 and m602 size chat bubbles to their text's rectangle and pad them by an offset of 23 px (which the scene does not draw yet). Each reference bubble is our rectangle plus 44 to 49 px both ways, with its centre within 1.5 px of ours, whatever its text: one-line bubbles whose words have a descender are 92 to 94 px tall in the reference, `Welcome to the Mixkit Crew!`, which has none, 85 px; ours 48 and 39. Ascent and descent would make every one-line bubble one height. m602's first bubble ends its text with a space: it comes out no wider against ours than its neighbour does (6 to 8 px narrower, against 5), where the space would add 12 px. Both samples set their text with tracking −10. | 33 bubbles in 10 frames of m543 and m602 |
| R2. Box text covers its words, not its box; `includeExtents` gives the box. | m624, m806, m808 and m813 frame callouts with the rectangle of text set in a box 2,086 by 1,034 px, m636 with one 1,864 by 362 and m778 centres its anchor on one 1,137 by 274: in every reference the frame hugs the words. None asks for extents. | 6 layers in 6 samples |
| R3. Animators change nothing but their tracking (R5): a character an animator moves or hides covers where it is set. | m586 sizes its box to its text at the current time while an animator reveals the text, each hidden character 100 px lower and transparent. At 1.0 s, when only `BOX` shows, and at 1.5 s, with `HERE` still hidden, the reference box spans the same 590 by 321 px as once all three lines show. Measured on the visible glyphs, the box would grow with the reveal; on the glyphs where the animator puts them, it would reach 100 px lower. | 1 layer, 9 frames |
| R5. An animator's tracking sets the text as the text's own does: each glyph covers where the tracking moves it along its line ([D237](decisions/D237-animator-tracking-widens-a-texts-rectangle.md)). | m624, m808 and m813 size a callout's underline to a title that tracks 4 px around each character through an animator. In every reference the underline runs the whole title. Without the animator's tracking it stopped 84 px short in m624 (21 gaps of 4 px); with it the line ends where the reference's does. m624's content error goes 0.1026 → 0.0864, m808's 0.0852 → 0.0588 and m813's 0.0638 → 0.0516. | 3 layers in 3 samples, 2026-12-19 |
| R4. Centring a layer's anchor on its rectangle centres its ink. | m748 centres its words' anchors on their rectangles: their ink's centre lies at y = 539.5 px in ours as in the reference (502 before, with the anchor kept). m778's title lies at (541.5, 884) in ours and (539.5, 883.5) in the reference (y 844 before). | 4 frames of m748, 1 of m778 |
| R6. Faux bold widens a text's rectangle on every side by twice its added character advance (0.054 of the run's size per side, [D521](decisions/D521-faux-bold-inflates-a-texts-content-rectangle.md)). | Measured against native 1080p frames with drawn glyphs within 0.25 px: at 54 px, m808's callout box is 6.10 px taller (`−3.03` / `+3.07`) and 4.63 px wider (`−3.01` / `+1.62`), m813's is 6.18 px taller (`−2.96` / `+3.22`) and 4.25 px wider (`−3.68` / `+0.57`), and m624's is 5.52 px wider (`−3.48` / `+2.04`); at 90 px, m633's pill is 10.01 px taller (`−5.02` / `+4.99`) and 5.54 px wider (`−2.85` / `+2.69`). Inflating each faux-bold glyph by `2 × FAUX_BOLD_TRACKING / 1000` (`0.054` per side, `±2.916 px` at 54 px and `±4.86 px` at 90 px) reduces full-frame error on all three scored samples and pill XOR on m633 by two-thirds. | 4 layers in 4 samples, 2026-12-30 |

What is left open:
- **Shapes and extents.** No local sample reads a shape layer's rectangle except m586 its own, in an expression that fails on `toComp` first, and none passes `includeExtents` true: of the 131 calls in the 241 local projects, 130 read text. A shape's rectangle covers its outlines where its groups put them, and with extents half each stroke's width, scaled by its groups, as the editor's reference says, unmeasured.
- **Other layers.** A layer with a source covers its source's box from the origin, as both sources say; no local sample reads one. A camera or a light is reported.
- **Empty text** covers an empty rectangle at the origin, unmeasured. So does text whose every glyph is a space.
- **A text stroke** is left out of the rectangle; the strokes of the local samples that read one are 1 px or less.
- **What the layout does not match.** The rectangle is our layout's; where it differs from the stored one ([the composed-line cache](#the-composed-line-cache)), the box differs with it. m602's white bubbles come out 5 to 8 px narrower in the reference than ours with the padding, its green ones within 3 px.
- **A property's own rectangle.** A layer whose content reads its own rectangle is measured with the expressions that wait drawn as the keys under them: what we take the original to read for a property while its own expression runs. m586 is the only such layer, and its expression fails first.
- **Horizontal faux-bold inflation at 90 px.** In m633 (90 px point text), the pill height grows by `+10.01 px` (`0.111 × 90`), matching `0.108 × 90 = 9.72 px`, while its width grows by `+5.54 px` (`0.062 × 90`). Symmetric `0.054` per side is retained until direct measurement separates horizontal from vertical expansion.

## Expanded outlines

Offset Paths (`ADBE Vector Filter - Offset`) becomes an `expand` item ([D68](decisions/D068-an-expansion-moves-outlines-out-by-an-amount.md)). Every one in the corpus grows a rectangle: 44 items in 10 samples, 40 of them storing an amount (23, 28, 45, 72 or 0) and nothing else, and 5 in m566 storing nothing. No local project of the 206 stores a line join, a miter limit, copies or a copy offset. These beliefs were measured once, by hand, on the reference frames; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| O1. A side moves out by the amount along its normal, so a rounded corner of radius `r` grows to `r + amount`. | m543 rounds its speech bubbles by 20 and grows them by 23. Fitting a circle to the left corners of the three whole blue bubbles of reference frame 13 gives radii 43.0, 41.5 and 43.5 px (rms 0.6, 0.7 and 1.2 px). | 3 bubbles of m543 |
| O2. The miter limit counts in amounts from the corner, as a stroke's counts in widths: at the default 4, a right-angled corner is mitred, square. | m624 grows its title bar, a sharp rectangle, by 28 under the default limit, and scales it by 0.93 by 0.11. The bar's rows in reference frames 3, 12, 16 and 20 all start at x = 2,503 or 2,504, its first and last ones too: square corners. A limit of 4 px, as one reading of the original's behaviour has it, would bevel them, cutting about 24 px from the first and last rows. | m624; m806, m808 and m813 use the same rig |
| O3. An Offset Paths that stores no amount grows by 10. | m566 stores none on its 5 items; the editor's default. | not measured: m566's boxes are sized by expressions the bake cannot run yet |

Other things we take without evidence:
- **Direction.** A positive amount moves a side to its left, so outward on a clockwise outline, and inward on a counterclockwise one. Every expanded outline in the corpus is a clockwise rectangle.
- **Space.** An expansion after a group grows that group's outlines in their own space, as a trim measures lengths. m624 grows a rectangle in a group whose scale animates, but its size and anchor come from expressions on the text's size, which the bake cannot run yet, so the frames cannot tell the two spaces apart.
- **Open outlines, crossing sides and copies.** No sample expands an open outline, a concave one, or makes copies. An open outline becomes the closed one around it, sides that cross are cut where they cross, and copy `k` moves `amount · (k + copy-offset)`.
- **The default match names** of the line join (`ADBE Vector Offset Line Join`), miter limit (`… Miter Limit`), copies (`… Copies`) and copy offset (`… Copy Offset`), which no local project stores.

## What expressions read

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| X1. An expression reads a 2D layer's anchor point, position and scale as two components, though the project stores three; a 3D layer's, a camera's and a light's as three. | A gaming lower-third family (m571 to m575, m739, m783) sizes its logo with a rig on a 2D null: its parent's scale expression gives `[thisComp.width, thisComp.height]`, two components, and the child divides each component of its own scale by its parent's, `for (i = 0; i < s.length; i++)`. With three components the third is `NaN` and the original would show an error; with two the logo's world scale is 2 by 2, and the logo lies on the reference's: m783 1.72 % → 0.93 % failing, m571 7.40 % → 1.85 %, m573 9.17 % → 1.78 %. | Over 42 corpus samples under 25 % failing, 5 draw closer and none farther. |
| X2. A fixed-point or floating-point effect slider whose `pard` display flag has bit 0 set (`0x92` for control type 2, `0x7E` for control type 10) evaluates expressions in percent: `0..1` storage scales by 100 and `0..255` storage scales by 100/255 ([D323](decisions/D323-percent-effect-sliders-evaluate-expressions-in-percent.md)). | All 4,829 fixed-point `pard` chunks in the corpus and fixtures are at least 148 bytes (`0x94`). `m556`'s `ADBE Drop Shadow-0002` reads a `0..100` slider (`Glow Opacity = 75`); at `75/255 = 0.294` the outer ring halo is less than half the reference's blue channel (20.6 vs 51.6 at `r = 690..700`), whereas at `75/100 = 0.75` it matches within rounding (52.5 vs 51.6; `all content_error 0.0159 → 0.0111`, `settled 0.0203 → 0.0145`, `failing 50.74% → 41.61%`, `1 → 2/10` frames passing). `m757`'s `ADBE Fill-0005` reads a `0..100` slider (`overlay opacity = 100`) and stops clamping all 152 frames. | Pending full corpus run on D323. |

## Beams

`ADBE Laser` becomes the `beam` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters by match name: `-0001` Starting Point and `-0002` Ending Point, effect points like any other; `-0003` Length and `-0004` Time, fractions from 0 to 1 (the definition's sliders, defaults 0.25 and 0.5); `-0005` and `-0006` the thickness at the start and at the end, in px; `-0007` Softness, 0 to 1; `-0008` Inside and `-0009` Outside Color; `-0010` 3D Perspective (on by default) and `-0011` Composite On Original (off by default), two checkboxes the definition leaves unnamed, told apart by their defaults and by m587 to m590, whose projects name `-0010` "3D Perspective". 20 local samples hold 101 lasers; the beliefs were measured once, by hand, against the references of the 11 that draw one. m622, m624, m808 and m813 are 3840 by 2160 compositions measured against 1080p previews scaled up, so lines a few px thick come out wider and softer in the reference.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| B1. The beam's front is `time × (1 + length)` of the way from the start to the end point, and its back is `length` behind the front, both kept to the line. With Length 1, Time 0 draws nothing, 0.5 the whole line, and 1 nothing again. | The call-outs of m622, m623, m624, m806, m808, m813 and m848 key Time from 0 to 0.5 with Length 1, and the corpus's static rigs (m571 to m575, m625, m779, m783) leave Time at its default of 0.5 with Length 1. Both make sense only if 0.5 draws the whole line. m622's underline runs from (2612, 1480) to (3544, 1480). Settled, the reference draws it from x 2598 to 3546 and we draw it from 2599 to 3543. Read with the front at `time` of the line, it would stop at 3078. m586 to m590 key Time from 1 down to 0.5; m589's settled reference draws the whole line from the text box to the dot, as we do. | 11 samples drawing a laser |
| B2. A laser draws in place of its layer: its solid does not show. | m589 and m622 put their lasers on white 1920 by 1080 or 3840 by 2160 solids; their references are dark around the lines. | 11 samples |
| B3. The thickness is in px of the layer. | m622's lines, 4 px by their controls, are 4.0 px wide drawn so against 4.4 px in the reference, measured across the diagonal line as the light summed over 15 rows. The 0.4 px is in line with the blur that scaling up the 1080p reference adds. | 1 sample |

Other things we take without evidence:
- **Length below 1 and round caps.** `ADBE Laser` caps both ends with semicircles of radius `thickness / 2`, matching m622 (`2598`..`3546` vs `2612`..`3544` endpoints) and the `Text Box` lasers (`length` `0.5`, `thickness` `3000`) of m587 to m590, which fill the `repeat-tile`-expanded text box cleanly behind `composite-original` once flat text layers collapse and `repeat-tile` bounds drawn ink ([D172](decisions/D172-text-layers-collapse-their-effects-and-repeat-tile-grows-their-ink-box.md)).
- **Softness and colours.** Every local laser has Softness 0 and the same inside and outside colour, after expressions. The scene fades the edges and blends from the inside to the outside colour as the audio effects, which share the parameters, do.
- **Unequal thicknesses.** Every local laser draws the same thickness at both ends after expressions; the scene runs it straight from one to the other along the line.
- **3D Perspective and Composite On Original.** No sample shows what 3D Perspective changes; the scene draws the beam flat and reports a laser that turns it off. No sample turns on Composite On Original; the scene keeps the layer under the beam when it is on.

## Glows

`ADBE Glo2` becomes `glow`. Its light is the layer's colours past the threshold, blurred and scaled by the intensity; these beliefs say how that light meets the layer. They were measured once, by hand, against the corpus's reference frames; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| G1. `Glow Operation` (`-0006`) is a menu of 25 choices whose codes count from 1 in the order the effect's definition stores them (`pdnm` beside the parameter's `pard`), with no separators: 1 none, 2 normal, 3 add (the default), 4 multiply, 5 dissolve, 6 screen, 7 overlay, 8 soft light, 9 hard light, 10 darken, 11 lighten, 12 difference, 13 hue, 14 saturation, 15 colour, 16 luminosity, 17 colour dodge, 18 colour burn, 19 exclusion, 20 and 21 stencil by alpha and by luma, 22 and 23 silhouette by alpha and by luma, 24 a premultiplied over, 25 alpha add. | The 33 local projects that define the effect store the same list. The 4 glows of m774 hold 6; as screen its content error falls 0.0490 → 0.0475 over all frames, the light no longer brightening the opaque layers it covers past what screen allows. | 33 definitions, 14 glows that set an operation |
| G2. `Composite Original` (`-0005`, `On Top`, `Behind`, `None`, default 2) says where the layer goes against its light: behind it, the light is laid over the layer by the operation (`with-original`); on top, the layer over the light (`behind-original`); none, the light alone (`glow-only`). | The names of the parameter and its choices; the default with the default operation, add, is the glow every corpus sample draws. m632's 10 glows use normal behind their layer and recolour it with a fill after, so only their alpha shows; it does not tell the two orders apart (both orders drew the same to the fourth decimal; 0.0974 against 0.0968 as add). | 33 definitions; no local glow sets `-0005` |
| G3. The threshold is held against the Rec. 709 luma of the straight colour (0.2126, 0.7152, 0.0722). | On the 24 scored samples that glow, measured on 2026-11-20 against five measures: Rec. 709 lowers failing content on m632 (78.15 % → 58.05 %), m786 (85.55 % → 81.32 %), m826 (25.44 % → 23.93 %) and m798 (18.87 % → 18.31 %), and moves no other sample past 0.1 points (m760 +0.08 at the same error). The largest channel and each channel alone lower m632 further (to 45.16 %) but raise m826 by 20 points and m819 by 3; each channel's excess over the threshold, normalised or not, raises m826 by 9 to 15 points. | 24 samples, 5 measures |

Other things we take without evidence:
- **The operations no sample uses.** Every operation but add, normal and screen is taken from its name: the blend modes blend as the layer blend modes of those names do, and the others as [compositing inside an effect](scene-format.md#shapes-masks-effects-and-compositions) describes them. Dissolve scatters by our own fixed pattern, so its pixels are not the original's.
- **None (code 1)** is reported: whether a glow combined by no operation draws its layer, its light, or both is not shown by any sample.
- **The original on top** with an operation other than add and screen, which give the same either way round: no sample sets it.

## Solid composites

`ADBE Solid Composite` becomes `solid-composite`. Its parameters by match name: `-0001` Source Opacity and `-0003` Opacity, sliders from 0 to 100 (default 100) that the scene takes as shares; `-0002` Color (default white); `-0004` Blending Mode. The beliefs were measured once, by hand, against the corpus's reference frames; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| S1. `Blending Mode` is a menu whose codes count from 1 in the order the effect's definition stores it, each separator (`(-`) taking a code: 1 normal (the default), 3 add, 4 multiply, 5 screen, 6 overlay, 7 soft light, 8 hard light, 10 colour dodge, 11 colour burn, 13 darken, 14 lighten, 15 difference, 16 exclusion, 18 hue, 19 saturation, 20 colour, 21 luminosity. | The 4 local projects that define the effect store the same 21 entries. m568 holds 5, which as screen over its white solid draws its title white, as its reference does. | 4 definitions, 1 mode set |
| S2. The effect lays the layer, at the source opacity, over a solid of the colour at the opacity by the blending mode, and the solid fills the layer's box: where the layer is clear the solid shows. | m568's particle composition, matted by its title, is clear where the title is until the effect fills it: its reference shows 53,873 bright px in the title at 3.5 s, the scene drew 4 before and draws 38,904 now, 13,802 of them where the reference's are; the title's font is substituted, so its letters do not land where the reference's do. m830 and m840 set the solid's opacity to 0 and fade the layer by its source opacity: m830 errs 0.0155 → 0.0146 over all frames, m840 holds 0.0043 (2.92 % → 2.89 % failing). | 4 samples, 9 effects |

Other things we take without evidence:
- **The modes no sample uses** blend as compositing inside an effect describes them ([scene format](scene-format.md#shapes-masks-effects-and-compositions)).
- **The colour's alpha** changes nothing ([C1](#colours)); the opacity is the solid's.
- **m591** puts a black solid composite on the adjustment layers of six transitions whose photo placeholders the reference fills with photos the project does not have. With nothing in the placeholders, the black now covers what showed through them: 0.1071 → 0.1662 over all frames, on a sample excluded from the score for those photos.

## Speed along a motion path

A point's keys hold one ease along its motion path: a speed in px a second and an influence, the share of the span its handle reaches over. The import cuts the reach to the path ([D436](decisions/D436-an-imported-point-does-not-leave-its-path.md)). Measured by hand; the sweep does not check it.

| Belief | Evidence | Held, 2026-12-27 |
|---|---|---|
| SP1. A handle whose speed over its reach would cover more than the whole path is shortened, keeping its speed, until it covers just the path. | m544, frame 5 (2.002 s): four panels move 1,093 px, leaving at rest with an influence of 54 % and arriving at 5,634 px a second with one of 100 %. Three take 0.367 s and are 0.364, 0.636 and 0.909 through; one takes 0.267 s and is 0.750 through. The shares of the way their edges show, and what the rule gives: 0.0302 and 0.0301, 0.3142 and 0.3142, 0.8269 and 0.8268, 0.6388 and 0.6388. With the whole reach: -0.180, 0.307, 0.828 and 0.647. No single shorter influence fits both durations. | 4 moves in m544 |

## Grid lines

Grid (`ADBE Grid`) draws lines around the cells its Anchor and Corner span. The import writes them as the original draws them, so `border` in a scene is the lines' width. Measured by hand against the references; the sweep does not check it.

| Belief | Evidence | Held, 2026-12-27 |
|---|---|---|
| GR1. A line is 1 px thinner than Border says, about the middle of the px its point names: a line at `c` with a border of `b` covers the px whose index is less than `b / 2` from `c`, the outermost by the part that is left. | m788, border 12, lines at rows 192, 384 and 576: over four frames each covers 11 rows, 187 to 197, 379 to 389 and 571 to 581, and sums to 10.8 rows of full strength. m750 and m751, border 2 every 2 px, read as a displacement map: every other row moves one way and the rest the other, all the way, where lines of 2 px would cover every row and lines of 1 px about the edge between two rows would half cover both. | 3 samples |

## Generator blending modes

4-Color Gradient (`-0014`), Grid (`-0014`) and Fractal Noise (`-0030`) each have a Blending Mode menu that lays what they draw over their layer. The import reads it by the generator's own menu.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| N1. Each generator's codes count from 1 in the order its definition stores its menu, each separator (`(-`) taking a code, and the menus differ. 4-Color Gradient: 1 none, 2 normal, 4 add, 5 multiply, 6 screen, 7 overlay, 8 soft light, 9 hard light, 11 colour dodge, 12 colour burn, 14 darken, 15 lighten, 16 difference, 17 exclusion, 19 hue, 20 saturation, 21 colour, 22 luminosity. Fractal Noise: the same up to 20, then 21 luminosity, its menu having no colour mode. Grid: 1 none, 2 normal, 3 stencil alpha, then the 4-Color Gradient's from 5, one code later. | The definitions in the local projects: 11 projects define 4-Color Gradient, 21 Fractal Noise and 17 Grid with these menus, each the same within its effect. None (1) and normal (2) are the replace and over the scene drew before. m771's fractal noise holds 6, screen; it draws into a hidden composition that no effect the scene draws reads yet, so its error holds at 0.0721. | 49 definitions, 1 mode beyond normal |

Other things we take without evidence:
- **The modes no sample uses** blend as compositing inside an effect describes them, the generator's colour at its opacity over the layer's: no local sample sets another mode than none, normal and m771's screen.

## Grid

The project's grid generator becomes the `grid` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)); its match names are in the import's rows (`ADBE Grid`).

| Belief | Evidence | Held, 2026-12-28 |
|---|---|---|
| G1. Grid lines centre on integer `anchor` pixels (evaluating `(at - 0.5) - anchor` at pixel centres) with effective width `border - 1` for `border >= 2` (`border / 2` below 2, 0 at 0), box-filtered over each pixel's layer footprint and combined by union at intersections. | `m750` `stripes-map-04` and `m751` `stripes-map-04` (`anchor = [-4.625, 1]`, `corner = [1960, 3]`, `border = 2`) alternate 1 px stripes on odd and even rows in the references (`f0004` in `m750`, `f0001` and `f0011` in `m751`) rather than filling solid white. `m750` `stripes-map-05` (`step.y = 6`, `border = 4`) gives 3 px white / 3 px black bands. `m788` `white-solid-2` (`anchor.y = 960`, `step.y = 192`, `border = 12`) has horizontal luma-channel centroids at the integer anchor rows (`y0 + 0.005` mean across six clean lines in `f0007`) and integrated widths of `10.7–11.1 px` (`border - 1 = 11`). | 3 samples, 4 grids |

## Wipes

The project's linear wipe becomes the `linear-wipe` effect and its iris wipe the `iris-wipe` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)); their match names are in the import's rows. The linear wipe's parameters, by the suffix of their match names: `-0001` completion, a slider from 0 to 100 (percent, default 0); `-0002` the angle in degrees (default 90); `-0003` the feather in px (0 to 32,000). The iris wipe's: `-0001` its centre (an effect point, default the layer's middle); `-0002` its count of points, a slider from 6 to 32 whose stored default (3) lies below its own least; `-0003` the outer radius and `-0005` the inner radius in px (0 to 2,000); `-0004` a checkbox, off by default, that turns the inner radius on; `-0006` the rotation in degrees; `-0007` the feather in px (0 to 1,000). Four local samples hold 43 linear wipes; none holds an iris wipe. The beliefs were measured once, by hand, against the references; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| W1. A linear wipe hides the layer from the side its angle points away from: the angle turns clockwise from straight up, so at 90° the left of the box goes first, at 0° the bottom, at 180° the top. Completion 0 shows the whole box and 1 hides it. | m592 reveals and hides its panels with pairs of wipes at 0° and 180°, 45° and −135°, −45° and 135°, and 90° and −90°, keyed over its first 1.8 s. Read this way, it fails on 34.67 % → 16.02 % of its content over all frames (content error 0.0432 → 0.0174) and passes 3 → 4 of its 20 frames. Read with every angle turned half a turn, it fails on 20.26 % (0.0309). m790 holds one at 45 % and −39°: 11.76 % → 11.55 %, against 11.97 % turned. | 2 samples, 37 wipes |

Other things we take without evidence:
- **The linear wipe's feather.** The edge fades over the feather, centred on it, and its travel runs from a feather's half before the box to a half past it, so 0 still shows the whole box and 1 hides it. m589 (a feather of 100) and m614 (1) lay their designs over stock footage the projects do not have; m589's content error moves 0.3141 → 0.3037 and m614's not at all.
- **The box of a layer without one.** A shape or text layer wipes across the frame's box seen from the layer, as the other effects that read a box do; in the original its box is its composition's size.
- **The iris wipe.** No local sample holds one, so its whole model is taken without a reference: a hole about the centre (the layer shows outside it, as a wipe that opens), a polygon of as many corners as its count of points, rounded, the first straight up; with the inner radius on, every other corner at the inner radius, a star with half as many tips, which is why the count starts at 6 (a three-pointed star); the rotation clockwise; the feather fading inwards from the outline, so a radius of 0 hides nothing, as a completion of 0 does. A count the project leaves out is taken as 6, the least the slider allows, not the 3 it stores.

- **The radial wipe's feather.** It fades over the feather centred on each edge, as the linear wipe's does, measured to the edge's ray from the centre; no local sample sets one ([D234](decisions/D234-a-radial-wipe-hides-a-wedge-that-opens-about-a-point.md)).

The project's radial wipe becomes the `radial-wipe` effect ([D234](decisions/D234-a-radial-wipe-hides-a-wedge-that-opens-about-a-point.md)). Its parameter table, by suffix: `-0001` the transition completion (percent), `-0002` the start angle, `-0003` the wipe centre (an effect point, default the layer's middle), `-0004` the way it turns, a popup `Clockwise|Counterclockwise|Both` from 1, `-0005` the feather. m572 and m575 hide stacked full-frame colour layers with anticlockwise wipes about the frame's middle; read so, m572 fails on 1.10 % where drawn, and read clockwise on 6.88 %.

## Effects that draw in place of their layer

Some generators draw something sparse of their own, particles, stars, a beam, from their layer and keep none of its pixels. While the scene cannot draw one, the import draws its layer as nothing, rather than the solid the effect covers: the `Policy::InPlace` effects of the import's policy table, reported as unsupported with the layer. Generators that fill their layer (gradients, noise, cells) keep their solid as the nearer stand-in, and effects that draw over their layer's pixels (a lens flare) keep them. The beliefs were measured once, by hand, against the reference frames; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| P1. `CC Star Burst` draws its stars in place of its layer: no pixel of the layer itself shows, whatever its colour and opacity. | m827, m845 and m846 lay `Skyback`, a white 3840 by 2160 solid at 40 % opacity holding only Star Burst, over `Sky`, a navy ramp. The references' background is (0.020 to 0.024, 0.035, 0.059 to 0.063) in m827's frames 1, 11 and 20; drawing the solid gives (0.416, 0.420, 0.439) there, drawing nothing (0.024, 0.035, 0.063). m774's `stars basckground` is an opaque white 1920 by 1080 solid with Star Burst first; its reference is black behind the title at 5 s and 9.5 s, where the solid drew the frame white. | 4 samples, every one holding the effect |
| P2. What follows such an effect works on what it draws, so it goes with it. | m774's stars layer runs `CC Light Burst 2.5`, `ADBE Matte Choker` and `CC Toner` after Star Burst; m563 runs Light Burst after `CC Particle Systems II`. Light Burst streaks what is drawn before it, a filter, not a generator: drawn as nothing with the stars, m774's frame at 5 s errs by 0.069 a channel against 0.921 with the solid. | 2 samples |

Other things we take without evidence:
- **The other `InPlace` effects.** `ADBE AudWave`, `CC Particle World`, `tc Particular` and `tc Form` draw on a transparent layer by default, as their documentation says. Nine samples hold Particle World; their references were not compared one by one. `ADBE Laser`, which was one of them, is now drawn: see [Beams](#beams).
- **A composite-on-original switch.** Several of these effects can keep their layer's pixels under what they draw. No local sample turns one on; a project that does draws nothing where it should draw its layer.

## Inverted fills

`ADBE Fill` turns what its layer draws one colour. Its `Invert` checkbox (`ADBE Fill-0006`) becomes the fill effect's `inverted` setting ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Two local samples turn it on, both with no mask chosen (`Fill Mask` 0) and full opacity. The belief was measured once, by hand, against their reference frames; the sweep does not check it.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| F1. Inverted, with no mask chosen, the fill takes the layer's transparency as its coverage within the layer's box: it fills where the layer draws nothing and clears where it draws. Where the layer is opaque, nothing shows. Per premultiplied pixel, the colour at `1 − a`, mixed with the layer by the fill's opacity. | m651 lays `White Solid 1`, an opaque 3840 by 2160 solid with an inverted fill of the default red, under its player interface. The reference is black behind the interface (mean 0.005 a channel at 3.5 s and 7 s), not white (the solid kept) or red (the fill drawn as it is, our frame at 3.5 s half red). m649's `Adjustment Layer 1`, an adjustment layer at the bottom of its composition with an inverted white fill, has nothing below it, so it adjusts a transparent frame. Its reference is white from the first frame. Read this way, m649's frames at 0 s, 3 s and 5.5 s differ from the reference by 0.0000, 0.0009 and 0.0023 a channel, and m651's at 3.5 s and 7 s by 0.0010 and 0.0009. Read as a fill that leaves the layer as it is, both stay as far off as before (black for m649, white for m651). | 2 samples, every one holding an inverted fill |

Other things we take without evidence:
- **Partial alpha and opacity.** Both samples fill fully transparent or fully opaque pixels at full opacity. The mix at an edge's partial alpha and below full opacity follows the plain fill's.
- **Layers without a box.** A shape or text layer has no box in the scene, so its inverted fill covers the whole frame. Its box in the original is the composition's size, in the layer's own coordinates; no sample shows where they differ.
- **Masks.** `Fill Mask` and `All Masks` are still only read at their defaults; an inverted fill of a chosen mask is reported, as before.

## Found edges

`ADBE Find Edges` becomes the `find-edges` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters: `-0001`, a checkbox the definition leaves unnamed and projects call Invert, off by default, and `-0002` Blend With Original, a share from 0 to 1. The belief was checked once, by eye, against reference frames; the sweep does not check it.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| G1. With Invert on, the edges are light lines on a dark ground; off, dark lines on a light ground. | m616 eases Blend With Original from 0 to 1 over its first 1.5 s on inverted edges of its footage. Its reference frame 2 (0.5 s), while the edges still dominate, is dark, with light lines along the footage's edges; dark lines on white would leave it mostly white. | 7 inverted edge effects in m616 and m771. |

Other things we take without evidence:
- **The operator.** The scene takes each colour channel's Sobel slope over the 3×3 frame pixels, scaled so a step from 0 to 1 gives 1, and caps it at 1. m616 draws its edges on stock footage its project does not have and m771 on a hidden map whose reference shows other photos, so neither can measure the operator's size or strength.
- **Transparent layers.** The slope is taken on colour times alpha, so an opaque shape on nothing has edges along its outline, and alpha stays as it was.

## Bevels

`ADBE Bevel Alpha` becomes the `bevel` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters, by the definition: `-0001` Edge Thickness (px, 0 to 200, default 2), `-0002` Light Angle (degrees, default -60), `-0003` Light Color (white) and `-0004` Light Intensity (0 to 1, default 0.4). None of the beliefs below is measured; they are what the scene takes, so the next sample that shows a strong bevel can test them.

Other things we take without evidence:
- **The angle.** The light comes from the angle clockwise from straight up, as the project's other angles turn, so the default -60 lights the upper left.
- **The surface.** It rises straight from the outline, where alpha crosses one half, to the thickness in, and is flat beyond; a slope goes towards the light's colour, or towards black facing away, by the intensity times how squarely it faces the light. m790's one bevel is 44 px thick at intensity 0.1 on a logo its reference also bends and lenses with effects the scene does not draw, so it cannot tell the profile or the strength; drawn so, its content error falls a little, 0.0525 → 0.0520 over all frames.
- **The layer's box.** The outline is where alpha falls, and the frame's edge is not one: a layer filling the frame is not bevelled along it.

## Contour strokes

`APC Vegas` becomes the `contour-strokes` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters by match name, as the definition lists and names them: `-0052` Stroke (`Image Contours`, `Mask/Path`), `-0002` Input Layer, `-0006` If Layer Sizes Differ, `-0010` Channel (`Intensity` to `Value`, nine), `-0012` Threshold (0 to 255, default 127), `-0014` Pre-Blur, `-0016` Tolerance, `-0044` Render (`All Contours`, `Selected Contour`), `-0046` Selected Contour, `-0048` Shorter Contours Have (`Same Number of Segments`, `Fewer Segments`), `-0050` Path, `-0028` Segments, `-0024` Length, `-0026` Segment Distribution (`Bunched`, `Even`, default 2), `-0030` Rotation, `-0032` Random Phase, `-0034` Random Seed, `-0008` Blend Mode (`Transparent`, `Over`, `Under`, `Stencil`, default 2), `-0018` Color, `-0020` Width, `-0022` Hardness, `-0036` Start, `-0038` Mid-point, `-0042` End Opacity and `-0040` Mid-point Position. `-0027`, `-0033`, `-0049`, `-0054`, `-0056`, `-0035`, `-0051` and `-0069` are the controls' headings. The belief was measured once against the references; the sweep does not check it.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| V1. Blend Mode 1 (`Transparent`) draws the strokes alone, in place of the layer's drawing; the strokes run along the outlines of the layer's drawing, where its intensity crosses the threshold. | m798 strokes the word of a neon logo, white text drawn twice, with Blend Mode 1, one segment 0.6 of each contour long at a fixed rotation and random phases, then glows it. Its reference shows coloured outlines and no filled letters. Drawn so, m798 fails on 36.29% → 18.87% of its content over all frames (content error 0.0551 → 0.0113), where the scene drew the letters filled. | 2 effects in m798. |

Other things we take without evidence:
- **Where a contour starts and which way it runs.** The scene starts each contour at its topmost, then leftmost crossing and runs with the inside on the right (clockwise on screen); m798's random phases hide where the original starts.
- **The random phase.** The scene draws its own from the seed and the contour's place in the order, so it cannot match the original's.
- **Mid-point opacity** (-1 to 1, default 0) is taken as a lift over the straight line from the start to the end opacity at the mid-point position, since its range runs below 0 and its default leaves a plain fade.
- **Segment Distribution `Bunched`, the unnamed checkbox `-0004`, and an input layer stretched to fit** are reported: no local project sets them.
- **The other channels, pre-blur, tolerance, selection, fewer segments, the other blend modes and strokes along a mask** follow their names; no local project sets them.

## Effects that follow a mask

A path parameter (`pard` control 12), such as Audio Spectrum's Path (`ADBE AudSpect-0004`), names one of its layer's masks. Its `cdat` holds 0 whatever it names; the mask is in a `tdli` beside it. These beliefs say how it is named and how the spectrum lays its bands along it. The first is checked by hand over every local sample, the layout measured against m812's reference frames; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| E1. The `tdli` beside a path parameter holds the id of a mask of the same layer: the big-endian `u32` at byte 8 of that mask's `mkif`. 0 names none. The id is neither the mask's index nor the number in its name. | m812's spectra store `tdli` 6 on layers whose one mask, `Mask 5`, has `mkif` id 6, and 1 on layers whose `Mask 1` has id 1. m594's stroke stores 5 for its only mask, `Mask 1`, id 5; the Masks fixture's `Mask 1` and `Mask 2` have ids 2 and 4. m621's two spectra store 0 on layers with a mask, and its reference draws them as straight bars along their points. | 135 path parameters in 18 projects carry a `tdli`: 44 `ADBE AudSpect-0004`, 79 `ADBE Fill-0001`, 9 `ADBE Stroke-0001`, 3 `APC Vegas-0050`. The 27 that are not 0 each match the id of exactly one mask on their layer. Over all 1,305 masks, no layer has two with one id. |
| E2. Audio Spectrum draws its bands along the mask its Path names, from the path's first vertex, evenly by length: band `k` of `n` at `k / (n − 1)` of an open path's length, both ends included, and at `k / n` round a closed one. Its points and its polar path go unused. Side A is to the left going along the path, as along the line from its start to its end. | m812, reference frame 5 (2.0 s), about the ring's centre at (540, 960), with our digital bands drawn as bars for the comparison. Round `Mask 1`, a circle of radius 220 drawn counterclockwise from its top, 100 bands: folded onto their 3.6° spacing, ours and the reference's ink line up with no shift, where bands centred in their spans (`(k + ½) / n`) would be 1.8° off. Their bars stand on the circle and reach inward, as side A says: the reference's ink runs from 195 to 220 px out, ours from 170 to 220. Along `Mask 5`, an open quarter circle of radius 239, 32 bands: the reference's bars are 2.90° apart, as `k / (n − 1)` gives (`k / n` gives 2.81°), and 14 of ours fall within 0.2° of one of its bars. | 21 spectra along a mask, in m549, m612 and m812. m549's and m612's projects ship their sound compositions empty (and m612 its background), so no frame of ours draws their bands. |

What is left open:
- **Heights.** m812's ring bars reach about twice as far as the reference's; the scale from loudness to px is the spectrum's own, not the path's.
- **Digital bands.** m812's bands without a stored display, `Digital` by the definition, are solid bars in its reference at a thickness of 6, where the scene draws columns of squares; m621's 40 px digital bands are squares. How the original spaces its squares is not measured yet.
- **Waveform.** Audio Waveform has the same Path parameter; no local sample uses the effect, so the scene's waveform follows a mask the same way without a measurement.
- **Animated paths.** No sample keys a path parameter; one that does is reported.

## Layers that run backwards

A layer's in and out points (`ldta`) say when it shows. These beliefs say how a layer whose stretch is negative, one that plays its source backwards, stores them. They were checked by hand over every local sample; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| W1. A layer with a negative stretch stores its in point after its out point, and shows between the two: from the out point to the in point. Its start time is where its own time is 0, as for any layer. | m821's `Text Animation` holds `Title Texts` twice: once from 0 to 2.46 s at stretch 1, and once with in point 4.92 s, out point 2.46 s, start 4.92 s and stretch −1, the title playing out backwards. The reference shows the title from 2.5 s to 4.0 s, a white `MIXKIT SPORTS TITLE` our frames lacked (mean −10.8, −7.6, −6.5 levels a channel over the whole of those frames). | 28 layers in 12 samples: every layer with a negative stretch, and no layer with a positive one, stores its in point after its out point |

Before, the import took such a layer for one that never shows and wrote it hidden, with nothing reported. Over all frames:

| Sample | Failing | Content error | Frames passing over the floor |
|---|---|---|---|
| m635 | 68.64 % → 66.21 % | 0.2671 → 0.1657 | 3 → 3 of 11 |
| m830 | 33.02 % → 29.43 % | 0.0307 → 0.0155 | 0 → 0 of 20 |
| m837 | 37.75 % → 35.00 % | 0.0370 → 0.0235 | 0 → 0 of 20 |
| m847 | 21.55 % → 20.49 % | 0.0139 → 0.0087 | 0 → 0 of 19 |
| m821 | 88.00 % → 86.75 % | 0.1041 → 0.0955 | 1 → 1 of 20 |
| m794 | 41.17 % → 40.91 % | 0.0191 → 0.0171 | 0 → 0 of 20 |
| m594 | 79.35 % → 79.28 % | 0.0464 → 0.0454 | 1 → 1 of 20 |
| m796 | 31.11 % → 30.78 % | 0.0378 → 0.0375 | 0 → 0 of 14 |
| m593, m631, m782, m784 | unchanged | unchanged | unchanged |

m821's levels, which hide its colour, are read in another change; with both, its error falls further.

### Expressions on a layer that runs backwards

These beliefs say what an expression on such a layer, or in a composition shown through one, evaluates at and reads. The bake refused every such expression before; the first was measured by EffectCraft against the original, the second follows from W1.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| W2. A layer that runs backwards keeps its keys in its own time's order, so their composition times fall along it, and its properties read them along its own time: at stretch −100 % from a start of 5 s, Opacity keys at the layer's own 1 s (20 %) and 5 s (100 %) read 80 % at the composition's 1 s and 40 % at its 3 s. `value` and `valueAtTime` read a property this way, whoever's expression reads it. | EffectCraft's case 982 (`crates/aep/tests/it/import/timing.rs`, `a_reversed_layer_plays_backwards`), measured against the original; our `a_reversed_layer_reads_its_keys_backwards` restates it on our evaluation. Through the decoder's mapping, the keys sit at the composition's 3.9997 s and −0.0003 s, and read 79.99 % and 39.99 %. Before, the evaluation searched them as if their times rose. | No expression on one of the 28 local reversed layers reads that layer's own keys, so no sample checks it |
| W3. An expression on a layer that runs backwards is evaluated at the composition's frames from the layer's out point to its in point, at the composition's time, as on any layer, and a composition shown through a layer that runs backwards is evaluated over the span of its own time that layer shows. | Follows from W1. The 22 expressions on reversed layers in m593 (1), m594 (15), m635 (4), m782 (1) and m784 (1) read controls on layers that run forwards, so their values do not depend on the layer's direction; they now bake, each to one still value, most of them as slots. | 28 layers in 12 samples |

The bake writes the values it takes at those frames as keys in the layer's own time, rising, as the scene keys every layer: on a reversed layer the last frame of the composition is the first key. Its fits and every-frame keys are made in that time, so their slopes are per second of it. Selector parts, the keyed audio levels and the frames between the keys of a path that bends in depth follow the layer's own time the same way.

Expressions not baked, over the samples that hold one on a reversed layer: m593 21 → 20, m594 17 → 2, m635 4 → 0, m782 21 → 20, m784 21 → 20 (those left fail for other reasons). 

Measured on the Linux render machine (its fonts and footage differ from the reference machine's; before and after on the same machine), over all frames:

| Sample | Failing | Content error | Frames passing over the floor |
|---|---|---|---|
| m635 | 69.43 % → 62.47 % | 0.2416 → 0.2025 (settled 0.2723 → 0.1863) | 3 → 3 of 11 |
| m594 | 93.52 % → 93.52 % | 0.2909 → 0.2907 | 1 → 1 of 20 |
| m593, m782, m784 | unchanged | unchanged | unchanged |

m635's lower-third colours, read from its controller, now fill its lines and texts. The expression newly baked in m593, m782 and m784 sets the opacity of a layer of `.flv` footage, which the scene does not draw. m633, whose layers all run forwards, writes three of its fitted selector curves with other slopes, as keys are now fitted in the layer's own time, and scores the same to the fourth decimal.

Other things we take without evidence:
- **What an expression reads of the layer.** `inPoint`, `outPoint` and `startTime` give what the project stores: on a reversed layer `inPoint` after `outPoint`, as W1 says the file keeps them, and `stretch` the negative percentage. No local expression reads them on a reversed layer.
- **Where a baked key sits.** A key the project stores keeps its own time, which the decoder places a 3000th of a second before the plain mapping on a reversed layer. A baked key sits where the scene's clock, `(t − start) / stretch`, draws the frame it was evaluated at, so the scene shows the value at that frame exactly; the two differ by that 3000th of a second, far below a frame.
- **Key numbers.** `key(n)` and `numKeys` count a reversed layer's keys in its own time's order, their times the composition's.
## Effects that read a collapsed composition

An effect parameter that names a layer (`pard` control 0) reads that layer's drawing in its own coordinates, without its transform ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). This belief says what it reads of a precomposition layer whose transformations are collapsed. It was measured by hand on one sample; the sweep does not check it.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| K1. A collapsed precomposition read by an effect is its composition in its own coordinates, as if it were not collapsed: collapsing changes where it draws, not what the effect reads. | m785's `Adjustment Glitch` layers displace the frame by `Noise Precomp 1`, a hidden, collapsed 3840 by 2160 composition of block noise 7.65 % high, scaled to 0.047 by 0.084 under a parent. Its collapsed layers carried the comp layer's transform, and the read laid them on the reading layer's coordinates once more, so the map read as one level almost everywhere: the frame moved as one by the full displacement (164 px across at 0.4 s, every row alike but at the frame's edges). The reference cuts the frame into thin horizontal slices, each moved its own way; read as its composition, ours does too. | 4 local samples read a collapsed composition, all by `ADBE Displacement Map`: m577, m785, and m598 and m601, excluded |

Over all frames, m785 fails on 49.67 % → 45.67 % of its content (content error 0.0608 → 0.0431) and m577's content error goes 0.4441 → 0.4320; m598 and m601 do not move, and no sample passes more frames. m785 still differs in its glitch frames: there the reference shows the clip further along (the runner smaller, nearer the sea) than the scene's clip at the same time, which this change does not explain.
## Inverted noise

`ADBE Fractal Noise-0003`, the noise's invert checkbox, becomes the `fractal-noise` effect's `polarity` (`inverted`). The belief says where the inversion falls among the level's steps. It was measured once, by hand; the sweep does not check it.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| N1. The level is inverted first, and contrast, brightness and overflow then apply to the inverted level. | A third-party project's background stacks an inverted noise at contrast 1.73 and brightness −0.39 under a curve that sends every level above 0.63 to white. Its reference stills are dark, with bright thin streaks over the whole frame. Inverting last turned the darkened field over into a white one with dark streaks, which the curve then sent to white everywhere. Inverting first gives the reference's dark field and bright streaks. m569, the one corpus sample with an inverted noise, keys its brightness: where our layer draws, the content error falls from 0.6954 to 0.2370 over its 8 scored frames; over the whole frame it moves from 0.7764 to 0.6644. | 1 corpus sample and 1 project outside the corpus |

## Mattes from other layers

The project's matte effect becomes the `set-matte` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)); its match name is in the import's rows. Its parameters by the suffix of their match names: `-0001` the layer it takes the matte from (`pard` control 0); `-0002` the level, a popup the definition lists as red, green, blue, alpha, luminance, hue, lightness, saturation, full and off, default 4 (alpha); `-0003` invert, `-0004` stretch when the layers' sizes differ, `-0005` composite with the original and `-0006` premultiply the matte layer, four checkboxes with defaults off, on, on and on. The definition names only `-0004` ("If Layer Sizes Differ"); `-0003`, `-0005` and `-0006` are told apart by their defaults and their order, and by corpus projects that name `-0005` "Composite Matte with Original". Seven local samples hold 17 mattes; the beliefs were measured once, by hand, against their references; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| S1. The matte layer is laid on the layer by their effect boxes: a rect's, an image's or a composition's own box, and for a shape or text layer a box the size of its composition centred on its origin. Stretched (`-0004` on) the matte's box covers the layer's; centred, the middles meet. | m558 takes the matte of a huge, scaled title line (a text layer) from a 1,920 by 1,080 solid the size of the composition. Laid by these boxes, the solid covers the whole line, and our frame keeps it as the reference does. Laid instead over the part of the frame the line's own coordinates see, the line read past the solid's edge and vanished: 8.47 % of the content failed before the effect was drawn, 18.68 % laid that way, 8.47 % laid by the boxes. | 1 sample with layers of different boxes |
| S2. A collapsed composition takes its matte in the coordinates of the canvas it draws into: its effect box is that canvas. | m716 scales three collapsed 1,500 by 500 title compositions 13 times and mattes them by a full-frame shape rectangle. The reference shows the letters whole. Laid on the 1,500 by 500 canvas, the rectangle covered a corner of it and cut the letters (5.36 % → 10.36 % failing); laid on the canvas the compositions draw into, nothing is cut (5.36 %). | 1 sample, 3 mattes |
| S3. The level is read from the matte's colour laid over black, its alpha as it is, with Rec. 601 weights for luminance; `-0005` on multiplies the layer's alpha by it. | m558, m566, m569 and m716 matte by the default alpha or by luminance (m569, 4 mattes) with `-0005` and `-0006` at their defaults; their frames hold. | 4 samples |

Other things we take without evidence:
- **The layer itself.** A matte that names its own layer, or none, reads the layer's drawing before its effects, cut by its masks, as a layer parameter that names its own layer does: a matte at the end of a chain of effects puts back the layer's own shape. No local sample names its own layer.
- **Composite off.** m579, m600 and m601 turn `-0005` off on a full-frame transition solid whose matte layer is an adjustment layer the scene draws as nothing (a pivot), so the matte reads empty and the solid is cleared. Their references show stock footage the projects do not have (99.95 % to 99.99 % failing before), so they cannot tell what the original reads of an adjustment layer.
- **Premultiply off, invert, hue, lightness, saturation, full and off.** No local sample sets them. Premultiply off reads the matte's own colour; the others follow the usual definitions, as the displacement map's levels do.

## Shifted channels

The project's channel-shift effect becomes the `shift-channels` effect; its match name is in the import's rows. Its four popups, `-0001` to `-0004`, take the alpha, red, green and blue from one list the definition stores: alpha, red, green, blue, luminance, hue, lightness, saturation, full on and full off, codes 1 to 10, defaulting to each channel's own (1, 2, 3 and 4). It has no layer parameter of its own beyond `-0000`, the layer it is on. No local corpus sample holds it, so no reference frame checks it; the codes come from the definition, and the levels are read as `set-matte` reads them, from the straight colour. The only use seen, three copies of a logo each keeping one of red, green and blue (the other two `full off`), gives the same pixels whichever way the colour is read.

## Colour cycles

The project's colour cycle effect becomes the `color-cycle` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)); its match name is in the import's rows. Its definition stores every popup's list: the phase from `-0002` and the added phase from `-0006` (intensity, red, green, blue, hue, lightness, saturation, value, alpha, zero, codes 1 to 10, default 1), how the added phase joins (`-0040`: wrap, clamp, average, screen), and which channels change (`-0016`: all, red, green, blue, the three pairs, hue, lightness, saturation, the three pairs of those, none, codes 1 to 14). `-0004` is the layer the added phase comes from, `-0008` the phase shift in degrees, `-0038` the repetitions (0 to 64, default 1), `-0014` a checkbox on by default that sits with the cycle (interpolation), `-0018` the "Modify Alpha" checkbox, on by default, and `-0036` the blend with the original in percent. The parameters with code 13 and 14 open and close groups. The cycle itself is `-0012`, 520 bytes of data. Three instances in the project the import was built against and two in m591 were read by hand; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| Y1. The cycle's data is 64 records of 8 bytes, then a big-endian `u32` count of the records used and 4 more bytes. A record is a big-endian `u32` position round the cycle, 65,535 for a whole turn, then the stop's colour as 8-bit alpha, red, green and blue. | The three instances that keep the effect's default cycle hold 6 records: positions 0, 10,922, 21,845, 32,768, 43,690 and 54,613 (sixths of 65,536 to the unit) with opaque red, yellow, green, cyan, blue and magenta, the order of a hue circle, and a count of 6 at bytes 512 to 515. m591's two cycles hold 14 records whose positions rise from 0 to 65,535 and whose colours run black to pale blue and dark red to pale orange, smooth ramps; every other record is zero but for one stray byte each (at 263 in the first set, 144 in m591's). | 5 cycles, 2 projects |
| Y2. A stored count of 0 means the records in use are those from the first whose positions rise. | m591 stores 0 at bytes 512 to 515; its 14 records rise and the 15th is zero. Read that way, the default cycles give 6, as their count says. | 5 cycles |

Other things we take without evidence:
- **The turn.** The cycle closes from its last stop back to its first, so the default's magenta runs back to red; m591's cycles end at a whole turn, where it changes nothing.
- **The phase.** Intensity is the mean of the colours and value the largest; the phase is repeated, then shifted, then wrapped into a turn. Every local instance reads intensity with no shift, one repetition and no added layer.
- **Interpolation off** holds each stop's colour until the next. No local instance turns it off.
- **Modify.** The pairs and the hue, lightness and saturation choices swap those parts of the colour in hue, lightness and saturation; every local instance changes all three colours.
- **Modify Alpha.** On, the cycle's alpha multiplies the pixel's. m591 turns it off on cycles that are opaque throughout, so neither reading changes its frames.
- **Not drawn, reported.** Pixel selection by a matching colour (`-0020` to `-0026`), masking by a layer (`-0028`, `-0030`), colouring empty pixels (`-0034`) and the checkbox `-0032` are reported at any value but their defaults, which every local instance keeps. A cycle of more than 16 stops is reported: the scene's curves hold 16 points.

## Brightness and contrast

`ADBE Brightness & Contrast 2` becomes the `brightness-contrast` effect ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). Its parameters by match name, as the projects' effect definitions give them: `-0001` Brightness, a slider from −150 to 150; `-0002` Contrast, −100 to 100; `-0003` Use Legacy (supports HDR), a checkbox, off by default; `-0000` the layer it reads, its own. The import divides the sliders by 100. Three corpus samples hold it: m563 four times without Use Legacy (Brightness 55 and Contrast 100 twice, Brightness 25 and Contrast −8, and a keyed Brightness), m595 once with it (Brightness keyed 0 → 147 → 0 over 2 s), and m591, excluded, ten times with it (Brightness −10, Contrast 44).

The curves are our own family, fitted to 19 levels EffectCraft measured the original drawing on grey ramps (`crates/effects/src/color_fx/tests.rs`, `brightness_contrast_modern_matches_ae_ramp_samples` and `negative_brightness_and_contrast_invert_the_positive_curves`): Brightness and Contrast as set, the input level and the original's 8-bit level, such as (0, 100, 64, 40) and (−40, 0, 191, 155). The unit tests hold the scene to every one of them.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| B1. Without Use Legacy, contrast c moves each level x by c·x(1 − x)(2x − 1), an S curve about mid grey that keeps black and white; brightness b then bends it through 1 − (1 − x^s)^p, with p = 2^(1.7 b) and s = p^0.21, a curve that keeps black and white and lifts the light tones more than the dark ones. | Fitted by least squares on the 19 levels over the brightness's two numbers, the contrast's scale left at 1: every level is drawn within one 8-bit step once rounded, at most 1.14 of a step off before rounding and 0.54 on average. The families we tried before it fit worse: the same contrast with brightness as 1 − (1 − x)^p, at most 3.63 off (it lifts the shadows too much at Brightness −40: 64 gives 46.4 for 50), a power about mid grey for the contrast, 4.85, a gamma x^(1/p) for the brightness, 23.7. EffectCraft's own fitted model, a different family, is at most 8.3 off on the same levels and 2.96 on average. | 19 measured levels; m563 (below) |
| B2. A negative brightness is the inverse of the positive curve of its size: (1 − (1 − x)^(1/p))^(1/s). | EffectCraft measured Brightness −40 as the inverse of +40 within 2.6/255 and Contrast −50 as the inverse of +50 (the tests above, `crates/effects/src/color_fx.rs`, `bc_modern`). Four of the 19 levels are at Brightness −40, and B1 meets them within 1.14 of a step this way. The contrast's cubic is not inverted for a negative contrast: at −50 its four levels fit within 1.06 as it is. | 19 measured levels |
| B3. A contrast below −50 draws as −50. | EffectCraft's ramps at Contrast −100 matched those at −50 (the comment above `brightness_contrast_modern_matches_ae_ramp_samples`). | EffectCraft's ramps |
| B4. Contrast applies before brightness. | One measured level sets both: Brightness 106 and Contrast −18 take 128 to 214. Contrast first draws 214.0, brightness first 209.9. | 1 measured level |

Other things we take without evidence:
- **Use Legacy.** The documentation calls it the old, linear adjustment, which clips: brightness shifts every level up or down, and contrast stretches or squeezes the levels about the middle. We take Brightness / 100 of the full range added to each level, then the level's distance from mid grey times 1/(1 − c) for a Contrast c / 100 of 0 or more (a threshold at mid grey at 100) and times 1 + c below (flat grey at −100), clipped only at the end. The scale of the brightness has one hint and no measure. m595 keys its legacy Brightness to 147 at 5.03 s, and its reference frame at 5.0 s is white nearly everywhere (a tenth of its pixels below 248/255, where its frames before have a tenth below 25). An offset of 1.47 whitens everything; 147/255 would leave the dark tenth near 170. Its light leaks add light at the same time, though, and the scene cannot draw this frame yet: the effect sits on an adjustment layer inside a collapsed composition, which changes nothing the scene draws there. The frame at 5.0 s is the same with the effect, without it, and with the brightness at 147/255. m591, excluded, holds the only legacy contrast.
- **Out-of-range levels.** Without Use Legacy each level is held to 0 to 1 first; with it nothing is held until the end, where every colour effect of the scene holds its result to 0 to 1. Every sample's project is 8 or 16 bits a channel, where the original holds levels to that range too.
- **Keys of Use Legacy.** The checkbox is animatable; a keyed one keeps its first value and is reported, as any keyed setting is. No sample keys it.

Measured over all frames, on the render box (no macOS fonts, no H.264), before and after:

| Sample | Failing share | Content error | Frames passing over the floor |
|---|---|---|---|
| m563 | 23.03 % → 22.02 % | 0.0194 → 0.0186 | 8 → 8 of 13 |
| m595 | 78.41 % → 78.41 % | 0.2867 → 0.2867 | 1 → 1 of 20 |

m563's four effects lie on its logo and flare layers, three of which also carry effects the scene does not draw (`CC Light Burst 2.5`, `CC Radial Fast Blur`, `ADBE Lens Flare`). m595's sits on the adjustment layer above (Use Legacy). m591, excluded, cannot be measured on the box, whose fonts it names; its scene imports and draws.

## Levels

`ADBE Easy Levels2` keeps its levels in its histogram parameter (`-0002`), as data: 108 bytes in every local sample. The effect definitions the projects carry mark that parameter animatable and the sliders (`-0003` to `-0007`) and the channel menu (`-0001`) not. These beliefs say how the data reads and how the effect applies it. They were checked by hand over every local sample; the sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| L1. The data is a 4-byte head (`00 0F 10 A7`), a big-endian `u32` (1 in every sample, the panel's channel by our reading), then five sets of five big-endian `f32`: input black, input white, gamma, output black, output white, levels from 0 to 1, for RGB, red, green, blue and alpha in that order. | Every value read lands in its range and the gammas are positive; the sets read as typed levels (0.1373 is 35/255, 0.0941 is 24/255, 0.8431 is 215/255, 0.7882 is 201/255). | 10 effects in 7 samples |
| L2. Each channel's set applies first, then the RGB set to red, green and blue, as curves apply theirs: a level becomes `((c − black) / (white − black))^(1/gamma)` clipped, then spread from output black to output white, on the values as stored. | m821's `Color Correction` holds RGB (0.1373, 1, 2.1089, 0, 1), red (0.0667, 1, 1.1399, 0, 1) and blue (0.0941, 1, 1.3282, 0, 1). On the flat regions of reference frame 7 (3.0 s), binned by our level before the effect, the reference's median sits within 4 levels of this model in every channel from 42 to 162 (green 54 → 84, model 80; 102 → 147, model 145; blue 102 → 158, model 156). Against the whole frame the mean error is 11.1 levels with each channel first and 12.4 with RGB first; with the stored sets left out it is 42.3. | m821; m591, whose only sets are red (0.0471, 0.9961, 1.0995, 0, 0.9725) and blue (0.0118, 1, 1, 0.0745, 0.9647), and m820, m839 and m551 move as the model says (below) |
| L3. The sliders and the channel menu change nothing drawn: they show one set of the data, as the panel last showed it. | m821's first `Color Correction` stores sliders named `Red Input Black` … `Red Output White` at 0, 1, 1, 0, 1, while its data's red set is (0.0667, 1, 1.1399, 0, 1) and its reference follows the data (L2). The other nine effects store no slider at all, and their data's sets are not all identity. | 10 effects in 7 samples |

Before the data was read, the import took the sliders, so all ten effects drew as identity and nothing was reported. Reading it, over all frames:

| Sample | Failing share | Content error | Frames passing over the floor |
|---|---|---|---|
| m821 | 88.00 % → 29.83 % | 0.1041 → 0.0173 | 1 → 1 of 20 |
| m820 | 66.00 % → 40.47 % | 0.0771 → 0.0678 | 0 → 0 of 20 |
| m839 | 50.50 % → 25.68 % | 0.0323 → 0.0182 | 0 → 0 of 20 |
| m551 | 18.20 % → 16.23 % | 0.0185 → 0.0169 | 0 → 0 of 11 |
| m591 | 94.92 % → 71.85 % | 0.1221 → 0.1071 | 1 → 1 of 20 |
| m558, m738 | unchanged | unchanged | unchanged |

m558's levels sit on a hidden noise layer. m738's darken two plates of its `_Camera` composition (output white 0.7882 on one, identity on the other); its numbers do not move to the fourth decimal.

What is left open:
- **The head and the `u32`.** Every sample stores the same head and 1; data with another length still reads its first 108 bytes.
- **Alpha.** Every sample's alpha set is identity; an alpha set applies to straight alpha as the scene's `levels` does, unmeasured.
- **Keys.** No sample keys the histogram; a keyed one keeps its first key and is reported.

## Animated curves

A curves effect keeps its curves as data (`aRbp`, see [Levels](#levels) for its sibling): five 256-level tables, then the same five curves as their points. A keyed curves effect keeps that data at each key. These beliefs say how the keys read and how the scene moves between them.

| Belief | Evidence | Held, 2026-11-18 |
|---|---|---|
| K1. Each key's data reads as a still curves effect's does; keys may hold different numbers of points, and different first and last inputs. | Five keyed curves in one local template, each key's points in rising input within 0 to 255, two to five points a key; one pair of keys starts at inputs 2 and 0. | 13 keys of 5 effects |
| K2. Between two keys the original moves each curve level by level, from one key's curve to the next one's, through the key's ease: a key's curve is a function from input to output level, and the curve between keys is the mix of the two functions. Keys with different points have no other common reading. | The data keeps each key as a 256-level table, a function of the input, whatever its points; mixing tables is defined for any two keys. Unmeasured against a reference: the one corpus sample with a keyed curve (m593) has it on video footage drawn as nothing. | by construction |
| K3. A natural cubic spline is linear in its levels on fixed inputs, and a natural spline through its own levels at more inputs between the same ends is itself. So keys put on the inputs of all of them, and moved point by point, give the mix of K2 exactly between each key's ends. | Unit tests in `nakkash-format` (`spline`) and `nakkash-import` (`map::curves`): the shared-input spline equals the key's own to 1e-9 at every level, and a mix of levels on shared inputs is the mix of the splines to 1e-12. | always |

A key that starts or ends inside the others' inputs is flat beyond its ends, and a spline meets that flat part without the corner the original has. The input beyond the key's end takes the level that keeps the key's curve closest over the whole range, by least squares, held between 0 and 1. The template's keys that start at 2 and at 0 then stray 0.51 levels at most (2.44 with the flat level). Within one 8-bit level, the stored tables' own rounding (half a level) and the scene's (half a level), the key is kept; beyond it, or with more than 16 inputs together, the import keeps the first key and reports the stray.

## Colours

A colour property stores four channels, its alpha among them. This belief says what the original draws of that alpha. It was checked by hand over every local sample; the sweep does not check it yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| C1. The original draws every colour it stores opaque: the alpha a colour carries, stored or given by an expression, changes nothing drawn. Where a colour can be see-through, an opacity of its own says so (a fill's opacity, a shape fill's). | m713, m714 and m716 colour their shapes and `ADBE Fill` effects by expressions that read colour controls storing alpha 0, so the fills, strokes and dashes they drive come out at alpha 0: 72 in m713, 44 in m714, 17 in m716. Their references show every one of them opaque. Written opaque, m713 goes from 67.84 % to 5.60 % failing over all frames, m714 from 87.70 % to 3.48 % and m716 from 29.72 % to 5.36 %; the 24 other samples whose scenes change score the same. | 10,982 stored colours under 122 match names in the 198 samples; the 145 with alpha below 1 are all effect parameters and colour controls: `ADBE Fill-0002` 48 (each driven by an expression), `ADBE Tint-0001` and `-0002` 77, `ADBE Laser-0009` 7, `ADBE PhotoFilterPS-0002` 1, `ADBE Color Control-0001` 12. No reference shows a colour see-through by its alpha. |

What is left open:
- **Text.** A text run's fill and stroke come from its document, not a colour property; a run with neither is written clear, as before.
- **Effects the scene does not draw yet.** The beams of `ADBE Laser` and Photo Filter store alphas below 1; they will draw opaque when mapped.


## Repeaters

A repeater (`ADBE Vector Filter - Repeater`) becomes a `repeater` item ([scene format](scene-format.md#shapes-masks-effects-and-compositions)). 13 local samples hold 65 of them, all at the end of their groups, after paths, paints, trims, zig zags or twists, and two of them twice in a row. None stores an offset, an anchor or a composite, and none animates the count. The beliefs were measured once, by hand: each sample's scene is drawn under two readings, and both are compared with the reference only at the pixels where the readings differ (more than 4 levels on a channel, premultiplied), as the mean of each pixel's largest channel error. The sweep does not check them yet.

| Belief | Evidence | Held, 2026-11-16 |
|---|---|---|
| R1. Copy `k` of `n` has the opacity `start + (end − start) · k / n`: the last copy stops one step short of End Opacity. | m647 fades 3 copies to an End Opacity of 0 and m769 the same rig with keyed opacities. Against `k / (n − 1)`, which would hide m647's last copy, `k / n` errs by 0.0368 against 0.0802 over 205 862 pixels of 6 frames of m647, and by 0.0145 against 0.0334 over 42 381 pixels of 16 frames of m769; it errs less on every frame where they differ. | 2 samples, 22 frames |
| R2. The repeater's match names: `Copies`, `Offset`, `Order` (the composite) and the group `Transform`, holding `Anchor`, `Position`, `Scale`, `Rotation`, `Opacity 1` (start) and `Opacity 2` (end), each after `ADBE Vector Repeater`. | The 129 repeaters in the 206 local projects store Copies, Position, Scale, Rotation and both opacities under these names, in the Transform group. Offset, Order and Anchor are stored by none; their names are the published ones. | 129 repeaters |
| R3. A repeater that stores no Position holds it at the origin. The editor gives a new repeater a position of [100, 0] and writes it, so a stored [100, 0] is that default. | 112 of the 129 store a Position; the 17 that do not turn their copies (m564's 5 lines at 73°, m565's rings at `360 / copies`, m631's at 60°), as a ring about the anchor does. Drawn with the origin, m564 errs by 0.3145 against 0.4552 for [100, 0] (19 036 pixels) and m565 by 0.3368 against 0.4385 (22 876). m631 ties (0.6394 against 0.6438), its reference far off elsewhere. | 2 samples |

Other things we take without evidence:
- **Steps add up, they do not compound.** Copy `k` moves by `k` positions and turns and scales about the anchor by `k` steps, as both external readings of the original do; a copy's move is not turned by the copies before it. The samples that move and turn or scale at once, m607 and m608, are transitions laid over stock footage the projects leave out, and their references cannot tell the readings apart (m608: 0.5033 against 0.5053 for compounding steps).
- **Scale is a power.** Copy `k` is scaled by Scale to the power `k`. m607's 20 copies at 105 % and m608's 3 at 91 % or 47 % are where it would show, behind the same footage.
- **Composite.** `Order` 1 is `below`, each copy under the one before, so the first is on top; 2 is `above`. Every sample is at the default, and flipping the order changes no pixel of m574, m607, m608, m647, m760 or m769: their copies do not overlap in colour.
- **Fractional counts.** None in the corpus. The scene draws one copy more, its opacity times the fraction, which is how the editor's users describe an animated count fading copies in; one external reading rounds the count, another takes its ceiling without a fade.
- **Fractional and negative offsets.** None in the corpus. The scene takes the offset as more or fewer steps, fractional steps included, with Scale's power and a turn in proportion; it does not change the fade.
- **Items after the repeater.** None in the corpus: a paint or trim after a repeater in its group reaches every copy's outlines in the scene, as the items after a group reach the group's. One external reading copies only the paints before the repeater, leaving its outlines to later paints once.
- **Copies.** Every repeater stores its count, so the default count, 3 for the scene as for a new repeater in the editor, is not measured.

## Vector footage

Footage in a PDF file, which every `.ai` file of the corpus is inside, becomes an image layer drawn from its outlines ([D70](decisions/D070-vector-footage-is-drawn-from-its-outlines.md)). 11 files in 10 local samples: one logo in m562, m593 and m595, another in m563 and m564, and m712, m716 (two), m794, m803 and m830 one each. All have one page, paths, fills and strokes, clips, ICC-based or device colour and normal-blend graphics states; none has text, images, shadings, patterns or soft masks, so the tests of those families are hand-written PDFs. Measured once, 2026-11-17, against a build of `main` (90def20), each sample's 20 frames or fewer under the floor rule ([D69](decisions/D069-a-reference-frame-passes-over-its-codec-floor.md)).

| Sample | Failing, before → after | Mean error, before → after | Frames passing over the floor, before → after |
|---|---|---|---|
| m562 | 0.64 % → 0.56 % | 0.0022 → 0.0012 | 13 → 13 of 13 |
| m563 | 23.77 % → 23.05 % | 0.0289 → 0.0208 | 2 → 8 of 13 |
| m564 | 7.88 % → 7.20 % | 0.0154 → 0.0075 | 1 → 6 of 11 |
| m593 | 43.53 % → 43.46 % | 0.0627 → 0.0621 | 1 → 3 of 20 |
| m595 | 72.66 % → 72.66 % | 0.0964 → 0.0964 | 1 → 1 of 20 |
| m712 | 4.72 % → 4.72 % | 0.0117 → 0.0117 | 10 → 10 of 20 |
| m716 | 5.36 % → 5.36 % | 0.0145 → 0.0145 | 5 → 5 of 20 |
| m794 | 41.21 % → 41.20 % | 0.0198 → 0.0197 | 0 → 0 of 20 |
| m803 | 77.49 % → 77.48 % | 0.0947 → 0.0923 | 0 → 0 of 20 |
| m830 | 36.22 % → 33.02 % | 0.0460 → 0.0307 | 0 → 0 of 20 |

m712's and m716's vector layers are hidden (guides), so they cannot change; m595's numbers do not change either, which is not yet explained. m794 also holds an `.eps` file, drawn since [D71](decisions/D071-eps-footage-is-drawn-by-our-own-postscript-interpreter.md) ([EPS footage](#eps-footage)).

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| V1. A vector file's footage size is its crop box rounded out to whole units, or, when the project imported it to its art, its art box rounded out. The layer shows that box at one pixel a unit. | Nine of the eleven are their crop box exactly (1440 by 900, 1080 by 1080, 190 by 36); m794's hearts are 46 by 30 on a 45.16 by 29.08 page; m830's footage is 444 by 662 on a 1920 by 1080 page whose art box, [738.14, 209.59, 1181.14, 870.59], rounds out to x 738 to 1182 and y 209 to 871. Drawing m830's art box errs 0.0307 over its 20 frames; its page stretched over the box, 0.0440. m794 cannot tell its page drawn one to one from stretched (0.01966 against 0.01968). | 11 files |
| V2. Without the layer's switch, vector footage is drawn at its footage size and the picture transformed; with it, it is drawn through the transform at the output's resolution. | m803 scales its ornament 5.34 and 3.45 times with the switch on: drawn continuously it errs 0.09235, at its box size 0.09288, lower on 18 frames and equal on 2. m563, m794 and m595 have the switch on at about their own size and cannot tell (equal to 0.00001). m562, m564 and m830, without it, shrink their footage (0.47, 0.7, 0.85 and 0.63 times), where the two readings agree to 0.00001. | 7 samples |

How close our drawing of each file is to an independent rasteriser's (the operating system's PDF renderer, run locally, never in CI), each page drawn whole on a clear background and compared premultiplied, over the pixels either covers:

| File | Mean error, 1 px a point | Failing (more than 8 levels), 1 px a point | Failing, 4 px a point |
|---|---|---|---|
| m562, m593, m595 logo | 0.00083 | 1.43 % | 0.39 % |
| m563, m564 logo | 0.00058 | 1.23 % | 0.35 % |
| m712 controller | 0.01038 | 32.74 % | 11.28 % |
| m716 geometry | 0.00024 | 0.75 % | 0.19 % |
| m716 plant | 0.00055 | 1.85 % | 0.48 % |
| m794 hearts | 0.01818 | 34.18 % | 12.90 % |
| m803 ornament | 0.02212 | 67.42 % | 35.70 % |
| m830 base | 0.00002 | 0.00 % | 0.00 % |

The files that differ most are thin line art (the controller's outline, the hearts, the ornament): the pixels that differ are their edges, by a few levels, where the two rasterisers spread coverage differently; their total coverage agrees within 1 % (the ornament 4480 against 4495 pixels at 4 px a point). Filled art agrees to under 2 % of its pixels at 1 px a point.

Other things we take without evidence:
- **Pages after the first.** Every corpus file has one page; the first is drawn.
- **Soft masks, shadings, patterns, images and text.** No corpus file has them; they follow the PDF standard, each tested on a hand-written file.
- **CMYK.** No corpus file paints in device CMYK; it goes through the interpreter's press profile. On a hand-written file the operating system's renderer, with a press profile of its own, draws 100 % magenta and yellow as (216, 34, 42) where ours is (237, 29, 36); an axial shading with a stitched function on the same file agrees within 2 levels.

## EPS footage

EPS footage is drawn by our own PostScript interpreter ([D71](decisions/D071-eps-footage-is-drawn-by-our-own-postscript-interpreter.md)). Five local samples hold EPS footage, five files in all: three plain programs (m788, m837, m838) and two binary EPS files whose programs carry half a megabyte of procedure sets (m772, m794). The beliefs were measured once, against the samples' reference renders, with the files drawn through a measuring build.

Drawn through the vector footage path, measured against a build of main with D70 (content failing share, content error, frames passing over the floor, over all frames):

| Sample | Failing, before → after | Mean error, before → after | Frames passing over the floor |
|---|---|---|---|
| m772 | 19.24 % → 18.48 % | 0.0149 → 0.0089 | 0 → 0 of 14 |
| m788 | 22.38 % → 22.34 % | 0.0130 → 0.0122 | 0 → 0 of 20 |
| m794 | 41.20 % → 41.17 % | 0.0197 → 0.0191 | 0 → 0 of 20 |
| m837 | 38.16 % → 37.75 % | 0.0392 → 0.0370 | 0 → 0 of 20 |
| m838 | 30.04 % → 29.92 % | 0.0176 → 0.0166 | 0 → 0 of 20 |

The three plain files reach what converting them to PDF outside nakkash and drawing that with the operating system's renderer reached (m788 22.3 %, 0.0122; m837 37.8 %, 0.0370; m838 29.9 %, 0.0165). m794's error is mostly its background clip; its ornaments are recoloured by a fill effect. The other samples hold their errors in footage and text the EPS files do not touch.

| Belief | Evidence | Held, 2026-11-17 |
|---|---|---|
| E1. Device CMYK is drawn by the language's own rule, each primary `1 − min(1, c + k)`, not through a press profile. | m772's button is `0 .993347 1 0` CMYK. The reference draws it (255, 3, 2), (254, 2, 1) and (255, 0, 0) at four points of frame 12. The rule gives (255, 2, 0); the system's generic CMYK profile gives (217, 37, 42). | 1 colour of 1 sample; m794's one CMYK colour is recoloured by a fill effect, so its reference cannot tell. |
| E2. The footage's size is the whole-point `%%BoundingBox`, and the art sits in it one point a pixel from its top-left corner, not stretched to it from the precise `%%HiResBoundingBox`. | Every project gives its EPS footage the whole-point box's size: m772 258 × 64 (precise 257.9711 × 63.9789), m794 78 × 24 (precise 77.3357 × 23.0674), m788 384 × 384, m837 410 × 366, m838 511 × 491. Drawn over the whole-point box, m794's content error is 0.01919 against 0.01961 stretched from the precise box (41.18% against 41.21% failing); m772's differs by under 0.001 points. | 5 of 5 files |

## Text methods in expressions

The embedded expression engine leaves out the language's Annex B, which both of the original's engines have; it takes `String.prototype.substr` from it as its own native method, to ECMA-262 Annex B.2.2.1. The belief says what a legacy expression on source text may call by name. It was checked by hand on the one local sample that does it; the sweep does not check it.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| Q1. In the legacy engine, an expression on source text reaches the string methods of its property's value by name, as it reaches `value`: `substr(0, n)` is the first `n` characters of the text. | m547's four typing titles, in a legacy project, end with `substr(0, src) + pipe`, `src` a slider that counts up and `pipe` an underscore. Its reference shows each title typed out behind an underscore (`Awesome cre_`, `Your dail_`, `d_`), never whole with no underscore, which a failing expression would leave. | 4 expressions in 1 sample, all bare `substr` |

The four expressions failed before with "substr is not defined" and kept the whole titles; they now bake, and with keyed words (D92, H1 below) each title is typed out behind its underscore. m547 is excluded: its reference lays the titles over stock footage the project lacks. Its numbers are in the table under H1.

Other things we take without evidence:
- **Which methods.** The names a legacy expression reaches are the string methods of the language's third edition, the one the legacy engine follows, and `substr`: `charAt`, `charCodeAt`, `concat`, `indexOf`, `lastIndexOf`, `localeCompare`, `match`, `replace`, `search`, `slice`, `split`, `substr`, `substring`, and the four case changes. A property of the string, such as `length`, is not reached; `length` stays the vector function. Only `substr` is seen in the corpus.
- **Other values.** On a property whose value is not text, these names are not defined, as m547's failure said before. Whether the original reaches a number's methods by name in the same way is not known.
- **The modern engine.** It is not given these names: no local modern project calls one bare, so nothing shows whether the modern engine reaches them. `value.substr(…)` works in both.

## Words that change over time

A text layer's Source Text may change from frame to frame, by an expression or by keys; the scene keys the words ([D92](decisions/D092-a-text-layer-words-may-be-keyed.md)). These beliefs say what the original draws. They were checked by hand on the local samples that change their words; the sweep does not check them.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| H1. An expression on Source Text is evaluated at every frame, and the original draws, at that frame, the words it gives, laid out on their own. | m828's `Countdown NYE Main/1` gives `(10 − floor(time)) + ""`: its reference shows 10 at 0 s and 0.5 s, 9 at 1 s and 1.5 s, 8 at 2 s and 2.5 s, down to 1, each centred where the 10 was. m547's titles give `substr(0, n) + "_"` and show each title typed out (Q1). m651's `TIME_Slider` gives a slider's value, a player's running time. | 6 expressions in 3 samples, every local Source Text expression whose words change |
| H2. The words an expression gives are set in the style of the document's first characters and its first paragraph. | m828's digits and m547's typed titles are drawn in their document's font, size, colour and alignment. EffectCraft sets a string an expression gives in a default style (`crates/render/src/text.rs`, `source_text`), which none of these references shows. | 3 samples |

Measured on the Linux render machine (its fonts and footage differ from the reference machine's; before and after on the same machine, at the fidelity frames each sample's ledger takes): error and the share of content failing, over all frames and settled.

| Sample | All frames | Settled |
|---|---|---|
| m547 (excluded: footage the project lacks) | 0.3077 → 0.3005, 90.61 % → 90.47 % | 0.3583 → 0.3555, 88.17 % → 87.99 % |
| m651 | 0.0788 → 0.0780, 70.80 % → 70.77 % | 0.0630 → 0.0619, 66.98 % → 66.94 % |
| m828 | 0.1631 → 0.1476, 85.40 % → 84.82 % | 0.1771 → 0.1607, 90.00 % → 89.43 % |

Frames passing the floor are unchanged (m547 0 of 14, m651 4 of 15, m828 0 of 20). Only these three samples' scenes change; m547's four expressions that failed now bake (146 → 142 not baked over the corpus). Text samples that are not keyed draw the same: `render --digest`, frames 0–90, is bit-identical before and after for m613, m736 and m543.

Other things we take without evidence:
- **Keys.** No local project keys its Source Text. A keyed Source Text is taken as the original's documentation gives it: each key holds its whole document until the next. The import keeps each key's words in the first key's style and reports a key that restyles.
- **The layout's anchor.** A changing text is laid out about the same origin with the same alignment, as point text always is; the scene keeps the layer's own words for its box, which for imported layers only `check` reads, since an import writes the anchor and position.

## Stencils, silhouettes, linear light and subtract

The layer blend modes stored as codes 17 to 20 (stencil alpha, stencil luma, silhouette alpha, silhouette luma) and 31 (linear light) were reported, and so was 37 (subtract). EffectCraft identified codes 2 to 34 by rendering each over a test image (its `docs/aep-format.md`, case 907: every code matched exactly one of its modes); 37 is the layer table's own code for subtract, past that sweep, which no measured case checks. EffectCraft gives their formulas in `crates/color/src/blend.rs`. They become the layer blend modes `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`, `linear-light` and `subtract` ([scene format](scene-format.md#layers)), the same names an effect's compositing already took; the effects now read them from the one table of layer modes.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| BM1. A stencil keeps what lies below it in its composition by its own share and clears the rest: alpha keeps by the layer's alpha, luma by the Rec. 601 luma of its premultiplied colour. A silhouette cuts by the same shares, `1 − share`, and keeps what lies past it. Both act on everything drawn below them, not just under their pixels, so a stencil that draws nothing clears its composition. | EffectCraft's formulas and its compositor's clearing of a stencil's whole canvas (`crates/gpu/src/ops.rs`). m647, m738 and m769 lay silhouettes (alpha), m791 a stencil alpha and a stencil luma, m796 a stencil alpha; their numbers are below. | 5 samples |
| BM2. Linear light is `clamp(b + 2s − 1)` and subtract `max(b − s, 0)`, on straight colours, laid as the separable modes are. | EffectCraft's formulas; case 907 matches its renders by code. m552 lays one linear light layer and m716 one subtract layer; neither moves (below), their layers sitting where the reference shows little of them. | 2 samples, unmeasured by them |


Laid by these modes rather than as normal layers, over all frames (content failing share, content error, frames passing over the floor). m791 was measured on the Mac (its project names a system font); the others on the render box, each against a build of development without the change:

| Sample | Failing, before → after | Mean error, before → after | Frames passing over the floor |
|---|---|---|---|
| m791 | 82.06 % → 55.44 % | 0.2039 → 0.0956 | 0 → 0 of 16 |
| m647 | 31.81 % → 26.33 % | 0.1320 → 0.0742 | 0 → 1 of 20 |
| m796 | 99.72 % → 94.55 % | 0.6708 → 0.6485 | 0 → 0 of 14 |
| m769 | 77.64 % → 77.64 % | 0.1081 → 0.0660 | 0 → 0 of 20 |
| m552, m716, m738 | unchanged | unchanged | unchanged |

Other things we take without evidence:
- **Opacity.** A stencil at partial opacity keeps by its share times its opacity, as its alpha would; no local sample fades a stencil.
- **Quality.** Linear light, subtract and the luma stencils have no counterpart in the vector rasteriser, and a destructive mode there composes only inside its clip's box; layers in these modes are laid in floats at either quality, which the precise quality already does for every layer.

## Skew

The shape group's transform and the transform effect take a skew and its axis: the group's `ADBE Vector Skew` and `ADBE Vector Skew Axis`, the effect's `-0005` and `-0006`, both in degrees. They become `skew` and `skew-axis` on the scene's `group` and `transform` ([scene format](scene-format.md#shapes-masks-effects-and-compositions)), where the import reported them. The effect's order was measured by EffectCraft against reference renders of the original (its `crates/effects/src/distort.rs`, cases 723, 819 and 820); the group's comes from the definition and from our text animators' slant, which a skew of the same name already draws.

| Belief | Evidence | Held, 2026-11-20 |
|---|---|---|
| SK1. The transform effect moves a point `p` of the layer to `position + K · R · S · (p − anchor)`: scaled, turned, then sheared, where `K = R(−axis) · shearY(tan skew) · R(axis)` and the skew is clamped to ±85 degrees. | EffectCraft's cases 723, 819 and 820 draw a 960 by 540 grey solid through the effect, with skews 10 at axis 20, 15 at axis 60 and 15 at axis 60 with the scale and turn of 723; 24 probe pixels a case, 18 inside the solid and 6 outside, read from the references. Our effect covers all 72 as the references do (a unit test holds them). Of the other orders and senses tried, none holds all three: the same shear before the turn misses 1 of 723's and 2 of 820's points, the text animators' slant after the turn 1, 1 and 5, and the opposite senses up to 12 of 819's. | 3 cases, 72 points |


Read and drawn rather than reported, over all frames on the render box, against a build of development without the change:

| Sample | Failing, before → after | Mean error, before → after | Frames passing over the floor |
|---|---|---|---|
| m847 (eight group skews) | 97.86 % → 97.84 % | 0.5437 → 0.5436 | 0 → 0 of 19 |
| m637 (excluded) | 98.51 % → 98.33 % | 0.1198 → 0.1179 | 0 → 0 of 10 |
| m636, m639, m640, m641, m581 | unchanged | unchanged | unchanged |

m636's skew sits in a transform effect on an adjustment layer at opacity 0, which applies nothing. m639 to m641 drive their effects' skew by an expression from a slider; their numbers do not move, which is not explained yet. m847 fails on nearly all of its content before and after, for reasons other than its skews.

Other things we take without evidence:
- **The group's order.** A group draws `T(position) · R(rotate) · slant(skew, axis) · S(scale) · T(−anchor)`: scaled, slanted along its axis, then turned, as the definition orders the group's rows and as our text animators lean their glyphs. No measured case checks a group's skew; m847 slants eight shape groups by it, and its numbers barely move (below).
- **Past 85 degrees.** The group's skew is clamped as the effect's is; no local sample comes near it.

## Legacy Gaussian blur

Older `.aep` projects store `ADBE Gaussian Blur` ("Gaussian Blur (Legacy)") with `-0000` (layer input), `-0001` (`Blurriness`), `-0002` (`Blur Dimensions`, `pdnm` `Horizontal and Vertical|Horizontal|Vertical`, codes `1..=3`), optional `-0003` (`Repeat Edge Pixels`), and `ADBE Force CPU GPU`. Both `m551` (`Blurriness` `30 -> 0` over `0..0.6 s`) and `m790` (`Blurriness` `160`) carry it and omit `-0003`.

| Belief | Evidence | Held, 2026-12-15 |
|---|---|---|
| GB1. Legacy `ADBE Gaussian Blur` blurs at `4/3` the `blurriness` of `ADBE Gaussian Blur 2` / `ADBE Fast Blur` (`sigma ≈ 0.4` vs `0.3` per unit). | On `m551` at `0 s` (`Blurriness = 30`, upper half `y < 1180`), `1.0x` (`30`) errs by `0.01139` mean / `0.01557` RMSE (`34.59 %` failing), while `1.30x–4/3x` (`39–40`) halves failing pixels to `15.5–16.5 %` (`0.0091` mean / `0.0105` RMSE). Across all frames, `m551` improves from `0.0141` (`15.80 %` failing, unmapped) and `0.0126` (`14.43 %`, `1.0x`) to `0.0125` (`13.40 %`, `4/3x`, `0 -> 1` frame passing over floor), and `m790` improves from `0.0289` (`6.90 %` failing, unmapped; settled `0.0436` / `10.34 %`) to `0.0282` (`6.65 %`, `4/3x`; settled `0.0426` / `10.09 %`). | 2 samples (`m551`, `m790`) |

## Basic 3D

`ADBE Basic 3D` stores `-0000` (layer input), `-0001` (Swivel, degrees), `-0002` (Tilt, degrees), `-0003` (Distance to Image), `-0004` (Specular Highlight) and `-0005` (Draw Preview Wireframe). `m843` keeps only `-0000..-0002` (swivel `22 → 0` over `0.21–1.41 s`, tilt `-75 → 0` over `0–0.31 s`, the logo fading in at `0.34–0.45 s`); `m580` animates only the swivel, on an adjustment layer.

| Belief | Evidence | Held, 2026-12-15 |
|---|---|---|
| B3D1. A positive swivel brings the layer's right side nearer, the right-handed turn about y down ([D177](decisions/D177-swivel-tilt-turns-the-layer-plane-before-a-default-camera.md)). | `nakkash diff` on `m843`, all 8 frames: content error `0.0015` with the swivel so, `0.0017` with no turn, `0.0018` with it turned over. | measured |
| B3D2. A positive tilt brings the top nearer, turned after the swivel, seen from the default camera's distance for the box's width. | The same right-handed convention as B3D1; `m843`'s tilt ends before the logo shows and its logo is too small to tell the distance. | derived |

## CC Slant

`CC Slant` stores `-0000` (layer input) and `-0001` (Slant). `m618`, the one corpus sample with it, keeps only those two on twelve full-frame shape layers (slant `±22`, `±23`); its other parameters (stretching, height, floor) are never stored, so their indices are not known.

| Belief | Evidence | Held, 2026-12-15 |
|---|---|---|
| CS1. A slant leans each row by slant / 100 px for each px it stands above the layer's bottom edge, which stays put; a negative slant moves the top left ([D178](decisions/D178-slant-shears-the-box-above-its-floor.md)). | `m618` at 3.0 s, slant `-23`: the reference edge at x = 923 … 1169 over rows 5 … 1075, 0.2299 px a row, the bottom unmoved; the rendered edge on the same pixels on all seven rows measured. | measured |

## Echo

`ADBE Echo` stores `-0000` (layer input), `-0001` (Echo Time, seconds), `-0002` (Number Of Echoes), `-0003` (Starting Intensity, 0..1), `-0004` (Decay, 0..100), and `-0005` (Echo Operator popup `1..=7`: Add, Maximum, Minimum, Screen, Composite In Back, Composite In Front, Blend). Three corpus/reference cases carry it: `m649` (two 3D parented shape layers with `time = -0.001`, `count = 60`, followed by `ADBE Fill`), `m621` (one layer at defaults), and `Title #02` (disabled, `time = 0.09`, `count = 5`, `decay = 0.6`, operator `in-back`).

| Belief | Evidence | Held, 2026-12-15 |
|---|---|---|
| EC1. `echo` samples pre-effect content at `t + k * time` (`k = 0..=count`, weight `intensity * decay^k`) after projecting 3D shape/text layers into canvas coordinates ([D180](decisions/D180-echo-combines-time-offset-samples-of-a-layer.md)). | On `m649` at `f0002.png` (0.5005 s), the reference traces left (`x = 472..520, y = 104..170`) and right (`x = 672..725, y = 120..207`) parented 3D arcs; `nakkash` renders `x = 474..520, y = 109..169` and `x = 674..723, y = 126..203` (darkness sum `112,689` vs reference `112,431`, ratio `0.9977`). `nakkash diff` on `f0002`: mean error `0.000420 → 0.000170`, PSNR `36.44 → 44.58 dB`; `m649` fidelity drops `content_error` `0.000797 → 0.000776` (`0` unsupported). | measured |

## Emboss

The emboss effect stores `-0000` (layer input), `-0001` (Direction, angle degrees clockwise from up), `-0002` (Relief, px `0..=1000`, default `1`), `-0003` (Contrast, percent `0..=32767`, default `100`), `-0004` (Blend With Original, percent `0..=100`, default `0`), plus optional built-in compositing parameters. Five corpus templates carry it (`m561` on an `overlay`-blended adjustment layer with `Relief = 4.2`, `Contrast = 153`; `m591`, `m593`, `m782`, and `m784` inside chromatic flare comps).

| Belief | Evidence | Held, 2026-12-16 |
|---|---|---|
| EM1. `emboss` takes the per-channel symmetric difference `(pos[c] - neg[c])` across `±relief` px along `direction` around `0.5`, scaled by `contrast / 100` ([D185](decisions/D185-emboss-shades-each-channel-by-its-directional-difference.md)). | On `m561` `f0014.png` across interior cyan/dark-blue/pink boundaries under `overlay` (`scale = 0.4541`, `relief = 4.2 * 0.4541 = 1.91` px, `contrast = 1.53`), symmetric `±1.0 * relief` at `1.0 * contrast` reduces interior patch MAE `0.01390 → 0.01006` and RMSE `0.04181 → 0.02498`, beating `±0.5 * relief` (`RMSE 0.02594`) and one-sided `+relief` (`RMSE 0.02521`). | measured |

## Path stroke

The mask-stroke effect stores `-0000` (layer input), `-0001` (Path mask reference, `0` when explicit None, or omitted when defaulting to mask 1), `-0010` (All Masks, checkbox default `false`), `-0011` (Stroke Sequentially, checkbox default `true`), `-0002` (Color), `-0003` (Brush Size, `0..=200`), `-0004` (Brush Hardness, `0..=0.95` default `0.75`), `-0005` (Opacity, `0..=1` default `1`), `-0008` (Start, `%`), `-0009` (End, `%`), `-0006` (Spacing, `%` default `15`), and `-0007` (Paint Style popup `1..=3`: On Original Image, On Transparent, Reveal Original Image). Five corpus templates carry it (`m553`, `m555`, `m594`, `m595`, `m738`).

| Belief | Evidence | Held, 2026-12-16 |
|---|---|---|
| PS1. `Brush Size` specifies the outer brush radius (`2 * size` diameter) with soft radial falloff `(1 - u^2)^(8 * (1 - hardness))`, and omitting `-0001` without `All Masks` strokes the layer's first mask ([D186](decisions/D186-path-stroke-paints-brush-dabs-along-layer-masks.md)). | On `m555` (`f0008.png`, `Brush Size = 3`, `scale = 1.439`, `Hardness = 0.75`, `Spacing = 15%`), the painted horizontal line spans `x = 184..447` matching `x = 445.03 + 4.32` cap reach, with cross-section `[1.00, 0.99, 0.92, 0.48, 0.07, 0.00]` (`6.0` px FWHM) and round cap tip `[1.00, 0.93, 0.68, 0.33, 0.05, 0.00]`; `m553` and `m738` drop solid-white unmasked rectangles (`Adjustment Layer 8`) to crisp `On Transparent` strokes when `-0001` defaults to mask 1. | measured |

## Optical kerning

Projects store optical kerning as the character style's kerning type and leave the composed line's width in the layout cache. Each optically kerned line's width, less its glyph advances and its tracking after every character, is the sum of its pairs' kerns. The cache also holds the kern of each pair (OK2), which the first reading of it missed.

| Belief | Evidence | Held, 2026-12-15 |
|---|---|---|
| OK1. Optical kerning takes the shifted Log-Sum-Exp soft minimum (`SOFTNESS = 0.025` em) over bands where both glyphs have ink (32 bands from baseline to capital height, each capped at 0.4 em), leaves non-inked glyphs such as spaces unkerned, and moves each overlapping pair 0.5 of the way toward a target interpolated between `0.88 × oo` and `0.94 × OO` by character tier (`0.35` for lowercase ascenders, punctuation inheriting its partner's tier) plus `(1 / max(size, 6) - 1 / 72)` em clearance lift below `72` px ([D176](decisions/D176-optical-kerning-from-glyph-profiles.md), [D216](decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md), [D525](decisions/D525-optical-kerning-overhang-cap-case-targets-and-small-size-lift.md)). | Initial D216 fit (`CAP = 0.2`, `SOFTNESS = 0.03`, `OO_SHARE = 0.9`, `PULL = 0.5`) lowered `text_worst` across `m565`–`m769` relative to D176. Extracting all 367 unique non-manual, exact-font per-pair adjustments from composed glyph caches across the 11 optical samples (10 font families) showed `CAP = 0.4`, `SOFTNESS = 0.025`, `0.88`/`0.94` shares, `0.35` ascender blend, punctuation tier inheritance, and `< 72` px lift drop per-pair RMSE `8.75 -> 5.98` thousandths of an em (`-31.7%`), improve true-alignment glyph X RMSE on all 9/9 exact-font samples (`m565` `2.06 -> 1.17`, `m596` `0.93 -> 0.90`, `m603` `2.08 -> 1.48`, `m647` `1.54 -> 0.71`, `m713` `2.39 -> 1.59`, `m714` `1.18 -> 1.04`, `m715` `1.93 -> 1.22`, `m716` `2.27 -> 1.30`, `m769` `1.22 -> 0.54` px), and close `m716` `f0018` `DATE` `A`–`T` screen error from `+38 px` to `+8 px` (`mae_ch 0.0280 -> 0.0091`). A one-character line's width is its advance plus its tracking, so tracking follows the last character too. | measured |
| OK2. A glyph run stores the space after each of its glyphs beyond its own advance: `/G /6` is `<< /0 [ values ] /1 [ counts ] >>`, each value holding for as many glyphs as its count, and a value's `/3` is that space in px. Under optical kerning it is the tracking plus the pair's kern, both times the size and the horizontal scale; under the font's kerning it is the tracking alone, the font's kerns being left out. The import reads the kerns from it ([D433](decisions/D433-an-import-keeps-the-optical-kerns-its-project-stores.md)). | The closing break's glyph, which no pair follows, leaves exactly 0 after the tracking is taken away on all 90 optically kerned lines of the corpus (11 samples, sizes 27 to 597 px, tracking -20 to 170), 7 of them set at a horizontal scale of 1.05. The space differs from glyph to glyph on 87 of the 90 (the other three hold one character or a lone space), and on 1 of the 1,709 lines kerned otherwise | 1,799 lines, 2026-12-27 |

## Superscript, subscript and multi-run leading

Project character runs carry `BaselineOption` (`0` = Normal, `1` = Superscript, `2` = Subscript) alongside empty text layers. `btdk` font defaults and stored line geometries give the scale (`0.583`), vertical shift (`±0.333 × size`), and line baseline steps across mixed-run lines.

| Belief | Evidence | Held, 2026-12-17 |
|---|---|---|
| SS1. Synthesised `superscript` and `subscript` scale size and tracking by `0.583` and shift the baseline by `+0.333` and `-0.333` of the unscaled font size while leaving leading and box first-line drop unscaled ([D216](decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md)). | Stored `btdk` font ratios (`0.583`, `0.333`) in `m735` (`318` px Montserrat-Black `"th"`) and `m736` (`sat 18th` across 4 runs): `m735 text_worst` drops `91.91 -> 3.00` px (`all content_error 0.1318 -> 0.1302`, `settled 0.1171 -> 0.1147`), and `m736 text_worst` drops `92.35 -> 0.02` px (`31 of 31` within). | measured |
| ML1. Multi-run lines step baselines by the maximum run leading on the line (`auto` = `size × auto_leading`, explicit = `leading`), unscaled, and empty text layers match a single stored zero-width placeholder line of `characters <= 1` ([D216](decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md)). | `m736` line 2 mixes runs with leading `132` (`auto` at `110`), `129`, `132`, and `89` px: max run leading (`132.0` px) closes the `+15.00` px Parley line-height mismatch so all `31` texts match within `0.02` px; `m773` (`inf -> 0.01` px, `9 of 9`) and `m817` (`inf -> 0.01` px, `7 of 7`) match single stored `{characters: 1, width: 0.0}` placeholder lines cleanly. | measured |

## 3D extrusion

The shatter extrusion effect stores `-0000` (layer input), `-0002` (`View`, `1` for Rendered), `-0004` (`Render`), `-0006` (`Pattern`), `-0008` (`Custom Shatter Map`), `-0016` (`Extrusion Depth`), `-0018` (`Shatter Threshold`), `-0028`/`-0030` and `-0036`/`-0038` (`Force 1`/`Force 2` Radius and Strength), `-0056` (`Color`), `-0058` (`Opacity`), `-0060`/`-0064`/`-0068` (`Front`/`Side`/`Back Mode` `1..=6`), `-0062`/`-0066`/`-0070` (texture layers), `-0072` (`Camera System`, `1` for Camera Position), `-0074`/`-0076`/`-0078` (`X`/`Y`/`Z Rotation`), `-0080` (`X,Y Position`), `-0082` (`Z Position`), `-0084` (`Focal Length`), `-0086` (`Transform Order` `1..=12`), `-0100`/`-0102`/`-0104`/`-0106`/`-0108`/`-0110` (lighting), and `-0112`/`-0114`/`-0116` (`Material`). All 14 instances across 11 `Dynamic Text Animations.aep` titles set zero force (`Force 1` and `Force 2` at `0`), `View=1`, `Side Mode=1`, `Extrusion Depth=0.45`, `Z Position=8.554428`, `Focal Length=255.39822`, `Light Type=3` with no light layer in the composition, and `Ambient Light=1.15`.

| Belief | Evidence | Held, 2026-12-16 |
|---|---|---|
| EX1. The extrusion camera projects with `zoom = (focal / 35) · W`, `distance = Z · W`, `depth = 0.05 · W · extrusion_depth`, rotation order `Rz(-rz) · Ry(ry) · Rx(rx)` in `xyz` order, and ambient-only lighting when `Light Type = 3` finds no composition light ([D191](decisions/D191-extrude-casts-a-layers-alpha-outline-into-a-lit-solid.md)). | Measured against `Dynamic Text Animations.aep` `Tutorial.mp4` (`Color #01` `#01 Shape 02`, `W = 3840`, screen viewport scale `0.530729`) at `62.5 s` (`01:01`, `rx=29.29°, ry=163.98°, rz=36.15°`, `outer_scale=0.8858`) and `97.5 s` (`01:17`, `rx=18.74°, ry=163.67°, rz=38.31°`, `outer_scale=0.9206`): `F / (35 · Z) = 0.8530` matches the projected star tip diagonals within `< 0.5` px, and `0.05 · 3840 · 0.45 = 86.4` px predicts vertical bottom-wall thickness `18.6` px vs measured `18.5 ± 0.5` px at `62.5 s` and `15.0` px vs measured `15.1` px at `97.5 s`, with `Ambient Light = 1.15` leaving solid walls uniformly lit at `(255, 206, 255)` after post-glow. | measured |

## Gradient ramp scatter

The gradient ramp effect stores `-0006` (`Ramp Scatter`, slider `0..=512`, default `0`) across `9` corpus templates (`15` non-default instances from `1.8` in `m840` to `450` in `m563`).

| Belief | Evidence | Held, 2026-12-16 |
|---|---|---|
| RS1. `scatter` adds a static layer-space uniform dither `±scatter / 65_536` to the unclamped ramp coordinate `t` before `clamp(0, 1)` ([D202](decisions/D202-ramp-scatter-dithers-gradient-position-by-a-layer-hash.md)). | Static frame differences across `m563` (`f0007..f0011`) and `m546` (`f0003..f0004`, `f0006..f0009`) are `0.00`; high-pass RGB residuals on `m546` `f0003` (`scatter = 155.2`) correlate negatively between `R` and `G` (`-0.58`) along the gradient vector while `m797` clamped corners (`t > 1`) have `std = 0.00`; `±scatter / 65_536` preserves exact background `content_error` on `m563` (`0.002261`), `m775` (`0.007466`), and `m790` (`0.001710`) whereas `±scatter / 16_384` and `±scatter / (2·L)` degrade all three. | measured |

## Fast radial blur

The fast radial blur effect stores `-0000` (layer input), `-0001` (`Center`, normalized fraction default `[0.5, 0.5]`), `-0002` (`Amount`, slider `0..=100`, default `50`), `-0003` (`Zoom` popup `1..=3`: `Standard`, `Brightest`, `Darkest`, default `1`), plus optional built-in compositing parameters across `5` corpus templates (`m561` `Amount=72`, `m563` `Amount={70, 85, 94}` with `Zoom=Brightest` and animated `Center`, `m774` `Amount=60`, `m827` and `m840` at omitted defaults).

| Belief | Evidence | Held, 2026-12-16 |
|---|---|---|
| RFB1. Pixels carry outward along rays from `center` with radius-independent exponential decay `(amount / 100)^(1 / 10)` per layer px ([D203](decisions/D203-radial-fast-blur-carries-pixels-outward-along-rays-with-exponential-decay.md)). | On `m827` `f0014` (`Amount = 50`, `Standard`), outward ray half-decay spans `10..15` px at `r = 92`, `195`, `312`, and `450` px (`14.43` px predicted); on `m561` `f0014` (`Shadow`, `Amount = 72` before 3-pass `box-blur` `13`), sweeping `lambda` puts the minimum at `lambda = 30` px (`30.44` px predicted, shadow box MAE `0.01119 → 0.00436`). | measured |
| RFB2. `Brightest` carries `max(x, alpha * prev)` per channel without smearing inward edges ([D203](decisions/D203-radial-fast-blur-carries-pixels-outward-along-rays-with-exponential-decay.md)). | On `m563` `f0004` (`Amount = 70`, `Zoom = Brightest`), 15 clean outer rays decay with `lambda ~ 28.5` px (`28.04` px predicted), and `Brightest` lowers ring MAE `0.04227 → 0.03466` (`f0004`) and `0.11362 → 0.10541` (`f0005`), beating `Standard` (`0.04073`). | measured |

## Color Balance (HLS)

The Color Balance (HLS) effect stores `-0000` (layer input), `-0001` (`Hue`, angle in degrees, default `0`), `-0002` (`Lightness`, slider `-100..=100`, default `0`), `-0003` (`Saturation`, slider `-100..=100`, default `0`), plus optional built-in compositing options across `4` corpus templates (`91` enabled instances: `30` each in `m593`, `m782`, and `m784` on `TR_Light Flare_01..10` layers with expression-driven `Hue` and `Saturation = 20`/`30`; `1` in `m787` on `MAIN COMP/TV EFFECT` with `Lightness = -100`, `Saturation = -50`, layer `opacity = 0.23`).

| Belief | Evidence | Held, 2026-12-17 |
|---|---|---|
| HLS1. Mapping `Hue` in degrees and `Lightness`/`Saturation` in `-100..=100` (`/ 100` to `-1..=1`) onto `hue-saturation` matches the darkened output of Color Balance (HLS) at `Lightness = -100, Saturation = -50` ([D207](decisions/D207-color-balance-hls-maps-to-hue-saturation.md)). | On `m787` (`MAIN COMP/TV EFFECT`, `Lightness = -100`, `Saturation = -50`, `opacity = 0.23`), mapping Color Balance (HLS) to `hue-saturation` drops `all content_error` `0.2251 → 0.1846` and `settled content_error` `0.2259 → 0.1855`, clearing all `91` occurrences across `m593`, `m782`, `m784`, and `m787` with zero scored regressions. | measured |

## Legacy Noise

The legacy Noise effect stores `-0000` (layer input), `-0001` (`Amount of Noise`, slider `0..=100`, default `0`), `-0002` (`Noise Type` / colour noise checkbox, default `true`), and `-0003` (`Clipping` checkbox, default `true`), plus optional built-in compositing options across `5` corpus templates (`15` enabled instances: `m563` `Amount=2`, `m564` `Amount=2`, `m591` `Amount=3` monochromatic `Noise Type=0`, `m595` `11` instances at `Amount=3`, and `m787` `MAIN COMP/TV EFFECT` `Amount=33`).

| Belief | Evidence | Held, 2026-12-17 |
|---|---|---|
| LN1. Mapping legacy Noise `-0001` (`Amount of Noise`, `/ 100`), `-0002` (`color`), and `-0003` (`clipping`) onto `add-noise` clears all `15` corpus occurrences using the same spread and per-channel settings as newer Noise ([D210](decisions/D210-legacy-noise-maps-to-add-noise.md)). | Clears all `15` occurrences across `m563` (`1 → 0`), `m564` (`1 → 0`), `m591` (`1 → 0`, `color: "off"`), `m595` (`11 → 0`), and `m787` (`1 → 0`) with zero regressions on all `9` other canaries; H.264 CRF 23 reference smoothing leaves expected L1 white-noise deltas (`m563` settled `0.0026 → 0.0037`; `m564` `0.0074 → 0.0096`; `m595` `0.0965 → 0.0975`; `m787` `0.2251 → 0.1892` vs baseline). | measured |

## Trim

A trim with `start > end` reverses its emitted outline so later trims, dashes, and tapers read it starting from `start`, and a full-length trim on a single closed outline rotates its starting seam to `offset` while staying closed ([D390](decisions/D390-trim-runs-backwards-when-start-is-after-end.md)).

| Belief | Evidence | Held, 2026-12-23 |
|---|---|---|
| T1. When `start > end`, `trim` emits segments backwards from `start` toward `end` (and reverses wrapped open subpath order). | In `m574 f0002` and `m779 f0002`/`f0011`, `shape-layer-25` chains `trim 1` (`start: 0 -> 1`, `end: 0`, `offset: 65° -> 181°`) into `trim 2` (`0..0.44`) on a 45°-rotated `832x832` square. Swapping `start` and `end` forward draws the top corner, whereas reversing places the chevron at the bottom corner matching the reference. | measured |
| T2. A whole trim (`\|end - start\| >= 1`) on a single closed outline still rotates its seam to `offset` and reverses when `start > end` while staying closed. | At `m574 f0003` and `m779 f0003` (`start = 1`, `end = 0`, `offset = 181°` followed by `trim 0.44`), leaving `width == 1` unrotated keeps `0.00..0.44` while rotating and reversing keeps `0.0628..0.5028`. On the exclusive tip pixels in `m574 f0003`, the unrotated tip `(x:2040..2111, y:615..818)` errs `0.6070` vs `0.0901` hidden (`+0.5169`), while the rotated reversed tip `(x:1067..1266, y:1166..1240)` errs `0.2563` vs `0.4414` hidden (`-0.1852`). In `m779 f0003`, the unrotated tip `(x:1200..1271, y:1455..1658)` errs `0.2050` vs `0.0900` hidden (`+0.1150`), while the rotated reversed tip `(x:227..426, y:2006..2080)` errs `0.1972` vs `0.2460` hidden (`-0.0488`). | measured |

## Tiled displacement map

When `displacement-map` tiles its map (`behaviour: "tile"`), repeats start from the top-left corner of the target box (or the composition canvas on an adjusting layer per [D424](decisions/D424-a-map-lies-on-the-canvas-an-adjusting-layer-adjusts.md)) rather than centring a tile on the target's middle ([D506](decisions/D506-a-tiled-displacement-map-starts-at-the-top-left-corner.md)).

| Belief | Evidence | Held, 2026-12-27 |
|---|---|---|
| DM1. `behaviour: "tile"` starts tiling at `target.origin()` (`map.origin() + (x - target.origin()) mod map.size()`). | `m574` (`3840x2160`) and `m779` (`2160x3840`) both tile the `1920x1080` `glitch-map-h-1` composition whose solids end at `x = 1908` and (when its taller layer is inactive) `y = 920`. In `m574 f0002`, the reference seam lies at `x = 1907/1908` (`1939` with stereo offset) instead of centred tiling's `960` and `2867`. In `m779 f0002`, the seam lies at `x = 1907/1908` instead of `2028`. In `m779 f0012`, the `y = 920` edge lies at `y = 2000` (`1080 + 920`) and `f0002`/`f0003`/`f0011` show the `y = 1080` edge at `y = 2160` (`1080 + 1080`) instead of `2300` and `2460`. Switching to top-left tiling improves all six active frames across `m574` and `m779` (`m574 f0002` `0.0912 -> 0.0861`, `f0003` `0.5088 -> 0.4040`; `m779 f0002` `0.3808 -> 0.3772`, `f0003` `0.3305 -> 0.2625`, `f0011` `0.4603 -> 0.4445`, `f0012` `0.4414 -> 0.4077`). | measured |

## Twirl

`twirl` measures `radius` as a percentage of the layer's own un-grown longer side (`max(width, height)`), with circular raised-cosine falloff `0.5 · (1 + cos(π · r / max_r))` inside `max_r` ([D511](decisions/D511-twirl-uses-longer-side-radius-and-raised-cosine-falloff.md)).

| Belief | Evidence | Held, 2026-12-28 |
|---|---|---|
| TW1. `twirl` uses `max_r = (radius / 100) · max(width, height)` of the layer's own box (not grown by earlier effects) and circular raised-cosine falloff `0.5 · (1 + cos(π · r / max_r))`. | On `m566` `f0009` (`text-3/distortion-3`, `1920x1080`, `radius = 50%`, `center = [960, 540]` after `transform` scale `~1.12`), a 442-point subpixel edge fit gives free `R = 963.5 px` (matching `0.5 · 1920 = 960 px`, `rmse = 0.274 px`) vs `0.875 px` on grown `1073 px`, `0.709 px` elliptical, and `3.163 px` quadratic. With the rebuilt binary, `m566` content error drops `0.20154 -> 0.03090` on `f0009` and `0.02701 -> 0.02192` on `f0010` (`m573`: `f0008` `0.008304 -> 0.008365`, `f0012` `0.008938 -> 0.008771`, `f0016` `0.009321 -> 0.009181`). | measured |

## Footage alpha interpretation

A footage item's `sspc` record stores its colour depth (`u16` at `0x3E`), alpha flags (`u8` at `0x45`), matte RGB (`[u8; 3]` at `0x46..0x48`), and alpha mode (`u8` at `0x49`: `0` straight, `1` premultiplied, `3` ignore or no alpha) ([D513](decisions/D513-image-and-video-layers-interpret-their-alpha-channel.md)).

| Belief | Evidence | Held, 2026-12-28 |
|---|---|---|
| FA1. On 4-channel file and sequence footage (`depth` in `32 \| 64 \| 128`), `sspc` `0x49` selects straight (`0`), premultiplied over `0x46..0x48` (`1`), or ignore (`3`), while 24-bit and 0-bit items store `0x49 = 3` and have no alpha channel to ignore. | Across the 198-sample corpus (`501` non-solid `sspc` records, all 222-byte): `84` are 32-bit straight (`0x45=0, rgb=[0,0,0], 0x49=0`); `5` are 32-bit premultiplied on black (`0x45=1, rgb=[0,0,0], 0x49=1`) in `m561` (`Lines_1.mov`), `m771` (`Shapes.mov`, excluded), `m818` (`particles.mov`), and `m840` (`Matte 1.mov`, ×2); `1` is 32-bit ignore (`0x45=0, 0x49=3`) in `m835` (`Untitled-1_0000_Line-2.png`, excluded); and `411` are 24-bit or 0-bit with `0x49=3`. On `m818` (`particles.mov`, 32-bit ARGB `rle `), `166,212` semi-transparent pixels on frame 30 all satisfy `RGB <= A`. Treating both `glitteer-mov` and `glitteer-mov-2` as premultiplied removes the dark bokeh halos (`f0003` MAE `0.04315 -> 0.00578`, `big(>0.08)` `27.80% -> 0.09%`; `f0008` MAE `0.02428 -> 0.01703`, `big(>0.08)` `12.03% -> 6.87%`, outperforming a post-layer `remove-color-matting` prototype at `0.00777` / `0.01744`). | measured |

## Spatial motion path speed handles

On a spatial motion path timed by a `speed(...)` curve, any handle whose rise leaves `[0, length]` is scaled back along its tangent ray so the speed at the key is preserved while the handle ordinate lands on `[0, length]` ([D519](decisions/D519-ray-scale-overshooting-spatial-speed-handles.md)).

| Belief | Evidence | Held, 2026-12-30 |
|---|---|---|
| SP1. Spatial `speed(...)` handles ray-scale along their tangent ray into `[0, length]` rather than extrapolating or clamping only their ordinate. | On `m713` (`hexagons-column/control-1` and `control-2`, `dt = 44/30 s`, `length = 186 px`, `speed(1992.857143, 0.14, 0, 0.66)`, `y1 = 2.200`), raw handles overshoot up to `s = 1.323` and naive Y-clamping misses `f0014` (`p = 5/44`) by `-11 px`, while ray-scaling matches `f0014` (`0.6432` vs `0.6399`, `+0.40 px`), `f0012` (`0.9039` vs `0.9034`, `+0.06 px`), `f0015` (`0.9611` vs `0.9639`, `-0.35 px`), and `f0013` (`0.9928` vs `0.9919`, `+0.11 px`). On `m565` `f0004` (`shape-layer-3/4`, curved `length = 488.6 px`, `y1 = 1.118`, `p = 25/29`), ray-scaling predicts `(+2.15, -3.84) px` shift versus measured `(+2.07, -3.76) px` even though `s < 1`. On `m544` `f0005` (`transition/white-2` and `white`, `length = 1093 px`, `y2 = -0.892`), ray-scaling matches edges within `~1 px` (`176.3` vs `175`, `736.6` vs `735`) whereas naive Y-clamping misses by `87 px` and `315 px`. Rebuilt local RGB MAE drops across every affected frame: `m713` `f0012`–`f0016` (`0.015406 → 0.009219`, `0.012105 → 0.009108`, `0.016247 → 0.009249`, `0.014628 → 0.009201`, `0.011767 → 0.009963`), `m565` `f0004` (`0.005195 → 0.005138`), and `m544` `f0005` (`0.015254 → 0.003835`). | measured |

## Lens flare

`lens-flare` applies `blend` after clamping and screening the flare, scales radius linearly with `brightness.clamp(0.35, 2.5)`, and draws `prime-105` as a smooth isotropic core and corona without diffraction spikes or a ring at `rn = 0.55` ([D526](decisions/D526-lens-flare-post-clamp-blend-linear-radius-and-prime-105-profile.md)).

| Belief | Evidence | Held, 2026-12-31 |
|---|---|---|
| LF1. `lens-flare` blends after clamping/screening, scales radius linearly with `brightness` (floor `0.35`) with amplitude `sqrt(brightness)`, and `prime-105` renders smoothly without spikes or a chromatic ring. | Inverting `m563`'s post-flare stack (`hue-saturation`, `brightness-contrast`, `curves`) on `f0004`–`f0006` shows an isotropic monotonically decaying reference with no 12-spoke pinwheel and no ring bump at `rn = 0.55`, while `m774` (`brightness = 0.651894`, `blend = 0.72`) requires post-clamp blending and narrower radius to match both its bright bottom core and tighter outer skirt. Rebuilt local single-frame MAE drops on every active frame: `m563` `f0004`–`f0006` (`0.01243 → 0.01213`, `0.01760 → 0.01437`, `0.00979 → 0.00766`; `f0007` unchanged at `0.00435`) and `m774` `f0002`, `f0005`, `f0008`, `f0012`, `f0016` (`0.04614 → 0.04227`, `0.02849 → 0.02693`, `0.02803 → 0.02636`, `0.03619 → 0.03393`, `0.02013 → 0.01899`; bottom region `y > 700, x = 500..1420` down `0.0063`–`0.0126`). | measured |




