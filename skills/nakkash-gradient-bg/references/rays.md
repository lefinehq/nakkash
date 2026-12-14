# Light-ray style: looks `r01`–`r10` and `rd<seed>`

## Contents
- Layers
- Families and keys
- Motion, framing and palette
- Picked looks

## Layers

`rays.py` draws the second style at 3840×2160 (2160×3840 for portrait frames). Its layers, in the colour comp `backdrop`:

| layer | what it is |
|---|---|
| `ground` | Full-frame rect in slot `background`: near-black (`dark`) or near-white (`light`). |
| `blob-1..3` | A smooth closed path, fill slot `blob-N`, stroke slot `rim-N` (60–120 px). Effects in order: Turbulent Displace `bulge` (70–170 gentle, or 850–1300 torn, in about 70 % of designs; size 360–520), a zoom `radial-blur` of 18–40 about a point beside the blob, then a zoom `radial-blur` of slot `ray-length` about the vanishing point (`edges: repeat`). |
| `haze` | With `spread`: a wide, very soft pool of the ground colour over the middle, opacity 0.45 × `spread`. |
| `noise` | Adjustment layer: monochrome noise `noise` 2 %. |

The path is drawn in frame px with the layer's anchor on it, so the blur centres are frame px too.

## Families and keys

Families (`family`, for an `rd` design):
- **burst**: the vanishing point near the middle, rays in every direction. Blobs ring it, pushed out by `spread`.
- **fan**: the vanishing point at a side or corner, rays fanning across the frame.
- **dawn**: the vanishing point just below (sometimes above) the frame, rays rising like light over a horizon.

Keys (`key`): `dark` (about two designs in three) or `light`. Light designs use bigger (1.35×), darker,
more saturated blobs, because the blur thins every ray towards white.

## Motion, framing and palette

**Motion.** Each blob drifts on a small ellipse (140 × 90 px at 4K × `motion`) with a tempo surge, its bulge field
circles once per ~14 s (`flow` scales the circle, so the lobes churn), its fan centre circles, and the shared
vanishing point travels a slow ellipse (160 × 110 px), so the rays sweep. Every path closes in the loop.

**Framing.** Portrait sizes are not turned: the seed is drawn again on a 2160×3840 canvas, so a dawn keeps its
horizon at the bottom and the rays keep their spread. A turned or narrowly cropped landscape design loses one
or the other. `turn`, `focus` and `zoom` still apply.

**Palette.** Ray looks keep their own colours unless the recipe sets `palette`; a palette name re-hues the blob
and rim slots and leaves `background` alone. `cloud`, `shimmer` and `borrow` do nothing here.

## Picked looks

| look | seed | design |
|---|---|---|
| `r01` | rd22 | dark burst, magenta and red |
| `r02` | rd8 | light burst, violet and sea green |
| `r03` | rd3 | dark dawn, warm |
| `r04` | rd25 | light burst, blue |
| `r05` | rd13 | dark burst, green |
| `r06` | rd10 | light dawn, coral |
| `r07` | rd41 | dark burst, ember |
| `r08` | rd38 | light dawn, pink |
| `r09` | rd15 | dark fan, teal and olive |
| `r10` | rd43 | dark dawn, violet |

To find a fresh ray look, `sheet` `rd` seeds with `--cell 960x540` and pick by eye; about one in three is good.
Reject designs where a single blob fills the frame flat, and light designs that wash out to white.
