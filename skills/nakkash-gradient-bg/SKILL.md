---
name: nakkash-gradient-bg
description: Make soft, cloudy, glowing gradient backgrounds and seamless loops with nakkash (a dark bowl ringed by soft luminous bands, broad sweeping arcs, folded two-lobed bowls, drifting cloud light, light rays bursting from a vanishing point on a dark or light ground, light seeping in from the frame's edges over near-black (a calm SaaS-hero look), fine film grain) at any size, colour and length, and edit them end to end. Use for a motion background, a looping backdrop behind titles or UI, an ambient brand loop, or a "grainy gradient / aurora" look.
---

# Gradient backgrounds with nakkash

The generic loop (scene → `nakkash check` → frames → render) is the `nakkash` skill. This skill adds:
- **`design.py`** draws original designs from a seed:
  - flat shapes with glow;
  - a spin radial blur about a nearby centre smears them into luminous bands;
  - they sit over a ramp background and a lens-warped light;
  - two blurred fractal-noise layers billow light and shade through it like cloud;
  - fine monochrome grain goes over everything.
- **`rays.py`** draws a second style, light rays, from a seed:
  - one to three smooth blobs, each filled with one colour and rimmed with another, on a flat dark or light ground;
  - Turbulent Displace bulges them into lobes;
  - a short zoom blur fans each blob, a long one about the vanishing point pulls everything into rays.
- **`edge.py`** draws a third style, edge glows, from a seed: light seeping in from the frame's edges or corners
  over a near-black ground, each glow a wide coloured halo, a lighter mid tone and a near-white rim.
- **`gradbg.py`** turns a design into a finished scene: palette, size and framing, loop length, motion, mixing,
  per-form edits.

The output is an ordinary nakkash scene with readable ids and slots, so anything can be changed afterwards.

**Engine.** It needs these effects:
- `add-noise`
- `fractal-noise`
- `gaussian-blur`
- `box-blur`
- `directional-blur`
- `lens` (radius in px)
- `radial-blur`, spin and zoom
- `turbulent-displace`

## Use

```sh
G=.agents/skills/nakkash-gradient-bg/gradbg.py   # wherever `nakkash skill install` put the skill
python3 $G describe 03                         # layers, colour slots with their role (dark/bright) and label
python3 $G make $(dirname $G)/recipes/ember-story.json -o out/bg.json   # recipes/... also resolves in the skill
python3 $G make --look 07 --palette '#FF5A1F' -o out/bg.json   # a brand colour (see `palette`)
python3 $G make --look 05 --palette ember --size 1080x1920 --dur 10 -o out/bg.json
python3 $G make --look d4711 --palette rose -o out/bg.json     # any seed is a new design
python3 $G make --look r04 --size 1080x1920 -o out/rays.json   # light rays; rd<seed> for any ray design
python3 $G make --look e03 --size 1920x1080 -o out/hero.json   # edge glow; ed<seed> for any edge design
python3 $G random 6 --seed 40 --out-dir out/   # new combinations + their recipes
python3 $G sheet d1-24 --cols 6 -o out/sheet.png   # 24 seeds, still, in one PNG (also rd1-24, ed1-24, named looks)
nakkash render out/bg.json --frame 41 --out out/f && nakkash render out/bg.json --out out/bg.mp4 --video-quality web
```

`sheet` renders through `nakkash` on `PATH`, or the binary in `$NAKKASH`. It prints which cell holds which look.

To find a fresh look:
1. `sheet` 12–24 seeds (cells default to 480×270; `--palette`, `--family`, `--key` apply to every cell).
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

## Light rays (`r` looks)

`rays.py` draws the second style at 3840×2160 (2160×3840 for portrait frames). Its layers, in the colour comp `backdrop`:

| layer | what it is |
|---|---|
| `ground` | Full-frame rect in slot `background`: near-black (`dark`) or near-white (`light`). |
| `blob-1..3` | A smooth closed path, fill slot `blob-N`, stroke slot `rim-N` (60–120 px). Effects in order: Turbulent Displace `bulge` (70–170 gentle, or 850–1300 torn, in about 70 % of designs; size 360–520), a zoom `radial-blur` of 18–40 about a point beside the blob, then a zoom `radial-blur` of slot `ray-length` about the vanishing point (`edges: repeat`). |
| `haze` | With `spread`: a wide, very soft pool of the ground colour over the middle, opacity 0.45 × `spread`. |
| `noise` | Adjustment layer: monochrome noise `noise` 2 %. |

The path is drawn in frame px with the layer's anchor on it, so the blur centres are frame px too.

**Families** (`family`, for an `rd` design):
- **burst**: the vanishing point near the middle, rays in every direction. Blobs ring it, pushed out by `spread`.
- **fan**: the vanishing point at a side or corner, rays fanning across the frame.
- **dawn**: the vanishing point just below (sometimes above) the frame, rays rising like light over a horizon.

**Keys** (`key`): `dark` (about two designs in three) or `light`. Light designs use bigger (1.35×), darker,
more saturated blobs, because the blur thins every ray towards white.

**Motion.** Each blob drifts on a small ellipse (140 × 90 px at 4K × `motion`) with a tempo surge, its bulge field
circles once per ~14 s (`flow` scales the circle, so the lobes churn), its fan centre circles, and the shared
vanishing point travels a slow ellipse (160 × 110 px), so the rays sweep. Every path closes in the loop.

**Framing.** Portrait sizes are not turned: the seed is drawn again on a 2160×3840 canvas, so a dawn keeps its
horizon at the bottom and the rays keep their spread. A turned or narrowly cropped landscape design loses one
or the other. `turn`, `focus` and `zoom` still apply.

**Palette.** Ray looks keep their own colours unless the recipe sets `palette`; a palette name re-hues the blob
and rim slots and leaves `background` alone. `cloud`, `shimmer` and `borrow` do nothing here.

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

To find a fresh ray look, render a sheet of `rd` seeds at 960×540 and pick by eye; about one in three is
good. Reject designs where a single blob fills the frame flat, and light designs that wash out to white.

## Edge glows (`e` looks)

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

**Families** (`family`, for an `ed` design):
- **horizon**: one glow below the bottom edge, a crescent of light along it.
- **eclipse**: one glow below and a weaker one above, offset from each other.
- **corner**: one glow in a corner, sometimes a weaker one in the opposite corner.
- **side**: one glow beyond the left or right edge, sometimes a weaker one beyond the other.

**Keys** (`key`): `night` (about two in three) or `dusk`, a lifted ground.

**Motion.** Each glow slides to and fro along its edge on a long, flat ellipse (520 × 90 px at 4K × `motion`,
one turn per ~20 s, with a tempo surge) and breathes (±5 % scale, one cycle per ~9 s). Its inner tiers follow
the halo a little behind (`flow` sets the lag), so the light flows rather than moving as one block.

**Palette and framing** work as for light rays: a palette re-hues `halo`, `glow` and `core` and leaves
`background` alone; portrait frames draw the seed on a portrait canvas. `cloud`, `shimmer` and `borrow` do nothing.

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

## Recipe keys (all optional)

| key | meaning |
|---|---|
| `look` | `"01"`–`"10"`, or `"d<seed>"` with optional `family` and `key`. Light rays: `"r01"`–`"r10"`, or `"rd<seed>"` (see **Light rays**). Edge glows: `"e01"`–`"e10"`, or `"ed<seed>"` (see **Edge glows**). |
| `size`, `fps`, `dur`, `seed` | Any size works: the 16:9 design is cover-scaled. `dur` is the loop length. `seed` varies the motion. |
| `palette` | Four forms, in a recipe or on the command line (`--palette` takes a name, a `#hex` or JSON). (1) A name moves every colour slot's OKLCH hue (dark slots → first hue, bright → second) and keeps lightness and chroma: `violet` 305→330, `aurora` 255→195 (blue to green), `ember` 30→55 (red-orange), `rose` 350→15, `lime` 140→120, `glacier` 245→230 at 0.7 chroma, `solar` 45→80 (orange to gold), `teal` 200→175, `ocean` 265→225 (blue to cyan; often reads teal), `mono` grey with a hint of blue, `copper` 40→60 at 0.7 chroma, `dusk` 285→25 (violet to coral). (2) `"#FF5A1F"`, a brand colour: the brightest third of the colour slots take it exactly, the others take its hue at their own lightness. Dark slots of a warm brand turn brown; that is the hue at low light, so prefer a glow look whose bright slots carry the frame. (3) `{"hues":[h1,h2],"chroma":k}` in OKLCH degrees: approximate, a hue drifts as lightness changes. (4) `{"color-01":"#hex",...}` sets exact slots; `describe` lists them with their role and label. |
| `spread` | How open the design is, for text in the middle: 0–1, default 0.6. It does three things. (1) The bowl centres and widens towards the edges, bands thicken, sweeps space out and folds move apart; these only rescale the seed's own shapes. (2) The spin smear and band softening grow. (3) A wide, very soft `haze` pool (slot `haze`) lifts the middle. Measured over the 10 looks at 480×270, in a text box 60 % × 36 % of the frame: luma std 23.0 → 10.5 (0.6) → 9.2 (1.0); light coverage 60 → 63 → 67 %. Use 0 for a graphic, high-contrast backdrop with no text. |
| `cloud` | How cloudy: 0–1, default 0.7. Adds the `clouds` and `cloud-light` layers (big, blurred fractal noise; no fine speckle), and makes the forms' edges billow (`turbulent-displace` complexity 1 + 2.5 × cloud, size 1000 − 300 × cloud). The cloud fields drift on a circle, one turn per loop. 0 gives the smooth, cloudless look. |
| `motion` | How far things travel: 0 still, 1 default, 2 lively. See **Motion** below. |
| `flow` | How much the shapes themselves bend: 0–2, default 0.6. See **Motion** below. 1 starts to look lumpy; 2 breaks the design. |
| `shimmer` | A fast, loopable wiggle of the spin centres (1.2 Hz, 70 px at 4K): 0–1, default 0. It measures as nervous; see **Checks**. |
| `turn` | 0 / 90 / 180 / 270. Default 90 for portrait frames (a 4K design turned is exactly 9:16), else 0. |
| `focus`, `zoom`, `flip` | Which point of the design sits mid-frame, extra scale, mirror. |
| `grain` | Noise %, default 2. Higher reads as sand or particles rather than cloud. |
| `borrow` | Glow looks only. `["05"]`: add another look's forms on top. Its slots come along, suffixed `-b0`. |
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

## Text over the background

The backdrop is the scene's first root layer; put titles after it in the root `layers`, so they draw above the
grain (the grain sits inside the backdrop) and stay crisp:

```json
{"id": "title", "text": "Launch week", "font": "Inter Variable 140 700", "fill": "#FFFFFF", "at": "center"}
```

- Make the scene with `spread` 0.8–1 for text in the middle; it calms the centre (see `spread`).
- Size: a blind test set 140 px bold on 1080×1920, 902 px wide; `nakkash check` measures contrast and found none
  low. Its worst case, sampled every 15 frames behind the text, was 5.0:1.
- For a light ray look, use dark text.
- Moves and timing for text are in the `nakkash` skill.

## Delivery

Use `--video-quality web` to deliver and `master` only to edit or encode again. Grain is most of a file's size,
because it changes every pixel every frame. Measured on look 07, 1080×1920, 2 s, `web`:

| `grain` | file | bitrate |
|---|---|---|
| 0 | 0.5 MB | 2 Mbit/s |
| 2 (default) | 10.6 MB | 43 Mbit/s |
| 5 | 34.8 MB | 139 Mbit/s |

nakkash has no bitrate setting yet; for a smaller file lower `grain`, or re-encode the `master` with another tool.

## Checks

- **Loop.** Every motion runs whole cycles, so the frame after the last one is frame 0 again. Frame `dur*fps`
  itself is outside the scene, so compare the last → first step against a normal step:
  - make the scene with `grain 0` (grain differs every frame) at a small size, and render PNG frames, not the mp4
    (the encoder's keyframe adds a seam-sized difference of its own):
    `nakkash render s.json --frames 0-1 --out f && nakkash render s.json --frames 359-359 --out f` for 12 s at 30 fps;
  - the mean absolute difference of frame 359 → 0 should be about that of 0 → 1.
  - Measured on look 01 (480×270, grain 0, cloud 0.7, 12 s): last → first frame 0.392, against a normal step of 0.389.
  - Light rays, look r01 (480×270, grain 0, 12 s): last → first frame 1.076, against a normal step of 1.245.
  - Edge glows, look e01 (480×270, grain 0, 12 s): last → first frame 0.397, against a normal step of 0.398.
- **Motion numbers.** `diffstats.py` (change and smoothness) and `motion_stats.py` (optical flow) take mp4s; each
  explains its numbers at the top of the file. Both need OpenCV and numpy (`pip install opencv-python numpy`).
  Run them on a `grain 0` render, because grain swamps them. Measured at 480×270, 10 s:

  | setup | change per second | smoothness (1–2 = steady flow) | share > 0.5 Hz |
  |---|---|---|---|
  | look 01, `motion 0, shimmer 1` (fast wiggle only) | 0.47 | 6.10 (jitter) | 1.00 |
  | look 01, default (`motion 1, flow 0.6, cloud 0.7`) | 9.52 | 1.44 | 0.15 |
  | look r01, default | 13.82 | 2.06 | 0.24 |

- **Edges.** Form comps are padded 600 px at 4K, so moving forms never show a clip edge. Raise `PAD` for big turns.
- **Cost.** About 1–3 s per 1080p frame on the Mac. Preview at 540p.
