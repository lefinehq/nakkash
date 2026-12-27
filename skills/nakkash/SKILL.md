---
name: nakkash
description: Writes a video from a brief as a nakkash scene (a JSON file), checks it with the nakkash CLI, fixes what the check reports and renders it. Use when asked to make a motion graphics video, an animated title, a lower third, a product promo or a social film from scratch with nakkash.
---

# Writing a video from scratch

How an agent turns a brief into a nakkash scene: the loop, the numbers `check` holds a scene to, the moves the format has, and practice that is still provisional. The examples in [`examples/`](https://github.com/lefinehq/nakkash/blob/development/examples/README.md) follow this loop; when the repository is at hand, read one before writing ([D72](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md)). The full format is in [Scene format](https://github.com/lefinehq/nakkash/blob/development/docs/design/scene-format.md); `check` and its `fix:` lines are enough for most scenes without it.

## The loop

1. **Read the brief** for its size, length and what the film must say and show. Take every number, name and claim from the brief: an invented one may be false, and the film goes out under the client's name.
2. **Write a beat sheet** before any layer: each beat's start, what it says, and what moves. Name the beats as `labels`, `"labels":{"punch":"1.2s","body":"2.8s","end":"7.6s"}`, so spans and offsets are written against them and moving a beat is one edit.
3. **Write the scene** against the labels: one composition per beat, drawn by a `comp` layer whose `span` and `offset` follow the beat.
4. **`nakkash check scene.json`** and fix every unintentional `E` or `W` line. A line with `fix:` gives the edit, which `nakkash edit scene.json '<line>'` applies. Where a deliberate creative choice breaks a rule (edge-bleeding framing, rapid kinetic cuts, overlapping display lines, linear camera dollies, or low-contrast background type), keep the choice and mark `"check":{"<rule>":"intended"}` on its layer rather than flattening the scene. Nine rules take the mark: `offscreen`, `unsafe`, `judder`, `text_hold`, `easing`, `contrast`, `overlap`, `no_frame` and `upscale`. `crowd`, `flash` and `pin` do not, and a scene that marks one of them is rejected: `crowd` is only a `W` and may stay, but fix every `flash` and `pin`. Run `check` again and go on once no unintended `E` lines remain.
5. **Inspect frames and motion:** `nakkash render scene.json --frames 0,24,48,72 --sheet sheet.png --columns 4 --tile-width 480` writes a contact sheet (`--frame 45 --out frames` writes one PNG). Check the opening, each beat after its move lands, and the close.
6. **Render and watch:** pin external fonts with `nakkash fonts fetch scene.json`, render with `nakkash render scene.json --quality precise --dither --out film.mp4`, and watch the encoded video (not only single stills) to judge real motion, pacing, and legibility before finishing.

External assets — live footage, 3D renders, or numbered picture sequences ([D426](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md)) — feed straight into a scene as `video` layers. For multi-beat or parametric scenes, author scenes in TypeScript with `@nakkash/sdk` (`bun add @nakkash/sdk` or `npm install @nakkash/sdk`, [D365](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D365-typescript-sdk-for-parametric-scene-authoring.md)) and run `bun run film.ts --verify` ([D368](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D368-sdk-single-command-verify-and-native-contact-sheets.md)) instead of writing ad-hoc scene generators. When starting from a template instead, `nakkash check scene.json --baseline template.json` prints only what your edits added, and `nakkash edit` reports the same way.

## What `check` measures

These are the limits the check holds every scene to. They are measured, and an agent can rely on them.

| Rule | Limit | What to write |
|---|---|---|
| `offscreen` (error) | a layer that draws stays inside the canvas | Keep what is read inside the frame. A layer may wait wholly off the canvas and push in or out, or cross the edge in motion for up to 0.5 s; it may not rest across the edge. Under a pivot that pushes in (its scale rising above where its track starts, or above 1 when it starts lower), in the layer's composition or one around it, a layer is measured where the pivot's starting scale, at least 1, puts it, so a push-in may crop what sits next to its focus. |
| `unsafe` | inside the title-safe area, 5% in from each side | Keep text and logos inside it: on 1080x1920, x 54 to 1026 and y 96 to 1824. Text wider than it is reported too; its fix scales it to fit. |
| `judder` | 11 px a frame on a 1080-px-tall canvas (scaled by height), for 1/8 s | A fast move needs `"mblur":true`; the fix says so. |
| `easing` | a move's peak speed at least 1.4 times its mean | Give moves a curve (`out-cubic`, `in-out-cubic`, `out-back`), not `linear`. |
| `text_hold` | readable for its characters at 20 a second, and at least 0.5 s | Hold a line of 30 characters for 1.5 s once it has landed. |
| `crowd` | at most 4 layers moving on their own at once | Stagger entrances; let a composition or a pivot carry a group. |
| `overlap` | two read texts' glyphs do not run into each other | Leave room between lines in separate layers, descenders included. Text of two beats in a matched push (the recipe below, same preset, curve and frames) is not compared while they push. |
| `contrast` (error) | 4.5:1 against what is behind, 3:1 at 24 px and up (of a 1080 px short side) | Light text on dark ground or the reverse; check text over pictures. |
| `flash` (error) | a quarter of the frame flashing at most 3 times a second | No strobing cuts or flicker. |
| `no_frame` | a `video` layer's clip has a frame for all the time the layer shows | Cut the layer's `span` to its clip, slow the clip with `stretch`, or use a longer one: past its end the layer draws nothing. |
| `upscale` | a picture or a clip drawn at most 2 times its own size, through its box, scale, pivots and compositions | Use a larger file, or push in less. |
| `still` | in a scene of 10 s and up, the picture never stands still for more than 1.5 s | Keep one thing alive through a hold, bring the next picture in earlier, or cut the hold. |
| `small_text` | the largest text on screen is at least 32 px (of a 1080 px short side), but for 1 s or less | Push in on what is to be read, enlarge it, or say it in a line of its own. |
| `pin` (error) | a `corner-pin`'s corners make a quad: not crossed, bent in, flat, or out of the layer's sight | Name corner pivots in order, top left then clockwise; `"pivots":"screen"` reads `screen-tl`, `-tr`, `-br`, `-bl`. |

A layer that breaks a rule on purpose, such as a prop meant to bleed past the frame, says so: `"check":{"offscreen":"intended"}`. The check then leaves that rule's findings on it, and on the layers inside it, out ([D132](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md)).

## Moves

A move is one key on the layer. Presets are in [Scene format](https://github.com/lefinehq/nakkash/blob/development/docs/design/scene-format.md#presets); `in` enters, and `out` leaves the same way, reaching its pose on the last frame the layer shows.

| Want | Write |
|---|---|
| Words readable at once that still arrive | `"in":"slam 10f out-expo"` (from scale 1.6) or `"in":"rise 60px 10f out-back"` (from below); both stay opaque |
| A line that fades into place | `"in":"fade-up 40px 12f out-cubic"` |
| Words or characters in turn | `"in":"fade-up word 24px 10f out-cubic stagger 3f"` |
| Shapes in turn: a wave of bars, a grid of dots popping in | key one item, then repeat it with a stagger, `{"repeater":24,"position":[56,0],"stagger":3,"order":"center"}`: each copy plays those keys its turn later (frames), so no copy needs keys of its own; a second staggered repeater after it makes a grid whose waits add up |
| A beat pushed in from below and out at the top | `"in":"push-up 12f in-out-cubic"` on the beat, `"out":"push-up 12f in-out-cubic"` on the beat before, both with `"mblur":true`, the second's span starting where the first's exit starts |
| A push-in on one control, as a camera moves into a screen | a `pivot` at the control with the screen's layers parented to it, `"anim":{"scale":[["0f",1,"cubic(.65,0,.35,1)"],["30f",2.8],["120f",2.88]]}`; the frame may crop the neighbours, which must fit inside it at scale 1 |
| A part that bends: a breathing chest, an arm bending at its elbow, a sleeve | a `puppet` after its outlines and before its paints, `{"puppet":[{"pin":[20,0]},{"pin":[220,0]},{"pin":[420,0],"anim":{"move":"0,0 -> -132,188 @0-1.5s in-out-cubic"}}],"spacing":10,"expansion":6}`: pins along the part, the one that moves keyed; `"holds":"turn"` with `scale` swells an area; a `starch` keeps an area stiff. `expansion` at least half the stroke width |
| An arm, leg, lamp or crane that reaches for a moving point | two `bone` layers, the second parented on the first's tip (`"bone":"300"`, then `"bone":"280","parent":"upper","at":"300 0"`), `"ik":"aim cw"` on the second, and only the `aim` pivot animated; the drawings are layers parented to the bones. `cw` or `ccw` keeps the elbow on one side; `pole <layer>` lets a layer choose it; `stretch` reaches past the length |
| A 3D card or phone swinging in | `"3d":true,"in":"swing-in 18f out-back"` |
| A plate that wipes open from an edge | `scale-x` from 0 under `anim`, with `anchor` on that edge |
| A slow drift that keeps the frame alive | `"anim":{"scale":"1 -> 1.15 @0-9s in-out-sine"}` |
| A layer that enters before the film starts | a negative `offset`, `"offset":"-6f"`, so frame 0 shows it landed |
| A screen or label pinned onto tracked footage | `nakkash ml track scene.json phone.tracks[screen] --to screen --corners` (in a build with `--features ml`), then on the layer to pin `"fx":[{"corner-pin":[0,0],"pivots":"screen"}]`; nudge a corner in px of the layer with `"top-left":[4,4]` |
| A shape painted with a gradient of three or more colours | a `gradient-fill` paint after its outline, its colours `stop` items: `{"ellipse":[600,600]},{"gradient-fill":[{"stop":"#05071A"},{"stop":"#33298A","offset":0.6},{"stop":"#0E5260","offset":1}],"type":"radial","start":[0,0],"end":[300,0]}`. `ramp` is the two-colour effect over a layer's whole box; a shape's own gradient is the paint |
| Glow as light added to what is below | `"blend":"add"` on the glow's layer: its colours add, never darken, and saturate towards white where they stack |
| A flat sprite in a 3D scene that always faces the camera: a glow, a disc, a label | `"3d":true,"auto-orient":"camera"` on the layer; it turns towards the camera from any camera setup, on top of its own rotation |
| Solid objects lit from a key light, with a fill and a rim, shading as they turn | `light` layers in the composition: `{"id":"key","light":"directional","color":"#FFF0D8","position":[400,-600],"z":-900,"target":[960,540]}`, `{"id":"fill","light":"ambient","color":"#4250C8","intensity":0.35}`; every `"3d":true` layer is then shaded from where it faces, by its material: `"rim":0.6`, `"specular":0.5`, `"bands":3` for terminator bands. A `point` or `spot` light with `"falloff":"inverse-square"` pools light where it shines. Never shade faces by hand |
| A round body (planet, pearl, ball) that turns and that the camera flies round | `{"id":"planet","sphere":120,"color":"#3A3EA6","at":"960 560","z":300,"rim":0.7,"bands":3}` beside `light` layers: an exact sphere, shaded per px from its own normal; a ring through it is a 3D shape layer that passes in front and behind it px by px. Never fake a sphere with a disc and drawn crescents |
| A slab, stepped tier, badge or frame with depth | `{"id":"tier","rect":"900x120 r24","fill":"#5D63E0","3d":true,"rotate-x":-90,"extrude":60,"bevel":8,"side":"#2B2F7A"}` beside `light` layers: the outline pushed back into a solid, walls and bevel lit per px; stack tiers as separate solids. Never build a slab from boxes of separate planes |
| A satellite on its orbit, a car on its road, an arrow along a line | `"along":"orbit/ring"` (the id of a layer and of its outline item or mask) and `"anim":{"along-progress":{"keys":[[0,0],["12s",1]],"repeat":"cycle"}}`; `"auto-orient":"path"` turns it the way it rides, and `x`/`y` keys move it off the outline |
| The same effect stack or entrance on several layers | write it once in `styles` and give each layer `"inherits":"<name>"`; a key the layer writes itself wins ([Scene format](https://github.com/lefinehq/nakkash/blob/development/docs/design/scene-format.md#styles-eases-and-defaults)). `nakkash compact` does it for a finished scene and proves it draws the same |
| Authoring parametric multi-beat scenes in TypeScript | `bun add @nakkash/sdk` (or `npm install @nakkash/sdk`) for typed `createScene`, `timeline().beat(...)`, `Scaler` and `runCli`; `bun run film.ts --verify` checks and renders a native contact sheet in one command ([D365](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D365-typescript-sdk-for-parametric-scene-authoring.md), [D368](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D368-sdk-single-command-verify-and-native-contact-sheets.md)) |
| A rendered frame sequence played directly as video | `"video":"frames/shot_[0001-0240].png","frame-rate":24,"box":[1920,1080]` (`png`, `jpg`, `jpeg`, `tif`, `tiff`, `webp` or `bmp`; `30` fps when `frame-rate` is omitted, [D426](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md)) |
| One-step colour grading and subtle film grain across a composition | an `"adjust":true` `rect` over an opaque Layer 0 ground with `"fx":[{"grade":0,"temperature":0,"contrast":0,"saturation":1,"vibrance":0,"highlights":0,"shadows":0},{"grain":0.015,"size":1}]` (`grade` is the exposure delta in stops, `0` neutral, [D375](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md)) |
| Starting from an existing motion or editing project | `nakkash import project.file` reads `.aep`, `.prproj`, `.fcpxml`, `.motn`, `.moti`, `.moef`, `.motr`, `.mogrt`, `.comp`, `.setting`, `.drfx`, `.drp` and Lottie `.json` and `.lottie` (partial coverage; its report lists what carried over and what did not) |

## Pitfalls

- **A child does not take its parent's span.** Parenting moves a layer, not its time: the children of a pivot show for their own spans. Put each beat in a composition, whose `comp` layer's span hides all of it.
- **An opaque entrance shows before it starts.** `rise` and `slam` start opaque, so a layer that enters later needs a `span` that starts with its entrance.
- **Enter after the push lands.** A child whose entrance runs while its composition is pushed moves on its own at the push's speed and judders. Give it an `offset` of the push's length or more.
- **`offset` shifts a layer's own `anim` clock.** Giving a delayed `video` or `comp` layer `"offset":"72f"` evaluates its own `"anim"` keys in offset-local time (`0f` = layer start). Author its `"anim"` keys from `0f`, or animate transforms and opacity on an un-offset parent or wrapper.
- **An `anim` tuple's curve governs the outgoing segment.** In `[["0f",1,"cubic(0.65,0,0.22,1)"],["30f",2.8]]`, the curve on key `i` applies from key `i` to key `i + 1`.
- **An `"adjust":true` layer needs an opaque ground beneath it.** Place an opaque canvas-sized `rect` at the bottom of any composition carrying adjustment effects (`grade`, `grain`, `glow`).
- **Media layers (`image` and `video`) need an explicit `"box":[w,h]`.** `image` and sequence layers read `png`, `jpg`, `jpeg`, `tif`, `tiff`, `webp` and `bmp` ([D418](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D418-more-still-formats.md)). Encode external video clips a few frames longer than their `span` (or pass a numbered sequence) so playback never hits end-of-file early.
- **`nakkash fonts fetch scene.json` edits `scene.json` in place** to add `"fonts":["scene.fonts.lock"]`; keep that entry if you regenerate the file.
- **Text is placed by the centre of its box.** To place a line by where its baseline starts, set `"anchor":[0,0]` and `position`.
- **`at` and `position` both place a layer;** write one of them.
- **A preset that turns in depth needs a 3D layer:** `swing-in` on a flat one is rejected.

## Practice that is provisional

These come from about forty 9:16 films scored by an AI critic, which is not a judge this project relies on ([D22](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D022-no-ai-judge.md)). Use them as defaults when the brief leaves the choice open; no rule checks them, and the brief wins over them.

- **Frame 0:** words readable and fully opaque by 0.3 s, a subject on screen, and something moving. Half-faded words at frame 0 scored worse than opaque ones.
- **Motion through the opening:** motion that lasts the whole opening beat scored better than a move that settles in half a second.
- **A second beat between 0.9 and 1.6 s,** which completes the first line: its answer, its punchline, the product landing. A slogan from elsewhere scored worse.
- **Few words in the opening:** 4 to 10, one line of at most 14 characters, 120 px and up on a 1080-wide 9:16 canvas, in the top or middle third.
- **An end card complete within 0.3 s that holds at least 1 s.** One still entering when the film ends read as cut.
- **One readable element on a desktop screen.** A whole desktop screen at phone size read as unreadable; one row or message filling 40% of the frame read better.
