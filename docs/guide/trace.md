# Tracing a picture

`nakkash trace` turns a flat-colour picture into a scene you can animate: a drawing of flat fills and ink lines, in PNG (its alpha kept) or JPEG, becomes shape layers, one a colour, with the ink on top ([D125](../design/decisions.md#d125-a-raster-picture-is-traced-into-shared-boundary-colour-regions-under-its-ink)).

```
nakkash trace examples/trace/mug.png -o mug.json --report
wrote mug.json: 7 layers, 8 fill and 5 ink regions, 21 paths (9 fill, 7 ink, 5 trap)
  ink IoU        0.9359
  fill ΔE2000    mean 0.11, 0.40 % of fill pixels over 10
  ...
nakkash check mug.json
```

The scene is the picture's size and one frame long. Its layers, bottom first:

- **`fill-01`, `fill-02`, …:** one layer a colour, the largest first. Each region is a closed path filled `nonzero`, its holes running the other way.
- **`dark-fill`:** the ink's colour where it is wider than a line, such as a black jacket.
- **`ink`:** the lines, as filled outlines.

Neighbouring regions share their boundary exactly: it is traced once and fitted once. Where a colour meets one drawn above it, a thin stroke of its own colour (a trap) runs under that boundary, so no background shows between them.

## What it does

1. **Colours.** Grain is smoothed, then a palette is found in CIE Lab. A small colour that is clearly different from its surroundings, such as a pin or a collar, gets its own entry however few pixels it has. Colours closer than `--merge` are one.
2. **Specks.** Antialiased rims go to the two colours they mix. Regions under `--min-area` join their closest neighbour, unless their colour is clearly their own (`--keep`).
3. **Ink.** The darkest near-neutral colour is the ink. Where it runs in a band no wider than `--ink-width` it is ink; wider, it is a dark fill. So dark-grey cloth stays a fill, and lines drawn on a black fill stay lines. The fills continue under the ink to its middle.
4. **Outlines.** Boundaries are placed between pixels where the antialiasing puts them, then fitted with béziers to `--tolerance`, keeping corners sharper than `--corner`.

## Options

| Option | Default | What it does |
|---|---|---|
| `--colors N` | every colour `--merge` apart | The most colours, the ink included. |
| `--palette #RRGGBB,…` | | A fixed palette: each pixel takes the nearest colour, drawn as given. |
| `--merge ΔE` | 8 | Colours closer than this (CIEDE2000) are one. Lower it for subtle tints; raise it for grainy scans. |
| `--min-area PX` | 16 | Regions under this many pixels join their closest neighbour. |
| `--keep ΔE` | 12 | A smaller region stays when its colour is this far from every neighbour's (CIEDE2000, lightness weighed half). |
| `--denoise ΔE` | 6 | How strong the grain smoothing is; 0 turns it off. |
| `--ink auto\|off\|#RRGGBB` | `auto` | Which colour is the ink. Name it for coloured line art (brown lines). |
| `--ink-width PX` | three times the typical line | The widest dark band that is ink. |
| `--tolerance PX` | 0.5 | How far an outline may stray from the pixels' edge. |
| `--corner DEG` | 60 | The least turn that is a corner. |
| `--trap PX` | 2 | The width of the strokes under shared boundaries; 0 for none. |
| `--keep-background` | | Draw the background's regions too. By default the colour around the picture's edge becomes the scene's `bg`. |
| `--report` | | Draw the traced scene at the picture's size and print ink IoU, the fills' ΔE, regions and paths. |
| `--json` | | Print the summary as JSON. |

The global `--mem-mib` sets the memory budget. A trace holds up to 96 bytes a pixel, and refuses a picture that would pass the budget rather than swap.

## Reading the report

- **Ink IoU** compares the ink the trace found with its `ink` layer drawn alone: 1 is a perfect outline. Lines 1 to 3 px wide in small pictures score lowest, since an outline of a hairline is mostly edge.
- **Fill ΔE2000** is the mean colour difference between the picture and the traced scene over everything that is not ink. Under 2 is hard to see. The share over 10 points at regions whose colour went wrong.
- **Paths** counts the fill outlines, the ink outlines and the traps.

## Planned

Ink as real strokes with a width profile (phase 2), splitting a traced figure into parts for a rig (phase 3), and the report as a quality gate (phase 4) are tracked in [issue 426](https://github.com/lefinehq/nakkash/issues/426).
