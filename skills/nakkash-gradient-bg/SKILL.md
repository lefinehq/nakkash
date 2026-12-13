---
name: nakkash-gradient-bg
description: Make soft, cloudy, glowing gradient backgrounds and seamless loops with nakkash (a dark bowl ringed by soft luminous bands, broad sweeping arcs, folded two-lobed bowls, drifting cloud light, fine film grain) at any size, colour and length, and edit them end to end. Use for a motion background, a looping backdrop behind titles or UI, an ambient brand loop, or a "grainy gradient / aurora" look.
---

# Gradient backgrounds with nakkash

The generic loop (scene → `nakkash check` → frames → render) is the `nakkash` skill. This skill adds:
- **`design.py`** draws original designs from a seed:
  - flat shapes with glow;
  - a spin radial blur about a nearby centre smears them into luminous bands;
  - they sit over a ramp background and a lens-warped light;
  - two blurred fractal-noise layers billow light and shade through it like cloud;
  - fine monochrome grain goes over everything.
- **`gradbg.py`** turns a design into a finished scene: palette, size and framing, loop length, motion, mixing,
  per-form edits.

The output is an ordinary nakkash scene with readable ids and slots, so anything can be changed afterwards.

**Engine.** It needs these effects:
- `add-noise`
- `fractal-noise`
- `box-blur`
- `directional-blur`
- `lens` (radius in px)
- spin `radial-blur`
- `turbulent-displace`

## Use

```sh
G=.agents/skills/nakkash-gradient-bg/gradbg.py   # wherever `nakkash skill install` put the skill
python3 $G describe 03                         # layers, form comps, colour slots of a look
python3 $G make recipes/ember-story.json -o out/bg.json
python3 $G make --look 05 --palette ember --size 1080x1920 --dur 10 -o out/bg.json
python3 $G make --look d4711 --palette rose -o out/bg.json     # any seed is a new design
python3 $G random 6 --seed 40 --out-dir out/   # new combinations + their recipes
nakkash render out/bg.json --frame 41 --out out/f && nakkash render out/bg.json --out out/bg.mp4 --video-quality master
```

To find a fresh look:
1. Render a sheet of 12–24 seeds at 480×270, with `motion 0`, at frame 0.
2. Pick by eye. About two in three seeds are good.
3. Reject muddy warm palettes in low light, and folds whose bands read as flat cartoon shapes.

## Designs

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

**Families** (`family`, for a `d` design):
- **bowl**: one large dark oval ringed by 1–2 bands, sometimes with sliver echoes in a corner.
- **sweep**: 2–3 broad parallel arcs around a centre far off the frame.
- **fold**: two ovals side by side, overlapping.

**Keys** (`key`):
- **bright**: a lit bowl, glow threshold 0.42. About one design in five.
- **moody**: deep tones, glow threshold 0.85–1.

**Picked looks.** A named look keeps its palette unless the recipe sets one.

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

## Recipe keys (all optional)

| key | meaning |
|---|---|
| `look` | `"01"`–`"10"`, or `"d<seed>"` with optional `family` and `key`. |
| `size`, `fps`, `dur`, `seed` | Any size works: the 16:9 design is cover-scaled. `dur` is the loop length. `seed` varies the motion. |
| `palette` | A name (`violet aurora ember rose lime glacier solar teal ocean mono copper dusk`) moves every colour slot's OKLCH hue (dark slots → first hue, bright → second) and keeps lightness and chroma. `{"hues":[h1,h2],"chroma":k}` for a brand hue. `{"color-01":"#hex","form-1":"#hex",...}` for exact slots (see `describe`). |
| `spread` | How open the design is, for text in the middle: 0–1, default 0.6. It does three things. (1) The bowl centres and widens towards the edges, bands thicken, sweeps space out and folds move apart; these only rescale the seed's own shapes. (2) The spin smear and band softening grow. (3) A wide, very soft `haze` pool (slot `haze`) lifts the middle. Measured over the 10 looks at 480×270, in a text box 60 % × 36 % of the frame: luma std 23.0 → 10.5 (0.6) → 9.2 (1.0); light coverage 60 → 63 → 67 %. Use 0 for a graphic, high-contrast backdrop with no text. |
| `cloud` | How cloudy: 0–1, default 0.7. Adds the `clouds` and `cloud-light` layers (big, blurred fractal noise; no fine speckle), and makes the forms' edges billow (`turbulent-displace` complexity 1 + 2.5 × cloud, size 1000 − 300 × cloud). The cloud fields drift on a circle, one turn per loop. 0 gives the smooth, cloudless look. |
| `motion` | How far things travel: 0 still, 1 default, 2 lively. See **Motion** below. |
| `flow` | How much the shapes themselves bend: 0–2, default 0.6. See **Motion** below. 1 starts to look lumpy; 2 breaks the design. |
| `shimmer` | A fast, loopable wiggle of the spin centres (1.2 Hz, 70 px at 4K): 0–1, default 0. It measures as nervous; see **Checks**. |
| `turn` | 0 / 90 / 180 / 270. Default 90 for portrait frames (a 4K design turned is exactly 9:16), else 0. |
| `focus`, `zoom`, `flip` | Which point of the design sits mid-frame, extra scale, mirror. |
| `grain` | Noise %, default 2. Higher reads as sand or particles rather than cloud. |
| `borrow` | `["05"]`: add another look's forms on top. Its slots come along, suffixed `-b0`. |
| `forms` | Per-form edits: `{"form-2": {"rotate": 20, "scale": 1.1, "offset": [x,y], "opacity": 0.7}}`. |

### Motion

`motion` scales how far each of these travels:
- Every form comp orbits its place in one shared direction, like a current. Nearer forms ride larger, quicker
  ellipses, which gives depth.
- All speeds ebb and surge together once per loop (tempo 0.45). Nothing stops or reverses.
- The light drifts against the current.
- Spin centres circle, so the bands' light sweeps round.
- The lens centre and the ramp ends circle, so the bowl bends and the colour slides.

`flow` puts Turbulent Displace (size 1000, amount 35/45 × flow at 4K) on each form, before its spin blur, and on
the light. Its noise field is carried round a circle once per loop.

### Editing the scene directly

Beyond the recipe, edit the output scene itself. Ids and slots stay readable, so any number can be changed
(blur lengths, lens radius, glow, a form's path):
- ids: `floor`, `background`, `element`, `form-N`, `clouds`, `cloud-light`, `noise`;
- slots: `color-01/02/04/05`, `form-N`, `blur-radius`, `blur-length`, `amount`, `glow-threshold`, `noise`.

## Checks

- **Loop.** Frame 0 and frame `dur*fps` match, because every motion runs whole cycles.
  - Check seams on PNG frames, not the mp4: the encoder's keyframe adds a seam-sized difference of its own.
  - Measured on look 01 (480×270, grain 0, cloud 0.7, 12 s): last → first frame 0.392, against a normal step of 0.389.
- **Motion numbers.** Run `diffstats.py clip.mp4` on a `grain 0` render, because grain swamps optical flow.
  Measured on look 01, 480×270, 10 s:

  | setup | change per second | ratio (1 = steady flow) |
  |---|---|---|
  | `motion 0, shimmer 1` (fast wiggle only) | 0.47 | 6.49 (jitter) |
  | default (`motion 1, flow 0.6`) | 7.60 | 1.48 |

- **Edges.** Form comps are padded 600 px at 4K, so moving forms never show a clip edge. Raise `PAD` for big turns.
- **Cost.** About 1–3 s per 1080p frame on the Mac. Preview at 540p.
