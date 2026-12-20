---
name: nakkash-gradient-bg
description: Generates seamless looping gradient backgrounds as nakkash scenes from seeded original designs in three styles (soft glowing bands with drifting cloud light, light rays from a vanishing point, light seeping in from the frame's edges over near-black), then sets palette or brand colour, size, length and motion, and renders them. Use for a motion or video background, a looping backdrop behind titles or UI, an ambient brand loop, an aurora or grainy-gradient look, or a dark SaaS hero background.
---

# Gradient backgrounds with nakkash

This skill turns a seeded design into an ordinary nakkash scene with readable layer ids and colour slots, so
the result can be edited further by hand. The general loop for any scene (write, `nakkash check`, look at
frames, render) is the `nakkash` skill; this one adds the designs and the tool that finishes them.

Terms used below:
- **style**: one of three design families of this skill: glow, light rays, edge glows.
- **look**: one design of a style, named (`07`, `r04`, `e03`) or drawn from any seed (`d4711`, `rd12`, `ed40`).
- **recipe**: a JSON object of look and edits (palette, size, length, motion); `gradbg.py make` turns it into a scene.
- **slot**: a named value in the scene (a colour, a number) that edits change without touching layers.

## Files and requirements

Paths are relative to this skill's folder, the folder this `SKILL.md` is in (for example
`.agents/skills/nakkash-gradient-bg` or `.claude/skills/nakkash-gradient-bg`). The commands below write it as `$S`:
set `S` to that folder first. Run the scripts; read them only to change how designs are drawn.

| File | Use |
|---|---|
| `gradbg.py` | Run it: `describe`, `make`, `random`, `sheet`. Needs only Python 3. |
| `design.py`, `rays.py`, `edge.py` | Imported by `gradbg.py`: they draw the glow, ray and edge styles. |
| `diffstats.py`, `motion_stats.py` | Run them to measure motion in an mp4. Need OpenCV and numpy: `pip install opencv-python numpy`. |
| `recipes/*.json` | Example recipes. `make recipes/<name>.json` finds them in this folder. |
| `references/*.md` | Details per style and the checks; see **Reference files**. |

`nakkash` must be on `PATH`, or its path in the `NAKKASH` environment variable (`sheet` uses it).

## Workflow

Copy this checklist and tick it off:

```text
- [ ] 1. Pick a style and a look (sheet of candidates if none is given)
- [ ] 2. Make the scene with the brief's size, length, palette and spread
- [ ] 3. nakkash check: no E lines
- [ ] 4. Look at 2–3 frames
- [ ] 5. Add text, if the brief has any, and check again
- [ ] 6. Render with --video-quality web
```

1. **Pick.** Use the brief's look if it names one. Otherwise choose a style from the table below and render
   candidates: `python3 $S/gradbg.py sheet 01 02 03 r01 r04 e01 e03 -o out/sheet.png`, or 12–24 seeds of one
   style (`d1-24`, `rd1-24`, `ed1-24`). The command prints which cell holds which look.
2. **Make.** `python3 $S/gradbg.py make --look e03 --size 1920x1080 --dur 20 -o out/bg.json`, adding `--palette`,
   `--spread` and other keys from **Recipe keys**; or write a recipe file and run `make recipe.json -o out/bg.json`.
3. **Check.** `nakkash check out/bg.json`. Fix every `E` line and run it again; continue only when there are none.
   Generated backdrops are marked as meant to bleed past the frame, so the background itself raises no warnings.
4. **Look.** `nakkash render out/bg.json --frame 60 --out out/f` writes `out/f/frame-00060.png`. Look at an early,
   a middle and a late frame.
5. **Text.** See **Text over the background**, then run step 3 again.
6. **Render.** `nakkash render out/bg.json --out out/bg.mp4 --video-quality web`.

To verify that a loop is seamless, or to measure motion, follow `references/checks.md`.

## Styles

| Style | Looks | What it is | Details |
|---|---|---|---|
| glow | `01`–`10`, `d<seed>` | A dark bowl ringed by soft luminous bands, broad sweeping arcs or folded lobes, with drifting cloud light. | `references/glow.md` |
| light rays | `r01`–`r10`, `rd<seed>` | Coloured blobs pulled into rays by zoom blurs about a vanishing point, on a dark or light ground. | `references/rays.md` |
| edge glows | `e01`–`e10`, `ed<seed>` | Light seeping in from the frame's edges or corners over near-black: a calm, dark hero background. | `references/edge.md` |

