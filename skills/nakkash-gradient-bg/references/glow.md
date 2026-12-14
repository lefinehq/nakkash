# Glow style: looks `01`–`10` and `d<seed>`

`design.py` draws this style: flat shapes with glow, smeared into luminous bands by a spin radial blur about a
nearby centre, over a ramp background and a lens-warped light, with blurred fractal-noise cloud light through it.

## Contents
- Layers
- Families and keys
- Picked looks
- Motion
- Editing the scene directly

## Layers

Each design is drawn at 3840×2160 and reframed to any size. Its layers:

| layer | what it is |
|---|---|
| `floor` | Opaque full-frame rect in the page colour, so blended layers never meet a transparent edge. |
| `background` | Full-frame rect. Vertical ramp `color-04` (black) → `color-05` (deep colour). Directional blur 900 at 225°. |
| `element` | The light: a U-shaped band hugging the left, right and bottom edges. Horizontal ramp `color-01` → `color-02`, box blur `blur-radius` 45, directional blur `blur-length` 450–950 at 40°, a 9000 px lens near the bottom centre. |
| `haze` | With `spread`: a wide, very soft pool of slot `haze` over the middle. |
| `form-1..3` | Comps, each holding one flat shape: fill slot `form-N`, glow 140 (threshold slot `glow-threshold`). The comp layer has a spin radial blur of `amount` (42° × (1 + 0.6 × spread)), about a centre 110–240 px off the shape's own centre, so its edges smear too. |
| `clouds` | With `cloud`: a mid-grey rect 800 px larger than the frame, basic fractal noise (complexity 3, scale 14, contrast 1.8) blurred 44, blended `overlay` at 0.75 × `cloud`: soft shade and light that keeps dark areas dark. |
| `cloud-light` | With `cloud`: a second, larger noise field (scale 18) multiplied into slot `form-1`, blurred 60, `screen` at 0.6 × `cloud`: coloured cloud light drifting into the dark. |
| `noise` | Adjustment layer: monochrome noise `noise` 2 %. |

## Families and keys

Families (`family`, for a `d` design):
- **bowl**: one large dark oval ringed by 1–2 bands, sometimes with sliver echoes in a corner.
- **sweep**: 2–3 broad parallel arcs around a centre far off the frame.
- **fold**: two ovals side by side, overlapping.

Keys (`key`):
- **bright**: a lit bowl, glow threshold 0.42. About one design in five.
- **moody**: deep tones, glow threshold 0.85–1.

## Picked looks

A named look keeps its palette unless the recipe sets one.

| look | seed | palette | design |
|---|---|---|---|
| `01` | d2 | violet | bright bowl |
| `02` | d3 | ocean | bowl |
| `03` | d5 | teal | sweep |
| `04` | d7 | dusk | sweep |
| `05` | d10 | violet | bowl + sliver |
| `06` | d12 | glacier | fold |
| `07` | d15 | ocean | bright bowl |
| `08` | d16 | dusk | sweep |
| `09` | d18 | rose | bright bowl |
| `10` | d19 | violet | bowl |

To find a fresh glow look, `sheet` 12–24 `d` seeds and pick by eye; about two in three are good. Reject muddy
warm palettes in low light, and folds whose bands read as flat cartoon shapes.

## Motion

`motion` scales how far each of these travels:
- Every form comp orbits its place in one shared direction, like a current. Nearer forms ride larger, quicker
  ellipses, which gives depth.
- All speeds ebb and surge together once per loop (tempo 0.45). Nothing stops or reverses.
- The light drifts against the current.
- Spin centres circle, so the bands' light sweeps round.
- The lens centre and the ramp ends circle, so the bowl bends and the colour slides.

`flow` puts Turbulent Displace (size 1000, amount 35/45 × flow at 4K) on each form, before its spin blur, and on
the light. Its noise field is carried round a circle once per loop.

Form comps are padded 600 px at 4K (`PAD` in `gradbg.py`), so moving forms never show a clip edge; raise it for
big turns.

## Editing the scene directly

Beyond the recipe, edit the output scene itself. Ids and slots stay readable, so any number can be changed
(blur lengths, lens radius, glow, a form's path):
- ids: `floor`, `background`, `element`, `form-N`, `clouds`, `cloud-light`, `noise`;
- slots: `color-01/02/04/05`, `form-N`, `blur-radius`, `blur-length`, `amount`, `glow-threshold`, `noise`.
