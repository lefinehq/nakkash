Status: Accepted · 2026-12-20

# Scene format

A nakkash scene is a small JSON file that describes a video: its size, length and layers, and what each layer does over time. It is built to be cheap for an agent to write. Defaults cover most values, and short strings say a lot in a few tokens.

## An example

```json
{"nakkash":1,"size":"1080p","fps":30,"dur":"5s","bg":"#0B0D12",
"layers":[
{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#F1F5FF","at":"center 260","in":"fade-up 40px 12f out-cubic"},
{"id":"accent","at":"center 340","shapes":[{"rect":[240,8],"round":4},{"fill":"#3B82F6","anim":{"color":"#3B82F6 -> #8B5CF6 @0-5s in-out-sine"}}]},
{"id":"cards","at":"center 700","shapes":[{"group":[{"rect":[300,400],"round":24},{"fill":"#FFFFFF"}],"position":[-680,0],"anim":{"opacity":"0 -> 1 @15f-27f out-cubic"}},{"repeater":5,"position":[340,0],"stagger":6}]},
{"id":"bloom","fx":[{"glow":20,"intensity":0.6}]}
]}
```

Here is what each layer does:

- **`title`** is a text layer. It fades up 40 px into place over 12 frames.
- **`accent`** is a shape: a thin rounded bar whose fill colour shifts from blue to violet across the whole clip.
- **`cards`** is one card repeated five times in a row by a `repeater`. Each copy fades in over 12 frames, the first at frame 15 and each next one 6 frames later (`stagger`).
- **`bloom`** has no content, only an effect. It adds a soft glow to everything below it.

`nakkash check` passes it with `OK 14`. Every key is listed with its values in the scene catalogue, which the documentation site generates from the parser's own tables.

## The canvas

The top of the file sets the canvas:

- **`size`:** a preset such as `1080p`, `4k` or `square`, or exact pixels such as `1920x1080`.
- **`fps`:** frames per second.
- **`dur`:** the length of the clip.
- **`bg`:** the background colour, opaque black when left out. `"bg":"#00000000"` leaves it clear: PNG frames and ProRes 4444 keep that, and a video in another codec has black there, which the render says ([D533](decisions/D533-a-video-that-loses-transparency-says-so.md)).
- **`shutter`:** what layers with `mblur` blur over, as `"angle phase samples"` ([D57](decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)).
  - The angle is how long the shutter stays open, in degrees of a frame, 0 to 720. 360 is a whole frame, and 0 turns motion blur off.
  - The phase is where it opens, in degrees from the frame's time, -360 to 360.
  - The samples are how many moments a frame takes, 2 to 64.
  - The default is `"180 -90 16"`, and the numbers left out keep theirs.
  - A composition under `comps` has its own shutter, the default unless it sets one.

**Units.** Time is counted in frames (`12f`), and seconds are accepted (`0.4s`). Colours are hex. Numbers are kept to 4 significant digits.

## Layers

Layers are stacked from bottom to top, in the order they are listed.

Every layer has an `id`: lowercase letters, digits, `-` and `_`, starting with a letter, and unique in its list. `scene` is reserved, because it names the scene itself in an address. A layer anywhere in a scene is addressed by the ids down to it, joined by `/`: `card/title` is the layer `title` inside the comp that `card` shows ([D43](decisions/D043-one-layer-address-and-edits-per-instance.md)).

