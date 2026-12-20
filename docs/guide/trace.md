# Tracing a picture

`nakkash trace` turns a flat-colour picture into a scene you can animate: a drawing of flat fills and ink lines, in PNG (its alpha kept) or JPEG, becomes shape layers, one a colour, with the ink on top as strokes ([D125](../design/decisions/D125-a-raster-picture-is-traced-into-shared-boundary-colour.md), [D126](../design/decisions/D126-ink-is-traced-as-strokes-along-its-centrelines-their-width-a.md)). With `--gate` it checks its own work and fails when the traced scene drifts from the picture ([D136](../design/decisions/D136-a-trace-is-gated-on-its-failure-modes-and-close-colours-are.md)).

```
nakkash trace examples/trace/mug.png -o mug.json --gate
wrote mug.json: 6 layers, 6 fill and 4 ink regions, 9 paths (7 fill, 0 ink, 2 trap), 8 ink strokes
  ink IoU        0.9563
  fill ΔE2000    mean 0.08, 0.28 % of fill pixels over 10
  wrong          0.000 % of the picture, 0 pieces, the largest 0 px
  ...
  ink as         strokes  IoU 0.9563, 8 strokes and 0 outlines of 52 segments, 0 of 8 junctions artefacts
  ink as         fills    IoU 0.9470, 0 strokes and 8 outlines of 91 segments, 0 of 8 junctions artefacts
  gate           passed
nakkash check mug.json
```

The scene is the picture's size and one frame long. Its layers, bottom first:

- **`fill-01`, `fill-02`, …:** one layer a colour, the largest first. Each region is a closed path filled `nonzero`, its holes running the other way.
- **`dark-fill`:** the ink's colour where it is wider than a line, such as a black jacket.
- **`ink`:** the lines, each a stroke along its middle with round caps, its width along it a taper (`taper-start-length`, `taper-end-width`, …, in px), so you can thin, taper, wave or trim it like any stroke. Blobs that are no line (a pupil, a pool where lines meet, a dash too short) are filled outlines in the same layer. With `--ink fills` the whole ink is filled outlines.

Neighbouring regions share their boundary exactly: it is traced once and fitted once. Where a colour meets one drawn above it, a thin stroke of its own colour (a trap) runs under that boundary, so no background shows between them.

## What it does

1. **Colours.** Grain is smoothed, then a palette is found in CIE Lab. A small colour that is clearly different from its surroundings, such as a pin or a collar, gets its own entry however few pixels it has. Colours closer than `--merge` are one, unless the picture draws them as shapes meeting at a crisp edge: black lines on a near-black fill, or a dark shading on a teal hoodie, stay two colours. Grain (a scatter, not shapes) and a soft gradient (a slope, not an edge) do not split.
2. **Specks.** Antialiased rims go to the two colours they mix, the rims of lines one or two pixels wide too. Regions under `--min-area` join their closest neighbour, unless their colour is clearly their own (`--keep`).
3. **Ink.** The darkest near-neutral colour is the ink. Where it runs in a band no wider than `--ink-width` it is ink; wider, it is a dark fill. So dark-grey cloth stays a fill, and lines drawn on a black fill stay lines. A line too thin for any pixel to take the ink's colour, drawn only in greys, is ink too, unless it lies in the ink's own colour: a grey highlight in black hair is a fill. The fills continue under the ink to its middle.
4. **Outlines.** Boundaries are placed between pixels where the antialiasing puts them, then fitted with béziers to `--tolerance`, keeping corners sharper than `--corner`.
5. **Strokes.** The ink is thinned to its centrelines. Where lines meet, two that run on into each other (within 60°) stay one stroke: a T keeps its bar, an X is two strokes. Across each point, the antialiasing gives the line's width and middle to a fraction of a pixel, so lines one or two pixels wide in small pictures come out right. The widths become the stroke's taper; a line that swells twice is cut where it dips. Ends are carried to where the ink stops.

## Options

| Option | Default | What it does |
|---|---|---|
| `--colors N` | every colour `--merge` apart | The most colours, the ink included. |
| `--palette #RRGGBB,…` | | A fixed palette: each pixel takes the nearest colour, drawn as given. |
| `--merge ΔE` | 8 | Colours closer than this (CIEDE2000) are one. Lower it for subtle tints; raise it for grainy scans. |
| `--min-area PX` | 16 | Regions under this many pixels join their closest neighbour. |
| `--keep ΔE` | 12 | A smaller region stays when its colour is this far from every neighbour's (CIEDE2000, lightness weighed half). |
| `--denoise ΔE` | 6 | How strong the grain smoothing is; 0 turns it off. |
| `--ink strokes\|fills` | `strokes` | How the ink is drawn: strokes along its centrelines with a tapered width, or filled outlines. |
| `--ink-color auto\|off\|#RRGGBB` | `auto` | Which colour is the ink. Name it for coloured line art (brown lines). |
| `--ink-width PX` | three times the typical line | The widest dark band that is ink. |
| `--tolerance PX` | 0.5 | How far an outline may stray from the pixels' edge; a stroke's middle is held to a third of it, and its width to it. |
| `--corner DEG` | 60 | The least turn that is a corner. |
| `--trap PX` | 2 | The width of the strokes under shared boundaries; 0 for none. |
| `--keep-background` | | Draw the background's regions too. By default the colour around the picture's edge becomes the scene's `bg`. |
| `--report` | | Draw the traced scene at the picture's size and print ink IoU, the fills' ΔE, what is drawn wrong, regions and paths, and the ink traced both ways. |
| `--gate [FILE]` | | Report, and exit 1 when a measure is past its limit: the defaults below, or the limits a JSON file names. |
| `--json` | | Print the summary as JSON. |