`family` and `key` steer a seeded look within its style; each style's reference file lists their values.

## Recipe keys

All keys are optional; the same keys work as `make` options (`--look`, `--palette`, …).

| Key | Meaning |
|---|---|
| `look` | A named look or a seeded one (see **Styles**). Default `01`. |
| `family`, `key` | For a seeded look: its family and key, from the style's reference file. |
| `size`, `fps`, `dur`, `seed` | Any size works. `dur` is the loop length in seconds; every motion is periodic in it. `seed` varies the motion, not the design. |
| `palette` | A name moves every colour slot's hue and keeps its lightness and chroma: `violet`, `aurora` (blue to green), `ember` (red-orange), `rose`, `lime`, `glacier`, `solar` (orange to gold), `teal`, `ocean` (blue to cyan, often reads teal), `mono`, `copper`, `dusk` (violet to coral). `"#FF5A1F"` is a brand colour: the brightest third of the colour slots take it exactly and the rest take its hue; dark slots of a warm brand turn brown, so prefer a glow look whose bright slots carry the frame. `{"hues":[h1,h2],"chroma":k}` gives OKLCH hues (approximate). `{"<slot>":"#hex"}` sets exact slots; `describe <look>` lists them with role and label. On the command line `--palette` takes any of these, JSON included. |
| `spread` | 0–1, default 0.6: how calm the middle is, for text. 0.8–1 for a headline in the middle; 0 for a graphic backdrop with no text. |
| `motion` | How far things travel: 0 still, 1 default, 2 lively. |
| `flow` | How much the shapes themselves bend: 0–2, default 0.6. Above 1 glow looks turn lumpy. |
| `cloud` | Glow looks: 0–1, default 0.7, soft drifting cloud light; 0 is smooth. |
| `shimmer` | Glow looks: 0–1, default 0, a fast wiggle that reads as nervous. |
| `grain` | Noise in %, default 2. Higher reads as sand and makes files much larger (see **Delivery**). |
| `turn`, `focus`, `zoom`, `flip` | Framing. Glow looks turn 90° for portrait frames by default; ray and edge looks are drawn upright on a portrait canvas instead. `focus` is the design point placed mid-frame (fractions), `zoom` extra scale, `flip` a mirror. |
| `borrow`, `forms` | Glow looks: `borrow: ["05"]` adds another look's forms; `forms` edits one form (`{"form-2":{"rotate":20,"scale":1.1,"offset":[x,y],"opacity":0.7}}`). |

To find what a look is made of before editing its scene, run `python3 $S/gradbg.py describe <look>`.

## Text over the background

The backdrop is the scene's first root layer. Put titles after it in the root `layers`, so they draw above the
grain (which sits inside the backdrop) and stay crisp:

```json
{"id": "title", "text": "Launch week", "font": "Inter Variable 140 700", "fill": "#FFFFFF", "at": "center center"}
```

- Make the scene with `spread` 0.8–1 so the middle is calm.
- About 140 px bold suits a 1080×1920 headline; `nakkash check` measures its contrast against the background.
- Use dark text on light ray looks.
- Moves and timing for text are in the `nakkash` skill.

## Delivery

Render with `--video-quality web` to deliver; use `master` only for a file that will be edited or encoded again.
Grain changes every pixel every frame, so it sets most of the file size. `web` holds it under a ceiling of
0.15 bits a pixel a frame (9.3 Mbit/s at 1080×1920, 30 fps), softening the grain once the ceiling is reached.
Look 07, 1080×1920, 2 s, measured 2026-12-16:

| `grain` | `web` | `--video-size 1MB` |
|---|---|---|
| 0 | 0.73 MB | 0.96 MB |
| 2 (default) | 3.7 MB (was 10.6 MB before the ceiling) | 0.98 MB |
| 5 | 7.4 MB (was 34.8 MB) | 0.99 MB |

For a file that must fit a limit, pass `--video-size 3MB` (sound included) or `--video-bitrate 4M`; the line
`render` prints gives the size written. A loop of a few seconds spends its first third of a second ahead of
the ceiling, so a short grainy loop lands above it; a size is held over the whole file.

## Reference files

Read one only when the task needs it:
- `references/glow.md`: when editing a glow look's layers or slots, choosing its family or key, or tuning its motion.
- `references/rays.md`: the same for light-ray looks.
- `references/edge.md`: the same for edge-glow looks.
- `references/checks.md`: to verify a seamless loop, measure motion, or estimate render time.
