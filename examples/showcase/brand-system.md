# Brand identity system: storyboard

The identity of Halvane, a studio that does not exist, built in front of you: a construction sheet draws itself, the mark is made from its geometry, the wordmark sets, the palette, the pattern and the applications follow, the system runs through its colours in four cuts, and it lands on the lockup.

Three scenes, one motion system:

| Scene | Size | Length | What it is |
|---|---|---|---|
| [`brand-system.json`](brand-system.json) | 1920x1080 | 36 s, 1080 frames | The film |
| [`brand-system-sting.json`](brand-system-sting.json) | 1920x1080 | 12 s, 360 frames | The sting: the mark, the wordmark, the four cuts, the lockup |
| [`brand-system-square.json`](brand-system-square.json) | 1080x1080 | 36 s, 1080 frames | The film laid out again for a square: the lockup stacks, the palette narrows, the applications' world closes in on a square screen |

All three are written by one generator kept outside the repository; the JSON is its output. The generator holds the style as tokens in one place (palette, typeface and weights, the mark's proportions, radii, grain, the six curves), so the film can be re-skinned without touching its beats.

## The clock

The film is cut to **120 BPM**: a beat is 15 frames, a bar 60 frames (2 s). Every act starts on a beat, the two big turns on a bar, so any 120 BPM track lines up with it by its start point alone.

## Beats

| # | Act | Label | Frames | Time | What happens |
|---|---|---|---|---|---|
| 1 | Construction | `construct` | 0–120 | 0–4.0 s | Crop marks, a ruler and guides through the golden divisions draw from their middles; five rings of radius 320/φⁿ sweep on; the golden spiral draws through them; crosshairs, dimension lines and a spec column tick in. |
| 2 | Mark | `mark` | 120–255 | 4.0–8.5 s | The tile's outline and the dot's ring draw; the tile fills as the guides fade; the bite grows out of the dot and is cut from the tile, with ripples; the corners round; a light sweep crosses it; at 8.0 s the mark moves into the lockup under motion blur. |
| 3 | Wordmark | `word` | 255–420 | 8.5–14.0 s | Type metrics draw; while the mark is still settling, the letters rise out of a baseline slot, skewed, while the tracking closes from +260 to −12; the tagline sets; an ember wave runs through the letters. |
| 4 | Colour | `palette` | 420–570 | 14.0–19.0 s | On the bar: the palette opens through the mark's own outline (paper to ink). Five swatches grow; names rise, hex codes settle in random order, RGB values tick in, digit wheels roll to each colour's share; a stacked bar grows, a ring draws round the accent. |
| 5 | Pattern | `pattern` | 570–720 | 19.0–24.0 s | Pushed in. One shape layer: the mark, a repeater that turns every other copy (0 → 90°), a second that turns the pair (0 → 180°), and two that tile it. |
| 6 | Applications | `apps` | 720–900 | 24.0–30.0 s | The pattern shrinks into a window and becomes a display; the camera pulls back past a phone whose screen is the pattern in tide and pollen and two business cards to a wayfinding sign in one move. The sign's dot grows until it is the frame. |
| 7 | The system | `burst` | 900–1010 | 30.0–33.7 s | On the bar: the wordmark across the frame, set whole on the ember the dot became and pushing in (2 s); then four cuts on the beat, 15, 15, 10 and 10 frames, under one push from 100 % to 130 %: the mark on ink, the pattern on tide, the mark on haze, the pattern on pollen. |
| 8 | Lockup | `lockup` | 1010–1080 | 33.7–36.0 s | The mark comes in large and moves into place, landing on the bar at 34.1 s; the word slides out from behind it (down from under it in 1:1), the tagline rises through its own slot, construction rings redraw round the dot, crop marks return, a sweep crosses the word. Complete at 35.0 s; the push runs on through the last frame. |

The **sting** plays frames 120–360 of acts 1–3 (it opens on the finished construction as the mark starts), then act 7's four cuts at 8.0 s and the lockup at 9.7 s, landing on the bar at 10.1 s.

The **square** keeps every beat and time. What changes is the layout: the spec column gives way to the labels on the geometry, the type metrics are labelled at the right margin, the lockup stacks the mark over the word, the swatches narrow to 176 px and drop their RGB line, the applications' screen is square and the world behind it moves in to keep the same gaps.

## The motion system

Every move uses one of six curves, and durations grow with distance (12 frames plus one per 40 px, up to 30):

| Curve | Used for |
|---|---|
| `cubic(.16,1,.3,1)` | entrances: fast off the mark, long settle |
| `cubic(.7,0,.84,0)` | exits |
| `cubic(.65,0,.35,1)` | moves from rest to rest: relayouts, bites, turns, the mark into the lockup |
| `cubic(.45,0,.2,1)` | line draws |
| `in-out-sine` | the camera and drifts, one key pair each |
| `out-back(1)` | landings only, 3.7 % overshoot |

Staggers are 2 frames (67 ms). A move leads and its fade follows: opacity has its own animator or track, on `out-sine`, never linear on a moving thing. The four cuts share one push (`cubic(.3,.25,.7,.8)`, scale 1 → 1.3 over 50 frames), so the motion carries across each cut. The wordmark is never faded in: it rises through its baseline slot, slides out from behind the mark, or is set whole on a cut.

## Type and colour

- Inter Variable throughout. The wordmark at 196 px weight 700, tracked −12; display heads 44–64 px; **no text smaller than 28 px at 1080** on the sheet; on the 3D applications the type is set large enough to read at about that size as the camera passes.
- Six colours, each a scene slot: `$paper` `#F1EEE7`, `$ink` `#15171C`, `$ember` `#E2583E` (the accent: the dot), `$pollen` `#F2B544`, `$tide` `#2F5D62`, `$haze` `#B9C3D6`. The greys and the dark ember are those slots changed in OKLCH (`"$ink l+0.2807 c+0.0098 h-0.6"`), so they follow a new palette.
- The wordmark and tagline are the text slots `$name` and `$tagline`. Roles: `logo` (`lockup/tile`), `headline` (`lockup/word`), `tagline`, `accent` (`$ember`), `bg` (`$paper`).
- The four cuts are instances of three compositions (`lk-row`, `lk-mark`, `lk-pattern`) whose colours are slots, given by the scene's palette in each instance's `overrides`.

## Numbers

| Measure | Film | Sting | Square |
|---|---|---|---|
| `nakkash check` | `OK 499`, nothing found | `OK 155`, nothing found | `OK 456`, nothing found |
| Compositions, layers written | 13, 157 | 4, 54 | 13, 146 |
| Animation | 302 tracks, 623 keys, 109 text animators | 168 tracks, 350 keys, 45 animators | 285 tracks, 589 keys, 94 animators |
| Values that follow a slot | 285 | 134 | 274 |
| Render, `precise`, one core of a 16-core EPYC box | 2,479 s for 1,080 frames (2.3 s a frame) | 610 s for 360 frames | 1,234 s for 1,080 frames |
| `check` on the same core | about 15 min | about 1.5 min | about 12 min |

Render times were measured on the cut before the last revision (the first burst shot, the final lockup and the phone screen changed since); the scenes are no heavier now.

The tests in `crates/nakkash-cli/tests/showcase.rs` keep all three passing `check`.

```sh
nakkash render examples/showcase/brand-system.json --out brand-system.mp4
nakkash render examples/showcase/brand-system-sting.json --out brand-system-sting.mp4
nakkash render examples/showcase/brand-system-square.json --out brand-system-square.mp4
```