The global `--mem-mib` sets the memory budget. A trace holds up to 96 bytes a pixel, and refuses a picture that would pass the budget rather than swap.

## Reading the report

- **Ink IoU** compares the ink the trace found with its `ink` layer drawn alone: 1 is a perfect match. Lines 1 to 3 px wide in small pictures score lowest, since a hairline is mostly edge.
- **Fill ΔE2000** is the mean colour difference between the picture and the traced scene over everything that is not ink. Under 2 is hard to see. The share over 10 points at regions whose colour went wrong.
- **Wrong** is the share of the picture drawn more than 10 off where the traced scene has no edge nearby, in pieces of 3 px or more: a region lost (a pin gone grey), recoloured (cloth gone black, a teal taken for ink) or a line dropped. An edge drawn a fraction of a pixel off is not wrong. The largest piece points at the worst place.
- **Paths** counts the fill outlines, the ink outlines and the traps; the strokes are counted beside them.
- **Ink as** compares the ink drawn as strokes and as fills: IoU, strokes, outlines, segments, and junction artefacts. A junction (three or more lines meeting) is an artefact when more than a quarter of the ink pixels around it are drawn wrong: a blob, a notch or a gap.

## The gate

`--gate` holds the report to limits and exits 1 when one is passed, listing each (`gate  wrong 0.0031 is over its most 0.0020`; with `--json`, under `gate.breaches`). The defaults suit a drawing of about a megapixel:

| Limit | Default | |
|---|---|---|
| `ink-iou` | 0.9 | the least ink IoU |
| `fill-delta-e` | 2.5 | the most mean ΔE of the fills |
| `fill-far` | 0.05 | the most share of fill pixels over 10 |
| `wrong` | 0.002 | the most share of the picture drawn wrong |
| `wrong-largest` | 64 | the largest wrong piece, in px |
| `junction-artefacts` | 0.15 | the most share of junctions that are artefacts, once there are 20 |

A gate file sets the limits it names and keeps the rest, for a small picture with hairlines:

```json
{ "ink-iou": 0.8, "wrong-largest": 120 }
```

```
nakkash trace small.png -o small.json --gate small-gate.json
```

## Parts for a rig

```sh
nakkash trace examples/trace/figure.png --rig -o figure.json
```

`--rig` splits a figure drawn in a rest pose (arms and legs apart from the body) on a plain background into parts, each a layer bound to a bone ([D141](../design/decisions/D141-a-traced-figure-is-split-into-rig-parts-along-its-medial.md)):

- `torso`, `head`, and `upper-arm-`, `forearm-`, `hand-`, `thigh-`, `shin-` and `foot-` each `left` and `right` as the picture shows them; `accessory-1` upwards for anything else reaching out on its own.
- Each part's bone (`bone-forearm-left`) turns about its joint. The arms and legs are IK chains ([D127](../design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md)): move `target-hand-left` or `target-foot-right` and the limb follows; turn `bone-head` or `bone-hand-left` directly.
- Each part is filled in under its children's joints, in its own colour with its ink rim, so a bent elbow or knee leaves no hole. `--no-caps` leaves the parts as cut.

The joints are found from the figure's shape and colours: a wrist or ankle where a sleeve or trouser ends, else where the limb turns or narrows; an elbow or knee halfway. The command prints each part with its parent, pivot and size; `--json` prints them as JSON.

### Arms over the body

An arm drawn across the body, or hanging down its side, does not show in the figure's outline. When the outline shows fewer than two arms, `--rig` looks for them inside the torso ([D164](../design/decisions/D164-an-arm-drawn-over-the-body-is-found-by-segmenting-the-torso.md)):

- The torso is cut into its colour regions, ink apart. Every region but the largest (the body) is a seed, and each seed gets a mask. Masks that touch, or lie an ink line apart (a sleeve and its glove), are one group.
- A group is an arm when it is long for its width and meets the figure's outline at its shoulder, above the pelvis, while its hand rests inside the figure or hangs well below the shoulder. A band across the body, such as a belt, a pocket or a button, is not an arm.
- The arm is split into upper arm, forearm and hand as an arm in the outline is, and drawn above the torso. The torso is filled in under the arm with its own colour, so the arm can swing away and leave no hole.

`--segment` picks what masks the seeds:

| `--segment` | masks from |
|---|---|
| `auto` (the default) | the local segmentation model when its files are in the model store, else the regions themselves |
| `model` | the model, or an error when it is missing |
| `ink` | the regions themselves: no model, the same on every machine |
| `off` | nothing: arms over the body stay in the torso |

The model is SAM 2.1's `segment.video` from the model lock. It needs a nakkash built with `--features ml` and its files fetched or imported (`nakkash ml models fetch`); nothing is downloaded here. The command says which one ran: `arms over the body: ink regions (no model: …)`, or `model segment.video (SAM 2.1)`; with `--json`, under `segmentation`.

The model helps where no ink closes the arm off from the body, for example a sleeve the jacket's colour whose inner line stops short of the armpit: the regions run on into the body there, so they find only the glove. Arms that cross each other, or reach past the body's far side, are not found yet.

## Planned

For `--rig`: arms that cross, a leg over the other, and which limb is behind (the far arm of a three-quarter view).

A line tapering to a point thinner than a pixel ends a little short of its drawn tip, and two lines closer than their antialiasing read as one. Try `--ink fills` when a drawing is more shapes than lines.
