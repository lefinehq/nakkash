# Edge-glow style: looks `e01`–`e10` and `ed<seed>`

## Contents
- Layers
- Families and keys
- Motion, palette and framing
- Picked looks

## Layers

`edge.py` draws the third style at 3840×2160 (2160×3840 for portrait frames). Its layers, in the colour comp
`backdrop`:

| layer | what it is |
|---|---|
| `ground` | Full-frame rect in slot `background`: OKLCH lightness 0.11 (`night`) or 0.17 (`dusk`), with a trace of the hue. |
| `glow-N-halo` | An ellipse lying along the edge, 1.1 × the frame's short side across and 1.6–2.2 times that along, Gaussian blur 0.6 × the short side, slot `halo` (the saturated colour). |
| `glow-N-glow` | 1.0 × across, blur 0.22 ×, slot `glow` (lighter, hue shifted), 90 % opacity. |
| `glow-N-core` | 0.95 × across, blur 0.17 ×, slot `core` (near white, tinted). A large disc that only just breaks the edge, so it reads as a bright rim. |
| `noise` | Adjustment layer: monochrome noise `noise` 2 %. |

Each tier is placed by how far its unblurred edge comes into the frame: 0.28 (halo), 0.14 (glow) and 0.07
(core) of the short side, times 0.85–1.15 from the seed, times (1 − 0.25 × `spread`). A second glow in a design
is weaker (its opacities × 0.4–0.9).

## Families and keys

Families (`family`, for an `ed` design):
- **horizon**: one glow below the bottom edge, a crescent of light along it.
- **eclipse**: one glow below and a weaker one above, offset from each other.
- **corner**: one glow in a corner, sometimes a weaker one in the opposite corner.
- **side**: one glow beyond the left or right edge, sometimes a weaker one beyond the other.

Keys (`key`): `night` (about two in three) or `dusk`, a lifted ground.

## Motion, palette and framing

**Motion.** Each glow slides to and fro along its edge on a long, flat ellipse (520 × 90 px at 4K × `motion`,
one turn per ~20 s, with a tempo surge) and breathes (±5 % scale, one cycle per ~9 s). A glow's three tiers ride
one pivot (`glow-N`), so `nakkash check` counts each glow as one moving thing and its `crowd` rule (at most four at
once) holds; only the halo adds a motion of its own, trailing the pivot by a phase that `flow` sets, so the light
flows rather than moving as one block.

Palette and framing work as for light rays: a palette re-hues `halo`, `glow` and `core` and leaves
`background` alone; portrait frames draw the seed on a portrait canvas. `cloud`, `shimmer` and `borrow` do nothing.

## Picked looks

| look | seed | design |
|---|---|---|
| `e01` | ed18 | eclipse, violet |
| `e02` | ed4 | horizon, cyan to white |
| `e03` | ed14 | horizon, violet to pink |
| `e04` | ed10 | eclipse, blue |
| `e05` | ed22 | corner, rose |
| `e06` | ed40 | side, violet |
| `e07` | ed7 | horizon, green, dusk |
| `e08` | ed50 | side pair, blue |
| `e09` | ed11 | corner, cyan, dusk |
| `e10` | ed5 | eclipse, magenta |

Over 24 seeds at 480×270 the light covers 17.5 % of the frame (luma above 45 of 255) at a mean luma of 29, so
most of the frame stays dark for text. About three seeds in four are good; reject muddy olive and brown hues.