| Layer | What it is |
|---|---|
| `text` | Text, with full shaping for any script |
| `rect` | A rectangle the size of its box, with an optional corner radius (`"300x100 r12"`) |
| `shapes` | Shape items: groups, rectangles, ellipses, stars and polygons, and free paths, drawn by fills and strokes (see [Shapes](#shapes-masks-effects-and-compositions)) |
| `image` | A PNG, JPEG, TIFF, WebP or BMP file, or vector footage (PDF, an `.ai` file that is PDF inside, or EPS), stretched over the layer's `box` (see [Images](#images)) |
| `video` | A video clip, or a numbered picture sequence, played in the layer's own time and stretched over its `box` (see [Videos](#videos)) |
| `comp` | A composition from `comps`, drawn in the layer's box at the layer's own time; `overrides` changes its layers and its slot values for this layer alone, and `collapse` draws them straight into the canvas the layer sits in |
| `pivot` | An invisible layer (`"pivot":true`) that only carries a position, rotation and scale. Other layers can use it as a parent. |
| `bone` | A pivot with a length (`"bone":"180"`), which two-bone IK can turn (see [Bones and IK](#bones-and-ik)) |
| filter layer | A layer with only an `fx` list. It applies the effects to everything below it in its composition (see `adjust`). |
| `camera` | The viewpoint for 2.5D layers |
| `light` | A light that shades its composition's 3D layers: `"light":"ambient"`, `"directional"`, `"point"` or `"spot"`; it draws nothing (see [Lights](#lights)) |
| `sphere` | A sphere round the layer's origin, of this radius in px: `"sphere":120`; always 3D, seen exactly through the camera and lit by the lights (see [Spheres](#spheres)) |
| `bevel-shape` | The profile of a solid's bevel: `"round"` (a quarter circle, the default) or `"flat"` (one band at 45°); needs `bevel` (see [Solids](#solids)) |
| `audio` | A sound file played in the layer's own time; it draws nothing (see [Audio](#audio)) |

There is no layer kind for a flat colour: it is a `rect` the size of the canvas, or the scene's `bg`. An SVG file is not read; a picture comes in as an `image` (PNG, JPEG, TIFF, WebP, BMP or vector footage). 3D models (glTF) are not built; lights, spheres and extruded solids are (see [Lights](#lights), [Spheres](#spheres) and [Solids](#solids)).

Every layer can also have:

- **position and transform:** `at`, `anchor`, `scale`, `rotate`, `opacity`, plus `z`, `rotate-x`, `rotate-y` and `orient` for depth on a 3D layer (see [Depth](#depth))
- **`parent`:** another layer to follow
- **`blend`:** how the layer blends with what is below it in its composition: `normal` (the default), `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha` or `silhouette-luma`. `linear-light` gives `b + 2s - 1`, `subtract` `b - s`, `divide` `b / s` and `linear-burn` `b + s - 1`, held to 0 to 1. `vivid-light` burns by twice a dark layer's colour and dodges by a light one's, `pin-light` takes the darker or the lighter of the two by the same half, and `hard-mix` fills each channel where `b + s` reaches 1 and empties it elsewhere. `lighter-color` and `darker-color` take the whole colour whose channels add up to more, or to less, and `lighter-luma` the one with the higher luma of HD video. The four that end in `-clamped` are the modes video editors have under those names ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)): a channel that passes 0 or 1 stops there, where the plain ones draw the whole colour towards grey instead, and they weigh the channels as video does. The stencils and silhouettes do not draw the layer: `stencil-alpha` and `stencil-luma` keep what is below by the layer's alpha or its luma, so they clear everything below where the layer draws nothing, and `silhouette-alpha` and `silhouette-luma` cut what is below out by them; the layer's opacity, clip and matte scale that share. A composition is drawn on its own, so its layers blend only with each other, unless it is collapsed
- **`mask`:** outlines that cut what the layer draws, with feather and expansion, before its `fx` ([D55](decisions/D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md); see [Shapes, masks, effects and compositions](#shapes-masks-effects-and-compositions))
- **`matte`:** another layer of the same list whose drawing is a stencil: `"matte":"reveal alpha"` shows the layer where `reveal` is opaque. The modes are `alpha` (the default), `alpha-inverted`, `luma` and `luma-inverted`; luma reads transparency as black. The matte layer is drawn as it would be at that moment, with its transform, parents, opacity, effects, span and its own matte. Whether it is also drawn in the frame is up to its `hidden`, and a hidden layer still mattes
- **`fx`:** a list of effects
- **`finish`:** a list of what is laid where the layer lands, after its masks, effects and transform: a `shadow` under it and an `overlay` of colour on it, in px of the composition it sits in ([D99](decisions/D099-layer-finishes-draw-where-the-layer-lands.md), [D171](decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md); see [Shapes, masks, effects and compositions](#shapes-masks-effects-and-compositions)). An empty list changes nothing. A layer that draws nothing of its own (an adjusting or filter layer, a pivot, a camera, an audio layer) takes none. This build draws every `shadow` finish and every `overlay` in `normal` mode; an `overlay` in another blend mode is read and kept but not drawn yet, and a scene with one says so when it is opened.
- **`adjust`:** `true` applies the layer's `fx` to everything below it in its composition instead of to its own content, which is not drawn but says where they apply, by its alpha. A filter layer, with no content, applies them everywhere. The change is mixed in by the layer's opacity and matte; in a `blend` mode other than `normal`, what its effects give is laid onto what is below in that mode, by the same share ([D115](decisions/D115-an-adjusting-layer-blends-its-result-in-its-blend-mode.md)); points and lengths of its effects are in the layer's own coordinates ([D49](decisions/D049-effects-that-read-pixels-run-on-a-canvas-of-their-own.md))
- **`collapse`:** on a `comp` layer, `true` draws the composition's layers straight into the canvas the layer sits in, under the layer's transform and opacity: they are not clipped to the composition's canvas, its background is not drawn, and their blend modes reach what is below unless the layer has effects or masks ([D54](decisions/D054-a-collapsed-composition-draws-into-the-canvas-it-sits-in.md)). An adjusting layer among them adjusts what the canvas drew below it, where it lands there, unless the layer has effects, masks, a matte, a finish, an opacity below 1 or a blend mode other than `normal`; then it adjusts only the composition's own layers below it ([D312](decisions/D312-an-adjusting-layer-in-a-collapsed-composition-adjusts-what-is-below-it.md)). Its `mask` items cut them in the composition's own coordinates, where they land, before its effects; a mask that reaches past the canvas lets them draw there ([D135](decisions/D135-a-collapsed-composition-masks-cut-its-layers-where-they-land.md)). The layer's effects then run over that canvas, so their points and lengths are in its coordinates, not the layer's. On a flat `shapes` or `text` layer, `true` runs its effects after its transform, as a continuously rasterised layer: their points are px of the canvas it sits in, and their lengths those px times the layer's own magnification, `√|sx·sy|` of its `scale`, never less than 1 (its parents' scale and its rotation do not change them). Its masks still cut it in its own coordinates first, and a 3D one keeps its effects in its own ([D120](decisions/D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md), [D172](decisions/D172-text-layers-collapse-their-effects-and-repeat-tile-grows-their-ink-box.md))
- **`hidden`:** `true` leaves it out of the frame but keeps it in the scene; its children still move with it
- **`mblur`:** `true` blurs the layer along its motion. It is drawn at moments evenly spread over its composition's open shutter, each moment its whole drawing with content, effects and parents. Those drawings are averaged and then blend, fade and matte as one. Whether it draws is decided at the frame, so it doesn't fade at the ends of its span. A layer whose corners move more px over the shutter than it has samples takes one sample per px, up to 8 times as many; on a text layer, the corners of each glyph its animators place count too, moved in depth on a 3D layer as the camera sees them ([D201](decisions/D201-glyphs-an-animator-moves-set-their-own-motion-blur-samples.md)). A `comp` layer, or one with effects, is drawn once and moved to each moment, up to 2 times as many; what moves inside it, its shapes, glyphs and masks, is averaged over the moments first, and its effects run once over that ([D434](decisions/D434-what-moves-inside-a-layer-with-effects-blurs-too.md)). A composition's layers blur by that composition's own `shutter`. A layer with `particles`, which fly on with time inside the effect, is drawn at each moment, effects and all, up to 2 times as many. Adjusting layers, and layers whose effects read another layer, are drawn unblurred On a `pivot`, which draws nothing, it blurs every layer the pivot carries, at any depth.
- **`3d`:** `true` makes the layer a plane in its composition's 3D space, seen through the composition's camera (see [Depth](#depth)). A camera, a light and a sphere always are; a 3D `rect`, `shapes` or `text` layer with `extrude` is a solid (see [Solids](#solids))
- **`falloff`:** how a `point` or `spot` light fades with distance from it, against its `radius` ([D159](decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)): `none` (the default), `smooth`, `inverse-square`, `inverse` or `square-law` (see [Lights](#lights))
- **`auto-orient`:** how the layer turns by itself, on top of its own rotation ([D129](decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md)): `off` (the default); `path`, along its motion path; or `camera`, on a 3D layer, to face the composition's camera (see [Depth](#depth))
- **`along`:** the outline the layer rides, `"<layer id>/<item id>"`: a shape item that draws an outline, or a mask, of another layer of the same list ([D158](decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md)). See [Riding an outline](#riding-an-outline)
- **`check`:** the measurements of `check` to leave out on this layer ([D132](decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md)), each set to `"intended"`: `{"offscreen":"intended"}` on a prop meant to bleed past the frame. They fail no scene, so none needs it ([D493](decisions/D493-check-says-what-is-broken-and-measures-the-rest.md)). `nakkash check` lists none of their findings on the layer or on the layers inside it. The rules it may name are `offscreen`, `unsafe`, `judder`, `text_hold`, `easing`, `contrast`, `overlap`, `no_frame`, `upscale`, `small_text`, `unseen`, `jump`, `sound_cut` and `no_sound`, as the report prints them.

- **`seen-by` and `hidden-from`:** the cameras of the same list the layer is seen through ([D133](decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md)): `"seen-by":["top"]` shows it through `top` alone, `"hidden-from":["top"]` through every camera but `top`, as a ceiling a top-down cutaway looks through. While the composition is seen through another camera, the layer is not shown, as outside its span; with no camera showing, `hidden-from` layers show and `seen-by` layers do not. One of the two at most, never on a camera or an audio layer (see [Depth](#depth))
- in and out points, and a time offset

## Depth

A layer with `"3d":true` is a flat plane that moves and turns in its composition's 3D space, and a `camera` layer is the viewpoint ([D58](decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md)):

```json
{"id":"cam", "camera":true, "z":-1800, "target":[960,540]},
{"id":"card", "rect":"600x400", "3d":true, "anim":{"rotate-y":"-90 -> 0 @0-0.6s out-cubic"}}
```

- **Space.** X runs right, Y down and Z away from the viewer, in px. A turn about Z is clockwise on screen, as `rotate` is; turns about X and Y follow the same right-hand rule, so a positive `rotate-y` brings the right edge closer.
- **The transform.** The anchor moves to the origin; then the layer scales, turns about Z (`rotate`), Y and X, takes its `orient`, and moves to its position. As a product: `T(position, z) · O · Rx · Ry · Rz · S · T(−anchor)`, after its parent's.
- **Depth rows.** `z`, `anchor-z`, `scale-z`, `rotate-x`, `rotate-y` and `orient` are for 3D layers, cameras and lights only, `zoom`, `focus-distance`, `aperture` and `blur-level` for cameras only, and `target` and `target-z` for cameras and the lights that aim (see [Lights](#lights)): on another layer they are an error.
- **Turning by itself** (`auto-orient`, [D129](decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md)). The turn comes before the layer's own `orient`, `rotate-x`, `rotate-y` and `rotate`, which add to it, and needs no keys.
  - `camera`, on a 3D layer: its Z axis points from the camera to its position, its Y as close to down as it can be, so a flat cut-out faces the camera from any camera setup. A layer straight in front of the camera's position is not turned. The camera and the layers it hangs from do not turn to face it.
  - `path`: a flat layer's X axis points the way it moves, and a 3D layer's or a camera's Z axis, in depth too. The way is the change of its position a 1/64 frame either side; where it stands still it keeps the way it last moved, or, before it first moves, the way it will. A layer that never moves does not turn.
- **Parents.** A 3D layer under a flat parent moves with the parent's transform in the plane at depth 0. A flat layer under a 3D parent moves with the parent seen straight on, without its depth.
- **The camera.** The last `camera` layer of the list that shows at a frame, and is not `hidden`, is the composition's camera. It draws nothing, is always 3D, and can be a parent.
  - It looks along its own Z axis from its position. A camera that sets or animates `target` turns to look at that point first, then takes its `orient` and rotations.
  - A camera with `"auto-orient":"path"` looks the way it moves instead, and may not also have a `target`.
  - `zoom` is the distance at which a plane facing it shows at 100 %. A camera's scale and anchor do not apply.
  - Without a `z`, a camera sits at minus its zoom, so it sees the plane at depth 0 as a flat layer would be drawn.
  - Depth of field ([D244](decisions/D244-camera-depth-of-field-blurs-out-of-focus-3d-layers.md)): `aperture` (in px, 0 at rest) opens the lens, `focus-distance` (in px, defaulting to the default zoom) sets the plane in front of the camera where 3D layers draw sharp, and `blur-level` (1 at rest) scales the out-of-focus blur. When `aperture` and `blur-level` are positive, each 3D layer whose centre lies off the focus plane is blurred in camera screen space proportionally to its circle of confusion.
  - Near and far ([D461](decisions/D461-a-camera-cuts-what-is-too-near-and-fades-what-is-far.md)): with `near` above 0 (in px along the way it looks) 3D layers show from that distance on, and a solid cut there shows the inside of its walls. `opaque-at` and `clear-at` are the distances where 3D layers are whole and where they are gone: between the two they fade px by px, by a smooth step. What is lit is cut to white after it fades. A solid that fades shows the inside of the walls behind its front.
- **Order.** Layers draw in list order, except that each run of adjacent 3D layers draws back to front. Planes that cross, where both show, are drawn px by px instead, each hiding the other on its own side of the line where they meet ([D131](decisions/D131-planes-that-cross-are-resolved-px-by-px.md)). Where the boxes of two show over each other, one wholly behind the other's plane draws first, so a label laid 1 px in front of a card stays in front however the card turns; two in one plane keep list order. Otherwise, and to break a cycle, the one whose box's centre is deeper in front of the camera draws first, then the first in the list. A flat layer that draws ends a run; one that draws nothing, such as a pivot, a camera or an audio layer, does not. Planes that cross each other are drawn whole, in that order, not cut where they meet.
- **Compositions.** A `comp` layer draws its composition through that composition's own camera. A collapsed one's 3D layers join the outer composition's space under the layer's transform, and are seen through the outer camera, sorted among themselves.
- **The default camera.** A composition without a camera that shows is seen through one centred on its canvas, at `z` minus its zoom, with a zoom of `width · 50/36`: a 50 mm lens on 36 mm film, a 39.6° horizontal view.

## Lights

Light layers shade every 3D layer of their composition from where it faces ([D159](decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)): a key, an ambient fill, a rim, and lights that pool where they shine.

```json
{"id":"key","light":"directional","color":"#FFF0D8","position":[400,-600],"z":-900,"target":[800,500]},
{"id":"fill","light":"ambient","color":"#4250C8","intensity":0.35},
{"id":"rim","light":"directional","color":"#9FF0FF","intensity":0.8,"position":[1800,300],"z":1200,"target":[800,500]},
{"id":"site","light":"point","color":"#FFB547","intensity":1.2,"falloff":"inverse-square","radius":600,"at":"820 460","z":80},
{"id":"slab","rect":"300x200","3d":true,"fill":"#5D63E0","rim":0.6,"bands":3}
```

- **A light is a layer.** Its colour (`color`, white by default), `intensity` (1), position, aim and cone are ordinary properties that animate; it can be parented, hidden, given a span and seen through some cameras only (`seen-by`, `hidden-from`), and it shines only while it shows. It draws nothing and is always 3D.
- **Kinds.** `ambient` lights every point alike, from no direction. `directional` shines along its own Z axis with no falloff, as the sun. `point` shines every way from its position. `spot` is a point light within a cone of `cone` degrees (90 by default) about its Z axis, its edge fading in over `cone-feather` degrees inside it (0, a hard edge), or out over `cone-spill` degrees past it ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)): by the cosine of the angle from its axis, whole at the edge and nothing where the spill ends. A spot light also casts shadows, below. A `directional` or `spot` light that sets or animates `target` (and `target-z`) turns to shine at that point, as a camera looks, and may not then also turn along its path.
- **Falloff.** A `point` or `spot` light fades with the distance `d` from it, against its `radius` `r` (500 by default), as its `falloff` says: `none`; `smooth`, `(1 − (d/r)²)²` to nothing at the radius; `inverse-square`, `r² / (r² + d²)`, half at the radius; `inverse`, `r / d`, and `square-law`, `(r/d)²`, both whole at the radius and brighter nearer than that ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)).
- **What a kind takes.** Every light takes `color` and `intensity`; `radius` and `falloff` a point or spot light; `cone`, `cone-feather`, `cone-spill`, `shadow`, `shadow-softness` and `shadow-bias` a spot; `target` and `target-z` a directional or spot light. Any other light row on a light, any light row on another layer, `zoom` on a light and `3d` false on one are errors.
- **Shading.** In a composition with at least one light that shows, every 3D layer that draws is shaded px by px, after its content, masks and effects and before it is laid through the camera: each px's straight colour `c`, at its point of space and its plane's normal turned to face the camera, becomes `c · (ambient · A + diffuse · Σ L·D) + specular · Σ L·S + rim · Σ L·R`, its alpha kept. `A` is the sum of the ambient lights, and for each other light `L` is its colour times its intensity and falloff, `D` how squarely it falls (the cosine of its angle to the normal), `S` its Blinn–Phong highlight and `R` how much of it shows round the edge seen at a grazing angle from behind. A plane seen from behind is lit as its back. Each colour channel is kept within 0 and 1.
- **Shadows.** A `spot` light with `shadow` above 0 loses that share of its light where a `sphere` or a flat 3D `rect` stands between it and what it lights ([D488](decisions/D488-a-spot-light-casts-shadows.md)); a see-through one keeps as much less. `shadow-softness` is how wide the soft edge is, as a share of how wide the light shines where the shadow falls: 0.02 is a lamp near by. `shadow-bias` lets a surface off darkening itself, all of it by default. Letters, shapes, pictures, solids and rolled layers receive shadows and cast none.
- **Material.** A 3D layer's rows say how lights shade it: `ambient` (1) and `diffuse` (1) scale those terms; `specular` (0) is how bright its highlights are, `shininess` (32) how tight, `specular-color` (white) what colour they are of under white light, `metal` (0 to 1, 0) how much they take its own colour rather than the light's; `rim` (0) how bright its rim is and `rim-power` (2) how tight to its grazing edge; `bands` (0) cuts its diffuse shading into that many even steps, `ceil(D · bands) / bands`, the lit, terminator and core-shadow bands of an editorial style, each edge softened over `band-softness` (0 to 1, 0) of a step; `two-sided` (1) lights a surface seen from behind as its front would be there, and at 0 leaves its back as bright as the front it belongs to, as the inside of a shell lit from outside ([D489](decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md)). They are errors on a flat layer, a camera or a light.
- **Without a light** a composition's 3D layers are drawn unlit, exactly as before: lighting adds no work and changes no px until a scene has a light. Flat layers are never lit.
- **Compositions.** A `comp` layer's composition is lit by its own lights. A collapsed one's 3D layers join the outer composition and are lit by the outer lights, as they are seen through the outer camera; its own lights, as its own camera, are left out.
- **Colour.** Shading works on the working space's values, gamma-encoded sRGB today, as blending does.

## Spheres

A `sphere` layer is a true sphere in its composition's 3D space ([D160](decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md)): its outline is exact under perspective, an ellipse where the camera sees it off its axis, and every px is shaded at its own point of the surface by the composition's lights, so a planet, a pearl or a ball turns and the camera flies round it with no drawn crescents.

```json
{"id":"planet","sphere":120,"color":"#3A3EA6","at":"960 560","z":300,"rim":0.7,"bands":3},
{"id":"ring","shapes":[{"ellipse":[380,380]},{"stroke":"#E8C67A","width":46}],"3d":true,"at":"960 560","z":300,"rotate-x":72},
{"id":"moon","sphere":34,"color":"#D8D4CC","at":"700 400","z":160,"anim":{"radius":"34 -> 40 @0-3s"}}
```

Only a part of it is drawn where `sweep-start` and `sweep-end` say from where to where, in degrees round its Y axis from its right side by way of the side that faces the viewer ([D489](decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md)): `"sweep-start":180` is the half that faces away, seen from inside, and animated they open and close it. Turned with `rotate-y` and nested in one another, such shells are the petals of a bud.

- **Radius and colour.** `sphere` is its radius in px, the resting value of its `radius` row, which animates it (`"anim":{"radius":...}`); `radius` may not also rest at another value. `color` (white by default) is its surface's colour and animates as a light's does. It sits round the layer's origin, so `at`, `z`, parents, `rotate-*`, `orient` and `scale` place, turn and stretch it as any 3D layer: an uneven `scale` (with `scale-z`) makes it an ellipsoid, drawn as exactly.
- **Material.** It takes the material rows of [Lights](#lights) (`ambient`, `diffuse`, `specular`, `shininess`, `specular-color`, `metal`, `rim`, `rim-power`, `bands`, `band-softness`), shaded per px by the same function as planes on the surface's own normal. Without a light it is drawn unlit, a flat disc of its colour.
- **Drawing.** Each px of the canvas casts the camera's ray: where it meets the sphere, the nearer hit is its point; the outline's edge is smoothed analytically, as a filled outline's is. A camera inside the sphere sees none of it, and none shows behind the camera.
- **Order.** A sphere takes its place among the 3D layers by its centre's depth. One wholly on one side of a plane is behind or in front of it wherever both show; two spheres apart, by their power from the camera (the square of the distance to the centre less the square of the radius). A sphere a plane cuts, or two spheres that meet, are resolved px by px by the depth of the surface each shows there, as planes that cross are: a ring through a planet passes in front of it on one side and behind it on the other.
- **Effects.** `fx` run on what the sphere draws, in px of the canvas it is seen on; `opacity`, `blend` and `matte` apply as on any layer. It has no outline in a plane, so `mask` and `finish` are errors on it, as are `3d` false and the light rows but `color` and `radius`.
- **Motion blur.** A sphere with `mblur` is drawn afresh at each moment of the shutter.

## Solids

A 3D `rect`, `shapes` or `text` layer with `extrude` above 0 is a solid ([D161](decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md), [D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)): its outline pushed back that many px along its own Z, away from a camera that sees its front, with lit walls and an optional bevel. Slabs, stepped tiers, badges, frames with depth, solid letters.

```json
{"id":"tier","rect":"900x120 r24","fill":"#5D63E0","3d":true,"rotate-x":-90,"extrude":60,"bevel":8,"side":"#2B2F7A"},
{"id":"badge","shapes":[{"ellipse":[90,90]},{"fill":"#FF7A59"}],"3d":true,"rotate-y":35,"extrude":24,"bevel":5,"bevel-shape":"flat","anim":{"extrude":"24 -> 48 @0-3s"}},
{"id":"ring","shapes":[{"ellipse":[110,110]},{"stroke":"#E8C67A","width":18}],"3d":true,"extrude":30},
{"id":"word","text":"Solid","font":"InterVariable-ExtraBold 120","fill":"#FFFFFF","3d":true,"rotate-y":-20,"extrude":40,"bevel-out":4,"bevel-shape":"flat","side":"#2B2F7A"}
```

- **Outline.** What the layer fills and strokes, in its own coordinates: each filled outline by its fill rule, each letter's, each stroke's band, inside wherever any is; an outline drawn inside another bounds nothing. Curves stay curves: each wall px takes the curve's normal where it is met, so a round outline gives a smooth wall.
- **Faces.** The front is the layer's own drawing on its plane, as a plane draws it, lit as a plane is. The back, at depth `extrude`, is that drawing too. The walls take the drawing's colour at the outline just inside them, so a gradient or two fills carry on down the walls; `side` is laid over the walls and the back by its alpha (`"side":"#2B2F7A"` paints them, `"#2B2F7A80"` tints them). Each face is shaded per px on its own normal by the composition's [lights](#lights) and the layer's material rows; with no light, the faces show their colours unlit. The highlights on the walls and the bevel may be others than the front's: `side-specular-color` is laid over `specular-color` by its alpha there, and `side-shininess` stands in for `shininess` where it is above 0.
- **Bevel.** `bevel` px cut back the front's edge, in from the outline and back into the depth, by `bevel-shape`: `round` (a quarter circle meeting the front and the wall without a crease) or `flat` (one band at 45°). The front shows inside the bevel's inset; the bevel takes the front's colours, lit on its own normal, so its highlight runs round the edge. `bevel-depth` is how far back it goes where that is not as far as in, held within `extrude`. With `bevel-out` the front stays as it is drawn, and the bevel goes on out from its outline to walls that stand that many px outside it, their corners as sharp as its own up to 4 times as far out; `bevel` and `bevel-out` add up. `bevel-back` bevels the back edge too, that many px forward from the back and as far across as the front edge.
- **Open caps.** A solid whose layer draws nothing but clear colour has no front and no back: through them shows the inside of its walls and bevels, painted by `side` and as bright as from outside ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)).
- **Drawing.** Each px of the canvas casts the camera's ray into the layer's space: it enters through a cap where it crosses the cap's plane inside the outline, through a wall where its track crosses the outline, and through the bevel where it is marched to the surface. Where the face a px shows changes inside it, it is the mean of 4 × 4 points, so edges, the bevel's line and the silhouette are smooth and no seam shows between faces. `extrude` 0, at rest or at a frame of its animation, draws exactly the plane.
- **Order.** A solid takes its place among the 3D layers by the middle of its box. A plane, a sphere or another solid that one face of the box parts from it, or whose plane leaves the solid wholly on one side, is ordered by the side the camera is on: tiers stacked on each other and a solid standing on a floor keep their order. One a plane cuts, or that meets a sphere or a solid, is resolved px by px by the depth of the face each shows there.
- **Effects.** `fx` run on what the solid draws, in px of the canvas it is seen on, as a sphere's do; `opacity`, `blend` and `matte` apply as on any layer. Its walls follow its drawing, so `mask`, `finish` and `collapse` are errors on it, as are the solid rows on a flat layer or on a layer that is not a `rect`, `shapes` or `text` layer, and any of the others without `extrude`.
- **Motion blur.** A solid with `mblur` is drawn afresh at each moment of the shutter.

## Rolled layers

A 3D `rect`, `image`, `video` or `comp` layer with a `roll` is wound round an upright cylinder, that many degrees of it, up to 360 ([D462](decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md)): labels on tins, a ring of words, a panorama seen from inside.

```json
{"id":"ring","comp":"words","at":"960 540","3d":true,"roll":360,"anim":{"rotate-y":"0 -> 360 @0-6s"}}
```

- **Where it stands.** It stays where it was along the middle of its box. Its sides go away from a camera that sees its front, or towards it where `roll` is below 0. The cylinder is as large as the width of the box asks: `width / roll in radians` px from its axis.
- **Drawing.** Each px of the canvas casts the camera's ray, and the far side shows through what the near one leaves clear. It is lit px by px on the cylinder's own normal, on both sides. The layer's picture is drawn no finer than its own px.
- **Errors.** `roll` on a flat layer or on one of another kind, on a solid, and with `collapse`.

## Bones and IK

A rig is a tree of bones, and two-bone IK turns a pair of them to reach for a layer ([D127](decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md)):

```json
{"id":"upper","bone":"300 limit -170 -10","at":"620 846"},
{"id":"lower","bone":"280 limit 10 170","parent":"upper","at":"300 0","ik":"aim cw"},
{"id":"forearm","rect":"280x22 r11","parent":"lower","at":"140 0"},
{"id":"aim","pivot":true,"anim":{"position":"1180,470 -> 1040,760 @0-2s in-out-cubic"}}
```

- **A bone** is a pivot with a length: `"bone":"<length> [limit <min> <max>]"`, in px and degrees. It draws nothing and runs from its anchor along its own X axis. Its box is empty at the origin, as a pivot's is, so its anchor is its joint and `"at":"300 0"` puts a child on the tip of a 300 px bone. A bone is never 3D.
- **Layers follow bones** through `parent`, as they follow any layer: a forearm drawing is a `rect`, `shapes` or `image` layer whose parent is the lower bone.
- **`ik`**, on a bone whose parent is a bone, makes the two a chain: `"ik":"<target> [cw|ccw] [pole <layer>] [stretch]"`. Both bones turn so that the lower bone's tip lands on the target's anchor, at every frame, so animating the target is all a reach takes.
  - **Bend.** The joint bends towards the `pole` layer's anchor, or else the way `cw` (the default) or `ccw` says: the way the lower bone turns from the upper. With a pole, the joint flips side only when the pole crosses the line from the root to the target; with a bend, it never flips.
  - **Out of reach,** the chain points straight at the target. With `stretch`, the upper bone's `scale-x` lengthens the chain until it lands, so the drawings on it stretch along it. A stretching chain keeps the lower bone on the upper bone's axis and a lower limit that allows a straight chain.
  - **Limits** bound the turn IK gives a bone, as its `rotate` in degrees; they do not bound keys.
  - **One writer.** IK writes the two bones' `rotate` and `scale`, so a scene may not set or animate them; turn or scale the bone's parent instead. A bone is in one chain at most.
- **Targets and poles** are layers of the same list that do not move with the chain. A chain may reach for what another chain carries; chains that reach for each other in a circle are refused.
- **Export.** The `.aep` format has no IK, so a rig leaves as one key a frame on each bone, unwound so keys never spin the long way round ([D127](decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md)).

## Riding an outline

A layer may sit a share of the way along an outline another layer draws, by arc length ([D158](decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md)): a satellite on its orbit, a car on its road, an arrow along its line.

```json
{"id":"orbit","at":"960 540","shapes":[{"ellipse":[600,600],"id":"ring"}]},
{"id":"sat","rect":"40x20","along":"orbit/ring","auto-orient":"path",
 "anim":{"along-progress":{"keys":[[0,0],["12s",1]],"repeat":"cycle"},"y":"0 -> -12 @0-1s in-out-sine repeat ping-pong"}}
```

- **The outline.** `along` names a layer of the same list and one of its items: a `rect`, `ellipse`, `star` or `path` item of its shapes, at any depth, or else one of its masks. The item's own outline is ridden, through the groups around it, at the ridden layer's own time; modifiers, repeaters and paints do not change it, and a hidden item or layer is ridden all the same, so a guide need not draw.
- **The point.** `along-progress` (0 at rest) is the share of the outline's length: 0 its start, 1 its end. A closed outline wraps, so a `cycle` of 0 to 1 laps it and 1.25 is a quarter round again, a whole lap stopping at the end with the way it arrived; an open one holds its ends. Subpaths follow one another, the jump between them taking no length.
- **Placing.** The point is taken through the ridden layer's place, in space for a 3D layer, into the rider's parent's space; a flat rider sees a 3D outline straight on. The rider's position (and its depth, on a 3D rider) is then that point plus its own: they rest at 0 and are offsets from the ride, so `x`, `y` and `z` keys move it off the outline. `at` would place it twice, so it is an error with `along`.
- **Turning.** `auto-orient: path` turns a rider the way it moves, the outline's own motion included: an outline that turns turns its rider. Where it does not move, it faces along the outline the way its `along-progress` last went, so a parked rider sits along its road.
- **Order.** Rides are worked out before chains are solved and before anything is placed: a chain may reach for a rider, and a camera may ride a dolly path. The outline's layer and its parents, and the rider's parents, may not be bones a chain turns. Riding never leads back to the rider: through rides and parents, no layer may reach itself.
- **Errors.** An unknown layer or item, an item that draws no outline (a paint, a modifier), `at` with `along`, `along-progress` on a layer that rides nothing, a ride that leads back to its rider, and a ride placed by a bone a chain turns.

## Properties

Every animatable value of a layer is a **property**. They are listed once, in `crates/nakkash-format/src/property.rs`; this table mirrors that list, and a test checks that the names match. Each property holds a typed value: a number, a point (`[x, y]`) or a colour ([D31](decisions/D031-typed-values-and-value-space-keys.md)).

| Property | Type | Rests at | Components | Meaning |
|---|---|---|---|---|
| `position` | point | where `at` puts it; `[0, 0]` on a layer that rides an outline | `x`, `y` | Where the anchor sits in the parent, in px. |
| `anchor` | point | the centre of the layer's box | `anchor-x`, `anchor-y` | The point of the layer that sits at `position`, and that it scales and turns about, in px of its own box. |
| `scale` | point | `[1, 1]` | `scale-x`, `scale-y` | Size factor on each axis. One number scales both; negative values mirror. |
| `rotate` | number | 0 | | Rotation in degrees, clockwise. |
| `opacity` | number | 1 | | How opaque the layer is, 0 (invisible) to 1 (solid). |
| `volume` | number | 1 | | The gain of the sound an `audio` or `comp` layer plays: 1 as recorded, 0 silent, up to 4 (+12 dB). |
| `z` | number | 0; a camera's minus its zoom, but 0 on a camera that rides an outline | | The depth of `position` on a 3D layer or camera, in px, away from the viewer as it grows. |
| `anchor-z` | number | 0 | | The depth of `anchor` on a 3D layer. |
| `scale-z` | number | 1 | | The size factor along depth of a 3D layer, which its children's depths feel. |
| `rotate-x` | number | 0 | | The turn of a 3D layer about its X axis, in degrees. |
| `rotate-y` | number | 0 | | The turn of a 3D layer about its Y axis, in degrees. |
| `orient` | orientation | `[0, 0, 0]` | `orient-x`, `orient-y`, `orient-z` | How a 3D layer or camera is turned, three angles in degrees applied after its rotations. Its keys turn the shortest way between them. |
| `zoom` | number | `width · 50/36` of the box `at` resolves in | | A camera's distance in px at which a plane facing it shows at 100 %; the default is a 50 mm lens on 36 mm film. |
| `target` | point | where `at` puts it | `target-x`, `target-y` | The point a camera turns to look at, in its parent's px, when the camera sets or animates it. |
| `target-z` | number | 0 | | The depth of a camera's `target`. |
| `remap` | number | its own time | | The time a `comp` or video layer shows of its content, in seconds, at each moment of its own time (see **Time remapping** below). |
| `along-progress` | number | 0 | | How far along the outline it rides (`along`) a layer sits, by arc length: 0 at the outline's start, 1 at its end (see **Riding an outline** below). |
| `color` | colour | white | | The colour of a light's light; its alpha is not read (see [Lights](#lights)). |
| `intensity` | number | 1 | | How strong a light is: 1 lights a surface facing it with its whole colour. |
| `radius` | number | 500 | | The distance in px a point or spot light's `falloff` is measured against. |
| `cone` | number | 90 | | The whole angle of a spot light's cone, in degrees. |
| `cone-feather` | number | 0 | | How many degrees inside its edge a spot light's cone fades in over; 0 cuts it sharp. |
| `ambient` | number | 1 | | How much of the ambient lights a lit 3D layer takes. |
| `diffuse` | number | 1 | | How much of the light falling on it a lit 3D layer gives back, by the angle it falls at. |
| `specular` | number | 0 | | How bright a lit 3D layer's highlights are. |
| `shininess` | number | 32 | | How tight a lit 3D layer's highlights are: the higher, the smaller. |
| `metal` | number | 0 | | How much a lit 3D layer's highlights take its own colour rather than the light's, 0 to 1. |
| `rim` | number | 0 | | How bright the light from behind a lit 3D layer shows where it is seen at a grazing angle. |
| `rim-power` | number | 2 | | How tight a lit 3D layer's rim is to its grazing edge: the higher, the narrower. |
| `bands` | number | 0 | | How many even steps of light a lit 3D layer's diffuse shading is cut into, rounded to a whole number; 0 leaves it smooth. |
| `band-softness` | number | 0 | | How much of a step a lit 3D layer's band edges soften over, 0 (sharp) to 1. |
| `extrude` | number | 0 | | How deep in px a 3D `rect`, `shapes` or `text` layer's outline is pushed back into a solid with walls; 0 leaves it a plane (see [Solids](#solids)). |
| `bevel` | number | 0 | | How far in px a solid's front edge is rounded or cut off (`bevel-shape`), both in from its outline and back into its depth; held within `extrude`. |
| `side` | colour | transparent | | The colour of a solid's walls and back, laid by its alpha over the colour its front shows at the edge above; transparent at rest, so the walls carry on the front's colours. |
| `focus-distance` | number | `width · 50/36` of the box `at` resolves in | | The distance in px in front of a camera where 3D planes are sharp. |
| `aperture` | number | 0 | | A camera's lens opening in px for depth of field; 0 draws sharp at every depth. |
| `blur-level` | number | 1 | | A multiplier on a camera's depth-of-field blur, 1 by default; 0 draws sharp. |
| `cone-spill` | number | 0 | | How many degrees past its edge a spot light's cone fades out over, by the cosine of the angle; 0 ends it at its edge. |
| `specular-color` | colour | white | | The colour a lit 3D layer's highlights are of under white light; its alpha is not read. |
| `bevel-depth` | number | 0 | | How far back into its depth a solid's bevel goes, in px, held within `extrude`; 0 is as far as it goes across. |
| `side-specular-color` | colour | transparent | | The colour the highlights on a lit solid's walls and bevel are of, laid by its alpha over its `specular-color`. |
| `side-shininess` | number | 0 | | How tight the highlights on a lit solid's walls and bevel are, as `shininess` says; 0 is as tight as on its front. |
| `bevel-out` | number | 0 | | How far in px a solid's walls stand out from its outline, its bevel going on out to them, corners sharp, while its front stays as it is drawn. |
| `near` | number | 0 | | How far in front of a camera, in px along the way it looks, 3D layers start to show; 0 cuts nothing before it. |
| `opaque-at` | number | 0 | | How far in front of a camera, in px along the way it looks, 3D layers are whole; the same as `clear-at` fades nothing. |
| `clear-at` | number | 0 | | How far in front of a camera, in px along the way it looks, 3D layers are gone, farther or nearer than `opaque-at`. |
| `roll` | number | 0 | | How many degrees round an upright cylinder a 3D layer's width goes, from -360 to 360; 0 is flat (see [Rolled layers](#rolled-layers)). |
| `bevel-back` | number | 0 | | How far forward from a solid's back its back edge is bevelled too, in px, as far across as its front edge; 0 leaves it sharp. |
| `shadow` | number | 0 | | How much of a spot light's light its shadows take, from 0 (it casts none) to 1. |
| `shadow-softness` | number | 0 | | How wide the soft edge of a spot light's shadows is, as a share of how wide it shines where they fall; 0 is sharp. |
| `shadow-bias` | number | 1 | | How far a surface is let off darkening itself by a soft shadow, as such a share; 1 never does. |
| `sweep-start` | number | 0 | | Where the part of a sphere that is drawn starts, in degrees round its Y axis from its right side by way of the viewer's. |
| `sweep-end` | number | 360 | | Where that part ends; 360 or more past `sweep-start` is all of the sphere. |
| `two-sided` | number | 1 | | How far a lit 3D layer seen from behind is lit as its front would be there, 0 to 1. |

**Resting values.** `at` sets where `position` rests, read in the parent's box. A layer may instead write `position` itself, an exact point in the parent's own coordinates, as imported scenes do; it cannot have both. Any other property rests where the layer sets it, by its name as a layer key, or at the value above:

```json
{"id":"diamond","rect":"500x500","at":"526 1254","rotate":45,"scale":0.8,"anchor":[242,109]}
```

**Components.** A track animates a whole property or one component of it: `"x"` moves only across, and `"scale"` animates both axes of scale. A property is animated whole or by its components, not both.

**Parenting and time.** A layer can move with another (`"parent":"card"`): its position, rotation and scale apply on top of the parent's, while opacity stays its own. Its `at` is then read in the parent's box, so `"at":"center center"` is the middle of the parent, and `nakkash at` prints where its anchor lands on the canvas. `"span":"1s-16s"` sets when a layer shows, on the scene's timeline (parenting moves a layer, not its time). `"offset":"1s"` says where the layer's own time starts: its keys and its entrance are in its own time, so moving a layer later is one edit. An offset may be negative, so a layer can start partway through its own time. `"stretch":2` plays its own time at half speed, and a negative stretch runs it backwards from `offset`. Speeds in `speed(...)` are per second of the layer's own time, so a stretch slows them too.

**Time remapping.** A `comp` or video layer may say which moment of its content it shows at each moment of its own time: `"remap"` is that moment in seconds of the composition or clip ([D62](decisions/D062-a-layer-may-remap-the-time-of-its-content.md)). Its keys are in the layer's own time, like any other track, so `"anim":{"remap":"0 -> 2 @0-4s"}` plays two seconds of the content over four, `"remap":1.5` holds one moment, and keys that fall back run it backwards. Only what the layer shows follows `remap`: its own transform and effects keep its own time. A moment before the content's start or past its end shows nothing. A composition remapped to exactly its end is drawn at its end: its layers whose `span` runs past the end show there, and those that end with it, or have no `span` (they last as long as their composition), do not. A `comp` layer's sound plays the remapped moment at the rate the remap moves, as a `stretch` would. A remapped moment within a millionth of a frame of one of the content's frames is that frame, so a remap keyed in seconds that lands on a frame shows it, whatever the last bits of seconds times the rate. A layer that neither sets nor animates `remap` shows its content at its own time. Only `comp` and video layers take a `remap`.

**Labels and relative times.** A composition, the scene's root included, may name moments of its timeline: `"labels":{"intro":"0.5s","cta":"6s","outro":"cta+2s"}`. A label name is a lowercase letter followed by lowercase letters, digits and `_` (no `-`), and a label is a time or another label of the same composition moved by a time, in any order but not in a circle. A layer's `offset` and the ends of its `span` may then be written against a base:

| Written | Means |
|---|---|
| `2s`, `-6f` | an absolute time |
| `cta`, `cta+12f`, `cta-0.5s` | a label of the layer's composition, moved |
| `<`, `<+6f` | where the layer before it in the list ends, moved |
| `<<`, `<<-3f` | where the layer before it starts, moved |

```json
{"id":"title","text":"Hello","span":"intro-cta"},
{"id":"card","comp":"card","offset":"<-6f"},
{"id":"cta","text":"Try it","span":"cta-outro+1s"}
```

- The layer before starts at its span's start, or at its `offset` without a span. It ends at its span's end; without one, a `comp` layer ends when its composition does at its stretch, and any other layer at the end of the timeline. The first layer has no layer before it.
- In a span, a `-` right after a base followed by a number moves the base; otherwise it separates the ends. `intro-6f-cta` runs from six frames before `intro` to `cta`, and `intro-2s`, which would have no end the other way, from `intro` to 2 s.
- A base and its move add in the unit they share, else in frames.
- Times resolve when the scene is read; the file keeps what was written, so moving a label or a layer moves everything written against it.

Checks measure the transformed box: the layer's box through its anchor, scale, rotation and position, and its parents'.

## Shapes, masks, effects and compositions

A `shapes` layer draws a list of **items**. Each item is an object whose kind's name is one of its keys; that key holds the kind's main value, and the other keys are its properties and settings. Every kind has its own property registry, so its values and `anim` tracks follow the same rules as a layer's ([D32](decisions/D032-one-format-for-authored-and-imported-scenes.md)).

```json
{"id":"badge","at":"540 960","shapes":[
  {"group":[{"rect":[300,100],"round":50},{"fill":"#FFE000"}],"rotate":-4},
  {"ellipse":[40,40],"position":[-110,0],"id":"dot"},
  {"stroke":"#101010","width":6,"join":"round"}
]}
```

How items combine:

- **Order.** The first item draws on top.
- **Paints.** A fill or stroke draws every outline listed before it in its group, including the outlines inside earlier groups, seen through those groups' transforms. Above, the stroke outlines both the rounded rectangle and the dot; the fill paints only the rectangle. By default (`"composite":"below"`), a later paint in a group draws underneath earlier paints in that group; `"composite":"above"` draws it over earlier paints in the same group.
- **Trims.** A `trim` cuts every outline listed before it in its group, the outlines inside earlier groups included, down to a stretch of its length. It changes the outline itself, so every fill and stroke that draws the outline draws the cut one, wherever it sits in the list. Trims inside a group cut before those of the groups around it, and those in one group cut in order.
- **Merges.** A `merge` takes every outline listed before it in its group, the outlines inside earlier groups included, seen through those groups' transforms, and leaves one outline in their place ([D65](decisions/D065-a-merge-replaces-the-outlines-above-it-by-one.md)). The paints listed before it draw nothing of what it takes; the paints after it, and the modifiers after it, see the one outline it leaves.
- **Repeaters.** A `repeater` draws everything listed before it in its group again, as copies: as if those items were one group per copy, each under the copy's transform and opacity ([D67](decisions/D067-a-repeater-copies-the-items-above-it-as-groups.md)). The paints before it draw every copy, faded by the copy's opacity; the trims and paints after it reach the outlines of every copy and draw them as they draw any other, unfaded. A later repeater in the same group copies an earlier one with its copies. With a `stagger`, each copy shows the items above it as they were its turn earlier ([D108](decisions/D108-a-repeater-copies-may-take-turns-in-time.md)).
- **Expansions.** An `expand` moves every outline listed before it in its group out, the outlines inside earlier groups included, each in its own space, as a trim cuts them: every fill and stroke that draws the outline draws the moved one, wherever it sits in the list. It acts in list order with the other modifiers of its group, after those of the groups inside it.
- **Zigzags.** A `zigzag` displaces every outline listed before it in its group into alternating ridges and valleys along each segment's normal, and at a vertex across the line between its neighbours, spaced by arc length (`size` px off the outline, `ridges` interior ridges per segment, joined with `corner` lines or `smooth` cubic curves). Like `trim` and `expand`, it modifies the outlines in list order for every paint that draws them.
- **Bloats.** A `bloat` moves the points of every outline listed before it in its group `amount` of their way to its middle, and the handles between them as much of theirs away from it, so its sides swell: 0 changes nothing, and at 1 every point is at the middle. The middle is that of the box around the points, or their mean with `"center":"mean"`. A negative `amount` puckers: the points stretch out and the sides sink in. Each subpath has a middle of its own ([D451](decisions/D451-a-bloat-swells-the-sides-of-an-outline.md)).
- **Space.** A paint fills and strokes in its own group's space, so a stroke's width scales with the groups around it, not with the groups it reaches into.
- **Fill rule.** All the outlines one fill covers count as one path for its `rule`, so `evenodd` cuts holes where they overlap.
- **Groups.** A group has a layer's transform (`position`, `anchor`, `scale`, `rotate`, `opacity`), resting at the origin, and a `skew`: a slant of that many degrees along `skew-axis` (degrees clockwise from across, [D520](decisions/D520-the-skew-axis-of-a-group-and-of-letters-stays-clockwise.md)), after the scale and before the turn, so with the axis at 0 a positive skew leans the group's top forward, as an italic does. As a product: `T(position) · R · K · S · T(−anchor)`, with `K = R(axis) · slant(−tan skew) · R(−axis)`. Its opacity multiplies the paints inside it.
- **Box.** A shape layer's own coordinates start at its anchor, `[0, 0]`; `check` measures the outlines it draws, widened by half of each stroke.
- **Ids and `hidden`.** An item may have an `id`, unique within its layer; `"hidden":true` leaves it out of the frame.

Each kind lists its properties in `crates/nakkash-format/src/item.rs`; this table mirrors that list, and a test checks it.

| Item | Key holds | Properties | Settings |
|---|---|---|---|
| `group` | its items | `position`, `anchor`, `scale`, `rotate`, `opacity`, `skew`, `skew-axis` | |
| `rect` | `size` | `size`, `position`, `round` | `direction`: `clockwise`, `counterclockwise` |
| `ellipse` | `size` | `size`, `position` | `direction`: `clockwise`, `counterclockwise` |
| `star` | `points` | `points`, `position`, `rotate`, `outer-radius`, `inner-radius`, `outer-roundness`, `inner-roundness` | `type`: `star`, `polygon`; `direction`: `clockwise`, `counterclockwise` |
| `path` | `path` | `path` | `direction`: `forward`, `reversed` |
| `fill` | `color` | `color`, `opacity` | `rule`: `nonzero`, `evenodd`; `composite`: `below`, `above` |
| `stroke` | `color` | `color`, `opacity`, `width`, `miter`, `dash`, `gap`, `dash-2`, `gap-2`, `dash-3`, `gap-3`, `dash-offset`, `taper-start-length`, `taper-end-length`, `taper-start-width`, `taper-end-width`, `taper-start-ease`, `taper-end-ease`, `wave-amount`, `wavelength`, `wave-phase` | `cap`: `butt`, `round`, `square`; `join`: `miter`, `round`, `bevel`; `taper-units`: `share`, `px`; `wave-units`: `px`, `cycles`; `width-space`: `layer`, `screen`, `canvas`; `composite`: `below`, `above` |
| `gradient-fill` | its items | `opacity`, `start`, `end`, `highlight`, `highlight-angle` | `type`: `linear`, `radial`; `rule`: `nonzero`, `evenodd`; `mix`: `premultiplied`, `straight`; `past-ends`: `hold`, `repeat`, `mirror`; `composite`: `below`, `above` |
| `gradient-stroke` | its items | `opacity`, `start`, `end`, `highlight`, `highlight-angle`, `width`, `miter`, `dash`, `gap`, `dash-2`, `gap-2`, `dash-3`, `gap-3`, `dash-offset`, `taper-start-length`, `taper-end-length`, `taper-start-width`, `taper-end-width`, `taper-start-ease`, `taper-end-ease`, `wave-amount`, `wavelength`, `wave-phase` | `type`: `linear`, `radial`; `cap`: `butt`, `round`, `square`; `join`: `miter`, `round`, `bevel`; `taper-units`: `share`, `px`; `wave-units`: `px`, `cycles`; `width-space`: `layer`, `screen`, `canvas`; `mix`: `premultiplied`, `straight`; `past-ends`: `hold`, `repeat`, `mirror`; `composite`: `below`, `above` |
| `trim` | `end` | `end`, `start`, `offset` | `mode`: `each`, `joined` |
| `merge` | `mode` | | `start`: `sweep`, `foot` |
| `round-corners` | `radius` | `radius` | |
| `puppet` | its items | `spacing`, `expansion` | |
| `repeater` | `copies` | `copies`, `offset`, `position`, `anchor`, `scale`, `rotate`, `start-opacity`, `end-opacity`, `stagger`, `seed` | `composite`: `below`, `above`; `order`: `first`, `last`, `center`, `edges`, `random`, `drawn`, `scattered` |
| `expand` | `amount` | `amount`, `miter`, `copies`, `copy-offset` | `join`: `miter`, `round`, `bevel`; `loops`: `keep`, `cut` |
| `zigzag` | `size` | `size`, `ridges` | `points`: `corner`, `smooth` |
| `twist` | `angle` | `angle`, `center` | |
| `wiggle-paths` | `size` | `size`, `detail`, `wiggles`, `correlation`, `temporal-phase`, `spatial-phase`, `seed` | `points`: `corner`, `smooth` |
| `bloat` | `amount` | `amount` | `center`: `box`, `mean` |

`size` splits into `width` and `height`, and `position` into `x` and `y`, for tracks. A rectangle's `round` is capped at half its shorter side. The outline of a rectangle starts at the top of its right side and that of an ellipse at its top; both run clockwise from there, or the other way round with `"direction":"counterclockwise"`, which a trim follows ([D444](decisions/D444-a-rectangle-and-an-ellipse-may-run-the-other-way.md)). A `path` is SVG path data with absolute `M`, `L`, `C` and `Z` (`"M0,0 C40,0 80,40 80,80 Z"`), and, as in SVG, `""` is the path with no vertex, which draws nothing; a track on it uses a key list, and every key keeps the same number of vertices and the same closure, so the outline moves vertex by vertex. A closed path written with a last segment back to its start reads as the one written without it: that segment's end is joined to the first vertex. So that whether a key's closing point lands exactly on its start never decides its count, when the keys of a track are all closed and some have one vertex more than the rest, each of the rest gets one where it closes: on its start, taking the closing side's handle, with a side of no length from it to the first. A key whose closing point rounds off its start, `C0,10 0,0.1 10,0.1 Z` after `M10,0`, then moves with one that lands on it. Keys further apart, open keys of different counts, and open and closed keys together are still an error. The same holds for a mask's path.

A `star` puts its corners at equal angles around `position`, the first straight up from it, turned clockwise by `rotate` degrees; its outline runs from there clockwise, or the other way round with `"direction":"counterclockwise"`. A `star` (the default `type`) alternates `points` points `outer-radius` px out with as many inner corners `inner-radius` px out; a `polygon` has `points` corners `outer-radius` px out, and no inner ones. `points` runs from 0 to 100, and only its whole part counts: 4.9 draws four. A roundness gives each corner of its circle two handles along that circle, one each way, as long as the roundness times 0.2761 of the way straight to the next point of the circle, `2 r sin(π / points)`; 0 is sharp, with straight sides between sharp corners, and a negative roundness turns the handles back so the sides loop. `{"star":5,"outer-radius":60,"inner-radius":25}` is a five-pointed star, `{"star":6,"type":"polygon","outer-radius":40,"outer-roundness":0.3}` a softened hexagon.

A stroke is dashed by its lengths in px, in its group's space as its `width` is: `dash`, `gap`, `dash-2`, `gap-2`, `dash-3`, `gap-3` in turn, repeating along the outline from its start. With every length 0, their rest, the line is solid; a trailing dash and gap both 0 add nothing, so `{"stroke":"#FFF","dash":12,"gap":6}` is a pattern of two lengths, and `"dash":0,"gap":10` with `"cap":"round"` draws dots. `dash-offset` starts the line that far into the pattern, so a growing offset moves the dashes back along it, as SVG's `stroke-dashoffset` does.

A stroke may taper and wave along its length ([D124](decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md)): its width changes along each line it draws, each outline, or each dash of a dashed one, from the line's start to its end. `taper-start-length` and `taper-end-length` say how far from each end the width ramps to the full `width`, in `taper-units`: a `share` of the line's length, 0 to 1 (the default), or `px`. At the very end the width is `taper-start-width` or `taper-end-width`, a share of `width` (0, a point, at rest). `taper-start-ease` and `taper-end-ease`, −1 to 1, shape each ramp: 0 is straight, towards 1 rounder (a quarter circle at 1), towards −1 more pointed. Where the two ramps overlap the narrower holds, so a line whose ramps add up to more than its length never reaches its full width. `wave-amount`, 0 to 1, swells and narrows the width by a cosine along the line, a crest at its start, troughs `wave-amount` of the width deep; `wavelength` is in `wave-units`, `px` from crest to crest (50 at rest) or `cycles`, waves to each line; `wave-phase` starts the line that many degrees into the wave, so a growing phase moves the crests back towards the start. A closed outline tapers from its first point around back to it, joined there by the narrower of its two ends; an open one ends in its caps at the width of each end. Joins, caps and the miter limit are the stroke's, and a trim before the stroke cuts the line first, so a growing trim draws a growing tapered line. With every length 0 and no wave, the stroke draws as it would without them.

```json
{"stroke":"#1A1A1A","width":14,"cap":"round","join":"round","taper-start-length":0.35,"taper-end-length":0.5,"taper-end-ease":0.4}
```

A stroke's `width-space` says what its lengths are measured in ([D128](decisions/D128-a-stroke-width-may-be-measured-on-the-screen.md)). `layer`, the default, is its group's units: the line scales with the layer, and on a `3d` layer with its distance from the camera. `screen` is px of the frame, after every transform and the camera: the line is as wide at any scale or distance, and as wide at the near and far edges of a slanted plane. `canvas` is px of the composition a `3d` layer sits in, as its camera sees it: as wide near as far, and larger where that composition is shown larger ([D481](decisions/D481-a-stroke-may-be-measured-on-its-canvas.md)); on a flat layer it is as `layer`. On `screen` its dash and gap lengths, `dash-offset`, and its taper and wave lengths in `px` are measured along the line on the frame too, and a `share` or `cycles` counts the line's length there. Desktop projects have no such option, so imported strokes are `layer`.

```json
{"stroke":"#1F1A2E","width":5,"join":"round","width-space":"screen"}
```

A `gradient-fill` or `gradient-stroke` paints as a fill or stroke does, with a gradient of the `stop` items its key holds in place of one colour ([D96](decisions/D096-gradient-paints-hold-their-stops-as-items-and-dashes-are.md)). Each stop lies at its `offset`, 0 to 1, with its colour and `opacity`; between stops the colours mix straight, in gamma-encoded sRGB, and before the first and after the last the end colours carry on. Where two stops are not equally opaque, `mix` says how: `premultiplied`, the default, weighs each colour by how opaque it is; `straight` mixes colour and opacity apart, so the colour of a clear stop shows near it ([D447](decisions/D447-a-gradient-may-mix-colour-and-opacity-apart.md)). `linear` lays offset 0 at `start` and 1 at `end`, the same across that line; `radial` lays 1 on the circle about `start` through `end`, and 0 at its focus, `highlight` of the radius out from `start` (within ±0.99) at `highlight-angle` degrees clockwise from the line to `end`. A gradient whose `end` is its `start` draws its last colour. Its own and its groups' opacities fade every stop. `start` and `end` are in px of the paint's group, `[0, 0]` and `[100, 0]` at rest. Before `start` and after `end` it holds its end colours, or with `past-ends` runs again (`repeat`), every other time backwards (`mirror`) ([D480](decisions/D480-a-gradient-may-go-on-past-its-ends.md)).

```json
{"gradient-fill":[{"stop":"#0B5D3B"},{"stop":"#A6E22E","offset":1}],"start":[-80,0],"end":[80,0]}
```

| Stop | Key holds | Properties | Settings |
|---|---|---|---|
| `stop` | `color` | `color`, `offset`, `opacity` | |

A `trim` keeps the stretch from `start` to `end`, shares of the length from 0 to 1 (`{"trim":0.5}` keeps the first half). When `start` is after `end`, the stretch runs backwards from `start` to `end`, so later trims, dashes and tapers read it from `start`, and a wrapped open stretch reverses its pieces too. `offset` moves the stretch along in degrees, 360 once around; a stretch that runs past the end goes on around a closed outline as one line and continues an open one as a second piece. `each` cuts every outline the same way, `joined` cuts them as one line in order. Equal `start` and `end` draw nothing, not even a cap. A whole stretch keeps closed outlines closed, turning a single closed outline's start by `offset` and reversing its direction when `start` is after `end`; on other outlines, `start` after `end` reverses each outline in place without splitting. A cut closed outline is open: a stroke ends in its caps, and a fill closes it with a straight line. Lengths are arc lengths in the space each outline sits in.

A `merge` combines the outlines it takes in list order. `{"merge":"merge"}` lays them one after another as they are, so the fill rule of a paint after it counts across them as before. The other modes combine the areas they cover, each outline read by the `nonzero` rule: the first outline's area with the second's, that with the third's, and so on. `add` keeps what either covers, `subtract` what the first covers and the next does not, `intersect` what both cover and `exclude` what one covers and the other does not, so `subtract` cuts every later outline out of the first. Their result is made of closed outlines that do not cross, outer ones clockwise and holes the other way, so it covers the same area under either `rule`; an open outline is closed by a straight line first, as a fill closes it. `merge` is the default. A trim before a merge cuts the outlines it takes; a trim after it cuts the outline it leaves, along its length from wherever its contours start. With `start` `foot` each of them is an outline of its own that starts at the end of the first side that rises from its lowest point and runs counter-clockwise, a hole the other way ([D484](decisions/D484-a-merge-may-start-its-outlines-at-their-foot.md)): a trim then draws them as a hand would, from the bottom.

`round-corners` rounds the sharp corners of every outline listed before it in its group, the outlines inside earlier groups included, each in its own space, as a trim cuts them: every paint that draws an outline draws it rounded ([D66](decisions/D066-round-corners-cut-sharp-corners-back-along-their-sides.md)). A sharp corner is a vertex with no handle on either side; it is cut back along each of its sides by `radius` px, or by half the way to the vertex at the other end of that side when that is shorter, and the two cut points are joined by a cubic whose handles reach 0.5519 of the way back towards the corner, a quarter circle where the sides meet square. Vertices with a handle, and the two ends of an open outline, stay as they are. `radius` defaults to 10.

A `puppet` bends the outlines listed before it in its group, those inside earlier groups included, as pins move, turn and grow them ([D130](decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md)). It lays a mesh of triangles `spacing` px wide over them, reaching `expansion` px past them, so a stroke along an outline is inside it (make it at least half the widest stroke). The mesh bends as rigidly as it can so each pin lands where it is moved, and every point of the outlines, handles too, moves with the triangle it lies in. It bends the outlines, not the pixels, so every paint after it strokes and fills the bent outline at its own width, sharp at any bend:

```json
{"puppet":[{"pin":[10,0]},{"pin":[150,0],"holds":"all","anim":{"turn":"0 -> -30 @0-1s"}},{"pin":[290,0],"anim":{"move":"0,0 -> -60,-140 @0-1s in-out-cubic"}},{"starch":[80,0],"amount":0.8}],"spacing":8,"expansion":6}
```

- **`pin`** holds the mesh at its point `at`, in px of the puppet's group. `move` is how far it has moved that point. `holds` says what it holds: `position` (the default) its point; `turn` the turn and growth of the mesh around it (`turn` in degrees, clockwise, and `scale`), its point left free; `all` both.
- **`starch`** stiffens the mesh around its point, out to `extent` px, so it bends less there: `amount` 0 bends as the rest of the mesh, 1 hardly bends.
- **At rest,** with every pin at its point and no turn, a puppet leaves the outlines exactly as they are. Parts of the mesh no pin reaches stay where they are.

| Pin | Key holds | Properties | Settings |
|---|---|---|---|
| `pin` | `at` | `at`, `move`, `turn`, `scale` | `holds`: `position`, `turn`, `all` |
| `starch` | `at` | `at`, `amount`, `extent` | |

A `repeater` draws `copies` copies, the first in place, and steps `[100, 0]` unless its `position` says otherwise. Copy `k` stands `t = k + offset` steps along: moved by `t` times `position`, turned clockwise by `t` times `rotate` degrees and scaled by `scale` to the power `t`, the turn and scale about `anchor`, in px of the group. The steps add up but do not compound: copy 2 stands two `position`s from the first however the copies turn, so a turn with no move fans copies about the anchor and a move with no turn lines them up. A negative scale mirrors every other copy. Copy `k` of `n` takes the opacity `start-opacity + (end-opacity − start-opacity) · k / n`, so the last stops a step short of `end-opacity`; the offset moves the copies but not their fade. A fractional count draws one copy more, its opacity times the fraction, so an animated count fades each copy in. With `composite` `below` each copy draws under the one before and the first is on top; `above` puts each over the one before. `{"repeater":12,"position":[0,0],"anchor":[0,80],"rotate":30}` rings what is above it twelve times around a point 80 px below it.

With a `stagger`, the copies take turns in time ([D108](decisions/D108-a-repeater-copies-may-take-turns-in-time.md)): copy `k` shows what is above the repeater as it was its wait times `stagger` frames earlier, on the layer's clock, so every copy makes the whole motion with its own keys and curves. `order` sets the waits as an animator's does: `first` waits `k` turns, `last` the reverse, `center` outward from the middle copy (the two middle copies of an even count go together, half a turn in), `edges` inward from both ends, and `random` a shuffle picked by `seed`. The repeater itself and the items after it are read at the present moment: the copies stand, turn and fade where the repeater says now, and only what they show waits, so keys on its `offset` or `rotate` move every copy together. A copy whose moment lies before the first key of a track holds that key, and one past the last key holds the last; a negative `stagger` runs each copy ahead instead. A later repeater sees an earlier one, its stagger included, at its own copies' moments, so the staggers of two repeaters add up. Below, a dot pops in and the two repeaters make a grid of it, 16 across and 6 down, whose dots pop in a diagonal wave: each 2 frames after the one to its left and 3 after the one above. With `stagger` 0, its rest, the repeater draws as it always has.

```json
"shapes":[{"ellipse":[0,0],"anim":{"size":"0,0 -> 20,20 @0-12f out-back(1)"}},{"fill":"#E4572E"},{"repeater":16,"position":[40,0],"stagger":2},{"repeater":6,"position":[0,40],"stagger":3}]
```

An `expand` moves every side of an outline `amount` px to its left, which is outward for an outline that runs clockwise, as `rect`, `ellipse` and `star` do, and inward with a negative amount ([D68](decisions/D068-an-expansion-moves-outlines-out-by-an-amount.md)). Where the outline turns away from the side it moves to, the moved sides part and `join` closes the gap: `miter` extends them until they meet, unless that point is more than `miter` amounts from the corner, then it bevels; `round` draws an arc about the corner; `bevel` a straight line. Where the outline turns towards that side, the moved sides cross and both are cut where they cross. An open outline is moved along both its sides, out and back, its ends joined the same way, and becomes one closed outline around it. Each outline becomes `copies` outlines, counting the whole part (0 leaves none), copy `k` from 1 moved `amount · (k + copy-offset)`. Where an outline is narrower than twice the amount, the sides moved into it cross and leave loops. `loops` `keep` draws them; `cut` moves the area the outline covers instead, outwards by a positive amount whichever way it runs, and leaves only what is that far inside it ([D486](decisions/D486-an-expand-may-cut-its-loops.md)). Lengths are in the space each outline sits in, as a trim's are. `{"rect":[300,100],"round":12},{"expand":20}` is a 340 by 140 rectangle rounded by 32.

**Masks.** `mask` is a list in the same item form, of the one kind `mask`, that cuts what the layer draws before its effects run ([D55](decisions/D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md)):

| Item | Key holds | Properties | Settings |
|---|---|---|---|
| `mask` | `path` | `path`, `feather`, `opacity`, `expand` | `mode`: `add`, `subtract`, `intersect`, `lighten`, `darken`, `difference`, `none`; `keep`: `inside`, `outside` |

- **The outline.** `path` is in the layer's own coordinates, written as a shape's `path` is. It closes when it is open, and keys of one track keep their vertex count, lined up where they differ only by a closing vertex as a shape's path keys are.
- **One mask's coverage.** It covers what is inside its outline, or what is outside it with `"keep":"outside"`, times its `opacity`.
  - `expand` moves the edge out by that many px, or in when negative. Out, every point moves the same distance whichever way the outline runs, and corners round about themselves, so an ellipse stays an ellipse-like outline ([D204](decisions/D204-a-mask-grows-by-the-same-distance-everywhere.md)).
  - `feather` fades the edge over about that many px, half inside and half outside. It is a Gaussian whose standard deviation is 0.37 of it, and one number fades both axes.
- **Combining.** The masks combine in order, each with the coverage of the ones before it, `a`, as its `mode` says:
  - `add` gives `a + m − a·m`;
  - `subtract` gives `a·(1 − m)`;
  - `intersect` gives `a·m`;
  - `lighten` and `darken` give the larger and the smaller;
  - `difference` gives `|a − m|`;
  - `none` is skipped.

  Before the first mask that is not `none`, `a` is 0 when that mask adds, lightens or differs, and 1 otherwise. A layer whose masks are all `none` is not cut.
- **Order of drawing.** The coverage cuts the content first. Then the effects run, so a blur spreads past the mask's edge, and then the matte and opacity apply. A `transform` effect moves the cut content with its mask.
- **Outlines to follow.** An effect that draws along a path, `audio-spectrum` and `audio-waveform`, may follow a mask's outline: its `along` names the mask by `id`, which must be one of the same layer's masks.
- **Filter layers.** On a filter or adjusting layer, the masks say where its effects apply. A filter layer's own coordinates have their origin where its anchor is: the composition's centre, unless it is moved.

```json
{"id":"photo","image":"photo.jpg","box":[800,600],"mask":[{"mask":"M0,0 L800,0 L800,600 L0,600 Z","feather":40},{"mask":"M300,200 C400,200 400,400 300,400 Z","mode":"subtract"}]}
```

**Effects.** `fx` is a list in the same item form, applied in order to what the layer draws:

| Effect | Key holds | Properties | Settings |
|---|---|---|---|
| `fill` | `color` | `color`, `opacity`, `layer-opacity` | `inverted`: `off`, `on`; `masks`: `off`, `all` |
| `solid-composite` | `color` | `source-opacity`, `color`, `opacity` | `mode`: `normal`, `add`, `multiply`, `screen`, `overlay`, `soft-light`, `hard-light`, `color-dodge`, `color-burn`, `darken`, `lighten`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity` |
| `composite-original` | `mode` | `opacity` | `rgb-only`: `on`, `off` |
| `transform` | `scale` | `position`, `anchor`, `scale`, `rotate`, `opacity`, `skew`, `skew-axis` | |
| `tint` | `amount` | `black`, `white`, `amount` | |
| `tritone` | `midtones` | `shadows`, `midtones`, `highlights`, `blend` | |
| `posterize` | `level` | `level` | |
| `add-noise` | `amount` | `amount`, `seed` | `color`: `on`, `off`; `clipping`: `on`, `off` |
| `hue-saturation` | `hue` | `hue`, `saturation`, `lightness`, `colorize-hue`, `colorize-saturation`, `colorize-lightness` | `mode`: `adjust`, `colorize` |
| `color-cycle` | `phase-from` | `red`, `green`, `blue`, `alpha`, `shift`, `repetitions`, `blend` | `add-from`: `intensity`, `red`, `green`, `blue`, `hue`, `lightness`, `saturation`, `value`, `alpha`, `zero`; `add-mode`: `wrap`, `clamp`, `average`, `screen`; `modify`: `all`, `red`, `green`, `blue`, `red-green`, `green-blue`, `red-blue`, `hue`, `lightness`, `saturation`, `hue-lightness`, `lightness-saturation`, `hue-saturation`, `none`; `interpolate`: `on`, `off`; `modify-alpha`: `on`, `off` |
| `exposure` | `exposure` | `exposure`, `offset`, `gamma` | `space`: `linear`, `gamma` |
| `grade` | `exposure` | `exposure`, `temperature`, `magenta`, `contrast`, `highlights`, `shadows`, `whites`, `blacks`, `saturation`, `vibrance` | |
| `brightness-contrast` | `brightness` | `brightness`, `contrast` | `legacy`: `off`, `on` |
| `sphere-map` | `radius` | `radius`, `offset`, `rotation-x`, `rotation-y`, `rotation-z`, `light-intensity`, `light-color`, `light-height`, `light-direction`, `ambient`, `diffuse`, `specular`, `roughness`, `metal` | `render`: `full`, `outside`, `inside` |
| `pixel-polly` | `force` | `force`, `gravity`, `spinning`, `center`, `direction-randomness`, `speed-randomness`, `grid-spacing`, `start-time` | `object`: `textured-polygons`, `textured-squares`, `polygons`, `squares` |
| `particle-world` | `rate` | `rate`, `longevity`, `position-x`, `position-y`, `position-z`, `radius-x`, `radius-y`, `radius-z`, `velocity`, `gravity`, `gravity-x`, `gravity-y`, `gravity-z`, `resistance`, `extra`, `extra-angle`, `axis-x`, `axis-y`, `axis-z`, `birth-size`, `death-size`, `size-variation`, `max-opacity`, `birth-color`, `death-color`, `custom-birth-color`, `custom-25-color`, `custom-50-color`, `custom-75-color`, `custom-death-color`, `rotation-speed`, `initial-rotation`, `camera-distance`, `camera-rotation-x`, `camera-rotation-y`, `camera-rotation-z`, `camera-fov`, `seed` | `animation`: `explosive`, `direction-axis`, `twirl`, `twirly`, `vortex`, `fire`, `jet-sideways`, `cone-axis`, `viscous`, `fractal-explosive`, `fractal-omni`; `shape`: `line`, `star`, `cube`, `sphere`, `faded-sphere`, `bubble`, `lens`, `tri-polygon`, `quad-polygon`, `textured-quad`; `color-map`: `birth-to-death`, `custom`, `origin-constant`; `opacity-map`: `fade-in-out`, `constant`, `fade-out-sharp`, `fade-out`, `fade-in`; `transfer`: `over`, `screen`, `add` |
| `shape-warp` | `bend` | `bend`, `h-distort`, `v-distort` | `warp-style`: `arc`, `arc-lower`, `arc-upper`, `arch`, `bulge`, `shell-lower`, `shell-upper`, `flag`, `wave`, `fish`, `rise`, `fisheye`, `inflate`, `squeeze`, `twist`; `warp-axis`: `horizontal`, `vertical` |
| `card-wipe` | `completion` | `completion`, `width`, `rows`, `columns`, `card-scale`, `randomness`, `seed`, `camera-distance`, `camera-rotation-x`, `camera-rotation-y`, `camera-rotation-z` | `flip-axis`: `x`, `y`, `random`; `flip-direction`: `positive`, `negative`, `random`; `order`: `left-to-right`, `right-to-left`, `top-to-bottom`, `bottom-to-top`, `top-left-to-bottom-right`, `top-right-to-bottom-left`, `bottom-left-to-top-right`, `bottom-right-to-top-left`, `gradient` |
| `glass` | `height` | `height`, `softness`, `displacement`, `light-intensity`, `light-color`, `light-height`, `light-direction`, `ambient`, `diffuse`, `specular`, `roughness`, `metal` | `property`: `alpha`, `red`, `green`, `blue`, `luminance`, `lightness` |
| `image-wipe` | `completion` | `completion`, `softness`, `blur` | `auto-softness`: `off`, `on`; `property`: `luminance`, `red`, `green`, `blue`, `alpha`, `lightness`, `hue`, `saturation`; `polarity`: `normal`, `inverted` |
| `color-threshold` | `level` | `level`, `blend` | `channel`: `luminance`, `rgb`, `saturation`, `alpha`; `polarity`: `normal`, `inverted` |
| `stereo-3d` | `convergence` | `convergence`, `vertical`, `balance` | `view`: `stereo-pair`, `over-under`, `interlace`, `difference`, `red-green`, `red-blue`, `balanced-red-green`, `balanced-red-blue`, `balanced-colored-red-blue`; `swap`: `off`, `on`; `units`: `percent`, `pixels` |
| `hex-tile` | `radius` | `radius`, `center`, `rotation`, `smearing` | `render`: `tile`, `fold-aligned`, `fold-seamlessly`; `lock-center`: `off`, `on` |
| `bender` | `amount` | `amount`, `top`, `base` | `curve`: `bend`, `marilyn`, `sharp`, `boxer`; `proportional`: `off`, `on` |
| `lens-flare` | `brightness` | `brightness`, `center`, `blend` | `optic`: `zoom-50-300`, `prime-35`, `prime-105` |
| `matte-choker` | `softness-1` | `softness-1`, `choke-1`, `gray-softness-1`, `softness-2`, `choke-2`, `gray-softness-2`, `iterations` | |
| `cell-pattern` | `evolution` | `evolution`, `contrast`, `disperse`, `size`, `offset`, `seed` | `pattern`: `bubbles`, `crystals`, `plates`, `static-plates`, `crystallize`, `separator`, `pillow`, `tubular`; `polarity`: `normal`, `inverted`; `overflow`: `clip`, `soft-clamp`, `wrap-back` |
| `toner` | `midtones` | `shadows`, `darktones`, `midtones`, `brights`, `highlights`, `blend` | `tones`: `tritone`, `duotone`, `pentone`, `solid` |
| `tiler` | `scale` | `scale`, `center`, `blend` | |
| `channel-blur` | `red` | `red`, `green`, `blue`, `alpha` | `edges`: `transparent`, `repeat`; `dimensions`: `both`, `horizontal`, `vertical` |
| `light-burst` | `intensity` | `intensity`, `center`, `ray-length`, `color` | `burst`: `fade`, `straight`, `center`; `halo`: `off`, `on`; `colorize`: `off`, `on` |
| `broadcast-colors` | `max-amplitude` | `max-amplitude` | `locale`: `ntsc`, `pal`; `action`: `reduce-luminance`, `reduce-saturation`, `key-out-unsafe`, `key-out-safe` |
| `median` | `radius` | `radius` | `alpha`: `off`, `on` |
| `scale-wipe` | `stretch` | `stretch`, `center`, `direction` | |
| `twirl` | `angle` | `angle`, `radius`, `center` | |
| `pixel-scatter` | `amount` | `amount` | `dimensions`: `both`, `horizontal`, `vertical`; `randomize`: `off`, `on` |
| `ripple` | `radius` | `radius`, `center`, `wave-speed`, `wave-width`, `wave-height`, `phase` | `conversion`: `asymmetric`, `symmetric` |
| `photo-filter` | `density` | `density`, `color` | `preserve-luminosity`: `on`, `off` |
| `light-sweep` | `intensity` | `intensity`, `center`, `direction`, `width`, `edge-intensity`, `edge-thickness`, `color` | `shape`: `sharp`, `smooth`, `linear`; `reception`: `add`, `composite`, `cutout` |
| `levels` | `gamma` | `input-black`, `input-white`, `gamma`, `output-black`, `output-white` | `channel`: `rgb`, `red`, `green`, `blue`, `alpha` |
| `particles` | `rate` | `rate`, `longevity`, `position`, `radius-x`, `radius-y`, `velocity`, `gravity`, `resistance`, `direction`, `extra`, `birth-size`, `death-size`, `size-variation`, `max-opacity`, `birth-color`, `death-color`, `seed`, `streak`, `inherit-velocity` | `animation`: `explosive`, `direction`, `twirl`, `twirly`, `vortex`, `fire`, `jet-sideways`; `shape`: `faded`, `disc`, `bubble`, `line`, `star`, `motion-polygon`, `tri-polygon`, `quad-polygon`, `cube`, `lens-convex`, `lens-concave`; `opacity-map`: `fade-out`, `constant`, `fade-out-sharp`, `fade-in`, `fade-in-out`; `transfer`: `over`, `screen`, `add` |
| `starfield` | `speed` | `scatter`, `speed`, `phase`, `spacing`, `size`, `blend` | |
| `displacement-map` | `horizontal` | `horizontal`, `vertical`, `horizontal-rest`, `vertical-rest`, `zoom`, `center` | `horizontal-from`: `red`, `green`, `blue`, `alpha`, `luminance`, `hue`, `lightness`, `saturation`, `full`, `half`, `off`; `vertical-from`: `green`, `red`, `blue`, `alpha`, `luminance`, `hue`, `lightness`, `saturation`, `full`, `half`, `off`; `behaviour`: `center`, `stretch`, `tile`; `edges`: `clear`, `wrap`, `repeat`; `zoom-from`: `luminance`, `red`, `green`, `blue`, `alpha` |
| `set-matte` | `channel` | | `inverted`: `off`, `on`; `behaviour`: `stretch`, `center`; `composite`: `on`, `off`; `premultiply`: `on`, `off`; `keeps`: `color`, `light` |
| `shift-channels` | `alpha-from` | | `red-from`: `red`, `alpha`, `green`, `blue`, `luminance`, `hue`, `lightness`, `saturation`, `full`, `off`; `green-from`: `green`, `alpha`, `red`, `blue`, `luminance`, `hue`, `lightness`, `saturation`, `full`, `off`; `blue-from`: `blue`, `alpha`, `red`, `green`, `luminance`, `hue`, `lightness`, `saturation`, `full`, `off` |
| `audio-spectrum` | `height` | `start`, `end`, `height`, `duration`, `offset`, `thickness`, `softness`, `inside-color`, `outside-color`, `from`, `to`, `bands`, `hue` | `display`: `digital`, `lines`, `dots`; `side`: `both`, `a`, `b`; `path`: `line`, `circle`; `average`: `off`, `on`; `symmetry`: `on`, `off`; `composite`: `off`, `on`; `blend-overlapping`: `off`, `on` |
| `audio-waveform` | `height` | `start`, `end`, `height`, `duration`, `offset`, `thickness`, `softness`, `inside-color`, `outside-color`, `samples` | `display`: `digital`, `lines`, `dots`; `channel`: `mono`, `left`, `right`; `path`: `line`, `circle`; `composite`: `off`, `on` |
| `motion-tile` | `tile-width` | `center`, `tile-width`, `tile-height`, `output-width`, `output-height`, `phase` | `edges`: `repeat`, `mirror`, `hold`; `shift`: `vertical`, `horizontal` |
| `wrap` | `to` | `to`, `blend` | |
| `turbulent-displace` | `amount` | `amount`, `size`, `offset`, `complexity`, `evolution`, `seed` | `displacement`: `turbulent`, `turbulent-smoother`, `bulge`, `bulge-smoother`, `twist`, `twist-smoother`, `horizontal`, `vertical`, `cross`; `pinning`: `all`, `left-right`, `top-bottom`, `none`; `resize`: `off`, `on` |
| `wave-warp` | `height` | `height`, `width`, `direction`, `speed`, `phase` | `shape`: `sine`, `square`, `triangle`, `sawtooth`, `circle`, `semicircle`, `unpinned`, `noise`, `smooth-noise`; `pinning`: `none`, `all`, `left`, `right`, `top`, `bottom`, `left-right`, `top-bottom` |
| `mirror` | `center` | `center`, `angle` | |
| `spherize` | `radius` | `radius`, `center` | |
| `page-turn` | `position` | `position`, `direction`, `radius` | `controls`: `classic`, `top-left`, `top-right`, `bottom-left`, `bottom-right` |
| `lens` | `radius` | `radius`, `center`, `convergence` | |
| `polar-coordinates` | `interpolation` | `interpolation` | `conversion`: `rect-to-polar`, `polar-to-rect` |
| `lens-distortion` | `field-of-view` | `field-of-view`, `center` | `distortion`: `add`, `remove`; `field`: `horizontal`, `vertical`, `diagonal`; `grow`: `off`, `2x`, `4x` |
| `bezier-warp` | `top-left` | `top-left`, `top-handle-left`, `top-handle-right`, `top-right`, `right-handle-top`, `right-handle-bottom`, `bottom-right`, `bottom-handle-right`, `bottom-handle-left`, `bottom-left`, `left-handle-bottom`, `left-handle-top` | |
| `corner-pin` | `top-left` | `top-left`, `top-right`, `bottom-right`, `bottom-left` | |
| `swivel-tilt` | `swivel` | `swivel`, `tilt` | |
| `slant` | `lean` | `lean`, `floor` | |
| `extrude` | `depth` | `depth`, `rotate-x`, `rotate-y`, `rotate-z`, `camera-offset`, `distance`, `zoom`, `side`, `opacity`, `ambient`, `diffuse`, `specular`, `shininess`, `light-intensity`, `light-color`, `light-offset`, `light-depth` | `front`: `layer`, `color`, `tinted`, `color-opacity`, `layer-opacity`, `tinted-opacity`; `side-mode`: `layer`, `color`, `tinted`, `color-opacity`, `layer-opacity`, `tinted-opacity`; `back`: `layer`, `color`, `tinted`, `color-opacity`, `layer-opacity`, `tinted-opacity`; `order`: `xyz`, `xzy`, `yxz`, `yzx`, `zxy`, `zyx`, `pos-xyz`, `pos-xzy`, `pos-yxz`, `pos-yzx`, `pos-zxy`, `pos-zyx`; `light-type`: `none`, `point`, `distant` |
| `repeat-tile` | `tiling` | `right`, `left`, `down`, `up` | |
| `ramp` | `blend` | `start`, `start-color`, `end`, `end-color`, `blend`, `scatter` | `shape`: `linear`, `radial` |
| `four-color` | `opacity` | `point-1`, `color-1`, `point-2`, `color-2`, `point-3`, `color-3`, `point-4`, `color-4`, `blend`, `opacity` | `mode`: `replace`, `over`, `add`, `multiply`, `screen`, `overlay`, `soft-light`, `hard-light`, `color-dodge`, `color-burn`, `darken`, `lighten`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `stencil-alpha` |
| `beam` | `time` | `start`, `end`, `length`, `time`, `start-thickness`, `end-thickness`, `softness`, `inside-color`, `outside-color` | `composite`: `off`, `on`; `perspective`: `off`, `on` |
| `contour-strokes` | `width` | `threshold`, `pre-blur`, `tolerance`, `contour`, `segments`, `length`, `rotation`, `seed`, `color`, `width`, `hardness`, `start-opacity`, `mid-opacity`, `mid-position`, `end-opacity` | `source`: `contours`, `outline`; `channel`: `intensity`, `red`, `green`, `blue`, `alpha`, `hue`, `lightness`, `saturation`, `value`; `render`: `all`, `selected`; `shorter`: `same`, `fewer`; `random-phase`: `off`, `on`; `mode`: `transparent`, `over`, `under`, `stencil` |
| `path-stroke` | `size` | `size`, `color`, `hardness`, `opacity`, `start`, `end`, `spacing` | `masks`: `selected`, `all`; `sequential`: `on`, `off`; `paint`: `on-original`, `on-transparent`, `reveal` |
| `grid` | `border` | `anchor`, `corner`, `width`, `height`, `border`, `color`, `opacity` | `size`: `corner`, `width`, `width-height`; `draw`: `lines`, `cells`; `mode`: `replace`, `over`, `add`, `multiply`, `screen`, `overlay`, `soft-light`, `hard-light`, `color-dodge`, `color-burn`, `darken`, `lighten`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `stencil-alpha` |
| `venetian-blinds` | `completion` | `completion`, `direction`, `width`, `feather` | |
| `block-dissolve` | `completion` | `completion`, `block-width`, `block-height` | `edges`: `hard` |
| `linear-wipe` | `completion` | `completion`, `angle`, `feather` | |
| `iris-wipe` | `outer-radius` | `center`, `points`, `outer-radius`, `inner-radius`, `rotation`, `feather` | `inner`: `off`, `on` |
| `radial-wipe` | `completion` | `completion`, `start-angle`, `center`, `feather` | `direction`: `clockwise`, `anticlockwise`, `both` |
| `fractal-noise` | `evolution` | `contrast`, `brightness`, `rotation`, `scale`, `scale-width`, `scale-height`, `offset`, `complexity`, `sub-influence`, `sub-scaling`, `sub-rotation`, `sub-offset`, `evolution`, `seed`, `opacity` | `fractal`: `basic`, `turbulent-smooth`, `turbulent-basic`, `turbulent-sharp`, `smeary`, `swirly`, `rocky`, `dynamic`, `dynamic-progressive`, `dynamic-twist`, `max`, `cloudy`, `terrain`, `subscale`, `small-bumps`, `strings`, `threads`; `noise`: `spline`, `soft-linear`, `linear`, `block`; `overflow`: `clip`, `soft-clamp`, `wrap-back`; `polarity`: `normal`, `inverted`; `mode`: `over`, `replace`, `add`, `multiply`, `screen`, `overlay`, `soft-light`, `hard-light`, `color-dodge`, `color-burn`, `darken`, `lighten`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `stencil-alpha`; `center-subscale`: `off`, `on` |
| `gaussian-blur` | `blurriness` | `blurriness` | `dimensions`: `both`, `horizontal`, `vertical`; `edges`: `transparent`, `repeat`, `mirror`; `space`: `gamma`, `linear` |
| `box-blur` | `radius` | `radius`, `iterations` | `dimensions`: `both`, `horizontal`, `vertical`; `edges`: `transparent`, `repeat` |
| `directional-blur` | `length` | `length`, `direction` | |
| `radial-blur` | `amount` | `amount`, `center` | `type`: `zoom`, `spin`; `stretch`: `behind`, `across`; `fade`: `none`, `linear`; `edges`: `transparent`, `repeat` |
| `simplex-noise` | `depth` | `scale-x`, `scale-y`, `center`, `rotation`, `depth`, `detail`, `contrast`, `brightness`, `low`, `high` | `layers`: `plain`, `folded`; `polarity`: `normal`, `inverted` |
| `sheet` | `relief` | `relief`, `lift`, `twist`, `scale`, `distance`, `zoom`, `columns`, `rows`, `light-elevation`, `light-azimuth`, `ambient`, `diffuse`, `specular`, `shininess`, `light-color` | `lighting`: `on`, `off` |
| `row-slip` | `across` | `across`, `drop`, `skew`, `amplitude`, `waves`, `phase` | |
| `prism` | `distance` | `distance`, `strength`, `center`, `softness` | |
| `radial-fast-blur` | `amount` | `amount`, `center` | `mode`: `standard`, `brightest`, `darkest` |
| `vector-blur` | `amount` | `amount`, `angle`, `ridge-smoothness`, `softness` | `type`: `natural`, `constant-length`, `perpendicular`, `direction-center`, `direction-fading`; `map-level`: `lightness`, `red`, `green`, `blue`, `alpha`, `luminance`, `hue`, `saturation` |
| `lens-blur` | `radius` | `radius`, `roundness`, `aspect`, `rotation`, `focal-distance` | `iris`: `hexagon`, `triangle`, `square`, `pentagon`, `heptagon`, `octagon`, `nonagon`, `decagon`; `map-level`: `luminance`, `red`, `green`, `blue`, `alpha`; `placement`: `center`, `stretch`; `inverted`: `off`, `on`; `edges`: `transparent`, `repeat` |
| `compound-blur` | `blurriness` | `blurriness` | `placement`: `stretch`, `center`; `inverted`: `off`, `on` |
| `drop-shadow` | `distance` | `color`, `opacity`, `direction`, `distance`, `softness` | `layer`: `shown`, `hidden`; `snap`: `off`, `px` |
| `grain` | `amount` | `amount`, `size`, `softness`, `chroma`, `shadows`, `highlights`, `rate`, `seed` | |
| `inner-shadow` | `distance` | `color`, `opacity`, `direction`, `distance`, `softness` | `mode`: `multiply`, `normal`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract` |
| `blob` | `softness` | `softness`, `cut-away`, `intensity`, `color`, `direction`, `height`, `ambient`, `diffuse`, `specular`, `roughness`, `metal` | `level`: `alpha`, `red`, `green`, `blue`, `luminance`, `lightness` |
| `bevel` | `thickness` | `thickness`, `angle`, `color`, `intensity` | |
| `glow` | `radius` | `threshold`, `radius`, `intensity`, `color-a`, `color-b`, `loops`, `phase`, `midpoint` | `dimensions`: `both`, `horizontal`, `vertical`; `composite`: `with-original`, `glow-only`, `behind-original`; `operation`: `add`, `normal`, `multiply`, `dissolve`, `screen`, `overlay`, `soft-light`, `hard-light`, `darken`, `lighten`, `difference`, `hue`, `saturation`, `color`, `luminosity`, `color-dodge`, `color-burn`, `exclusion`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`, `premultiplied-over`, `alpha-add`; `colors`: `original`, `a-and-b`; `looping`: `triangle-a-b-a`, `triangle-b-a-b`, `sawtooth-a-b`, `sawtooth-b-a`; `based-on`: `color-channels`, `alpha` |
| `sharpen` | `amount` | `amount` | |
| `simple-choker` | `choke` | `choke` | |
| `minimax` | `radius` | `radius` | `operation`: `maximum`, `minimum`, `minimum-then-maximum`, `maximum-then-minimum`; `channel`: `color`, `alpha-and-color`, `red`, `green`, `blue`, `alpha`; `dimensions`: `both`, `horizontal`, `vertical`; `edges`: `transparent`, `repeat`; `window`: `box`, `disc` |
| `roughen-edges` | `border` | `border`, `color`, `sharpness`, `influence`, `scale`, `stretch`, `offset`, `complexity`, `evolution`, `seed` | `edge`: `roughen`, `roughen-color`, `cut`, `spiky`, `rusty`, `rusty-color`, `photocopy`, `photocopy-color` |
| `find-edges` | `lines` | `blend` | |
| `emboss` | `relief` | `relief`, `direction`, `contrast`, `blend` | |
| `black-white` | `tint` | `reds`, `yellows`, `greens`, `cyans`, `blues`, `magentas`, `tint`, `tint-color` | |
| `curves` | `rgb` | `rgb`, `red`, `green`, `blue`, `alpha` | |
| `extract` | `channel` | `black`, `white`, `black-softness`, `white-softness` | `keep`: `inside`, `outside` |
| `mosaic` | `columns` | `columns`, `rows`, `block` | `color`: `mean`, `center` |
| `color-key` | `color` | `color`, `tolerance`, `softness` | `match`: `rgb`, `hue`, `chroma`; `operation`: `key-out`, `keep` |
| `invert` | `channel` | `blend` | |
| `echo` | `count` | `count`, `time`, `intensity`, `decay` | `operator`: `add`, `maximum`, `minimum`, `screen`, `in-back`, `in-front`, `blend` |
| `time-displace` | `max-time` | `max-time`, `resolution` | `placement`: `stretch`, `center` |
| `posterize-time` | `frame-rate` | `frame-rate` | |
| `channel-combiner` | `from` | | `to`: `lightness`, `red`, `green`, `blue`, `alpha`, `hue`, `saturation`, `red-only`, `green-only`, `blue-only`, `alpha-only`, `hue-only`, `lightness-only`, `saturation-only`; `inverted`: `off`, `on`; `solid-alpha`: `off`, `on` |
| `remove-color-matting` | `background` | `background` | `clipping`: `on`, `off` |
| `cross-blur` | `radius-x` | `radius-x`, `radius-y` | `transfer`: `blend`, `add`, `screen`, `multiply`, `lighten`, `darken`; `edges`: `transparent`, `repeat` |
| `spotlight` | `intensity` | `from`, `to`, `height`, `cone-angle`, `edge-softness`, `color`, `intensity` | `render`: `light-shadow`, `light-only`, `light-add`, `light-add-plus` |
| `vignette` | `amount` | `amount`, `angle-of-view`, `center`, `pin-highlights`, `midpoint`, `roundness`, `feather` | `falloff`: `lens`, `frame` |
| `cartoon` | `detail-radius` | `detail-radius`, `detail-threshold`, `shading-steps`, `shading-smoothness`, `edge-threshold`, `edge-width`, `edge-softness`, `edge-opacity`, `edge-enhancement`, `edge-black-level`, `edge-contrast` | `render`: `fill-and-edges`, `fill`, `edges` |
| `timecode` | `position` | `time-units`, `starting-frame`, `position`, `size`, `color`, `box-color`, `opacity` | `display`: `smpte`, `frames`, `feet-35mm`, `feet-16mm`; `source`: `layer`, `composition`, `custom`; `drop-frame`: `off`, `on`; `show-box`: `on`, `off`; `composite`: `on`, `off` |

**Effect mix.** Every drawing effect (every entry above except `posterize-time`) also takes an optional, animatable `mix` property from `0` to `1` (`1` at rest), blending in premultiplied RGBA between what came before the effect (`0`, leaving it untouched) and the effect's full result (`1`) ([D167](decisions/D167-an-effect-may-mix-its-result-with-what-came-before-it.md)).

**Held time.** `posterize-time` draws nothing: it holds the layer on steps of time, `frame-rate` steps a second ([D134](decisions/D134-a-layer-may-hold-its-time-on-steps.md)). At each frame the layer is evaluated at the last step at or before it: its content (a composition's layers, a text's words, a video's frame, particles), its masks, every effect in its `fx`, before the `posterize-time` and after it, and its own transform and opacity. Whether it shows follows the frame itself, and so do its parents and the camera, so a character held on twos (`{"posterize-time":12}` in a 24 fps scene) steps while the camera and the rig it hangs from move smoothly. Steps are counted on the clock of the canvas the layer sits in, so layers held at one rate step on the same frames wherever each starts; a step that falls within a millionth of a frame of a whole frame is that frame. Under motion blur every moment of a frame's shutter reads the frame's step, so a held layer is not blurred by its own motion. Two `posterize-time` effects hold the time in order. A layer without one is evaluated as before, bit for bit.

**Time echoes.** `echo` combines the layer's current drawing (`k = 0`) with `count` rounded copies sampled at offset times `t + k · time` (`k = 1..=count`), each scaled by the geometric weight `intensity · decay^k` (`intensity` for `k = 0`) ([D180](decisions/D180-echo-combines-time-offset-samples-of-a-layer.md)). Each echo sample evaluates the layer's content, masks, transform, 3D projection, and effects preceding `echo` at `t + k · time` (transparent where the layer lies outside its span or has empty content), then combines them according to `operator`: `add` sums premultiplied RGBA values; `maximum` and `minimum` take channelwise extrema over `[0, 1]`-clamped weighted samples; `screen` screens weighted samples in `[0, 1]`; `in-back` places the current moment behind successive echoes (`echo_k over ... over echo_1 over current`); `in-front` places the current moment in front of successive echoes (`current over echo_1 over ... over echo_k`); and `blend` averages `count + 1` frames (`(current·intensity + Σ echo_k·w_k) / (count + 1)`). On 3D `shapes` and `text` layers, `echo` evaluates after projection onto the composition canvas so motion across the frame produces trails in screen space.

**Time displacement.** `time-displace` draws each pixel as the layer was or will be at another moment: `max-time` × (L − 128) / 128 seconds away, L the luminance of `map` there on the 8-bit scale, so mid-grey stays, black goes `max-time` back and white nearly as far on ([D232](decisions/D232-a-time-displacement-draws-each-pixel-at-the-moment-its-map-names.md)). The offset is rounded to steps of 1/`resolution` s, at most 240 either way. `map` is another layer of the same list, read as `compound-blur` reads it, its box stretched over the layer's or centred on it (`placement`), nothing beyond it; without `map` the layer's own luminance picks. Each step's moment is drawn as `echo` draws its samples, on an adjusting layer what lies below it, and only the steps some pixel names are drawn; a moment outside the layer's span leaves its pixels empty.

A `transform` moves everything the layer draws, inside the layer, as a group's transform moves its items: `anchor` (px of the layer's own coordinates) goes to `position`, scaled and turned about it, and `opacity` multiplies the layer's. Its `skew` shears after the turn, unlike a group's: across `skew-axis`, turned that many degrees counter-clockwise, points move along the axis's normal by the tangent of `skew` times how far along the axis they stand, so with the axis at 0 a positive skew moves the right side down. As a product: `T(position) · K · R · S · T(−anchor)`, with `K = R(−axis) · shear(tan skew) · R(axis)`. Both skews are held within −85 and 85 degrees. Both points rest at the origin, so `{"transform":1.5}` scales about the layer's origin; an import writes both. Several apply in order, each moving what the ones before it moved. On a layer with a box (an image, a video, a rect or a composition), the content is cut to the box first and the box goes where the move takes it: a composition scaled up twice shows twice its size, not cut at its own edges ([D224](decisions/D224-a-transform-effect-takes-the-layer-box-where-it-moves.md)).

`particles` draws, in place of the layer, particles a producer sends out over the layer's own time: `rate` a second from an ellipse `radius-x` by `radius-y` px around `position`, each living `longevity` seconds, leaving at `velocity` px a second every way or towards `direction`, varied by `extra`, falling with `gravity` and slowed by `resistance`. Each grows from `birth-size` to `death-size` px and turns from `birth-color` to `death-color`. A particle is drawn as a soft dot (`faded`), a solid one (`disc`), a ring (`bubble`), a `line` or a `star`. A `line` is a streak 1 px wide along the particle's own path, from where it was `streak` seconds before (no further back than its birth) to where it is, whatever its size; an import writes one frame of the composition, as imported `.aep` line particles draw. A `star` is four rays along the layer's axes, reaching twice its size from its centre, 0.4 of its size thick there, thinning and fading to their tips as 1 − (d / reach)². `rate` acts on births only: particle `i` is born when the running total of `rate` over the layer's own time, from 0, first passes `i` (at `i / rate` seconds while the rate holds), and then lives its `longevity` whatever the rate does, so a rate keyed down to 0 leaves a burst that lives out its time. The running total is worked out once from `rate`'s keys: exactly over held and straight spans, and over any other ease by cutting the span into 32 equal parts taken as straight, so a birth falls at the same moment whichever frame or shutter moment draws it. Its random draws come from `seed` and `i`, so every frame draws alone and the same, with at most 200,000 at once and 20× the grid's area in total particle boxes, the oldest left out ([D522](decisions/D522-particles-bound-frame-work-by-overdraw-and-higher-count-cap.md)). Every other property is read at the moment drawn and acts on every living particle.

`starfield` draws, in place of the layer, stars on a square grid over the layer's box that fly towards the viewer over the layer's own time ([D138](decisions/D138-a-starfield-flies-its-layer-grid-towards-the-viewer.md)). A cell is `spacing` × 3 px and holds one star, strayed from its middle by up to `scatter` % of a cell. A star's depth runs from the box's plane to a quarter of it, `speed` passes a second, `phase` degrees (360 a pass) ahead; at depth `z` it is seen `1 / z` times as far from the box's centre and as large, and one that reaches the near end starts again on the plane, fading in over a tenth of a pass. A star is `size` % of 3 px across on the plane, a disc the colour and alpha of the layer's pixel under it; `blend` mixes the layer's own drawing back in, 0 to 1.

`contour-strokes` draws strokes along contours: where `channel` of the layer's drawing (its colour over black, or its alpha), or of the layer `layer` names centred on its box, crosses `threshold`, after a Gaussian blur of `pre-blur` as a blurriness. The contours are traced by marching squares between the frame's pixel centres, inside on the right going along (clockwise on screen), each starting at its topmost, then leftmost crossing, and simplified to within `tolerance` px; past the frame counts as 0, so every contour closes. With `source` `outline` the strokes follow the outline of the layer's mask `along` names instead. Each contour, or only the `contour`-th from the top with `render` `selected`, takes `segments` strokes spaced evenly round it (with `shorter` `fewer`, as many as its length is of the longest's), each `length` of its share long, starting `rotation` of a turn round from the contour's start, and a random share further with `random-phase` `on`, drawn from `seed`. A stroke is `width` px wide with round ends, its edge softened by 1 − `hardness`, in `color`; its opacity runs straight from `start-opacity` at its start to `end-opacity` at its end, lifted by `mid-opacity` at `mid-position`. `mode` draws the strokes alone (`transparent`), over or under the layer, or keeps the layer only where they are (`stencil`).

`path-stroke` paints circular brush dabs of radius `size` px in `color`, radial `hardness` (`0` soft to `1` hard), and `spacing` (a share of brush diameter, `0` for continuous distance coverage) along the mask named by `along` (with `masks` `selected`) or every mask on the layer (with `masks` `all`), trimmed to `[min(start, end), max(start, end)]` end-to-end (`sequential` `on`) or per subpath (`off`), scaled by `opacity`, and laid onto the layer as `paint` `on-original`, `on-transparent`, or `reveal` ([D186](decisions/D186-path-stroke-paints-brush-dabs-along-layer-masks.md)).

`displacement-map` reads another layer, the one `map` names in the same list (its own drawing without `map`): that layer's drawing in its own coordinates, with its effects but not its transform, opacity or matte, as a project reads a layer parameter. A collapsed `comp` layer is read as its composition, uncollapsed: collapsing changes where the composition draws, not what an effect reads of it. Each pixel moves up to `horizontal` and `vertical` px by the map's levels at the same place, 0.5 moving nothing; the map's box lies centred on the layer's, stretched over it, or tiled from its top-left corner, and a map layer may be hidden. On an `adjust` layer it lies on the composition's canvas, which is what the layer adjusts ([D424](decisions/D424-a-map-lies-on-the-canvas-an-adjusting-layer-adjusts.md)). A layer may not reach itself through the layers its effects read and its matte. `horizontal-rest` and `vertical-rest` say which level moves nothing instead of 0.5: with 0 a pixel moves twice `horizontal` at level 1 and nowhere at 0, and where the map is clear it is at that level. `zoom` reads each pixel that share of its way nearer to `center` where the level of `zoom-from` is 1, and as far as the level says between ([D466](decisions/D466-a-map-may-move-from-any-level-and-draw-nearer.md)).

`sheet` lays the layer on a sheet in space ([D474](decisions/D474-a-drawing-on-a-sheet-in-space.md)): a net of `columns` by `rows` flat cells, `scale` times as large as the layer's box, whose corners the layer `map` names pushes towards the camera, by `relief` px where it is white, and whose right end is turned by `twist` degrees from its left. A camera `distance` px away with a lens of `zoom` px sees it, and one light shines on it from `light-elevation` degrees up and `light-azimuth` to the right. `{"sheet":120,"map":"waves","twist":40}` with a `simplex-noise` layer as `waves` is a ribbon in the wind.

`set-matte` takes the layer's alpha from a level of another layer, the one `matte` names in the same list, read as `displacement-map` reads its map. Without `matte` it reads the layer's own drawing before any of its effects run: what the layer drew, cut by its masks, so a matte at the end of a chain of effects puts back the layer's own shape. The matte layer is laid on the layer by their effect boxes, each what its content fills (a rect, an image's or video's frame, a composition's canvas) or, for shapes and text, a box the size of the composition they sit in centred on their origin; a collapsed composition's box is the canvas it draws into. With `behaviour` `stretch` the matte's box is stretched over the layer's, with `center` its middle lies on the layer's at its own size; boxes of one size lie the same either way. `channel` picks the level, read from the matte's colour laid over black (`premultiply` `on`) or as it is (`off`): a colour, `alpha`, `luminance` (Rec. 601 weights), `hue` (a turn from red, 0 for greys), `lightness` (the mean of the largest and smallest colour), `saturation`, or `full` (1) and `off` (0). `inverted` turns it into its opposite. With `composite` `on` it multiplies the layer's own alpha; with `off` it replaces it inside the layer's box, over what `keeps` says stays: the layer's straight colour, black where the layer drew nothing (`color`), or its colour as it was multiplied by the alpha it had, up to the new one (`light`), which gives layers that were added together the alpha of one of them.

`blob` cuts the layer to a soft blob and lights it as a raised surface ([D139](decisions/D139-a-blob-is-a-softened-level-lit-as-a-surface.md)). The blob is a `level` of another layer, the one `layer` names, read as `displacement-map` reads its map and under each pixel where it lies (the layer's own drawing without `layer`), over black, softened by a Gaussian of 0.21 px per unit of `softness`, as a shadow's. Where the softened level falls below `cut-away` percent the layer is cut, along the contour smoothed across one px. The level stands as a surface, one standard deviation of the softening high where it is 1, lit by a distant light from `direction` degrees clockwise from straight up and `height` degrees above the layer's plane (90 straight in front of it): each straight colour takes `ambient` percent of itself, `diffuse` percent of itself in the light's `color` as squarely as the surface faces it, and a highlight of `specular` percent at `intensity` percent around the mirror direction, as wide as `roughness` (a Beckmann distribution), coloured from the light's colour to the layer's by `metal` percent.

`shift-channels` rebuilds each channel of the layer from a level of its straight colour and alpha as they were: `alpha-from` (which the kind's key holds), `red-from`, `green-from` and `blue-from` each name a channel, `luminance`, `hue`, `lightness` or `saturation` as `set-matte` reads them, or `full` (1) and `off` (0). Where the layer drew nothing its colour reads black, so only a `full` alpha draws there, inside the layer's box.

`color-cycle` sends each pixel round a cycle of colours. Its phase, 0 to 1, is a level of the pixel's straight colour (`phase-from`, which the kind's key holds): `intensity` (the mean of red, green and blue), a colour, `hue`, `lightness`, `saturation`, `value` (the largest colour), `alpha`, or `zero`. When `add` names a layer of the same list, a level of its drawing at the same place (`add-from`) joins the phase: summed and wrapped (`wrap`), summed and held at 1 (`clamp`), averaged, or screened. The phase runs `repetitions` times round the cycle, moved on by `shift` degrees of a turn. The cycle is four curves of the phase, `red`, `green`, `blue` and `alpha`, written as the `curves` effect writes its curves (`M x,y L x,y …`, at most 16 points in rising phase): each is joined straight from point to point and round from its last point back to its first, or held at each point until the next with `interpolate` `off`; an empty curve is the phase itself for a colour and 1 for alpha. The cycle's colour replaces the channels `modify` names, some of red, green and blue or of hue, lightness and saturation, or none; with `modify-alpha` `on` its alpha multiplies the pixel's, and `blend` keeps that much of the pixel as it was. Pixels the layer left empty stay empty.

`audio-spectrum` and `audio-waveform` draw another layer's sound in place of what their layer draws: the `audio` layer, or the `comp` layer whose composition's sound, `audio` names in the same list. They read a window `duration` ms long, centred `offset` ms after the layer's time, as the mix plays it there (volume and fades included), so every frame draws alone.

- **Where.** Bands or points stand along the line from `start` to `end`, in px of the layer, or round the circle about `start` through `end` with `path` `circle`. They reach up to `height` px out from it: to the left going from `start` to `end` on side `a`, to the right on `b`, both ways on `both`.
- **Along a mask.** `along` names one of the layer's masks by its `id`, and the bands or points stand along that mask's outline instead, from its first vertex, evenly by length: from end to end of an open outline, the first and last on its ends, and once round a closed one. Side `a` is then to the left going along the outline, so inward round a mask drawn counterclockwise. The outline is the mask's path as it is, whatever its feather and expansion, and the mask still cuts the layer's own drawing by its `mode` (`none` cuts nothing). A hidden mask is left out, and an effect that names it draws along its line.
- **Spectrum.** `bands` frequencies, evenly spaced from `from` to `to` Hz (`from` may be the higher), each as tall as the loudest part of the spectrum within half a band's spacing: a full-scale sine reaches `height`. `average` averages the window's quarters, overlapping by half, which steadies the bands. `hue` turns the colour's hue over the bands, in degrees, to the middle band and back with `symmetry` `on`.
- **Waveform.** `samples` points of the wave, evenly through the window, of both channels averaged or of one (`channel`).
- **Drawing.** `display` `digital` draws a band as a column of squares `thickness` px apart and the wave as a bar a point; `lines` as a solid bar and a line through the points; `dots` as a dot at the tip. Lines are `thickness` px thick, their edges faded over `softness` of it, `inside-color` up to where the edge starts to fade and turning to `outside-color` over the fade, so a hard line has an outside fringe a pixel wide ([D235](decisions/D235-polar-rings-reach-half-the-height-and-a-spectrum-fringes-its-outside-colour.md)). The layer's own drawing is cleared under them unless `composite` is `on`.

The distortions read the layer's drawing at other points of its own coordinates. Those that tile, wrap or pin use the layer's box: a rect's, an image's or video's frame, a composition's canvas; layers without one (shapes, text) use the frame's. `motion-tile` repeats the box, shrunk to `tile-width` by `tile-height` of itself, around `center`, over `output-width` by `output-height` of the box about its middle, which becomes the layer's box for the effects after it and the clip a composition's layer shows within ([D205](decisions/D205-motion-tile-draws-past-its-layer-box.md)); `mirror` flips every other tile, `hold` draws one and its outermost px on past it ([D476](decisions/D476-two-sizes-and-what-lies-past-the-edge.md)), and `phase` shifts every other column, or row with `shift` `horizontal`. `wrap` moves the box's middle to `to`, wrapping around it. `turbulent-displace` moves each pixel up to `amount` percent of `size` along a smooth noise of cells `size` px wide, in `complexity` octaves: both ways at once (`turbulent`), along one axis (`horizontal`, `vertical`), the same both ways (`cross`), out along the noise's slope (`bulge`) or round its hills (`twist`); pinned edges stay put, the movement fading in over a cell. `mirror` reflects the layer across the line through `center` that `angle` turns clockwise from upright: the side the angle faces (the right at 0°, the bottom at 90°) shows the other, and nothing shows outside the box. `spherize` wraps the disc of `radius` px about `center` onto a sphere seen from the front: a point d px from the centre shows the layer along the same ray at r·asin(d/r)/(π/2), so the middle swells by π/2 and the rim stays; outside the disc the layer stays, and at a `radius` of 0 nothing changes ([D144](decisions/D144-a-spherize-wraps-a-disc-onto-a-sphere-by-arc-length.md)). `page-turn` turns the layer as a page lifted off the line through `position` and rolled round a cylinder of `radius` px, and draws its front ([D230](decisions/D230-a-turned-page-shows-its-flat-part-and-the-front-of-its-curl.md)): `direction` (degrees clockwise from up) points across the line to the side that lies flat, which shows as it is; a point s px past the line, on the other side, shows the page r·asin(s/r) px past it, the arc the page has gone round to rise over it, so the curl's front quarter squeezes the page towards its rim; past `radius` the page faces away and nothing of it shows. `lens` draws the disc of `radius` px about `center` as the layer wrapped round a ball of its radius, and nothing outside it: a point a share s of the radius out shows the layer along the same ray asin(s) radii out at a `convergence` of 1, so the middle keeps the layer's size and more of it gathers towards the rim; none at 0, towards sin(s) below 0, once at -1 and twice at -2, mixed between for the values between; a point it gathers from past the px drawn reads their edge px ([D156](decisions/D156-a-lens-bends-a-disc-by-a-share-of-the-sphere-and-cuts-the-rest.md)). `polar-coordinates` with `rect-to-polar` wraps the box's rows into rings about its middle: the point at angle φ counterclockwise from straight up, `r` px from the middle, shows the layer φ/2π of the way across the box and 2·`r` px below its top, so the top row is the middle, the bottom row rings it at half the box's height and the columns run round from straight up ([D235](decisions/D235-polar-rings-reach-half-the-height-and-a-spectrum-fringes-its-outside-colour.md)). `polar-to-rect` is its inverse, rings unrolled into rows. Each pixel goes `interpolation` of the way from where it is to where the conversion takes it, and nothing shows outside the box. `lens-distortion` bends the layer about `center` as a wide lens draws it: a lens that draws a ray at angle φ from its axis f·sin φ from the axis, where a pinhole draws it f·tan φ away, with its focal length f set so that `field-of-view` degrees span the box's width, height or diagonal (`field`) from one end to the other. `add` draws the layer as that lens sees it, drawn in towards the axis, with nothing where the lens would need rays at a right angle or wider; `remove` undoes it, stretching the layer out from the axis. A `field-of-view` of 0 bends nothing. It reads only the box and draws in it, or, with `grow` `2x` or `4x`, in the box grown to hold all it draws, but no more than twice or four times the box's width and height about its middle; the grown box is the one the effects after it see. `bezier-warp` lays the box on a patch bounded by four cubic curves: each side runs from corner to corner through its two handles. Every point is how far, in px, it moves from where it rests: the corners on the box's corners and the handles a third of the way along each side, so at rest the sides are straight and nothing moves. What lies `u` across and `v` down the box shows `u` across and `v` down the patch, which fills between its sides by blending the opposite ones (a Coons patch). Where the patch folds over itself the part nearer its bottom right shows, and its outline is smoothed over a pixel. It grows the box by as far as any point moves past it. `repeat-tile` repeats the box around itself as far as `right`, `left`, `down` and `up` px reach past its sides: every tile alike (`repeat`), every other column flipped across and every other row upside down so neighbours meet at their edges (`unfold`), every other row shifted by half a tile (`brick`), the rows and columns counted from the box, or no tiles at all (`none`), the box grown with nothing in it for the effects after it. On layers without a box of their own (`shapes`, `text`), it measures the tight box of drawn non-transparent pixels first and grows that box (leaving an empty transparent layer empty) for the effects after it ([D172](decisions/D172-text-layers-collapse-their-effects-and-repeat-tile-grows-their-ink-box.md)). It grows the layer's box, which the effects after it see, and the clip a composition's layer shows within; the content is cut to its own clip first. A collapsed composition's box is its canvas where it lands in the composition it draws into.

`corner-pin` lays the layer's box onto four corners through the perspective (a homography) that takes the box there ([D89](decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md)). Each of `top-left`, `top-right`, `bottom-right` and `bottom-left` is how far that corner moves from where it rests, in px of the layer, so `{"corner-pin":[0,0]}` moves nothing. A corner rests on the corner of the layer's effect box (a rect's, an image's or video's frame, a composition's canvas; for shapes and text a box the size of the composition, centred on the layer's origin), or, with `pivots`, on where a layer of the same list lands its anchor:

```json
{"id":"app","comp":"app","fx":[{"corner-pin":[0,0],"pivots":"screen"}]}
```

`swivel-tilt` turns the layer's box in depth about its middle and lays it where a camera sees it ([D177](decisions/D177-swivel-tilt-turns-the-layer-plane-before-a-default-camera.md)): first by `swivel` degrees about the upright middle line, a positive turn bringing the right side nearer, then by `tilt` degrees about the level one, a positive turn bringing the top nearer. The camera is the default camera for a canvas as wide as the box, its eye `width × 50/36` px in front of the middle, so the unturned box lies where it was. The box rests as `corner-pin`'s does, and it is laid through the perspective that takes its corners where they are seen; when it is seen edge-on, or a corner reaches the eye, the layer draws nothing.

`slant` leans the layer's box sideways ([D178](decisions/D178-slant-shears-the-box-above-its-floor.md)): each row moves right by `lean` px for each px it stands above the floor line and left below it, so a rectangle becomes a parallelogram. `floor` places that line as a share of the box's height from its top, 1 (the rest) its bottom edge.

`extrude` pushes the layer's alpha outline back by `depth` px into a lit 3D solid viewed through its camera (`rotate-x`, `rotate-y`, `rotate-z`, `camera-offset`, `distance`, `zoom`, `order`) ([D191](decisions/D191-extrude-casts-a-layers-alpha-outline-into-a-lit-solid.md)). Each face (`front`, `side-mode`, `back`) reads the layer's pixels, `side`, or their product (`tinted`), optionally scaled by `opacity`, and is shaded with `ambient`, `diffuse`, `specular`, `shininess`, and the `light-type` light (`none`, `point`, or `distant`) placed by `light-offset` and `light-depth`.

- **`pivots`** is the id of a pivot whose four corner pivots `screen-tl`, `screen-tr`, `screen-br` and `screen-bl` are in the same list, as `nakkash ml track scene.json phone.tracks[screen] --to screen --corners` writes them, or a list of four layer ids, top left first and clockwise: `"pivots":["a","b","c","d"]`. A pivot's landing is taken into the pinned layer's own coordinates, so the pin meets the pivots wherever the pinned layer is, parented, scaled or 3D. The corner values then move the corners from the pivots, in px of the layer: `"top-left":[6,6]` insets that corner from a tracked bezel.
- **Drawing.** The layer's content, masks and the effects before the pin are drawn flat at twice the size they land at (up to four times their own), so text and shapes stay sharp, and laid onto the canvas with each px the mean of what it covers on that drawing. A pin draws all of its box, however much of it lies off the canvas before it is pinned. The effects after it run on the pinned layer, in its coordinates, with the box grown to the corners; a pin on an adjusting layer pins what is below it.
- **Motion blur.** With `mblur`, the corners are taken at each moment of the shutter too, pivots and all, with the layer's own move then.
- **Corners that make no quad.** At a frame where the corners cross (two sides meet), bend in (one corner inside the other three), lie flat (three on a line, or two at one point) or cannot be seen from the layer (it is scaled to nothing, or a pivot lies past its horizon), the layer draws nothing, and `check` reports the error `pin` with the frames and the corners: `E pin app 11-20f crossed: top-right–bottom-right meets bottom-left–top-left`. Swapping two pivots or two corner values is the usual fix.

The generators draw where the layer is, by its alpha (a solid's box), worked out in the layer's own px so they move with it. `ramp` runs from `start-color` at `start` to `end-color` at `end`, along the line or around `start`, dithering each pixel's place along the gradient by a static layer-space draw of up to `scatter / 65536` (`0` to `512`) before clamping, and keeping `blend` of the layer's colour ([D202](decisions/D202-ramp-scatter-dithers-gradient-position-by-a-layer-hash.md)). `four-color` weighs its four colours by the inverse of the squared distance to their points plus 100² px², to the power 100 / `blend`: the colours meet in soft spots rather than sharp points. `grid` draws lines around cells from `anchor`, or the cells, `border` px wide about `anchor` and none at 0, each pixel by the share of it they cover ([D508](decisions/D508-a-grid-draws-lines-as-wide-as-its-border-box-filtered.md)). With `mode` `replace` they draw alone, with `over` over the layer, by `opacity`; with an operation of compositing inside an effect (below) they combine with the layer by it, the generator's colour at `opacity` over the layer's own, so `multiply` darkens the layer by the pattern and `stencil-alpha` keeps the layer where the pattern is. `fractal-noise` takes the same modes, `over` by default. `venetian-blinds` hides `completion` of every stripe `width` px wide, counted from the centre of the layer's box aligned to integer pixel centres and box-filtered over each pixel's projected layer footprint and `feather` width; 0° stands the stripes upright and the direction turns them clockwise ([D197](decisions/D197-venetian-blinds-stand-upright-at-zero-from-the-box-centre.md), [D518](decisions/D518-venetian-blinds-align-to-integer-pixels-with-box-filtered-edges.md)). `block-dissolve` cuts the layer into blocks `block-width` by `block-height` px from its origin and hides each, whole and for good, once `completion` passes a share hashed from its place, the same on every frame; the shares spread evenly, so about `completion` of the blocks are hidden ([D145](decisions/D145-a-block-dissolve-hides-grid-blocks-in-a-hashed-order.md)). `linear-wipe` hides the layer behind a straight edge that crosses its box along `angle`, in degrees clockwise from up (90° runs left to right, so the left goes first), `completion` of the way; the edge fades over `feather` px, and its travel takes the feather in, so 0 shows the whole box and 1 hides it. `iris-wipe` cuts a hole about `center`: a polygon of `points` corners (rounded) `outer-radius` px from it, its first corner straight up turned `rotation` degrees clockwise, or with `inner` `on` a star whose every other corner is `inner-radius` px from it. Its edge fades inwards over `feather` px, so a radius of 0 hides nothing. `radial-wipe` hides the layer in a wedge about `center` that opens from `start-angle`, in degrees clockwise from up, `completion` of a full turn: clockwise, `anticlockwise`, or `both` ways at once, half as far each. Its edges fade over `feather` px about them, measured to each edge's ray from `center`, so 0 shows the whole layer and 1 hides it. `beam` draws a round-ended stroke along the line from `start` to `end` (`length` of the line long at `time`, `start-thickness` to `end-thickness` px thick, faded over `softness` from `inside-color` to `outside-color`), kept to the layer's box and replacing the layer unless `composite` is `on` ([D172](decisions/D172-text-layers-collapse-their-effects-and-repeat-tile-grows-their-ink-box.md)). `fractal-noise` is grey value noise in `complexity` octaves; a cell is 100 px at a `scale` of 1, each octave is `sub-scaling` the size and `sub-influence` the weight of the one before, and `evolution` moves through it, a turn per cell. It is the same kind of noise as a project's, not the same pixels.

`grain` moves each pixel's straight colour by a film grain and keeps its alpha ([D148](decisions/D148-grain-is-seeded-white-noise-on-cells-of-the-layer.md)). The grain is white noise on cells of `size` px of the layer's own coordinates, so it moves and scales with the layer: each cell a standard normal number from a hash of the cell, the step of time and `seed`, the same in every render. `softness` blurs it by a Gaussian of that many cells; `amount` is its standard deviation in levels before it softens. With `chroma` 0 the three channels move together; at 1 each has a grain of its own, and between, the two are mixed at the same deviation. It shows in full at mid grey, `shadows` of it at black and `highlights` at white, straight between (Rec. 601 luma). It changes `rate` times a second of the layer's own time, on whole steps, so `rate` 0 holds one grain for the whole film and the frame rate gives a new one each frame. On a filter layer it grains everything below.

`mosaic` cuts the layer's box into `columns` by `rows` equal blocks in its own coordinates, so they move, turn and scale with it; each count rounds to a whole number from 1 to 4000. A pixel belongs to the block its centre falls in, and the whole block takes one colour: with `color` `mean`, the mean of its premultiplied pixels, transparent ones too, so a block half covered is half opaque; with `center`, the pixel under the block's middle (on an edge between two, the one after it: a 16 px block reads its ninth pixel). Pixels outside the box keep their colour. A `block` above 0 is the side of the blocks in px and stands in for `columns` and `rows`: they are counted from the box's top left corner, and its far edges cut the last ones ([D460](decisions/D460-a-prism-and-blocks-of-a-size.md)).

`prism` throws the layer's light out along rays from `center`, each colour as far as a prism throws it: blue at the picture, then red and green, then blue again ([D460](decisions/D460-a-prism-and-blocks-of-a-size.md)). `distance` is how far, in per cent of each pixel's distance from `center`; `strength` how much of each colour goes, the rest staying where it was; `softness` the standard deviation of a blur of the colours, in px.

`simplex-noise` fills the layer with gradient noise on a lattice of simplices, the noise Ken Perlin described in 2001, between the colours `low` and `high`, mixed as they cover ([D465](decisions/D465-simplex-noise-and-what-it-is-for.md)). A cell is `scale-x` by `scale-y` px, counted right and up from `center` and turned by `rotation`. `detail` layers are summed, each half the size and half the weight of the one before; a fraction weighs the last, and 0 leaves the middle colour. `contrast` spreads the sum about the middle, `brightness` moves it. With `layers` `folded` each layer counts as twice how far it lies from its middle, from black up, which leaves creases. Moving `depth` goes through a third dimension, so the noise seethes in place.

`sheet` lays the layer on a sheet in space of `columns` by `rows` flat cells, `scale` times as large as the layer's box, which a camera of its own sees from `distance` px away through a lens `zoom` px long ([D474](decisions/D474-a-drawing-on-a-sheet-in-space.md)). The corners of the cells are pushed `relief` px towards it where the layer `map` names is white, and all of them `lift` px; the right end is turned by `twist` degrees from the left one. With `lighting` `on` a light from `light-elevation` degrees up and `light-azimuth` to the right gives `ambient` everywhere, `diffuse` where the sheet faces it, and a shine of `specular`, the smaller the higher `shininess` is; with `off` the sheet looks as bright as the layer.

`row-slip` slides the rows of the layer's box sideways, each by whole px, as a television without hold does ([D464](decisions/D464-rows-slip-as-a-television-shows-them.md)). All go `across` px to the right, and `skew` px more from the topmost row to the lowest. The layer then rolls `drop` px down. Last, a wave slides each row up to `amplitude` px to either side, `waves` waves from top to bottom, `phase` waves on. What leaves the box at one side comes in at the other.

`extract` keeps the layer where one level of each pixel's straight colour, its `channel` (`luminance` by Rec. 601, `red`, `green`, `blue` or `alpha`), lies from `black` to `white`, and makes it transparent elsewhere: the pixel, premultiplied, is scaled by how much of it stays. The ends are 8-bit levels, 0 to 255, as the original's histogram reads them: a level is kept when it rounds to a step of the range, so the range runs from half a step below `black` to half a step above `white`, and two extracts on neighbouring steps (0–38 and 39–119) split every level between them with neither gap nor overlap. Below the range the alpha falls to nothing over `black-softness` levels, above it over `white-softness`; with `keep` `outside` what stays is inverted.

`color-key` makes the colours near `color` transparent. Each pixel's straight colour is measured from it, from 0 at the colour to 1 at the farthest any colour can be: with `match` `rgb` the Euclidean distance over √3, with `hue` the turn between the hues over half a turn (a grey counts as red), with `chroma` the distance between their Rec. 601 chromas (B − Y, R − Y) over that of blue from yellow, lightness left out. Within `tolerance` a colour goes entirely; past it, the share that stays is the square of how far past it is over 2.6 times `softness`, up to 1, the shape and reach the original keys with ([D142](decisions/D142-a-colour-key-fades-back-in-as-a-square.md)); without softness the edge is hard. With `operation` `keep` only what it would key out stays.

`grade` corrects the straight colour in one step ([D375](decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md)), alpha kept. On light, a level to the power 2.4: `temperature` and `magenta`, then `saturation`, `whites` and `blacks`. Then on levels: `contrast`, `exposure` in stops, `highlights`, `shadows` and `vibrance`. Exposure above 0 falls towards white, so white stays. Every control rests where it changes nothing: `saturation` at 1, the others at 0.

`vignette` darkens the layer away from its middle, or brightens it below 0. With `falloff` `lens` the light falls as through a lens of `angle-of-view` around `center`. With `frame` it follows the layer's box ([D376](decisions/D376-a-vignette-may-follow-its-layer-s-box.md)): `amount` is the share of its levels a corner loses, `midpoint` how far out the light has half fallen, `feather` how gradually, and `roundness` the shape, from the box (-1) by its ellipse (0) to a circle (1). `midpoint`, `roundness` and `feather` change nothing with `lens`.

An `amount` of `tint` below 0 moves the colours away from the tint: from black to white, `-0.8` is 1.8 times the saturation. The blurs run in the layer's own px, through its transform. With `edges` `repeat` a blur takes what is on the edge of the layer's box past it. `gaussian-blur` is a Gaussian whose standard deviation is 0.3 of `blurriness`, as three box passes; with `space` `linear` it averages light, decoding sRGB first and encoding it again after ([D446](decisions/D446-a-blur-may-average-light.md)); `box-blur` runs `iterations` boxes of `radius`. `dimensions` blurs both ways, along rows or along columns, and `edges` takes what lies beyond the layer's box, or beyond the canvas where that cuts it, as nothing or as the edge pixels repeated. `minimax` replaces each pixel's active straight channel (`color`, `alpha-and-color`, `red`, `green`, `blue`, or `alpha`) with the extremum over a separable axis-aligned box window of `radius` px along `dimensions` (`both`, `horizontal`, or `vertical`) via `operation` (`maximum`, `minimum`, `minimum-then-maximum`, or `maximum-then-minimum`), reading beyond the frame as `transparent` or `repeat` ([D169](decisions/D169-minimax-takes-the-extremum-over-a-separable-box-window.md)). `roughen-edges` blurs the layer's alpha over `border` px, distorts the resulting edge band with `complexity` octaves of 3D fractal noise of `scale` (24 px at 1, stretched horizontally by `stretch` > 0 or vertically below 0), `offset`, `evolution`, and `seed` scaled by `influence`, thresholds the boundary with `sharpness`, and optionally blends `color` into eroded borders across eight `edge` styles ([D170](decisions/D170-roughen-edges-modulates-blurred-alpha-with-fractal-noise.md)). `drop-shadow` draws the layer's alpha in `color` at `opacity`, `distance` px towards `direction` (degrees clockwise from up), blurred by `softness` as a blurriness, under the layer, or alone when `layer` is `hidden`. `inner-shadow` moves the layer's alpha the same way and blurs it the same way, and shades the layer where that moved outline leaves it uncovered, by that share times `opacity`, in `color` laid by `mode` on the layer's own colour; the layer keeps its alpha, and what lies beyond the frame counts as outside the outline ([D147](decisions/D147-an-inner-shadow-is-the-drop-shadow-turned-inside-out.md)). `glow` blurs the light of the bright parts by `radius` as a blurriness, made `intensity` times as bright: its colour times `intensity` but never past its coverage, the blurred alpha, which an intensity under 1 fades and one over 1 never raises ([D236](decisions/D236-a-glow-brighter-than-1-keeps-its-blurred-coverage.md)); each straight colour channel at or past `threshold` gives its own light and one below it none, so a saturated colour glows in its bright channels only, as a glow based on colour channels does; `composite` `with-original` lays that light over the layer by `operation`, `behind-original` lays the layer over the light by it, and `glow-only` draws the light alone. With `colors` `a-and-b` the light takes its colour from a ramp between `color-a` and `color-b` instead ([D137](decisions/D137-a-glow-may-light-in-its-own-a-and-b-colours.md)): the ramp is read at the light's level, the Rec. 709 luma of its spread colour, which `loops` times runs through loops shaped by `looping` (A to B, then back in the next loop; B to A, then back; or A to B, or B to A, in each), begun `phase` degrees of a loop in, with `midpoint` the point of the way from A to B where the two mix half and half; the light is that colour times its level and keeps its alpha. With `based-on` `alpha` the light is taken from the layer's opacity instead ([D140](decisions/D140-a-glow-may-be-based-on-alpha.md)): each pixel whose alpha is at or past `threshold` lights whole, in its own colours, and one below lights not at all; a ramp is then read at the light's spread alpha, so with white A and black B an opaque layer adds nothing where its spread alpha is whole and lights only where it falls short, past its edges. Each loop of the ramp runs one way, from one colour to the other: a triangle turns back at the end of each loop, a sawtooth starts again. The GPU kernels run the original's colours, on either base; a glow in its own runs on the CPU. The operations are those of effects that combine their result with the layer (see compositing inside an effect, below). `sharpen` moves each pixel away from the mean of its four neighbours by `amount` percent of the difference. `bevel` lights the layer as if its alpha rose from its outline: the surface rises straight from the outline, where alpha crosses one half, to `thickness` px in, and is flat beyond. Light of `color` comes from `angle` degrees clockwise from straight up; a slope facing it goes towards its colour and one facing away towards black, each by `intensity` times how squarely it faces the light, while flat parts and alpha stay. The distance in from the outline is measured on the frame's pixels, exactly (a Euclidean distance transform). `lens-blur` makes each pixel the mean of the layer over a lens's iris about it: a polygon of `iris` sides whose corners lie `radius` px out, one straight up, its sides bowed `roundness` of the way to a circle, `aspect` times as wide as high and turned `rotation` degrees clockwise. It reads `map`, another layer of the same list, as `displacement-map` does, when it names one: each pixel then spreads by `radius` times how far its `map-level` of the map (taken from 1 when `inverted`) is from `focal-distance`, the map's box centred on the layer's or stretched over it (`placement`). Without `map` every pixel spreads by `radius`. The iris is taken a row of pixels at a time from running sums, so a pixel costs two reads a row it spans, and its edges fall between pixels where they are. `compound-blur` is the same spread over an upright square: each pixel becomes the mean of the layer over the square reaching `blurriness` px each way from it, times the luminance of `map` there (taken from 1 when `inverted`), the map's box stretched over the layer's or centred on it (`placement`); without `map` every pixel spreads by `blurriness`. Nothing lies beyond the frame ([D229](decisions/D229-a-compound-blur-is-a-square-spread-by-a-maps-luminance.md)). `find-edges` draws where the colours change as lines: each colour channel's slope across the 3×3 frame pixels around each pixel, by the Sobel operator scaled so a step from 0 to 1 gives 1, at most 1. With `light-on-dark` the edges are light on black, with `dark-on-light` dark on white; alpha stays, and `blend` of the layer as it was shows through. `emboss` shades each colour channel independently around mid-grey (`0.5`) by `contrast` times the difference between bilinearly sampled neighbours `relief` px either way along `direction` (degrees clockwise from up), keeping alpha (`a == 0` stays clear) and mixing back `blend` of the layer as it was ([D185](decisions/D185-emboss-shades-each-channel-by-its-directional-difference.md)). `radial-blur` makes each pixel the mean of the layer along the line through it that runs out from `center` (`zoom`) or round it (`spin`): over `amount` percent of its distance from the centre for a zoom, `amount` degrees for a spin. With `stretch` `behind` the stretch runs from the pixel back towards the centre, or clockwise, so the layer streaks outwards, or counterclockwise, and the other way for a negative amount; a zoom's stretch ends at the centre. With `across` it runs half either side. With `fade` `linear` the pixels of a stretch weigh from all at the pixel to none at its far end. With `edges` `repeat` a stretch that runs past the frame reads its edge pixels there, as the other blurs' `repeat` does, so the colour stays solid up to the edges; with `transparent` it reads nothing there. The mean is taken over the whole stretch, not from samples, in time that does not grow with it; the centre goes through the layer's transform, and a spin's rings are circles of the frame. `radial-fast-blur` carries each pixel outward along rays from `center` with a radius-independent exponential decay factor `(amount / 100)^(1 / 10)` per layer px in `standard` (moving average), `brightest` (decayed maximum), or `darkest` (decayed darkness absorption) mode ([D203](decisions/D203-radial-fast-blur-carries-pixels-outward-along-rays-with-exponential-decay.md)). `vector-blur` smears the layer along the slope of one level (`map-level`) of `map`, another layer of the same list read as `displacement-map` reads it, or of its own drawing without `map`. The level is softened by `softness` and its slope by `ridge-smoothness`, each as a blurriness, so where the slope turns sharply, along a ridge or a valley, the streaks shorten rather than flip. Each pixel becomes the mean along a straight streak through it, turned `angle` degrees clockwise from the slope: `natural` both ways along the slope and `amount` px long at the map's steepest, shorter where it is gentler; `constant-length` always `amount` px; `perpendicular` across the slope, along the contours; `direction-center` behind the pixel only, down the slope, and `direction-fading` the same with the pixels weighing less the farther behind. `directional-blur` takes each pixel's mean over `length` px of the straight line through it along `direction`, degrees clockwise from up (0 streaks up and down), half the stretch either way and all of it alike; beyond the layer's px lies nothing, so its edges fade and spill past its box ([D155](decisions/D155-a-directional-blur-takes-the-mean-along-parallel-lines.md)).

**Compositing inside an effect.** Some effects combine what they make with the layer's own pixels, and name how with an operation. Both sides are premultiplied colours. The blend modes (`normal`, `multiply`, `screen`, `overlay`, `soft-light`, `hard-light`, `color-dodge`, `color-burn`, `darken`, `lighten`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `linear-light`, `subtract`) blend the straight colours as the layer blend modes of those names do, then lay the blend over: where only one side covers a pixel that side shows, where both do their blend. `add` is the sum of both premultiplied colours and alphas, held to 1. The others do not blend colours: `replace` keeps the effect's result alone; `dissolve` shows the result, opaque, at a share of the pixels as large as its alpha, scattered by a fixed pattern of the pixel's place; `stencil-alpha` and `stencil-luma` keep the layer by the result's alpha or luma, `silhouette-alpha` and `silhouette-luma` cut it out by them; `premultiplied-over` lays the result's premultiplied colour over without holding it to its alpha first, so light past its alpha adds; `alpha-add` adds the alphas, the result covering what it can and the layer filling the rest, so two edges that share a pixel close it.

`solid-composite` lays the layer, at `source-opacity`, over a solid of `color` at `opacity` by `mode`, as compositing inside an effect does. The solid fills the layer's box (a rect's, an image's or video's frame, a composition's canvas; the frame for a layer without one), its edges covering the share of each pixel they do, so a clear layer shows the solid and a layer over an opaque solid comes out opaque within its box. The colour's own alpha changes nothing; `opacity` says how opaque the solid is.

`composite-original` combines the layer's own pixels from before any of its effects ran (its pre-effect drawing cut by its masks) back with the pixels produced by the effects before it ([D168](decisions/D168-composite-original-blends-a-layer-with-its-pre-effect-original.md)). A filter or adjusting layer draws nothing of its own, so its original is empty and the blend modes leave its effects' result as it is; what lies below it is not its original ([D330](decisions/D330-an-adjusting-layer-has-no-original-to-composite.md)). `mode` picks how the original combines: laid `in-front` or `behind` in `normal` order, `copy`ing the original over by `opacity`, blended by a blend mode (`darken`, `multiply`, `linear-burn`, `color-burn`, `add`, `lighten`, `screen`, `color-dodge`, `overlay`, `soft-light`, `hard-light`, `linear-light`, `vivid-light`, `pin-light`, `hard-mix`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`), stencilled or cut out (`stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`), or combined by `alpha-add` or `premultiplied-over`. With `rgb-only` `on` (default), the composited straight colours keep the incoming alpha channel; with `off`, alpha composites too (stencil, silhouette, `alpha-add`, and `premultiplied-over` ignore `rgb-only`).

`light-burst` turns the layer into light rays streaming from `center` over `ray-length`, weighted by `burst` (`straight`, which does not fade and is twice as bright, `fade`, or `center`), with optional `halo` and optional `colorize` tinting with `color`; `intensity` % scales their colour, not their alpha ([D252](decisions/D252-light-burst-casts-volumetric-radial-light-rays.md), [D328](decisions/D328-light-burst-keeps-only-its-rays.md)). `broadcast-colors` constrains pixels whose composite NTSC or PAL signal exceeds `max-amplitude` IRE by reducing luminance, reducing saturation, or keying out unsafe or safe pixels ([D251](decisions/D251-broadcast-colors-constrains-composite-signal-amplitude.md)). `median` replaces each pixel's straight RGB channels (and optionally alpha when `alpha` is `on`) with the median over its `(2·radius + 1)²` square neighbourhood ([D250](decisions/D250-median-replaces-each-pixel-with-its-neighbourhood-median.md)). `scale-wipe` stretches pixels on the `direction` side (degrees clockwise from up) of `center` outward by `1 + stretch`, leaving the opposite half unchanged ([D249](decisions/D249-scale-wipe-stretches-pixels-across-a-directed-line.md)). `twirl` rotates pixels around `center` by `angle` degrees with raised-cosine falloff `0.5 · (1 + cos(π · r / max_r))` to zero at `radius` % of the layer's longer side (`max(width, height)` of the layer's own box) ([D248](decisions/D248-twirl-rotates-pixels-around-a-centre-with-radial-falloff.md), [D511](decisions/D511-twirl-uses-longer-side-radius-and-raised-cosine-falloff.md)). `pixel-scatter` deterministically relocates each pixel within `amount` px along `dimensions` (`both`, `horizontal`, or `vertical`), optionally varying each frame from the layer's time when `randomize` is `on` ([D247](decisions/D247-scatter-relocates-pixels-by-a-deterministic-random-offset.md)). `ripple` displaces pixels within `radius` % of the layer's half-diagonal from `center` along animated waves (`wave-speed` cycles/s, `wave-width`, `wave-height` px, `phase` degrees) either radially (`symmetric`) or across axes (`asymmetric`) ([D246](decisions/D246-ripple-displaces-pixels-along-concentric-animated-waves.md)). The colour effects change each pixel on its own, on its straight colour, levels from 0 to 1. `tint` maps each colour's luma (Rec. 601) from `black` to `white` and mixes that in by `amount`. `tritone` maps it the same way from `shadows` at 0 through `midtones` at 0.5 to `highlights` at 1, straight between each two, and keeps `blend` of the original colour ([D143](decisions/D143-a-tritone-runs-luma-through-three-colours.md)). `hue-saturation` turns hues by `hue` degrees and moves saturation and lightness towards their ends by shares from -1 to 1; in `colorize`, every colour takes the `colorize-` hue and saturation at its own luma. `exposure` multiplies light by 2 to the `exposure`, adds `offset` and raises it to 1/`gamma`, on light decoded from sRGB in `linear` space. `brightness-contrast` bends each colour level by curves that keep black and white: first `contrast` times x(1 − x)(2x − 1), an S curve about mid grey (a `contrast` below −0.5 draws as −0.5), then, for a `brightness` b above 0, 1 − (1 − x^s)^p, with p = 2^(1.7 b) and s = p^0.21; a `brightness` below 0 runs the curve of its size backwards, (1 − (1 − x)^(1/p))^(1/s), so it undoes the same brightening. With `legacy` `on` it is a straight line instead: `brightness` is added to each level, then its distance from mid grey is times 1/(1 − `contrast`) for a `contrast` of 0 or more (a threshold at mid grey at 1) and times 1 + `contrast` below (flat grey at −1), clipped only at the end. The curves are fitted to the original's levels ([evidence B1–B4](aep-evidence.md#brightness-and-contrast)). `photo-filter` applies a physical optical colour filter in linear light, multiplying each pixel's linear sRGB by `1 − density · (1 − color_linear)`, and with `preserve-luminosity` `on` (the default) restores the pixel's original CIE L\*a\*b\* lightness `L*` before encoding back to sRGB ([D242](decisions/D242-photo-filter-multiplies-in-linear-light-with-lab-lightness.md)). `light-sweep` sweeps a directional band of `color` through `center` at `direction` degrees clockwise from vertical with half-width `width` px (`sharp`, `smooth`, or `linear` falloff), combining `intensity` across the surface with `edge-intensity` along alpha boundaries of `edge-thickness` px using `reception` (`add`, `composite`, or `cutout`) ([D243](decisions/D243-light-sweep-illuminates-a-directional-beam-and-alpha-edges.md)). `levels` maps its channel from `input-black`–`input-white` to `output-black`–`output-white` through a power of 1/`gamma`. `black-white` turns each colour to grey: its lowest level, plus what its highest has over its middle times the share of its primary (`reds`, `greens`, `blues`), plus what its middle has over its lowest times the share of the secondary the two make (`yellows`, `cyans`, `magentas`); `tint` mixes in the hue and saturation of `tint-color` at that grey. Each `curves` property is a path of up to 16 points from input to output level in rising input, `"M 0,0 L 0.5,0.6 L 1,1"`, joined by a natural cubic spline and flat beyond its ends; a channel's own curve applies before `rgb`, and an empty path changes nothing. A curve animates as any path does, point by point, so its keys need the same number of points; keys on the same inputs then move from one curve's levels to the other's (the import puts keyed curves on shared inputs, see [the evidence](aep-evidence.md#animated-curves)). `invert` turns each level of its channel (`rgb`, `red`, `green`, `blue` or `alpha`) into 1 minus itself, keeping `blend` of the original. `posterize` cuts each channel into `level` bands of equal width, white in the top one, and draws each band as one of `level` levels spread evenly from black to white, so 2 levels split at mid grey and 255 move no 8-bit level by more than one step ([D154](decisions/D154-a-posterize-cuts-each-channel-into-bands-of-equal-width.md)). `add-noise` moves each level by half `amount` times a draw spread evenly from -1 to 1, so the moves span `amount` in all ([D198](decisions/D198-noise-spreads-its-amount-across-both-sides.md)), one draw for all three channels with `color` `off` or one each with `on`, hashed from the layer px the pixel shows, the layer's time and `seed`, so the pattern changes at every moment, stays put on the layer and is the same bits in every run; with `clipping` `on` a level moved past black or white is held there, with `off` it comes round from the other end ([D153](decisions/D153-noise-moves-each-level-by-a-hashed-draw-for-each-moment.md)).

**Finishes.** `finish` is a list in the same item form, laid where the layer lands ([D99](decisions/D099-layer-finishes-draw-where-the-layer-lands.md)). It is not an effect: an effect runs in the layer's own space, before its transform, and the result lays by the layer's `blend`. A finish runs after every mask and effect, whatever the order they are written in, on the layer as it lands in the canvas it sits in, after its transform, parents and 3D projection. Each kind's role says where it lies: a `shadow` under the layer, an `overlay` on its pixels.

| Finish | Key holds | Properties | Settings |
|---|---|---|---|
| `overlay` | `color` | `color`, `opacity` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma` |
| `shadow` | `distance` | `color`, `opacity`, `direction`, `distance`, `size`, `spread`, `noise` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`; `knockout`: `on`, `off` |
| `outer-glow` | `size` | `size`, `color`, `opacity`, `spread`, `noise`, `range` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma` |
| `inset-shadow` | `distance` | `color`, `opacity`, `direction`, `distance`, `size`, `choke`, `noise` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma` |
| `inner-glow` | `size` | `size`, `color`, `opacity`, `choke`, `noise` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`; `source`: `edge`, `center` |
| `outline` | `size` | `size`, `color`, `opacity` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`; `position`: `outside`, `inside`, `center` |
| `bevel-emboss` | `size` | `size`, `depth`, `soften`, `angle`, `altitude`, `highlight-color`, `highlight-opacity`, `shadow-color`, `shadow-opacity` | `style`: `inner-bevel`, `outer-bevel`, `emboss`, `pillow-emboss`; `direction`: `up`, `down`; `highlight-mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`; `shadow-mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma` |
| `gradient-overlay` | its items | `opacity`, `angle`, `scale`, `offset` | `mode`: `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity`, `add`, `linear-light`, `subtract`, `divide`, `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `lighter-color`, `darker-color`, `lighter-luma`, `hue-clamped`, `saturation-clamped`, `color-clamped`, `luminosity-clamped`, `stencil-alpha`, `stencil-luma`, `silhouette-alpha`, `silhouette-luma`; `style`: `linear`, `radial`, `angle`, `reflected`, `diamond`; `reverse`: `off`, `on` |

- **Defaults.** They are the original's styles': an overlay of red (`#FF0000`) at opacity 1 by `normal`; a shadow of black at 0.75 by `multiply`, falling toward 150° (clockwise from up, as `drop-shadow` measures) 5 px with a `size` of 5 px, no `spread`, no `noise`, knockout `on`. An import writes only what a project stores, and an author writes the short form, `{"shadow":12,"size":24}`.
- **Glows, inset shades and outlines** ([D226](decisions/D226-outline-inner-shadow-and-glow-finishes.md)). An `outer-glow` lies under its layer as a shadow that falls nowhere and is never knocked out: the outline spread by `spread` of `size`, blurred by the rest, pale yellow (`#FFFFBE`) at 0.75 by `screen`. Its `range`, at rest 1, divides the blurred coverage, which is capped at 1 ([D316](decisions/D316-a-glow-s-range-lays-its-blur-stronger.md)): 0.5 doubles the faint tail. An `inset-shadow` and an `inner-glow` change the layer's own pixels where it lands and keep its alpha: the inset shadow lays the layer's outside, moved `distance` px towards `direction`, choked by `choke` of `size` and blurred by the rest, in black at 0.75 by `multiply`; the inner glow lays a band from the edge inwards (`source` `edge`) or from the middle out (`center`), pale yellow at 0.75 by `screen`. An `outline` lays a band of `size` px (3) outside the edge, inside it or centred on it, red at 1 by `normal`, over the layer and the finishes before it; a shadow or glow under the layer is cast from the outlined layer. The blur is the shadow's, 0.42 px of standard deviation per unit of the blurred share of `size`.
- **Lengths.** `distance` and `size` are px of the composition the layer sits in, measured where the layer lands, from 0 to 4,000. They are never scaled or turned by the layer's own transform: a layer scaled to a quarter keeps a full-size shadow, and a turned layer's shadow does not turn. Drawn on a canvas larger than its composition, they grow with that canvas's px per composition px.
- **Overlay.** It lays `color` at `opacity` on the layer's pixels by its `mode`, one of the layer blend modes, and keeps the layer's alpha.
- **Shadow.** It is cast from the layer's alpha as it lands: grown by `spread` (a share of `size`, 0 to 1), blurred by the rest of `size`, moved `distance` toward `direction`, coloured `color` at `opacity` and jittered by `noise` (a share of its opacity, 0 to 1, by a fixed pattern). Below a `range` of 1 the blurred coverage is divided by `range` and capped at 1, so the edge lays stronger and reaches its full strength sooner, as a glow's range does ([D316](decisions/D316-a-glow-s-range-lays-its-blur-stronger.md)). With `knockout` `on`, it does not show where the layer covers it, so a see-through layer does not show its own shadow. It lays on what is below the layer by its own `mode`, not by the layer's `blend`.
- **With the rest of the layer.** Overlays lay in list order, then shadows are cast in list order, each from the layer's alpha (cut by any `matte`), which no overlay changes. The layer's `opacity` and `matte` scale its shadows with it, and `knockout` reads the layer's pre-opacity alpha. Its `blend` lays the layer alone, while each `shadow` lays on the backdrop by its own `mode` ([D171](decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md)). A finish on a `collapse`d `comp` layer draws the composition on its own canvas first, as effects do. With `mblur`, a finish is laid once on the averaged drawing.

```json
{"id":"title","text":"BREAKING NEWS","fill":"#000",
 "finish":[{"overlay":"#ffffff"},
           {"shadow":5,"direction":150,"size":15,"color":"#000","opacity":0.45,"mode":"multiply"}]}
```

**Compositions.** `comps` holds compositions by id. Each has its own `size`, `dur`, optional `fps` (the scene's by default), `bg` (clear by default) and `labels`, and its own `layers`. A layer with `"comp":"card"` draws it in a box of the composition's size. The composition's time is the layer's own time, so `offset` and `stretch` move and slow it, and the layer shows nothing outside the composition's length. Compositions may draw other compositions, but never themselves.

```json
"comps":{"card":{"size":"600x400","dur":"5s","layers":[{"id":"title","text":"Hello"}]}},
"layers":[{"id":"card-1","comp":"card","at":"540 700","offset":"1s"}]
```

**Overrides.** A `comp` layer may change the layers of the composition it draws, for itself alone, with `overrides`: layer keys by the address of the layer they go on, relative to the composition ([D43](decisions/D043-one-layer-address-and-edits-per-instance.md)). Each override's keys replace the same keys of that layer, and the result is checked as any layer is, so an error points at the inner layer, `card-2/title.text`. An address may reach deeper, through the composition's own `comp` layers: `badge/icon`. Layers without overrides share the composition; an override cannot change a layer's `id`.

```json
"layers":[{"id":"card-1","comp":"card"},
          {"id":"card-2","comp":"card","overrides":{"title":{"text":"Sale"},"badge/icon":{"fill":"#E63946"}}}]
```

## Slots

A scene, and any composition in `comps`, may declare `slots`: named values that layers follow ([D44](decisions/D044-slots-are-named-values-that-layers-follow.md)). A value written `"$id"` takes the value of slot `id`, so one change to a slot changes every value that follows it.

```json
{"nakkash":1,"size":"1080p","dur":"5s",
 "slots":{"accent":{"color":"#E63946","label":"Accent"},"title":{"text":"Launch"},"lift":40},
 "layers":[{"id":"plate","rect":"600x300 r24","fill":"$accent"},
           {"id":"headline","text":"$title","font":"Inter Variable 96 700"}]}
```

- **Types.** The value fixes the slot's type: a colour is a `color`, as a string or as `[r, g, b, a]`, a number a `number`, `[x, y]` a `point`. Words are written `{"text":"…"}`, a picture or vector footage file `{"image":"logo.png"}` and a clip `{"video":"hero.mov"}`; a file slot may be `null`, for no file yet ([D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md)). Any type may be written out, `{"color":"#E63946"}`, with an optional `label` for people and an optional `role`, an id that says what the slot is for: `{"text":"SPEED","label":"Title","role":"title"}`. `"seen": false` marks a slot that `nakkash slots --verify --mark` found changes nothing drawn; a variant leaves it as it is, and the mark goes when a later run sees it change the render.
- **Choices.** `{"choice":"end-centred","values":["end-centred","end-left"]}` is a word from a closed list. Any string may follow it, a `comp` key included, so `"comp":"$ending"` lets an instance choose a section ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)). A value that is not one of `values` is an error naming them.
- **What a declaration may bound** ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)). Beside its value, `label` and `role`, a written-out declaration may say what an instance may give it, and `check` and `nakkash brief` read it. Each key belongs to the types it names, and on any other type it is an error:

  | Key | Types | Meaning |
  |---|---|---|
  | `uid` | any | What the slot was made from, which a later import of the same project gives again |
  | `aliases` | any | Other ids an instance may name it by |
  | `min`, `max` | number | Its least and greatest value |
  | `values` | choice | Its words, in order |
  | `overflow` | text | `shrink`, `wrap` or `reject`: what happens to a text longer than its `fit` |
  | `min-size` | text | The smallest it may be set, in px |
  | `max-lines` | text | The most lines it may break into |
  | `pair` | color | The colour slot it is read against |
  | `contrast` | color | The least contrast ratio with its pair, 1 to 21 |
  | `kind` | image, video | `screen`, `logo`, `image`, `video` or `texture` |
  | `accepts` | image, video | The file types it takes: `["image","video"]` lets a picture slot take a clip, which the layers following it play in the same box and fit |
  | `min-px` | image, video | The least size of a file, `[width, height]` |
  | `aspect` | image, video | The proportions it is shown at, `"16:10"` |

  A slot's own value must keep inside its bounds.
- **Changed colours.** A reference to a colour slot may change it, after a space, in OKLCH: `l±n` adds to its lightness (0 to 1), `c±n` to its chroma, `h±n` degrees to its hue, each at most once and in that order, and `/ a` sets its alpha (0 to 1): `"$accent l-0.021 c+0.004 h+1.6"`, `"$accent / 0.5"`. The result is clipped into sRGB, so a new value of the slot moves every changed use with it. Only a colour slot takes a change; text after an id that is no change, as in `"$title rocks"`, stays text.
- **Canvas keys.** The scene's and each composition's `bg` and `dur` may follow slots too: `bg` a colour, written in hex whatever form the slot has, and `dur` a number slot, in seconds.
- **Scope.** A reference names a slot of the composition it is written in, then one of the scene. A composition never sees another composition's slots.
- **Dollars.** `$` followed by an id is a reference. A string starting with `$$` stands for itself with one `$` fewer, so a price is `"$$99"`. A `$` before anything that is not an id, as in `"$99"`, stays as written.
- **Checking.** A reference to no slot is an error at the value, `plate.fill`. A slot whose value does not fit where it is used is reported there, naming the slot: `plate.fill: … (the value of slot `$title`)`.
- References are resolved before anything else reads the scene, so drawing a scene with slots costs nothing more, and the file keeps the references as written.
- **Instances.** A `comp` layer gives its composition's slots values of its own in `overrides`, by `$id` next to the layer keys: `{"$title":"Sale","badge/icon":{"fill":"#E63946"}}`. The value replaces the slot's for every value of the composition, as that instance draws it, that follows it: its layers' values, and its own `bg` and `dur`, so two instances of one composition may draw different backgrounds and last different lengths, and a layer placed after an instance follows the instance's length ([D101](decisions/D101-an-instance-draws-its-composition-read-again-with-its-slot.md)). A layer key set by address wins over it. The value is read where the `comp` layer is written, so `"$title":"$promo"` passes on a slot of the outer scope, which is how a value reaches a composition drawn inside another. An id the composition does not declare, a value that does not fit its slot, or one its composition's `bg` or `dur` cannot take, such as a length of `-1`, is an error at the entry, `card-2.overrides.$title`.

## Roles

A scene's `roles` say what its layers and slots do ([D50](decisions/D050-roles-name-what-a-master-layers-do.md)): each role name, an id, names a layer by its address, at any depth, or a slot of the scene by `$id`.

```json
"roles":{"headline":"title","cta":"end/cta","accent":"$accent"}
```

A role that names no layer or slot is an error at it, `roles.headline`. An edit may target a role: `@headline text="Sale"` edits `title`, and `@accent=#2A9D8F` sets the slot. `nakkash roles` lists them with what each holds.

## Locks

A scene's `locks` list what a variant may not change ([D51](decisions/D051-locks-are-refused-in-the-edit.md)):

```json
"locks":["@logo","end","$accent","palette","typefaces"]
```

- `@logo`: what the role names. `end`: that layer and everything inside it. `$accent`: that slot of the scene.
- `palette`: an edit may only set colours the scene already has. `typefaces`: an edit may only set font families it already uses.

A lock that names no role, layer or slot is an error at it, `locks[1]`. An edit that touches a lock is refused before it is made, naming the lock: `` `end/cta` is inside `end`, which is locked by `end` ``. `nakkash roles` marks the roles a lock holds.

## Looks

A scene's `looks` are named sets of slot values, `"looks":{"light":{"background":"#F5F7FA","text":"#0B0D12"}}`. Each value names a slot of the scene, `id`, or of a composition, `comp/id`, and must fit it. A look changes nothing by itself: an instance chooses one with `"look":"light"`, and its own values win over the look's ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)).

## Instances

An instance fills a template without copying it: a small file of slot values, pinned to the template by its path and hash, which every command that reads a scene (`render`, `check`, `vary`, `batch`, `export`, `at`, `slots`) reads as the scene it makes ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)). [`examples/instance/`](../../examples/instance/) has one.

```json
{"schema":"nakkash.Instance.1",
 "template":{"path":"promo.json","hash":"sha256:9f3c…","uids":{"headline":"u-4f9a"}},
 "look":"light",
 "slots":{"headline":"Jeder Markt auf einmal","accent":"#0B6E4F",
          "screen":{"video":"shots/app-de.mp4"},"ending":"end-left",
          "feature":{"$unset":true},"cta":{"$hide":true}},
 "sections":{"hook":{"role":"hook"},"product":{"role":"feature"},"end":{"role":"cta"}},
 "raw":[{"at":"product/plate.opacity","expect":"number","value":0.25}]}
```

- **`template`.** `path` is the template's file, relative to the instance's folder. `hash` is the SHA-256 of the template's canonical form (`nakkash.Canon.1`: its JSON compact, keys in the order written), so writing the template pretty or compact leaves it and any other change moves it, the order of keys included. `uids` holds the `uid` of each slot the instance writes, where the template declares one. `nakkash slots promo.json --as-instance --out de.json` writes a pinned instance; `--all` puts every current value in it.
- **`slots`** is a patch keyed by slot id, `title`, or `comp/id` for a composition's slot, never by position. A value of the slot's type sets it: a string for words, a colour, a number, a choice's word, a file. A file slot also takes an object of one file, `{"image":"shots/app.png"}` or, when it `accepts` clips, `{"video":"…"}`. Files are relative to the instance's folder. `{"$unset":true}` keeps the template's value; `{"$hide":true}` hides every layer that draws what follows the slot. There is no `null`.
- **`look`** chooses one of the template's `looks`; **`sections`** says what each `comp` layer of the template's root is for: `hook`, `problem`, `feature`, `proof`, `cta` or `unknown`.
- **`raw`** is the one way to set a value no slot holds, each entry an address, the type it expects (`number`, `string`, `bool`, `color`, `point`, `json`) and a value. It never sets motion, timing, effects, finishes or drawn paths (`anim`, keys, `in`, `out`, `span`, `offset`, `dur`, `fx`, `finish`, `shapes`, `mask` and the like), an address by list position, or anything a lock holds; `check` lists each entry it applies as a warning.
- **Only what is declared is written.** A slot a lock holds ([Locks](#locks)), directly, through a role, or because a locked layer draws what follows it, is refused; under `palette`, a colour the template does not have is refused.
- **Stages.** An instance is read in stages, each returning every problem it finds at once, and a stage with an error stops the stages after it: *parse* (the closed schema: an unknown field or schema is an error), *resolve* (the pin; ids, uids and aliases; the look; the sections), *type* (each value against its slot's type, bounds and locks; `raw`), *measure* (each text the instance gives set in the template's font into its fit, against `min-size`, `max-lines` and `overflow`; each colour pair's contrast; each file against `min-px` and `aspect`). Each problem is one object, `{"level","code","stage","slot","path","message","rule","measured","limit","hint"}`, which `nakkash check de.json --json` prints:

  | Code | Level | When |
  |---|---|---|
  | `schema.unknown_field`, `schema.version_unsupported`, `schema.missing`, `schema.invalid` | error | The instance's own shape |
  | `slot.unknown` | error | An id the template does not declare; the hint names the nearest |
  | `template.changed` | warning | The hash differs, and every slot written is still there with its uid |
  | `target.relinked` | warning | A slot found by its pinned uid, or an alias, under another id |
  | `target.stale` | error | A slot pinned by a uid the template no longer has |
  | `look.unknown`, `section.unknown` | error | A look or section the template does not have |
  | `slot.locked` | error | A slot a lock holds |
  | `type.mismatch`, `value.out_of_range`, `choice.unknown` | error | A value that does not fit its slot; `measured` and `limit` for a range |
  | `raw.refused` | error | A `raw` entry that is not allowed or does not fit |
  | `raw.applied` | warning | A `raw` entry set |
  | `scene.invalid` | error | The scene the instance makes does not read |
  | `text.overflow` | error | A text that fits only below `min-size`, past `max-lines`, or at all under `overflow: reject`; the hint says how many characters to cut |
  | `text.shrunk` | warning | A text its fit sets smaller than written, above the floor |
  | `color.contrast` | error | A colour and its `pair` below `contrast` (WCAG ratio) |
  | `media.small`, `media.crop` | warning | A picture smaller than `min-px`, or of other proportions than `aspect` |

  An instance with an error renders nothing. `check` on an instance prints the problems, then what the scene it makes adds to its template's own check. `check` on a template prints its own values that break these contracts first, as warnings.
- **`nakkash brief promo.json [--json]`** is what an agent reads before it fills a template: the rules and locks first, then a table per kind, sections with their structural role (`opening`, `body`, `transition`, `closing`, `section` when inferred with `?`, or any valid identifier set by an instance, [D370](decisions/D370-neutral-structural-section-roles-in-brief-and-instances.md)), texts with about how many characters fit a line, the lines the fit's box holds and what the floor allows, colours by what they paint with their pair and contrast, files with their kind, aspect and smallest size, and choices and numbers with their bounds. On the imported 28 s promo of the measurements it is 1,643 tokens where the scene is about 57,000. `≈ch` is a guide; `check` sets the real font.
- **`nakkash edit de.json '$headline="Jeden Markt"' 'look=light'`** sets slots and the look, and writes the instance only when no stage finds an error. Values equal to the template's are left out of what it writes; `$id=none` returns a slot to the template's value and `$id=$hide` hides it. The template is never written: a session on an instance refuses to save.
- **`nakkash migrate de.json`** pins an instance to its template as it is now: relinked slots under their new ids, the value of a slot the template lost kept under `stale`, never dropped, and the hash pinned again.

## Images

An image layer draws a picture file: `image` names a PNG, JPEG, TIFF, WebP or BMP file, or vector footage (a PDF file, an `.ai` file that is PDF inside, or an EPS file, whose PostScript program nakkash runs itself, [D71](decisions/D071-eps-footage-is-drawn-by-our-own-postscript-interpreter.md)), relative to the scene file (an absolute path also works), and `box` says where it goes in the layer's own coordinates, `[width, height]` from the origin or `[x, y, width, height]`, as for box text. By default the picture is stretched to fill the box, so its size in the file does not have to match; an import writes the size the project gave it.

```json
{"id":"photo","image":"photos/beach.jpg","box":[1920,1080],"at":"center center","opacity":0.8}
{"id":"logo","image":"brand/logo.ai","box":[444,662],"crop":[738,209,444,662],"continuous":true}
{"id":"brand","image":"$logo","box":[3840,800],"fit":"contain"}
```

- **Box.** `box` is required: the scene is read, checked and laid out without opening its files, so the layer's size is in the scene. `anchor` rests at the box's centre, and `check` measures the box.
- **`crop`:** the part of the picture fitted to the box, `[x, y, width, height]` from the picture's top-left corner (or `[width, height]` from it), in the picture's own units: pixels for a raster picture, the page's units (points) for vector footage. Nothing outside it shows. Without it the whole picture is fitted: every pixel, or the page's crop box.
- **`fit`:** how the picture fills the box. `fill`, the default, stretches it over the box. `contain` keeps its proportions and draws it as large as fits inside the box, centred. `cover` keeps its proportions and draws it as small as covers the box, centred and cut by the box, so nothing shows outside it. The proportions are those of what is shown: the `crop` when there is one, else the whole picture. The box stays the layer's box: `anchor`, layout, effects and `check` use it whatever the fit, since the scene is read without opening its files. A picture whose fitted size is within one unit of the box across and down (half a unit on each side) is drawn exactly as `fill` draws it, so a box written in whole units over a page in fractional points draws as it did. Vector footage is fitted the same way, drawn once or `continuous`. Any other value is an error at `fit` listing the three, and `fit` on a layer that is neither an image nor a video (nor text, whose `fit` is its own) is an error.
- **No file yet:** `"image": null` is an image layer with its box and no picture. It draws nothing and reads no file, so `check` finds nothing to say about it; otherwise it is a layer like any other, which can be a parent, be matted and be a matte (one that shows nothing). A template writes it through a slot whose value is `null` ([D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md)), so a variant can give it a file later.
- **Vector footage** ([D70](decisions/D070-vector-footage-is-drawn-from-its-outlines.md)) is drawn by nakkash from its outlines, paints, gradients, images and text, never converted to pixels outside the engine. By default its part is drawn once into a picture the box's size (one pixel per unit of the box), which is then transformed like any picture: scaled up, it softens, as a raster picture would. What it holds that cannot be drawn is reported at import.
- **`continuous`:** `true` draws vector footage through the layer's transform at the output's resolution every frame, so it stays sharp however far it is scaled. On a flat image layer with `fx`, it also runs the layer's effects after its transform in the canvas's coordinates ([D517](decisions/D517-continuous-image-layers-run-effects-after-transform.md)). It changes nothing for a raster picture. On a `comp` layer it does the same for the composition ([D445](decisions/D445-a-composition-may-be-drawn-where-it-lands-and-stay-whole.md)).
- **Files.** A render reads and decodes each file once, the first time a frame shows it, and draws every later frame from that. A file that is missing, or is not a PNG, JPEG, TIFF, WebP, BMP, PDF or EPS file, is an error that names the file; a file no frame shows is never read. The format is recognised by the file's first bytes, not its name.
- **Colour.** Transparency is kept where the file has it: in a TIFF, the channel its tags call alpha; in a BMP, what its header has a mask for ([D418](decisions/D418-more-still-formats.md)). Pixels are read as sRGB, and sampled bilinearly. Vector footage's colours are converted to sRGB as it is read: device grey and RGB as they are, CMYK through a built-in press profile, ICC-based colours through the file's own profile.
- **`alpha`:** how a raster picture's alpha channel is interpreted ([D513](decisions/D513-image-and-video-layers-interpret-their-alpha-channel.md)): `straight` (the default), `premultiplied` (RGB already multiplied over black, or over an opaque `#RGB` / `#RRGGBB` matte colour such as `"premultiplied #FFFFFF"`), or `ignore` (every pixel treated as opaque). It changes nothing for vector footage.
- Like any layer, an image has a transform, parent, opacity, span and time, can be a matte, and can be matted. Video files are not image layers; they are [video layers](#videos).

## Videos

A video layer plays a clip: `video` names an `.mov` or `.mp4` file, relative to the scene file, and `box` says where its frames go, as for an image ([D47](decisions/D047-video-layers-play-their-clip-in-their-own-time.md)).

```json
{"id":"sparks","video":"footage/sparks.mov","box":[1920,1080],"offset":"2s","opacity":0.8}
```

- **`fit`** and **`alpha`** are an image's (`fit`: `fill`, `contain` or `cover`; `alpha`: `straight`, `premultiplied [#RGB|#RRGGBB]` or `ignore`, [D513](decisions/D513-image-and-video-layers-interpret-their-alpha-channel.md)), with the proportions of the clip's frames. `"video": null` is a video layer with no file yet, which draws nothing, as an image's `null` does.

- **Time.** The clip plays in the layer's own time: at its own time `t`, the layer draws the frame showing `t` seconds into the clip. So `offset` starts it later and `stretch` slows it (`2`) or speeds it (`0.5`). Before the clip starts and from its end on, the layer draws nothing.
- **Codecs.** QuickTime Animation (`rle `, RGB, or ARGB with its alpha) and Photo JPEG decode everywhere. H.264 decodes on macOS through the system's decoder ([D60](decisions/D060-h-264-footage-decodes-through-the-system-decoder.md)), in the matrix and range its tags give, or BT.709 limited range for an untagged HD clip; on other platforms it is an error that says so. H.265 decodes on macOS the same way, and is an error elsewhere. A clip in HLG or PQ is shown in standard range as macOS shows it, and one stored on its side is shown upright ([D431](decisions/D431-h-265-footage-decodes-through-the-system-decoder.md)). A clip in any other codec is an error that names the file and the codec. The container is read by nakkash itself, with no system library.
- **Picture sequences.** `video` may name numbered picture files instead of a clip: the range of their numbers in brackets stands for them all, `smoke_[0001-0120].png` for `smoke_0001.png` to `smoke_0120.png` ([D426](decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md)). Each file is one frame, and `frame-rate` is how many play a second (30 unless given; a clip plays at its own). The first number's digits say how many the files' numbers have, zeros in front. The files are any of the pictures an image layer takes, but not vector footage. A frame whose file is missing is an error that names it. `cutout` and `tracks` need a clip.

  ```json
  {"id":"smoke","video":"footage/smoke_[0001-0120].png","frame-rate":24,"box":[1920,1080]}
  ```

- **Files.** A render opens each clip once and decodes frames as they are shown, keeping the last ones, so a render going forward decodes each frame once. A file no frame shows is never read.
- **`cutout`** cuts the layer's own object out of its clip, from a bake ([D85](decisions/D085-baked-results-enter-the-scene-as-requests-on-video-layers.md), [D87](decisions/D087-an-object-matte-is-its-segmentation-refined-at-its-edge.md)). `nakkash ml bake` finds the object the prompts point at, follows it through the clip and writes the matte's digest into `baked`; the render multiplies each frame's alpha by the baked alpha of the same clip frame, so the matte follows the clip through `offset`, `stretch` and `remap`. It never infers.

  ```json
  {"id":"phone","video":"footage/phone.mov","box":[1920,1080],
   "cutout":{"prompts":[{"frame":0,"box":[690,470,1210,735]}],"baked":"3f9a…"}}
  ```

  - **`prompts`** is a list of prompts, each on a `frame` of the clip (counted from 0 in the order frames show), with a `box` `[x0, y0, x1, y1]`, points to keep (`include`, `[[x, y], …]`) or points to leave out (`exclude`), all in the clip's pixels. A prompt takes a box or at least one point to keep, and no two share a frame. Every prompt conditions the whole clip.
  - **`edges`**: `refine` (the default) refines the edge with an edge matting model where it agrees with the segmentation; `hard` keeps the segmentation's mask; `soft` its probability. `band` (px either side of the edge, 12 by default) and `agree` (the IoU from which the refinement is trusted, 0.9 by default) tune `refine`.
  - **`smooth`**, `{"amount":0.6,"tolerance":0.08}`, carries the previous frame's matte along the optical flow and blends it in, by up to `amount` (0 to 1) where the two differ by little against `tolerance`. It is off unless written, since it lowers flicker by lagging.
  - **`baked`** is the digest the bake wrote. A cutout without one is an error at `cutout` that names `nakkash ml bake`, as is a digest the cache lacks. A matte baked for other prompts or settings, or another clip, is an error too: edit a prompt and bake again. A digest keeps a matte frozen: another model or nakkash version never changes it.
- **`tracks`** asks for motion tracks of objects in the clip ([D88](decisions/D088-a-track-is-baked-once-and-applied-as-keys-on-pivots.md)), each with an `id`, unique on the layer, `prompts` as a cutout's, optional `corners` of the object on the first prompted frame (`[[x, y], …]`, top left, top right, bottom right, bottom left, in clip pixels) and `anchors`, each a `frame` and the `corners` there, which correct drift. `nakkash ml bake` writes each track's `baked` digest, and `nakkash ml track` writes a baked track as keys on a pivot; a render never reads tracks. With `--corners` it writes four corner pivots too, which a `corner-pin` names by the pivot's id (`"pivots":"screen"`) to pin a layer onto the tracked object.

  ```json
  "tracks":[{"id":"screen","prompts":[{"frame":0,"box":[700,480,1200,720]}],
             "corners":[[712,488],[1190,492],[1186,716],[708,712]],
             "anchors":[{"frame":36,"corners":[[640,470],[1120,470],[1118,700],[642,702]]}]}]
  ```

  An anchor's frame is not the first prompted frame, and no two anchors share one. `cutout` and `tracks` on any layer but a video layer are errors.
- Like any layer, a video has a transform, parent, opacity, span and time, can be a matte, and can be matted. Its sound is not played yet: an `audio` layer of the same file plays it once AAC can be read.

## Audio

An audio layer plays a sound file: `audio` names a WAV, MP3, FLAC or Ogg Vorbis file, relative to the scene file. It draws nothing, so it needs no box ([D56](decisions/D056-audio-layers-mixed-at-48-khz-and-read-by-effects.md)).

```json
{"id":"music","audio":"music/theme.mp3","offset":"0.5s","span":"0.5s-12s","anim":{"volume":"0 -> 1 @0-1s"}}
```

- **Time.** It plays in its own time, as a video does: at its own time `t` it plays the sound `t` seconds into the file. `offset` starts it later, `span` trims it, and `stretch` plays it slower (`2`) or faster (`0.5`), pitch included, as tape would. Before 0 and from the file's end on it is silent.
- **Volume.** `volume` is a gain, 1 as recorded, 0 silent, up to 4 (+12 dB). It is a property like `opacity`, so a fade is keys. A `comp` layer's `volume` scales everything its composition plays, and an audio layer inside a composition plays while the `comp` layer is in its span, in the composition's time. Only `audio` and `comp` layers take a `volume`.
- **Ducking.** `"duck":"voice"` brings a sound down by 10 dB while the layer `voice` of the same list is heard, and `"duck":"line-1 line-2 12dB"` by 12 dB under either of two ([D536](decisions/D536-a-sound-ducks-under-others.md)). It is down by the first word, stays down over pauses of up to 1 s, and multiplies with `volume`. Its timing suits a voice; for anything else say it after the level, in any order: `above -24dB`, the level from which the other sound counts (-40 dB), `attack 0s`, how long it takes to come down (0.2 s), `hold 0s`, the longest pause it stays down over (1 s), and `release 0.15s`, how long it takes to come back (0.6 s), as in `"duck":"kick 6dB attack 0s hold 0s release 0.15s"`. An `audio` or `comp` layer ducks, under `audio` or `comp` layers:

```json
{"id":"music","audio":"music/theme.mp3","volume":0.6,"duck":"voice"},
{"id":"voice","audio":"voice/intro.wav","offset":"1s"}
```

- **Muting.** A `hidden` audio or `comp` layer is silent.
- **What it is not.** An audio layer has no effects and no matte, and is no layer's matte: it draws nothing.
- **Drawn.** `audio-spectrum` and `audio-waveform` effects on other layers draw its sound, or a composition's through its `comp` layer (see effects).
- **Followed.** A track written `@level <id>` follows its level (see property tracks).
- **The mix.** Every audible layer is mixed into one stereo track at 48 kHz. Files are read by their first bytes, not their names, folded down to stereo, and resampled. Volume moves smoothly between keys, and layers are summed without a limiter. `nakkash render scene.json --out mix.wav` writes the mix, and says when it goes above full scale; a video of the scene holds the mix as its sound (AAC in MP4, PCM in MOV).

## Animation, at three levels of detail

All three levels compile to the same thing inside the engine: a **track** of keys for each property. Use the simplest level that does the job.

**1. Behaviours.** These say what happens in a few words:

```json
"in":"fade-up 60px 12f ease-out @15f stagger 6f"
```

**2. Property tracks.** These animate one property, in the `anim` object. The string form goes from A to B:

```json
"anim":{"x":"0 -> 200 @0-30f ease-out"}
```

The range after `@` takes `f` (frames) or `s` (seconds). The curve is optional and defaults to `linear`. Values outside the property's range are rejected.

The string form may chain values, which split the span evenly; each step takes the curve. A value between the first and the last may say where it falls, as a percentage of the span, and the others share what is left:

```json
"anim":{"x":"0 -> 200 -> 150 @0-30f out-quad","y":"0 -> 80@25% -> 40 -> 0 @0-1s"}
```

A value may be written against the property's resting value on its layer or item: `rest`, `rest+<value>`, `rest-<value>` (a value of the property's type, such as `rest+0,-40` for a point) or `rest*<factor>`. It works on numbers and points, in the string form and in key lists, and resolves against the rest after layout, so a move written from `rest` follows the layer when `at`, its parent or its text changes:

```json
"anim":{"y":"rest+60 -> rest @0-12f out-cubic","scale":"rest*0.8 -> rest @0-12f"}
```

A relative value is not range-checked when the scene is read, since the rest may be known only once text is measured; the property's range clamps it when it is drawn.

**Following a sound.** In place of the time range, `@level <id>` makes the track follow the level of a sound: the `audio` layer, or the `comp` layer for its composition's sound, that `<id>` names in the same list. It goes from the first value at silence to the second at full level:

```json
"anim":{"scale":"rest -> rest*1.25 @level music 30-150Hz smooth 0.06s out-quad"}
```

- **The level** at a frame is the sound over a frame's window centred on it, as the mix plays it there, volume and fades included. Without a band it is the RMS level, scaled so a full-scale sine reaches 1. With a band (`<low>-<high>Hz`) it is the loudest part of the spectrum within the band, as a spectrum's bands are measured. Above 1 it counts as 1.
- **`smooth <time>`** lets the level rise and fall towards each frame's with that time constant (a one-pole filter run from the list's first frame), so it does not flicker. It is 0 by default.
- **The curve** shapes the level: `out-quad` lifts quiet passages, `in-quad` keeps only the peaks.
- A track that listens takes two values, which may be written against the rest, on a number, a point or a colour. `volume` cannot listen, since its own sound would change what it hears.
- The engine measures each level once, one a frame of the list's clock, and keys the track every frame, linear between, so any frame evaluates alone.

**3. Keyframes.** These give exact values at exact times, as a list of `[time, value]` or `[time, value, curve]`:

```json
"anim":{"rotate":[[0,-10],["1s",0,"cubic(.2,0,0,1)"],["2s",5]]}
```

A value is written in its property's type: `0.5`, `[540, 960]` or `"#FFE000"`. A key can also be an object, which bends the path of a point that moves in space (`position`, `anchor`):

```json
"anim":{"position":[{"t":0,"v":[540,1800],"curve":"ease-out","path":[[0,-200],[-120,0]]},{"t":"1s","v":[540,960]}]}
```

`path` holds two offsets: the handle leaving this key, from its value, and the handle arriving at the next key, from that key's value. Without it the path is straight. Between two keys at the same point the handles bend nothing: the point holds there, whatever the curve ([D233](decisions/D233-a-point-keyed-twice-at-one-place-holds-there.md)). A point that moves in space takes one curve, which times the whole move along the path; a point that does not (`scale`) can take one curve per component, `["ease-out","linear"]`.

A text layer's words take a key list too, of held words (see **Keyed words** under Text). A bare time is frames; a string such as `"1s"` carries its unit. A key may fall before the layer's own zero (`-6` or `"-0.2s"`). Keys go in time order. The curve on a key leads to the next key. The last key's curve is unused. Before its first key a property holds the first value, and after its last key the last value.

**Repeating.** A track holds its end values past its keys, unless it repeats ([D149](decisions/D149-a-track-may-repeat-its-keys-lap-after-lap.md)). The string form ends in `repeat <how>`; a key list becomes `{"keys":[...],"repeat":...}`:

```json
"anim":{"rotate":"0 -> 360 @0-4s linear repeat cycle",
        "y":"rest -> rest-12 @0-1s in-out-sine repeat ping-pong",
        "x":{"keys":[[0,0],["1s",40]],"repeat":"continue"},
        "opacity":{"keys":[["1s",1,"hold"],["1.2s",0.2,"hold"],["1.4s",1]],"repeat":{"after":"cycle","before":"cycle","count":3}}}
```

- A lap is as long as the keys span, from the first key to the last. `cycle` plays the keys again from the first, `ping-pong` backwards and then forwards again, `continue` again from where the last lap ended, adding the keys' change (last value less first) each lap, so a turn or a drift goes on; `hold` is what a track does without `repeat`.
- A name repeats after the last key. The object form says each side, `after` and `before` (both `hold` when left out), and `count`, how many laps each way, past which the track holds where the last lap ends.
- The keys must span some time. `continue` adds values, so it takes a number or a point.
- A moment of motion blur does not cross a `cycle`'s jump back to its first key; it crosses into a lap that runs on without a jump, as `ping-pong` and `continue` do. A running total (a particle `rate`) goes on lap after lap too.

We store the highest level that fits. A delay or a stagger therefore stays a single value, and changing it is a single edit.

### Curves

A curve is a cubic bézier, as in CSS, a family's curve, steps, or `hold`. The names are shortcuts from one table:

| Name | What it does |
|---|---|
| `linear` | Constant speed. |
| `hold` | Keeps the start value, then jumps to the end value at the end. |
| `ease` | Starts and ends gently. |
| `ease-in` | Starts slowly. |
| `ease-out` | Ends slowly. |
| `ease-in-out` | Starts and ends slowly. |

`cubic(x1,y1,x2,y2)` sets the curve exactly, for example `cubic(.2,0,0,1)`. The x values must be between 0 and 1, so time only moves forward. The y values may go outside 0 to 1, which makes the value overshoot (`cubic(.3,1.6,.5,1)`) or wind up first.

`speed(out,out-reach,in,in-reach)` sets the speed leaving the key and arriving at the next, in the value's units per second (pixels per second along the path for a moving point), each with how far into the span its handle reaches, 0 to 1. `speed(0,.33,0,.33)` eases in and out over a third of the span on each side. Unlike `cubic`, it can hold a span whose two keys are equal, where the value leaves and comes back. A speed below 0, or one that covers more than the path within its reach, carries a moving point past an end of its path and back ([D519](decisions/D519-a-speed-may-carry-a-point-past-its-path.md)).

**Families.** `<shape>-<family>` names one of the classic curves, such as `out-expo` or `in-out-quint`. Each starts at exactly 0 and ends at exactly 1, and is evaluated exactly at every frame.

- **Shapes** run a family's curve `f` four ways:
  - `in` starts slowly;
  - `out` ends slowly (`1 - f(1 - t)`);
  - `in-out` does `in` over the first half and `out` over the second;
  - `out-in` does the reverse.
- **Families:**

  | Family | Curve |
  |---|---|
  | `quad`, `cubic`, `quart`, `quint` | Powers 2 to 5 of time. |
  | `sine` | A quarter of a cosine. |
  | `circ` | A quarter circle. |
  | `expo` | Exponential, `(2^(10t) - 1) / 1023`. |
  | `back` | Winds up before it goes, or overshoots on the way out. |
  | `elastic` | Swings past the end and settles, like a spring. |
  | `bounce` | Bounces up to the end four times. |

- **Parameters:**
  - Any power: `in-out(2.5)`.
  - Back's overshoot: `out-back(2)`; 1.70158 by default, about 10%.
  - Elastic's amplitude (at least 1) and period (above 0, at most 2): `out-elastic(1.2,.4)`; `1` and `.3` by default.
- **Overshoot:** back and elastic go past the end value as a `cubic` with `y` beyond 1 does. A moving point carries on along the path's direction, and a property's range still clamps the value.

**Springs.** `spring(bounce)` moves like a spring released from rest that settles on the end value.
- **Bounce** lies between -1 and 1. At 0 the spring settles as fast as it can without overshooting. Above 0 it overshoots and rings: `spring(.5)` overshoots by about 16%. Below 0 it creeps in more slowly.
- **Perceived duration:** `spring(bounce,perceived)` sets how long the move feels, as a time such as `10f` or `.5s`; 0.5 s by default. It is one period of the spring without damping.
- **Timing:** in a key span the spring is scaled to fit the span. A behaviour that gives no duration lasts until the spring comes to rest, within 1/2000 of the change: `pop spring(.4,10f)`.
- **Exact:** the rest time is solved exactly, and the end meets the key.

**Steps.** `steps(n)` moves in `n` equal steps, jumping at the end of each, and reaches the end value at the next key. `steps(n,start)` jumps at the start of each. At the key itself a property is always that key's value. `hold` is `steps(1)`.

### Presets

A preset is data: a list of properties and where each starts. The behaviour then animates each one from its start to its resting value. These are built in (`crates/nakkash-format/src/presets.json`):

| Preset | Starts from |
|---|---|
| `fade` | opacity 0 |
| `fade-up` | opacity 0, moved down by the distance, so it rises into place |
| `fade-down` | opacity 0, moved up by the distance |
| `fade-left` | opacity 0, moved right by the distance |
| `fade-right` | opacity 0, moved left by the distance |
| `pop` | opacity 0, scale 0.6 |
| `spin-in` | opacity 0, rotated -90 degrees |
| `rise` | moved down by the distance, already opaque |
| `slam` | scale 1.6, already opaque |
| `push-up` | moved down by the canvas's height; as `out`, it leaves at the top |
| `push-down` | moved up by the canvas's height |
| `push-left` | moved right by the canvas's width |
| `push-right` | moved left by the canvas's width |
| `swing-in` | turned 35° about x and -20° about y, scale 0.9; a 3D layer only |

A start is a number, `"+d"` (the resting value plus the behaviour's distance) or `"-d"` (minus it), or the canvas's size: `"+h"` and `"-h"` move by the height of the canvas the layer sits on (its composition's), `"+w"` and `"-w"` by its width. A push between two beats is one `out` and one `in` at the same moment with the same curve, on the pivot that carries each beat: `{"id":"offer","pivot":true,"span":"0s-2s","out":"push-up 12f in-out-cubic"}` and `{"id":"end","pivot":true,"span":"1.6s-4s","in":"push-up 12f in-out-cubic"}`. A preset that moves a depth row, such as `swing-in`, needs `"3d":true` on the layer. A scene adds presets, or overrides a built-in one by reusing its name, with a `presets` key:

```json
"presets":{"drop":{"opacity":0,"y":"-d","scale":0.8}},
"layers":[{"id":"title","text":"Hi","in":"drop 80px 12f ease-out"}]
```

### Exits

`out` is an exit, the mirror of `in`: `"out":"fade-down 12f"` plays the preset so the layer reaches its pose on the last frame it shows: the last of its span, or of its composition when it has no span ([D72](decisions/D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md)).

- **The pose:** a start relative to the rest is mirrored and an absolute one kept, so a layer leaves the way its entrance arrives: `fade-up` rises into place and rises out, `pop` grows in and shrinks out.
- **When:** the exit ends on that frame, in the layer's own time like its keys, so a push is wholly off the canvas, and a fade wholly clear, on the frame before the layer goes. `@6f` ends it 6 frames earlier. The curve runs from the rest to the pose, so `ease-in` leaves slowly and speeds away.
- **With an entrance:** `in` and `out` may move the same property when the exit starts once the entrance has ended; otherwise the file is rejected at `out`.
- **Not yet:** an exit of the parts of a text (`fade word`), and an exit on a layer that runs backwards (a negative `stretch`), are rejected.

```json
{"id":"offer","text":"Free for a week","span":"2s-4s","in":"fade-up 10f out-expo","out":"fade-up 8f ease-in"}
```

### One writer per property

If `in` or `out` already animates a property, `anim` may not also animate it: the file is rejected, naming the property and the preset. There are two ways out. For `in`, move the entrance into `anim`: set `in=none` and write the preset as `anim` tracks, one per property it sets; the error message gives that edit for the layer, computed from the preset, the layer's `at` and the scene size (custom curves are shown to two decimals). Or define a scene preset under `presets` that leaves the property out. For example `"in":"fade 10f"` with `"anim":{"opacity":"0 -> 1 @0-12f"}` is an error; `anim` on `rotate` is fine.

## Repeats

A `repeater` shape item draws the items listed before it again, as copies, each moved by its `position` and, with a `stagger`, later in time ([D67](decisions/D067-a-repeater-copies-the-items-above-it-as-groups.md), [D108](decisions/D108-a-repeater-copies-may-take-turns-in-time.md); see [Shapes](#shapes-masks-effects-and-compositions)). The five cards above are one layer, not five. A track repeats its own keys with `repeat` ([D149](decisions/D149-a-track-may-repeat-its-keys-lap-after-lap.md); see [Animation](#animation-at-three-levels-of-detail)). There is no `repeat` layer key, no `data` key that fills copies from rows, and no addresses for single copies: a variant per row of data is made by [`nakkash batch`](edits-and-checks.md#batches-of-variants) or `nakkash vary --axis rows=<file>`.

## Layout

Layers are placed by `at` (or `position`) and their parents; there is no `layout` key. Rows, columns and grids (`row gap 40`, `grid 3 gap 24`) are designed but not built yet.

## Text

A text layer sets its words (`text`, where `\n` ends a paragraph) from font assets ([D33](decisions/D033-text-is-shaped-from-font-assets.md)). `fonts` at the top of the scene lists font files, folders and locks, relative to the scene file; Inter ships built in as the family `Inter Variable`. `font` names a family or a PostScript name, a size and a weight: `"Inter Variable 96 700"` or `"Lato-Black 55"`. A font the scene does not have is an error that lists the faces there are, never a silent fallback.

```json
"fonts":["fonts/lato"],
"layers":[{"id":"title","text":"Keep\nyour life\nsimple","font":"Lato-Black 55","fill":"#FFFFFF",
  "style":{"caps":"all","align":"center","stroke":"#8F8F8F","stroke-width":2,"leading":66},
  "runs":[{"range":[0,4],"fill":"#FFE000"}]}]
```

- **`style`** sets character and paragraph keys for the whole text, and the keys of the text level, which only the whole text has. `font` and `fill` stay layer keys.
- **`runs`** override character keys over `range`, `[start, end]` in characters; a later run wins where runs overlap.
- **`paragraphs`** holds one object of paragraph keys per paragraph, in order.
- **`box`** makes box text, which wraps inside the box: `[w, h]` from the layer's origin, or `[x, y, w, h]` from the box's top-left corner in the layer's own coordinates, as imported box text keeps it. The first line's baseline sits below the box's top by the height of its font's lowercase `d` (the top of its outline, in whole thousandths of an em) at the size written, as the original sets it: the largest of the first line's styles, half of faux bold's added space more for a faux bold style, and the line's ascent, with vertical scale applied, for a font whose `d` is missing or shorter than 0.3 of its ascent. So the first line's ascenders touch the top and its capitals and accents may rise above it ([evidence](aep-evidence.md#box-texts-first-baseline)). Without it the text is point text: each paragraph is one line, aligned about the origin, and the origin is where the first line's baseline starts.
- **`fit`** keeps longer words inside the size the text was laid out for, as when a slot replaces them ([D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md)). A text never grows, and a text that fits is set exactly as written.
  - `"shrink <w>x<h>"`, on point text: when the lines are wider than `w` or taller than `h`, every size in the text scales down by the largest factor that makes them fit: each `font` size, `leading` in px, `baseline`, `stroke-width`, the indents and the paragraph spacing (tracking is in thousandths of an em, so it follows). The scaled lines keep the vertical middle of the lines as written, from the first line's ascent to the last line's descent, and still align about the origin.
  - `"wrap <w>x<h>"`, on point text: the lines break at `w`, as box text's do, each still aligned about the origin as point text is, and the first baseline stays at the origin. When the wrapped lines are taller than `h`, the text shrinks as above, breaking again at `w`, and keeps its top.
  - `"shrink"`, on box text: when the wrapped lines are taller or wider than the box, the text shrinks as above until they fit, still wrapping at the box's width. Their height is measured from the box's top to the last line's descent, the space the box gives them, since capitals and accents may rise above the top.

  `w` and `h` are numbers of px above zero, written as `rect` writes its size (`600x300`, decimals allowed). The factor is found by trying the real layout, since line breaks and kerning do not follow the size exactly, and comes within 0.1 % of the largest that fits. `check`, text animators and everything else that reads the lines see them fitted. A size on box text, a bare `shrink` on point text, or a text `fit` on a layer that is not text, is an error at `fit`.

- **Keyed words.** `anim.text` changes the words over time ([D92](decisions/D092-a-text-layer-words-may-be-keyed.md)): a key list, each key `[time, words]` or `{"t":time,"v":words}`, in the layer's own time like any key. Each key's words hold from its time to the next key, and the first key's before it; nothing moves between keys, so a key takes no curve but `hold` and no `path`. Words may follow a text slot, `[0, "$title"]`.

  ```json
  {"id":"count","text":"10","font":"Inter Variable 160 700","at":"center center",
   "anim":{"text":[[0,"3"],["1s","2"],["2s","1"],["3s","Go"]]}}
  ```

  - A key's words are set in the layer's style: its `font`, `fill` and `style`, with every paragraph in the first paragraph's keys. `runs` and `paragraphs` count the characters and paragraphs of the layer's own `text`, so they style only those words.
  - Each key's words are laid out on their own, once, when the scene is read; keys of the same words share one layout. The layer's own `text` still sets its box, where `anchor` rests and what `at` centres, so a centred count stays where the layer was placed while its words change; what each frame draws, and what `check` measures, are the words shown then.
  - Animators and `in` presets on the text's parts count the parts of the words shown at each frame: a `range` by `char` spans the characters there are then, and a `parts` selector's items choose those parts in reading order.
  - With `fit`, the layer's own words and every key's are set at one scale, the smallest any of them would take alone, so the size does not change from key to key.

The layer's box is the box its lines cover, which for point text starts above and maybe left of the origin; `anchor` rests at its centre, so `at` centres the text. The keys are listed once, in `crates/nakkash-format/src/text.rs`; this table mirrors that list, and a test checks it.

| Style key | Level | Accepts |
|---|---|---|
| `font` | character | `<family or PostScript name> <size> [<weight>]`, e.g. `Lato-Black 55` |
| `italic` | character | `true` or `false` |
| `fill` | character | a colour, e.g. `#FFFFFF` or `[1, 1, 1, 1]` |
| `stroke` | character | a colour, e.g. `#8F8F8F` |
| `stroke-width` | character | a number of px, at least 0 |
| `stroke-join` | character | `miter`, `round` or `bevel` |
| `stroke-space` | character | `layer`, `screen` or `canvas` |
| `stroke-dash` | character | a list of px, e.g. `[12, 6]` |
| `stroke-cap` | character | `butt`, `round` or `square` |
| `paint` | character | `fill-over` or `stroke-over` |
| `tracking` | character | a number, in thousandths of an em |
| `kerning` | character | `font`, `none` or `optical` |
| `optical-pairs` | character | pairs of characters and their kerns, in thousandths of an em, e.g. `{"AT": -80}` |
| `horizontal-scale` | character | a number above 0, e.g. `0.93` |
| `vertical-scale` | character | a number above 0, e.g. `1.04` |
| `leading` | character | `auto` or a number of px |
| `baseline` | character | a number of px |
| `caps` | character | `normal`, `small`, `all` or `all-small` |
| `script` | character | `normal`, `superscript` or `subscript` |
| `faux-bold` | character | `true` or `false` |
| `faux-italic` | character | `true`, `false` or an angle from 0 to 45, e.g. `11` |
| `outlines` | character | `font`, `cff` or `truetype` |
| `missing-glyphs` | character | `error` or `box` |
| `lang` | character | a language tag such as `tr` or `pt-BR` |
| `align` | paragraph | `left`, `right`, `center`, `justify-left`, `justify-right`, `justify-center` or `justify-all` |
| `indent-first` | paragraph | a number of px |
| `indent-start` | paragraph | a number of px |
| `indent-end` | paragraph | a number of px |
| `space-before` | paragraph | a number of px |
| `space-after` | paragraph | a number of px |
| `auto-leading` | paragraph | a number, at least 0 |
| `composer` | paragraph | `latin` or `multi-script` |
| `anchor-by` | text | `char`, `word`, `line` or `all` |
| `anchor-align` | text | `[x, y]`, fractions, e.g. `[0, -0.3]` |
| `path` | text | the id of one of the layer's masks, e.g. `"arc"` |
| `path-reverse` | text | `true` or `false` |
| `path-perpendicular` | text | `true` or `false` |
| `path-force-align` | text | `true` or `false` |
| `path-margins` | text | `[first, last]` in px, e.g. `[20, 0]` |
| `paint-across` | text | `each`, `fills-over` or `strokes-over` |
| `box` | text | an object, e.g. `{"around":"line","pad":[24,8],"round":12,"fill":"#101418"}` |
| `gradient` | text | an object, e.g. `{"stops":["#FF5A36","#7A2BFF"],"angle":90,"around":"line"}` |

`horizontal-scale` sets the characters wider (above 1) or narrower than the font draws them: each advance, the tracking after it and the glyph scale across by it, so a line of `horizontal-scale` 0.93 is 93 % as long. `vertical-scale` draws the glyphs taller or shorter, up from their baseline; a line's ascent grows with its tallest glyphs, while the spacing from one baseline to the next stays. When a line mixes runs, its leading is the largest run leading shown on the line, unscaled.

`script` sets characters as `superscript` or `subscript` (default `normal`): both scale the glyph size and tracking by 0.583, and shift glyphs by `+0.333` (`superscript`) or `-0.333` (`subscript`) of the unscaled font size while leaving line leading and a box's first baseline below top at the unscaled size ([D216](decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md)).

`faux-bold` thickens the glyphs and adds 30 thousandths of an em after each character, the space the project files' own layouts give it.

`kerning` `font` (the default) spaces each pair of characters by the font's kerning, and on lines ending at a paragraph break (or explicit line separator, except full-width justified lines) also kerns the closing glyph against the font's space glyph ([D435](decisions/D435-a-paragraph-ends-kerned-with-its-break.md), [D524](decisions/D524-paragraph-end-glyphs-kern-against-space.md)), `none` advances each character by its own width, and `optical` spaces each pair by the two glyphs' shapes, leaving the font's pairs out ([D176](decisions/D176-optical-kerning-from-glyph-profiles.md), [D216](decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md), [D525](decisions/D525-optical-kerning-overhang-cap-case-targets-and-small-size-lift.md)): the horizontal space between them is measured in 32 bands from the baseline to the capital height, each band capped at 0.4 em, taking only bands where both glyphs have ink via a shifted Log-Sum-Exp soft minimum (`0.025` em temperature); the pair then moves halfway (0.5) from that gap toward a target interpolated between `0.88 ×` the face's `oo` gap and `0.94 ×` its `OO` gap (0.12 em when the face has neither)—capitals and tall numerals taking the upper tier, lowercase x-height glyphs taking the lower tier, lowercase ascenders blending at `0.35`, and punctuation inheriting its partner's tier (falling back to mean inked height when neither has a tier)—plus `(1 / max(size, 6) - 1 / 72)` em clearance lift below `72` px. Characters without ink (such as spaces), pairs with no overlapping inked bands, zero-width glyphs, and characters missing from the face keep their own advance. `optical-pairs` gives the kern of a pair outright, in thousandths of an em, by its two characters as they are drawn (capitals under `caps` `all`), spaces included: an import writes the ones its project stores ([D433](decisions/D433-an-import-keeps-the-optical-kerns-its-project-stores.md)). Pairs it does not name are measured as before, so changed words are spaced by both.

`paint-across` stacks fills and strokes across characters. With `each`, the default, every character draws its two paints in its own `paint` order over the characters before it, so a wide stroke can cover a neighbour's fill. `fills-over` draws every stroke and then every fill, so no stroke covers a fill; `strokes-over` draws every fill and then every stroke.

`box` draws a box behind the text, each `line`, each `word` or each `char` (`around`, the whole `text` by default), so a label's background needs no layer of its own and follows its words as they change ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)). It goes from the font's ascent to its descent and `pad` px past that, `[across, down]`, less where the pad is below 0; `round` is the radius of its corners. `fill` colours it, and `stroke`, `stroke-width` px wide and centred on its edge, outlines it; each is clear by default. The layer's box takes the boxes in. An animator moves the letters and leaves their boxes, and a text along a `path` has none. `matrix`, `[a, b, c, d]`, slants, turns and sizes each box about its own middle, across by `a` and `b` and down by `c` and `d` as in an SVG transform; `[1, 0, 0, 1]` is at rest ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)).

```json
{"id":"label","at":"center","text":"New in July","font":"Inter-Bold 64","fill":"#FFFFFF","style":{"box":{"around":"line","pad":[28,10],"round":16,"fill":"#5B2BFF"}}}
```

`gradient` paints the letters with a gradient in place of their fill, or with `"of":"stroke"` of their stroke, which must not be clear; `"of":"box"` paints the inside of the text's `box` instead, whatever its `fill`. Its `stops` are colours, spread evenly or each written `[offset, colour]`. It is laid anew over the box of the text, each `line`, each `word` or each `char` (`around`), `pad` px past it, and runs at `angle` degrees clockwise from left to right, so 90 goes down; in a box that is not square a slanted one runs from corner to corner as it would in a square one. `scale` makes it longer than the box, or shorter. Letters that an animator moves, or `baseline` raises, take their colours along.

`stroke-join` is the shape of the stroke at the corners of the glyphs: `miter`, the default, is sharp and cut off where it would reach far, `round` and `bevel` are as in a shape. `stroke-space` says what the stroke's lengths are measured in: the `layer`'s own px, the default; px of the frame at any scale or distance (`screen`); or, for a 3D layer, px of the composition it sits in at any distance (`canvas`, [D481](decisions/D481-a-stroke-may-be-measured-on-its-canvas.md)).

`stroke-dash` breaks the stroke of the glyphs into dashes: its lengths are those of a dash, the gap after it, the next dash and so on, in px, and start anew at the first point of each outline. `stroke-cap` is the shape of the ends of a dash; with `round` a dash of 0 px is a dot. A `box` takes both for its own edge, which starts at its top left corner and goes clockwise ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)).

`path` sets the text along the outline of one of its layer's masks, named by its `id`, instead of on straight lines ([D302](decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md)). The mask still cuts by its `mode`, so a guide is usually `"mode": "none"`. Each character's middle goes as far along the outline, by arc length, as it is along its line from the line's alignment point; that point goes to the first margin (left), the last (right) or halfway between them (centred), the margins being `path-margins` px in from the outline's start and end. The baseline lies on the outline, each character turned square to it, or upright with `path-perpendicular` `false`. Past the ends of an open outline the characters go on straight; round a closed one they wrap. `path-reverse` runs the text from the outline's end back to its start, on its other side, and `path-force-align` spreads the characters so the first starts at the first margin and the last ends at the last. An animator's move across slides a character along the outline and its move down lifts it off it. The outline animates with its mask.

`missing-glyphs` says what becomes of a character the font has no glyph for: `error` (the default) refuses the text and names the character, and `box` draws the sign the font has for a missing glyph, mostly a box, as wide as the font makes it ([D417](decisions/D417-a-text-may-draw-boxes-for-characters-its-font-lacks.md)).

`lang` says what language the words are in. Capitals follow it: with `caps` `all`, Turkish and Azerbaijani (`tr`, `az`) keep the dot on i, so `ücretsiz` is set `ÜCRETSİZ`, where the default makes `ÜCRETSIZ`. The shaper also uses the font's local forms for the language, such as the Turkish forms that keep `fi` apart. Korean (`ko`) wraps at its spaces only, where its words may else be cut between any two syllables. Without it, text is cased and shaped as no particular language.

`composer` selects which text layout composer aligns unwrapped point lines ([D523](decisions/D523-multi-script-composer-point-lines-align-less-twice-trailing-tracking.md)): `latin` (the default) aligns on the line's full advance less the tracking after its last character, while `multi-script` aligns on the full advance less twice that tracking. Box text and wrapped lines are unaffected.

### Text animators

`animate` on a text layer lists animators. An animator's key holds its selectors, and its other keys are what it applies: each part of the text takes those values scaled by how much the selectors choose it. An animator with no selectors (`"animator":[]`) chooses every part at 1 ([D172](decisions/D172-text-layers-collapse-their-effects-and-repeat-tile-grows-their-ink-box.md)). An animator applies only the properties it sets or animates.

```json
"animate":[{"animator":[{"range":"line","anim":{"offset":[{"t":"0.48s","v":0},{"t":"2.76s","v":1,"curve":"ease-out"}]}}],"position":[0,75],"opacity":0}]
```

Above, every line starts 75 px low and invisible. As `offset` moves the range off the lines, from the first line to the last, each line rises and fades in.

- **Selectors.** `range` counts characters (`char`), characters other than spaces (`char-no-space`), `word`s or `line`s; its key holds which. `start`, `end` and `offset` are fractions of the parts, from 0 (before the first) to 1 (after the last). `amount` scales the choice, and a negative amount reverses the animator. With the `square` shape, a part is chosen by how much of it the range covers, and `smooth` 0 makes that all or nothing, decided by the part's middle. The other shapes are read at each part's middle: `ramp-up` rises across the range and stays chosen after it, `ramp-down` is the reverse, and `triangle`, `round` and `smooth` rise and fall inside it. `ease-low` and `ease-high`, from -1 to 1, bend the choice a shape gives, before `amount`: it follows a cubic from 0 to 1 whose first handle lies `ease-low` along the bottom (or, negative, up the start) and whose second lies `ease-high` back along the top (or, negative, down the end). Above 0 the choice leaves 0 or nears 1 more slowly, below 0 more quickly ([D63](decisions/D063-a-range-selector-eases-its-choice-by-a-cubic.md)). `mode` combines a selector with the ones before it. With `units` `index`, `start`, `end` and `offset` count parts instead: 0 is before the first, 1 after the first, `n` after the last of `n`, and fractions of a part cover part of it, so an `offset` of 2 moves the range two parts on.
- **Each part its own amount.** A `parts` selector holds one `part` item per part it counts by `by`, in reading order; each item's key is how strongly its part is chosen, from -1 to 1, and may be animated. Two numbers choose it across and down apart: `position`, `anchor` and `scale` take each axis its own amount, and the animator's other values the first. A part past the last item is not chosen. It combines with the selectors before it by `mode`, as `range` does. An import writes one where the original computed each part's choice by an expression ([D64](decisions/D064-a-selector-may-choose-each-part-by-its-own-amount.md)).

  ```json
  {"parts":[{"part":1},{"part":0,"anim":{"amount":"0 -> 1 @0-1s"}}],"by":"word"}
  ```

- **What applies.** `position`, `rotate`, `rotate-x`, `rotate-y`, `skew` and `skew-axis` add. `scale` moves from 1 toward the animator's value and multiplies across animators. `opacity`, `fill-opacity` and `stroke-opacity` start at 1 and move from the part's current value toward each animator's value in order (clamped to 0 to 1), so a later animator can reveal a part an earlier one hid ([D510](decisions/D510-text-animator-opacities-blend-sequentially-from-current-value.md)); `fill-opacity` and `stroke-opacity` fade only the fill or only the stroke, and a `fill` or `stroke` colour leaves that fade as it is. `fill`, `stroke` and `stroke-width` move from the part's own toward the animator's. `tracking` adds space beside each chosen part, where the animator's `track` says: after it (`after`, the default), half towards each neighbour it has on its line (`around`: nothing goes beyond a line's ends, so its first part stays and a centred line keeps its middle), or before it (`before`), in thousandths of an em of the part's size or, with `tracking-units: px`, in px; the parts after it on its line move along, keeping the line's alignment. An animator with `line-anchor` holds the space its own `tracking` adds at that fraction of the line's growth instead, whatever the paragraph's alignment: 0 keeps the line's start in place, 0.5 its middle, 1 its end ([D174](decisions/D174-a-text-animator-holds-its-tracking-at-its-line-anchor.md)). `line-spacing` (`[x, y]`, px; splits into `line-spacing-x`, `line-spacing-y`) shifts each line after the first cumulatively by the line's chosen spacing ([D241](decisions/D241-animator-line-spacing-shifts-subsequent-lines.md)). `rotate-x` and `rotate-y` pitch and yaw each chosen part about its own anchor in 3D ([D276](decisions/D276-text-animator-rotate-x-and-rotate-y-turn-glyphs-in-3d.md)). `blur` adds up, across and down apart (`blur-x`, `blur-y`), and blurs each part in a buffer of its own, by the `blurriness` the `gaussian-blur` effect takes.
- **Each part's anchor** is the middle of its baseline, moved by the animator's `anchor`; parts scale, slant and turn about it, in that order. `skew` slants a part by that many degrees along the direction `skew-axis` degrees clockwise from across ([D520](decisions/D520-the-skew-axis-of-a-group-and-of-letters-stays-clockwise.md)): with an axis of 0, a positive skew leans its top forward, as an italic does. The skew is held within -85 and 85 degrees. The text's `anchor-by` style key gives every character the anchor of its word, its line or the whole text instead of its own (a space keeps its own under `word`), and `anchor-align` moves every anchor across by fractions of its part's width and down by fractions of its font's size: `[-0.5, 0]` is the start of the part's baseline, `[0, -0.3]` 30 % of the size above it. An animator with `about` set to `word`, `line` or `all` turns, scales and slants the parts it chooses about the anchor of that instead, as one and after what other animators do to each part alone ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)).
- **Depth (per-character 3D).** On a 3D layer, `z` moves each chosen part that many px in depth, away from the viewer as it grows, and adds as `position` does. A part off the layer's plane is a plane of its own, parallel to the layer's, seen through the composition's camera: it shows where the camera sees it through the layer's plane, scaled about the point of that plane in line with the camera, so a part moved towards the camera grows and one moved away shrinks. The layer's masks and effects apply to it there, and the layer is ordered among 3D layers by its own plane. A part at or beyond the camera is not drawn. A flat layer's animator may not set `z` ([D114](decisions/D114-a-text-animator-moves-parts-in-depth-under-the-camera.md)). Below, every letter comes from 400 px nearer the camera and leaves to 400 px beyond the layer:

  ```json
  {"id":"stomp","3d":true,"at":"960 540","text":"STOMP","font":"Inter Variable 100 800","animate":[{"animator":[{"range":"char","anim":{"amount":"1 -> -1 @0-10f"}}],"z":-400}]}
  ```

- **Changed characters.** `char-value` and `char-offset` change which character each chosen part shows ([D146](decisions/D146-a-text-animator-may-change-the-characters-it-chooses.md)). `char-value` turns a character into that code point, a part-chosen one that far of the way from its own code point towards it, rounded, and leaves one chosen negatively as it is, as `fill` does; `char-offset` moves it along by that many code points, scaled by the choice and rounded. With `char-range: case-and-digits` (the default) an offset comes round within the character's group (capitals, small letters, digits, each run of ASCII symbols, Hebrew letters, hiragana, katakana, Hangul syllables) and leaves a character of no group, such as a space, as it is; with `unicode` it runs anywhere. Animators change the character in their order, each from what the ones before left. The layout stays: the new glyph sits at the start, the middle or the end of the room the old one took (`char-align` `left`, `center`, `right`), or takes its own advance and moves the rest of its line along (`kerning`). A character the font has no glyph for, or a code point that is no character, is not drawn. Below, each letter of a word scrambles through 19 letters of its case as the range sweeps:

  ```json
  "animate":[{"animator":[{"range":"char","anim":{"start":"0 -> 1 @0-20f"}}],"char-offset":19}]
  ```

- **Wiggly selector.** A `wiggly` selector chooses each part by a smooth noise between `min` and `max` that wanders `wiggles` times a second; `correlation` 1 moves every part together, 0 each on its own. `time-phase` and `space-phase` move the wandering along time and across the parts, 360 degrees to one wiggle or, at a correlation of 0, one part; `seed` picks another wandering, and `lock: together` chooses a part across and down alike. Its `mode` is `intersect` unless set, so it varies what the selectors before it chose. The same frame always chooses the same.
- **Random order.** A `range` with `order: random` runs over the parts in the shuffle `seed` picks, the same shuffle an animator's `random` order of that seed takes: a range over its first three parts chooses the three that animator sends first. The shuffle runs over the parts of the range's `by` count: a line break never takes a place, a space takes one under `char` and none under `char-no-space`, and words and lines are shuffled whole. It is fixed by the seed and the count, so another count gives another order, and `-0` is the seed `0`. It is nakkash's own shuffle, not the reference renderer's randomize order, whose generator is not known: an imported title shuffles its letters as evenly, but not into the same order ([D163](decisions/D163-a-random-range-order-is-nakkash-own-seeded-shuffle.md)).
- **Stagger.** With `stagger` above 0, the parts counted by `by` take turns: each part sees the animator, its selectors included, as it was its wait earlier, so every part makes the whole motion with its own curve. A part waits `stagger` frames per turn. `order` sets the turns: `first` in reading order, `last` the reverse, `center` outward from the middle (the two middle parts of an even count go together, half a turn in), `edges` inward from both ends, and `random` a shuffle picked by `seed`. A glyph in no part, such as a space under `word`, sees the animator as it is. Two more orders go by a fixed row of 64 numbers, the same in every text, whatever the `seed`: with `drawn` each turn takes one of the parts that are left, and with `scattered` each part waits a share of all the turns of its own, so two may go at once ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)).

  Turns count from the text's first part, not from the first part a selector chooses: a range over the 11th to the 20th characters with `stagger` 1 starts its 11th character 10 frames late, as if the first ten took their turns too. To start a range's turns on time, key the animator that many turns earlier; keys may lie before frame 0. Below, the range's `amount` keyed at `0f` and `5f` would leave the range hidden until frame 10; keyed at `-10f` and `-5f`, the 11th character starts at frame 0 and each after it a frame later.

  ```json
  "animate":[{"animator":[{"range":"char","start":0.5,"end":1,"anim":{"amount":[{"t":"-10f","v":1},{"t":"-5f","v":0}]}}],"by":"char","opacity":0,"stagger":1}]
  ```

- **Moving gradient.** A `gradient` item in `animate` moves the colours of the text's `gradient`: its `stop` items stand in place of the `stops` in `style`, and each stop's `offset`, `opacity` and colour are keyed like any property. Where stops pass each other they are taken in the order they lie in at that frame. The angle, scale and `of` stay as `style` has them. A text has one at the most, and it needs a `gradient` in its `style` ([D457](decisions/D457-the-rest-of-the-titles-of-a-drp.md)).

  ```json
  "style":{"gradient":{"stops":["#FF5A36","#7A2BFF"]}},
  "animate":[{"gradient":[{"stop":"#FF5A36","anim":{"offset":"0 -> 0.5 @0-1s"}},{"stop":"#7A2BFF","offset":1}]}]
  ```

| Animator | Key holds | Properties | Settings |
|---|---|---|---|
| `animator` | its items | `position`, `anchor`, `scale`, `rotate`, `skew`, `skew-axis`, `opacity`, `fill`, `stroke`, `stroke-width`, `tracking`, `blur`, `stagger`, `seed`, `z`, `char-offset`, `char-value`, `fill-opacity`, `stroke-opacity`, `line-anchor`, `line-spacing`, `rotate-x`, `rotate-y` | `by`: `char`, `char-no-space`, `word`, `line`; `order`: `first`, `last`, `center`, `edges`, `random`, `drawn`, `scattered`; `about`: `own`, `word`, `line`, `all`; `track`: `after`, `around`, `before`; `tracking-units`: `em`, `px`; `char-range`: `case-and-digits`, `unicode`; `char-align`: `left`, `center`, `right`, `kerning` |
| `gradient` | its items |  |  |

| Selector | Key holds | Properties | Settings |
|---|---|---|---|
| `range` | `by` | `start`, `end`, `offset`, `amount`, `smooth`, `ease-high`, `ease-low`, `seed` | `shape`: `square`, `ramp-up`, `ramp-down`, `triangle`, `round`, `smooth`; `mode`: `add`, `subtract`, `intersect`, `min`, `max`, `difference`; `units`: `fraction`, `index`; `order`: `first`, `random` |
| `wiggly` | `by` | `max`, `min`, `wiggles`, `correlation`, `time-phase`, `space-phase`, `seed` | `mode`: `add`, `subtract`, `intersect`, `min`, `max`, `difference`; `lock`: `apart`, `together` |
| `parts` | its items | | `by`: `char`, `char-no-space`, `word`, `line`; `mode`: `add`, `subtract`, `intersect`, `min`, `max`, `difference`, `replace` |

| Part | Key holds | Properties | Settings |
|---|---|---|---|
| `part` | `amount` | `amount` | |

## Text motion

A text layer's `in` can move the parts of the text instead of the whole layer, one after another:

```json
"in":"fade-up word 30px 10f out-back stagger 3f"
"in":"pop char spring(.5) stagger 2f center"
```

- A part word, `char`, `char-no-space`, `word` or `line`, makes each part enter by the preset about its own anchor.
- `stagger <time>` is how long each part waits after the one before it, and an order word (`first`, `last`, `center`, `edges`, `random`, `drawn`, `scattered`) is who goes first. Both need a part word.
- The preset may move `position` (`x`, `y`), `scale`, `rotate` and `opacity`, which become the same values of a text animator. A preset that moves anything else is an error on a text's parts.
- It becomes an animator ahead of the layer's own `animate`: the values go from the preset's start to rest over the behaviour's frames and curve, a `range` by the same parts chooses them all, and the parts take turns as `stagger` says. The file keeps the one line.

## Modifiers

Modifiers add motion that would otherwise need keyframes or code. Two are built:

- **`repeat`** on a track plays its keys again, lap after lap: `cycle`, `ping-pong` or `continue` ([D149](decisions/D149-a-track-may-repeat-its-keys-lap-after-lap.md)).
- **`@level`:** follows a sound's level (see property tracks).

`jitter` (a repeatable random shake), `link` (one value following another) and `follow` (a layer trailing another) are designed but not built yet ([D10](decisions/D010-modifiers-instead-of-scripts.md)). Modifiers are declarative and repeatable, so checks and repeatability keep working. nakkash does not run arbitrary scripts inside scenes.

## Fonts and assets

nakkash never goes to the network while rendering. A render depends only on the scene, the files it points to, and the nakkash version.

- **Inter** is built in.
- **Other fonts, images and audio** are referenced by file path.
- **`nakkash fonts fetch <scene>`** finds every face the scene's text uses and its `fonts` lack, in open-licensed sources, and pins each to an exact file in a lock beside the scene (`story.fonts.lock` for `story.json`). It adds the lock to `fonts` and downloads the files into the font cache (`$NAKKASH_CACHE`, or the platform's cache folder). It is a separate, explicit step; `nakkash import --fetch-fonts` runs it for an imported project ([D39](decisions/D039-fonts-are-resolved-before-a-render.md)).
- **A fetch finds a face as a render does:** `"font":"IBMPlexMono-Medium 56"` by its PostScript name, `"font":"IBM Plex Mono 56 500"` by family, weight and slant (`style.italic`), a variable font's named instances included ([D61](decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md)). A style spelt otherwise, `Semibold` or `Semi Bold` for `SemiBold`, is the same face ([D403](decisions/D403-a-face-is-found-however-its-style-is-spelt.md)). A face it does not find is printed as `not found:`, with the faces its family has, their weights and slants, and how far its variable fonts' weight axes reach, so the `font` can be corrected; the command then exits 1.
- **A lock in `fonts`** loads each face it pins from the cache and checks the file's hash. A face the cache lacks is an error that names `nakkash fonts fetch`.
- **System fonts** work, but the checker warns about them, because the result then depends on the machine.
- **A missing font or glyph** is an error, never a silent fallback, unless the text's style asks for boxes (`missing-glyphs`). Only an import substitutes a font it does not have, by writing another face's name into the scene and reporting it ([D40](decisions/D040-missing-fonts-are-substituted-at-import.md)), and asks for boxes where that face lacks a character.

## Styles, eases and defaults

A scene says a repeated set of layer keys, or a repeated curve, once ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)). Both are read before anything else, slots included, so a scene written with them is, once read, the scene written without them, and draws the same bits; the file keeps them as written.

```json
"styles":{"fx-glow-drop-shadow":{"fx":[{"glow":24},{"drop-shadow":20,"color":"$accent"}]},
          "anim-rise":{"anim":{"y":[{"t":"0s","v":40,"curve":"still-to-stop-95-97"},{"t":"1s","v":0}]}}},
"eases":{"still-to-stop-95-97":"speed(0,0.95,0,0.97)"},
"layers":[{"id":"plate","rect":"600x300","inherits":["fx-glow-drop-shadow","anim-rise"]},
          {"id":"card","rect":"400x200","inherits":"fx-glow-drop-shadow","fx":[{"glow":40}]}]
```

- **`styles`** holds named sets of layer keys. A layer takes them with `inherits`, one name or a list applied in order, the later winning; a list lets an effect stack and an animation that repeat apart each be one style. A key the layer writes itself wins over every style's, whole: `card` above draws one glow, not three effects. A style may hold any layer key but `id` and `inherits`. A slot reference in a style follows the slots of each layer's own composition, as if written on the layer. An `inherits` that names no style is an error at it, listing the styles there are.
- **`eases`** holds named curves. The `curve` of a key written as an object, `{"t":…,"v":…,"curve":"still-to-stop-95-97"}`, may name one, alone or in a list of one per component. A name that already reads as a curve (`ease-out`, `out-cubic`, `speed(…)`) cannot be taken.
- **Edits.** An edit of a styled layer writes the layer, which then wins over its style for that key; an edit inside a key the layer only inherits starts from the style's value. Removing a key the layer only inherits is refused, since the style would still give it: set a value instead, or edit the style.
- **Defaults.** A property written at the fixed resting value the format's version gives it, and a setting written at its default choice, may be left out; the table of those values belongs to the format's version, so changing one bumps it, and its migration writes the old value back where a scene left it out ([D36](decisions/D036-the-format-only-changes-in-the-open.md)). A snapshot of the table (`crates/nakkash-format/tests/defaults.rs`) fails when one moves.
- **`nakkash compact scene.json -o out.json`** writes the compact form: repeated effect stacks and animations as styles, repeated `speed(…)` and `cubic(…)` curves as eases named by their shape, values at their defaults left out. It reads the result back and writes it only when it is the same scene: a property the reader keeps as written even at its rest (a `rotate` of 0 on a layer, today) stays written, and the report names it; a part that would still change the scene is left out. Names are long and readable, since agents read them. A template's hash is of the scene as written, so compacting a template moves it: its instances warn `template.changed`, and keep working since every slot is still there, until `nakkash migrate` pins them again.

## Compositions in files of their own

A long scene can keep each composition in a file of its own, so an agent opens one section and nothing else ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)). An entry of `comps` is then `{"include":"comps/hook.json"}`, and that file holds the composition as it would stand in the scene:

```text
promo/scene.json         {"nakkash":1,…,"comps":{"hook":{"include":"comps/hook.json"},…},"layers":[…]}
promo/comps/hook.json    {"size":"1080x1920","dur":"1.2s","layers":[…]}
```

- **Reading.** Opening the scene from its file reads every include first, relative to the scene file, and the scene is then the one file it would have been: it reads as the same `Scene` and draws the same bits. Every file an included composition names (an image, a clip) is relative to the scene file too, as for every composition, so a composition moves into its file and back unchanged. An included file holds one composition and no include of its own; the entry holds nothing beside its `include`. A file that is missing or not a composition is an error at `comps.<id>.include`, and the scene's JSON read without its files is an error that says to open it from its file.
- **Writing.** `nakkash split scene.json -o promo/scene.json` writes the split form, each composition to `comps/<id>.json` beside the scene; `nakkash flatten promo/scene.json -o flat.json` writes one file again. A command that saves the scene it read (`edit`, `slots --mark`) writes it back to its files: each composition to the file the scene names, over that file's text, so an edit inside a composition changes that file alone ([D105](decisions/D105-an-edit-writes-over-the-text-it-read.md)).
- **Identity.** A template's hash is of the one scene it reads as, keys in the order written, so splitting it and flattening it back leave the hash, and the pins of its instances, as they were. Writing either form into another folder rewrites the files it names relative to that folder, which is a change of the scene as written and moves the hash.

## Validation

- **The catalogue.** Every scene, layer and item key, with its values, is listed in the scene catalogue, generated from the format's own tables and published on the documentation site. No JSON Schema is published yet; `nakkash check` is the validator.
- **Errors you can act on.** When a short string does not parse, the error shows what the full, expanded form should look like.

## Versions

`"nakkash": 1` is the format's version. Scenes written before the project was renamed say `"motion": 1`: that is read as the same key, with a deprecation note, and a scene may not have both ([D73](decisions/D073-the-project-is-named-nakkash.md)). It stays 1 while changes only add: a new key, a new value form, a looser limit. A change that alters what a written scene means bumps it, and nakkash reads every older version through migrations ([D36](decisions/D036-the-format-only-changes-in-the-open.md)). The scenes in `crates/nakkash-format/tests/compat/` hold that promise in CI: together they use every name in this document, and what each one draws is a snapshot.

## Why JSON

We measured the same scene in several formats (see the [research note](../research/2026-11-13-baselines.md#formats)). JSON wins on three counts:

- **Density matters more than syntax.** Defaults, presets and short strings cut tokens about 11 times. Switching between JSON, YAML and a custom language changed the count by only 3–15%.
- **Models write JSON reliably.** Published studies find that models produce valid JSON more reliably than YAML.
- **The tooling already exists.** JSON Schema and constrained output come for free.

The short strings inside the JSON look like CSS on purpose, because models already know that style.
