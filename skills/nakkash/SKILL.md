---
name: nakkash
description: Writes a video from a brief as a nakkash scene (a JSON file), checks it with the nakkash CLI, fixes what the check reports and renders it. Use when asked to make a motion graphics video, an animated title, a lower third, a product promo or a social film from scratch with nakkash.
---

# Writing a video from scratch

How an agent turns a brief into a nakkash scene: the loop, what `check` finds and measures, the moves the format has, and practice that is still provisional. The examples in [`examples/`](https://github.com/lefinehq/nakkash/blob/development/examples/README.md) follow this loop; when the repository is at hand, read one before writing ([D72](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md)). The full format is in [Scene format](https://github.com/lefinehq/nakkash/blob/development/docs/design/scene-format.md); `check` and the messages of a scene that does not read are enough for most scenes without it.

## The loop

1. **Read the brief** for its size, length and what the film must say and show. Take every number, name and claim from the brief: an invented one may be false, and the film goes out under the client's name.
2. **Write a beat sheet** before any layer: each beat's start, what it says, and what moves. Name the beats as `labels`, `"labels":{"punch":"1.2s","body":"2.8s","end":"7.6s"}`, so spans and offsets are written against them and moving a beat is one edit.
3. **Write the scene** against the labels: one composition per beat, drawn by a `comp` layer whose `span` and `offset` follow the beat.
4. **`nakkash check scene.json`** and mend what it prints: each `E` or `W` line is something broken. The `MEASURED` line under them counts numbers, not faults. Ask for one when a frame leaves you in doubt, `nakkash check scene.json --measure=contrast,text_hold`, and decide by the film: letters that bleed off the frame, a cut every six frames or faint type behind a title may be the very idea ([D493](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D493-check-says-what-is-broken-and-measures-the-rest.md)).
5. **Inspect frames and motion:** `nakkash render scene.json --frames 0,24,48,72 --sheet sheet.png --columns 4 --tile-width 480` writes a contact sheet (`--frame 45 --out frames` writes one PNG). Look at the opening, each beat after its move lands, both sides of every cut, and the close: what reads, what is cut off by accident, what stands empty. The frames decide, not the check.
6. **Render and watch:** pin external fonts with `nakkash fonts fetch scene.json`, render with `nakkash render scene.json --quality precise --dither --out film.mp4`, and watch the encoded video (not only single stills) to judge real motion, pacing, and legibility before finishing.

External assets — live footage, 3D renders, or numbered picture sequences ([D426](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md)) — feed straight into a scene as `video` layers. For multi-beat or parametric scenes, author scenes in TypeScript with `@nakkash/sdk` (`bun add @nakkash/sdk` or `npm install @nakkash/sdk`, [D365](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D365-typescript-sdk-for-parametric-scene-authoring.md)) and run `bun run film.ts --verify` ([D368](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D368-sdk-single-command-verify-and-native-contact-sheets.md)) instead of writing ad-hoc scene generators. When starting from a template instead, `nakkash check scene.json --baseline template.json` prints only what your edits added, measurements too, and `nakkash edit` reports the same way.

## What `check` finds and measures

**Broken.** These lines are faults in any film. Only an `E` makes `check` exit 1.

| Rule | What it finds | What to write |
|---|---|---|
| `flash` (`E`) | a quarter of the frame flashing more than 3 times a second, in brightness or in and out of a strong red, which can cause seizures | No strobing cuts or flicker. |
| `pin` (`E`) | a `corner-pin` whose corners make no quad, crossed, bent in, flat, or out of the layer's sight, so the layer draws nothing | Name corner pivots in order, top left then clockwise; `"pivots":"screen"` reads `screen-tl`, `-tr`, `-br`, `-bl`. |
| `no_frame` (`W`) | a `video` layer that shows at a time its clip has no frame for, so it draws nothing | Cut the layer's `span` to its clip, slow the clip with `stretch`, or use a longer one. |
| `unseen` (`W`) | a layer no frame shows: its `span` outside the scene's time, or a text something covers whole | Mend its `span`, or move the text above what covers it (later in the list is on top). Take the layer out if it is a leftover, or say `"hidden":true`. |
| `sound_cut` (`W`) | a sound still going where the scene or its composition ends, such as a voice that loses its last words | Make the scene longer, start the sound earlier, fade its `volume` to 0, or end its `span` there to cut it on purpose. |
| `overload` (`W`) | a mix more than 1 dB above full scale, which is distorted | Lower the `volume` of what plays at once. |
| `no_sound` (`W`) | an `audio` layer whose file cannot be read or decoded | Mend the path, or use WAV, MP3, FLAC or Ogg Vorbis. |

**Measured.** These are numbers past a reference, told as `M` lines when you ask with `--measure`, or with `--measure=contrast,judder` for some. The references are common practice, not limits of nakkash. An `edit:` at the end of a line is the edit that would bring the number within its reference.

| Rule | What it measures | Reference |
|---|---|---|
| `contrast` | how strongly a text stands out from what is behind it | 4.5:1, 3:1 at 24 px and up (of a 1080 px short side) |
| `text_hold` | how long a line can be read once it has landed | its characters at 20 a second (Chinese 9, Japanese 4, Korean 12, Thai 17), and at least 0.5 s |
| `small_text` | the largest text on screen, for more than 1 s | 32 px (of a 1080 px short side) |
| `overlap` | two read texts whose glyphs run into each other | no overlap; beats in a matched push are not compared |
| `offscreen` | how far a layer that draws reaches past the canvas | none, but for up to 0.5 s in motion; under a pivot that pushes in, measured at the pivot's starting scale |
| `unsafe` | how far text or a logo reaches past the title-safe area | 5% in from each side: on 1080x1920, x 54 to 1026 and y 96 to 1824 |
| `judder` | px a layer moves in one frame without `"mblur":true`, for 1/8 s or more | 11 (of a 1080 px short side) |
| `jump` | how many times longer one step in the middle of a move is than those around it | 6 |
| `unseen` | a layer see-through or off the canvas throughout | shown at some frame |
| `easing` | a move's peak speed over its mean | 1.4; 1 is constant speed |
| `crowd` | layers moving on their own at once | 4 |
| `still` | how long the picture does not change at all, in a scene of 10 s and up | 1.5 s |
| `upscale` | how many times its own size a picture or a clip is drawn | 2 |

Words that must be read are where they earn a look: a price, a name, the line the film turns on. A layer can leave a measurement out of the list for good with `"check":{"offscreen":"intended"}`; no scene needs it.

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
| Music that comes down while a voice speaks | `"duck":"voice"` on the music's layer, or `"duck":"line-1 line-2 12dB"`; under a drum, `"duck":"kick 6dB attack 0s hold 0s release 0.15s"` |
| Captions under a voice | `nakkash captions scene.json talk.srt --at 1s` (or WebVTT, or JSON that times each word; `--words 1` shows them one by one, `--font` sets them in another of the scene's fonts), then style the one layer it adds |
| The same effect stack or entrance on several layers | write it once in `styles` and give each layer `"inherits":"<name>"`; a key the layer writes itself wins ([Scene format](https://github.com/lefinehq/nakkash/blob/development/docs/design/scene-format.md#styles-eases-and-defaults)). `nakkash compact` does it for a finished scene and proves it draws the same |
| Authoring parametric multi-beat scenes in TypeScript | `bun add @nakkash/sdk` (or `npm install @nakkash/sdk`) for typed `createScene`, `timeline().beat(...)`, `Scaler` and `runCli`; `bun run film.ts --verify` checks and renders a native contact sheet in one command, and `--cuts` draws the frames around every cut ([D365](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D365-typescript-sdk-for-parametric-scene-authoring.md), [D368](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D368-sdk-single-command-verify-and-native-contact-sheets.md)) |
| A card, button or list whose parts fit their words | in TypeScript, `row`, `column` and `stack` with `arrange` from `@nakkash/sdk`: it measures the words as nakkash draws them and returns where each part stands; `fitText` finds one size for several lines ([D494](https://github.com/lefinehq/nakkash/blob/development/docs/design/decisions/D494-the-sdk-measures-words-and-arranges-boxes.md)) |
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
