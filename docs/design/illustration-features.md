Status: Draft · 2026-12-10

# Illustration features

What the engine needs so an agent can make editorial vector illustrations with real perspective and solid, lit objects, and loop them, without shading or placing anything by hand outside the scene. The one thing to remember: **every feature below is one more row in a table the engine already has, or one more kind of leaf in the display list, never a special case**: lights are layers and their kinds a registry, a lit surface is one shading function every solid shares, and grain and inner shadow are effects.

## Where this comes from

An illustration agent built two editorial frames (an orbiting planet with website satellites, a lighthouse on a stepped base) with nakkash's 2.5D layers and a camera. Six things it could not say in a scene, so it worked them out in Python next to the scene and wrote the results in as constants:

| Gap | What the agent did instead | Cost |
|---|---|---|
| Lights | Shaded every face from its world normal against a key light in Python, and wrote each face's colour | A moved light or camera means a rebuild; faces never change shade as they turn |
| Spheres | Drew flat discs at the screen place a copy of the camera in Python gave their 3D centre; lit them with hand-placed crescents and gradients | A moving camera breaks them; silhouettes are circles where perspective makes ellipses |
| Extruded solids | Built slabs and stepped tiers from boxes of separate planes | Seams, no bevels, and each face shaded by hand |
| Grain | A full-frame `fractal-noise` at a tiny scale, laid by `overlay` | Lattice-smoothed noise, not grain; the same on every frame; a whole extra layer |
| Inner shadow | Not available; faked with offset shapes | Shapes that do not follow the artwork |
| Loops | Every repeating track written out as keys for the whole film | Long scenes, and a loop that drifts when one key is edited |
| Motion along a path | Position keys copied from the orbit's points | Copies that do not follow when the orbit changes |

Two items from the original list are already in the engine, and only needed to be found:

- **Gradient fills with any number of stops**: the `gradient-fill` and `gradient-stroke` paints hold `stop` items, each a `color`, `offset` and `opacity` that key on their own, linear or radial with a focus ([D96](decisions/D096-gradient-paints-hold-their-stops-as-items-and-dashes-are.md)). `ramp` is the two-colour *effect* for a layer's whole box; a shape's own paint is the gradient fill. The agent skill should say so; no engine work.
- **Add (linear dodge)**: `"blend":"add"` is a layer blend mode, and `add` an operation of every effect that composites (`glow`'s default). No engine work.
- **Billboards** for flat things (glow sprites, discs, labels): `"auto-orient":"camera"` on a 3D layer turns it to face the camera from any camera setup ([D129](decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md)). What it cannot give is a body that looks round from every side: that is the sphere below.

## Implementation order

Each step ships working, with its tests, decision record and changelog fragment, and changes no bit of a scene that does not use it.

| Step | Feature | Crates | Why here |
|---|---|---|---|
| 1 | `inner-shadow` effect | format, raster | Self-contained; the drop shadow's sibling |
| 2 | `grain` effect | format, raster | Self-contained; replaces the fractal-noise misuse in every frame |
| 3 | Repeating tracks (`repeat`) | format, scene | Small, and every loop needs it |
| 4 | Motion along a path (`along`) | format, scene | Builds on spatial tracks; orbits need it with step 3 |
| 5 | Lights and materials on 3D planes | format, scene, engine, raster | The shading model steps 6 and 7 reuse |
| 6 | Spheres | format, scene, engine, raster | Needs step 5's shading |
| 7 | Extruded solids, then bevels | format, scene, engine, raster | Needs step 5's shading and D131's per-px order |
| 8 | Lights on the GPU path | gpu | A plan row for the shading pass, D74 tolerances |

Cast shadows (a solid darkening what lies behind it from a light) are not in this plan: they need a shadow map per light, which is its own design once steps 5 to 7 are in.

---

## 1. Inner shadow

**What it is.** A shadow cast *inside* the layer's outline from an edge offset towards a direction, as if the artwork were cut into the surface: the shading that makes a screen sit inside its frame, or a crater sink into the ground.

```json
{"id":"screen","rect":"420x260 r18","fill":"#141943",
 "fx":[{"inner-shadow":8,"direction":160,"softness":14,"color":"#06081C","opacity":0.7}]}
```

**Where.** A row in the format's effect registry (`nakkash_format::item::EFFECTS`, registry `INNER_SHADOW`) and one in the rasteriser's (`nakkash_raster::EFFECTS`), joined by name as every effect is; the drawing in `nakkash-raster/src/blur.rs` beside `drop-shadow`, which it mirrors.

**Data.** Properties, each an animatable track: `color` (black), `opacity` (0.75), `direction` (degrees clockwise from up, 135), `distance` (px, 5, the key), `softness` (px, 0, the drop shadow's unit: a Gaussian of 0.21 px of standard deviation per unit, [D121](decisions/D121-a-drop-shadow-softness-is-a-gaussian-of-0-21-px-per-unit.md)). One setting, `mode`: how the shadow lays on the layer, a name of the compositing table `nakkash_raster::composite::OPERATIONS` that `glow` already picks from, default `multiply`.

**Drawing.** In the layer's own space, after the effects before it, on premultiplied floats:

1. Take the layer's alpha `a`, moved `distance` px towards `direction` (lengths through the layer's transform, as the drop shadow moves its own), and blur it by `softness`: `m = blur(shift(a))`.
2. The shadow's coverage is what lies *outside* the moved outline: `s = opacity · (1 − m)`. Blurring is linear and its kernel sums to 1, so `blur(1 − shift(a)) = 1 − blur(shift(a))` with the clear beyond the grid read as `a = 0`; no second buffer of the inverse is needed, and the outside of the grid counts as outside the outline, which is what it is.
3. Lay `color` at coverage `s` on the layer's straight colour by `mode`, *atop*: the result keeps the layer's alpha. With the backdrop opaque, the operation's mix is `(1 − s)·c + s·B(c, color)`, then multiplied by `a` again.

**Reach.** `distance` plus three standard deviations of the softness, so a layer whose edge lies off the canvas is drawn on a widened grid and the off-canvas edge casts no false shadow (the grid widening that `Reach::Within` already drives).

**Determinism.** Pure arithmetic on the layer's own pixels.

**Tests** (`crates/nakkash-raster/tests/unit/blur.rs`): no shadow at distance 0 and softness 0; a hard square shadowed 4 px to the right has exactly the 4 px band on its left edge at `opacity`, none elsewhere; alpha and pixels outside the layer unchanged; `normal` and `multiply` against hand-computed values; softness matches the drop shadow's Gaussian; the reach covers the band. The format's catalogue and defaults snapshots gain the row.

**Lottie.** lottie-web's SVG renderer draws no layer styles. Export as shapes: the layer's outline minus its moved outline (a merge `subtract`, computed), filled with `color` at `opacity`, blurred by lottie-web's Gaussian blur effect (`ty 29`, which it draws), matted by the layer's own alpha. Exact up to lottie-web's blur kernel; `multiply` maps to blend mode 1.

## 2. Grain

**What it is.** Per-pixel film grain, changed in place on the layer's pixels: as an effect on a layer, or on a filter layer over the whole frame. Not a lattice noise: every grain cell is independent.

```json
{"id":"grain","fx":[{"grain":0.06,"size":1.2,"softness":0.6,"shadows":0.6,"highlights":0.3,"seed":3}]}
```

**Where.** Format registry `GRAIN` and an `EFFECTS` row; the drawing in a module of its own, `nakkash-raster/src/grain.rs`, which reuses the lattice hash `generate::lattice([x, y, z], seed)` that `block-dissolve` and `fractal-noise` use rather than adding a hash of its own.

**Data.** Properties: `amount` (the key, 0 to 1, the standard deviation of the grain in levels from 0 to 1, default 0.08), `size` (px of the layer per grain cell, default 1), `softness` (how far the grain is blurred, in cells, default 0), `chroma` (0 to 1: 0 is the same grain in every channel, 1 an independent grain per channel, default 0), `shadows` and `highlights` (how much grain shows at luma 0 and 1, a share of the full amount at mid grey, defaults 0.5 and 0.5), `rate` (how many times a second the grain changes, default 0: still), `seed`.

**Drawing.** For each px of the grid:

1. Its centre taken back into the layer's own coordinates; its cell `floor(p / size)`; its time step `n = floor(time · rate + 1e-6)` of the layer's own time, so `rate` 0 gives one grain for the whole film and `rate` at the frame rate a new one each frame, with no switch between the two.
2. A standard normal sample from two uniform draws of `lattice([cx, cy, n], seed + channel)` by the Box–Muller transform: the shared grain and one for each colour, mixed by `chroma` and scaled back to one standard deviation.
3. With `softness`, the grain field is blurred by a Gaussian of `softness · size` layer px. The field is worked out on a grid padded by the blur's reach, so a px's grain never depends on the grid it is drawn on. `amount` is the deviation before softening, as written.
4. The pixel's straight colour moves by `amount · response(luma) · grain`, held to 0 to 1; alpha is kept. `response` runs straight from `shadows` at luma 0 to 1 at ½ to `highlights` at 1 (Rec. 601 luma, as `tint`).

Cells are in layer px, so the grain keeps its size on a canvas drawn larger than the composition and moves with a layer that moves.

**Determinism.** A pure function of integers (cell, step, seed): the same frame gives the same grain in every render, in any order, on any thread. Motion-blur moments read their own time, so grain that changes inside a shutter averages as film does.

**Tests** (`crates/nakkash-raster/tests/unit/grain.rs`): amount 0 changes nothing; alpha kept; the same seed and time give the same bytes, another seed or step other bytes; `rate` 0 gives one grain at every time; the measured standard deviation of a mid-grey field within 3 % of `amount`; `chroma` 0 moves the three channels together and 1 or ½ keeps the deviation; `shadows`/`highlights` scale the deviation at black and white; `size` 4 gives 4 × 4 px blocks at scale 1.

**Lottie.** No player draws noise. A still grain exports as a tiled PNG image layer laid by `overlay` (exact for `rate` 0); a changing grain as a few such tiles in turn on held frames (an approximation of the changing pattern; the statistics are the same).

## 3. Repeating tracks

**What it is.** A track that repeats its keys after its last key (and, optionally, before its first), instead of holding: every orbit, spin, bob and blink of a loop written once.

```json
"anim":{
  "rotate":{"keys":[[0,0],["4s",360]],"repeat":"cycle"},
  "y":"rest -> rest-12 -> rest @0-2s ease-in-out repeat ping-pong",
  "x":{"keys":[[0,0],["1s",40]],"repeat":"continue"}
}
```

**Where.** The table of kinds and the time map in `nakkash-format/src/repeat.rs` (`REPEATS`, `Repeat::lap`); the written form in `nakkash-format/src/anim.rs` and `doc.rs` (`AnimTrack::repeat`, the object form `{"keys":[...],"repeat":...}` and one more word, `repeat <how>`, in the winnow grammar of the string form); the sampling in `nakkash-scene/src/track.rs`, where every sample of a track passes, so presets, `at`, checks, motion blur and edits all see it. Shipped as D149.

**Data.** `repeat` is one word, or an object `{"after":"cycle","before":"hold","count":3}`. The kinds are a table, `REPEATS`, each row a name and its map from a share of a lap and the lap's number to a share of the keys and how many times their change is added, whether laps join without a jump, and whether it adds:

| Kind | Inside the keys at | Value |
|---|---|---|
| `hold` (the rest) | the end key | as today |
| `cycle` | `t mod period` | the keys again |
| `ping-pong` | forwards, then backwards, alternating | the keys again |
| `continue` | `t mod period` | plus whole periods times (last − first), as values add (numbers and points) |

`count` stops repeating after that many periods and holds.

**Sampling.** A track's sample at time `t` maps `t` by the row's function, samples the keys there, and adds the row's offset. A track's running total (`Integral`, which particles read) is worked out lap by lap as far as it is read (`Integral::until`, the layer's time at the frame), each lap cut where it meets a key read either way, so held and straight spans stay exact and a `continue`d rate, clamped to its range, is read lap by lap.

**Rules.** `repeat` on keys that span no time, or `continue` on a property that does not add (anything but a number or a point), is a validation error. `ping-pong` and `cycle` on a spatial track repeat the path, and `auto-orient: path` reads the turn back on the way back.

**Determinism.** Exact modular arithmetic on frames as `f64` with the period an exact difference of key frames; tests pin the frame boundaries.

**Tests:** grammar round-trips and errors (kind, path, expected) in `crates/nakkash-format/tests/unit/anim.rs` and the error snapshot; each row's time map at, before and after period boundaries; `continue` on numbers, points and colours; `count`; integrals across periods equal the sum of the periods; a never-panic proptest.

**Lottie.** Bake the repeated keys over the composition's length: exact. (lottie-web also runs `loopOut()` expressions, but other players do not, so baking is the portable choice.)

## 4. Motion along a path

**What it is.** A layer placed at a share of the way along an outline that another layer draws, by arc length: a satellite on its orbit, a car on its road, an arrow along its line.

```json
{"id":"sat-1","shapes":[...],"3d":true,"along":"orbit/ring","anim":{"along-progress":{"keys":[[0,0],["12s",1]],"repeat":"cycle"}},"auto-orient":"path"}
```

**Where.** A layer key `along` (`layer/item`: a shape item that draws an outline, at any depth, or else a mask) in `nakkash-format/src/doc.rs`, its grammar in `shorthand/along.rs`, validated in `validate/ride.rs` like `parent` (the same list, and no loop through rides and parents); a property row `along-progress` (rest 0, unbounded, its components none) in the property registry; the compiled ride and its geometry in `nakkash-scene/src/ride.rs` (`Ride`, `point_along`), and the placing in `nakkash-scene/src/evaluate.rs`. Shipped as D158.

**Placing.** The item's outline at the ridden layer's own time, in its layer's coordinates (through the groups around it), taken through that layer's place (and its 3D space) into the rider's parent's space; the point at `along-progress · length` by arc length (kurbo's arc length to `ARC_ACCURACY`, as spatial spans already measure), closed outlines wrapping so 1.0 meets 0.0 (a whole lap stopping at the end, with the way it arrived). The point is added to the layer's position and depth, which rest at 0 on a rider, so `x`/`y`/`z` keys are offsets and a satellite can bob off its orbit; `at` with `along` is an error. Rides are added to the values before chains are posed and before anything is placed (`settle`): each rider's parents and outline layer first, and the camera's before the camera, so a camera may ride a dolly path. `evaluate_node_at` reads the ridden layers too, so motion blur sees the ride. Outline layers and riders' parents may not be bones a chain turns (they are placed before chains are solved). `auto-orient: path` turns a rider along the way it moves, as it does today, from the change of position (D129): the canvas is evaluated again as far as the ride reads, a 1/64 frame either side, so an outline that turns turns its rider; a rider that stands still faces along the outline the way its progress last went.

**Tests:** a point at 0, ½ and 1 of a circle, a square and an open polyline, wrapping and holding; a moving outline and one inside a moved group; a mask; a parent's space; a 3D outline; turning along the ride, stopped and parked, and with a turning outline; a node evaluated alone matches the canvas with riders, a riding camera and riders of riders; the cycle, chain and missing-outline errors; a compat scene.

**Lottie.** With a linear `along-progress`, position keys at each vertex of the path, timed by arc length, with the path's tangents as spatial handles: exact. Otherwise baked per frame.

## 5. Lights and materials

**What it is.** Light layers that shade every 3D layer of their composition from its normal: a key, an ambient fill, a rim, and story lights that pool warm light where they shine.

```json
{"id":"key","light":"directional","color":"#FFF0D8","intensity":1.0,"position":[400,-600],"z":-900,"target":[800,500]},
{"id":"fill","light":"ambient","color":"#4250C8","intensity":0.35},
{"id":"rim","light":"directional","color":"#9FF0FF","intensity":0.8,"position":[1800,300],"z":1200,"target":[800,500]},
{"id":"site","light":"point","color":"#FFB547","intensity":1.2,"falloff":"inverse-square","radius":600,"at":"820 460","z":80},
{"id":"slab","rect":"300x200","3d":true,"fill":"#5D63E0","diffuse":1,"rim":0.6,"bands":3}
```

**Where.**

| Piece | Crate and module |
|---|---|
| The `light` layer key and the light kinds' table, `LIGHT_KINDS` (name, which rows apply, doc) | `nakkash-format`: `doc.rs`, a new `light.rs` |
| Light rows (`intensity`, `radius`, `cone`, `cone-feather`) and material rows (`ambient`, `diffuse`, `specular`, `shininess`, `metal`, `rim`, `rim-power`, `bands`, `band-softness`) | `nakkash-format/src/property.rs`, one row each; material rows on 3D layers only, light rows on lights only, as `zoom` is on cameras only |
| Placing lights: each light layer's matrix into its composition's 3D space, aimed at `target` as a camera is (`space::aim`) | `nakkash-scene/src/space.rs`, `evaluate.rs`; `FrameState` gains the composition's lights at the frame |
| Handing them to the rasteriser: a lit 3D layer's `Layer::lighting` | `nakkash-engine/src/render/` |
| The shading pass and the light kinds' table on the drawing side, `LIGHTS` | `nakkash-raster`: a new `shade.rs` beside `light.rs` (bevel, blob) |

**Data model.** A light is a layer, so its colour, intensity, position, aim and cone are ordinary tracks, it can be parented to a pivot, hidden, and given a span, and `seen-by` cameras ([D133](decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md)) work for it unchanged. It draws nothing and is always 3D. The kinds are rows:

| Kind | Placed by | Incident light at a point |
|---|---|---|
| `ambient` | nothing | from no direction: adds to every point's ambient term |
| `directional` | its aim (its Z axis) | parallel, from behind its aim, no falloff |
| `point` | its position | from its position, falloff by `falloff` (`none`, `smooth`, `inverse-square`) over `radius` |
| `spot` | position and aim | a point light inside a cone of `cone` degrees, softened over `cone-feather` |

A row is a name and a function `fn(&Light, point, normal) -> Incident { direction, amount }`: adding a kind is a row, and the shading never matches on kinds. Falloff curves are a table of their own.

**The shading function.** One function, `shade(material, lights, point, normal, eye, colour)`, shared by planes (step 5), spheres (step 6) and solids (step 7), on straight colour in the working space:

```
v   = unit(eye − point);  n faces v (a plane seen from behind is lit as its back)
A   = Σ ambient lights  intensity · colour
D_i = max(0, n·l_i)                               (banded, below)
S_i = max(0, n·h_i)^shininess,  h_i = unit(l_i + v)
R_i = (1 − max(0, n·v))^rim-power · max(0, −l_i·v)
out = c · (ambient·A + diffuse·Σ k_i L_i D_i)
    + specular · Σ k_i mix(L_i, c·L_i, metal) S_i
    + rim · Σ k_i L_i R_i
```

with `k_i` each light's intensity times its kind's amount at the point. `bands` > 0 quantises each `D_i` to that many even steps, edges softened over `band-softness` (a smoothstep): the terminator bands of the editorial style (lit, terminator, core shadow) come from the light, not from drawn crescents. A composition with no light shows its 3D layers unlit, exactly as today: lighting adds no work and changes no bit until a scene has a light.

**Drawing.** For a lit 3D layer, after its content, masks and effects are drawn flat on its plane's buffer ([D58](decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md)), and before the buffer is laid through the projection, the shading pass runs on that buffer: each px's centre taken back to the layer's own coordinates, through the layer's 4 × 4 matrix to a world point, the plane's normal from the matrix's inverse transpose, and `shade` applied to its straight colour (alpha kept). Point and spot lights vary across the plane, so this is per px, not per layer, and there is one code path for every kind. Finishes, opacity, blend mode and matte apply after, unchanged.

**Colour space.** Shading runs on the working space's values: gamma-encoded sRGB today, as blending does; under linear-light compositing ([D21](decisions/D021-linear-light-float-compositing.md)) the same function runs on linear values. Nothing in it assumes either.

**Determinism.** `f64` arithmetic per px with fixed iteration order; no randomness.

**Tests** (`crates/nakkash-raster/tests/unit/shade.rs`, `crates/nakkash-scene/tests/unit/light.rs`, `crates/nakkash-format/tests/unit/light.rs`, `crates/nakkash-engine/tests/unit/render/mod.rs`): a plane facing a directional light at 0°, 60° and 90° gets `cos θ` of its colour; ambient alone multiplies; a back-facing plane is lit as its back; a point light's falloff at 0, ½ and 1 of its radius for each falloff row; a spot's cone and feather; the Blinn–Phong highlight at the mirror direction and metal's tint; rim zero facing the camera and full at grazing from behind; `bands` 3 gives exactly three levels; a plane shaded before it is laid at either quality, a white ambient light changing no byte; lights placed and aimed as cameras, through parents, hidden, spanned and seen-by, the same at a motion-blur moment; flat layers and unlit scenes untouched, a collapsed composition lit by the outer lights; the format's errors (kind, path, expected) and the tables in step with the rasteriser's. Every compat scene keeps its frame hashes; `lights.json` uses every new row, at rest and animated.

**Shipped as D159.** Where it differs from the plan above: the light rows are `color`, `intensity`, `radius`, `cone` and `cone-feather`, and `falloff` is a layer key; `target` and `target-z` are shared with cameras, taken by the lights that aim. The lighting rides on the rasteriser's `Projection::lighting` rather than on `Layer`, since only a projected layer is lit; the pass is `Painter::laid_lit`, the same for a plane laid alone and one among crossing planes. Specular is gated by `n·l > 0`; `bands` N is `ceil(D·N)/N` with each edge softened over `band-softness / N`; `inverse-square` is `r²/(r²+d²)`; channels clamp to 0..1. A collapsed composition's 3D layers take the outer lights. An 8-bit buffer is shaded in floats and rounded back; an accelerator's buffer is brought to the CPU until step 8.

**Lottie.** Lottie has no lights. Under ambient and directional lights a plane's shade is one colour per frame: export the face's fill with that colour keyed per frame (exact; hold keys when nothing moves). Point, spot, specular and rim vary across a face: export a gradient fill whose stops are the shade sampled along the face's steepest change (an approximation), or a baked raster for that face.

## 6. Spheres

**What it is.** A true sphere: an exact silhouette under perspective (an ellipse off the axis, not a disc), an exact normal at every px, lit by step 5's lights, and optionally wrapped with artwork (continents, clouds, city lights) from a composition, so a planet can turn and the camera can fly round it.

```json
{"id":"planet","sphere":300,"at":[800,560],"z":700,"rotate-y":-20,
 "map":"earth","map-projection":"equirect","fill":"#3A3EA6","rim":0.7,"bands":3}
```

**Where.** The `sphere` layer key (radius, a property row `radius` so it animates) and `map`/`map-projection` in `nakkash-format`; a sphere is always 3D. The map projections are a table, `MAP_PROJECTIONS` (`equirect`: longitude and latitude over a 2:1 composition; `orthographic`: the front hemisphere drawn as seen straight on, as the agent draws globes today), each a row of `fn(local direction) -> map point`. On the drawing side a new display-list leaf, `Layer::sphere: Option<Sphere>` (centre, radius, its turn, the view, the map's pixels, the lighting), drawn by `nakkash-raster/src/sphere.rs`.

**Drawing.** Per canvas px in the sphere's projected box (the exact box of the conic where the tangent cone meets the canvas):

1. The ray from the camera through the px centre; its nearest approach to the centre `d`. If `d ≤ r`, the near hit `p`, the normal `n = (p − centre)/r`.
2. Coverage: the signed distance from the px centre to the silhouette, in px (from `d − r` and the px's footprint at that depth): `clamp(0.5 − dist, 0, 1)`, an analytic edge as exact as a filled path's. At an edge px with no hit, the nearest point of the limb gives the colour.
3. Colour: the map's pixel at `projection(turn⁻¹ · n)`, sampled from a mip chain by the px's footprint on the map (as planes are sampled, D58), or `fill` without a map; then `shade` with the sphere's material.

**Order.** A sphere is one item of its composition's back-to-front run, ordered by its centre's depth. Step 6b makes it a member of crossing groups ([D131](decisions/D131-planes-that-cross-are-resolved-px-by-px.md)): its depth at a px is exact from the hit, so a ring passing through a planet is resolved px by px with the same rule planes use.

**Tests** (`crates/nakkash-raster/tests/unit/sphere.rs`): on the axis, the silhouette is a circle of the projected radius `r·f/√(z² − r²)`; off the axis an ellipse whose axes match the conic's; area coverage within 0.5 % of 16 × 16 supersampling; normal-lit shading equal to step 5's `shade` on the same normal; an equirect map's meridian 0 faces the camera at turn 0 and turns with `rotate-y`; a camera moving round keeps the silhouette exact (the failure the agent hit).

**Shipped as D160.** Where it differs from the plan above: the surface's colour is the `color` row (one row for lights and solids, as D159 planned), not `fill`, and `sphere` is the resting value of the shared `radius` row. The sphere's leaf is `Node::Sphere(SphereDraw)`, cast in the sphere's own space through `from_camera` (the inverse of camera × layer), so turns, scale and ellipsoids are one rule; coverage is `clamp(0.5 + f/|∇f|)` on the ray's discriminant `f`. Step 6b came with it: a sphere joins crossing groups with a nearness exact at any point (`crossing::Nearness::Sphere`); a sphere wholly on one side of a plane, or two spheres apart (ordered by power from the camera), stay out of them. Masks and finishes are refused on a sphere, effects run on the canvas it is seen on, and a sphere with motion blur is cast afresh at each moment. The wrapped map (`map`, `map-projection`, `MAP_PROJECTIONS`) is not in D160: it needs a composition evaluated as a second content of a node, and comes as its own step.

**Lottie.** The silhouette exports exactly as an ellipse path keyed per frame. Shading becomes radial gradients (lit side, terminator band, core shadow) placed from the light's direction: an approximation the agent already accepts. A wrapped map exports as a baked image sequence for a turning planet, or as the front hemisphere's artwork matted by the silhouette for a still one.

## 7. Extruded solids

**What it is.** A 3D layer's outline extruded into a slab of `extrude` px with lit walls and an optional bevel: website slabs, stepped tiers, frames with depth, extruded type.

```json
{"id":"tier-1","rect":"900x120 r24","3d":true,"rotate-x":-90,"extrude":60,"bevel":6,"bevel-shape":"round",
 "fill":"#2B2F7A","side":"#1A1D58"}
```

**Where.** Property rows `extrude` (px, rest 0) and `bevel` (px, rest 0) and the colour row `side` (rest: the layer's `fill`), the setting `bevel-shape` (`flat`, `round`) in `nakkash-format`; the solid's geometry in a new `nakkash-scene/src/solid.rs`; a display-list leaf `Layer::solid: Option<Solid>` drawn by `nakkash-raster/src/solid.rs`. `extrude` 0 is a plane, so a layer with no extrusion is drawn exactly as today: the property's rest *is* the current behaviour, not a branch.

**Geometry.** The outline is the union of what the layer fills, in its own coordinates (a `rect`'s or `shapes` layer's filled outlines, a text layer's glyphs), through the boolean operations the `merge` modifier uses. The solid's faces:

- the **front cap** at depth 0: the layer's own drawing, on its plane as today;
- the **back cap** at depth `extrude`, mirrored, painted `side`;
- the **walls**: each outline segment swept along the layer's Z. Curves are cut into straight pieces whose chord error is below 1/8 px where they land (from the projection's scale), and each wall px takes the *curve's* normal at its place along the piece, so a round outline gives a smooth wall, not facets;
- the **bevel** with `bevel` > 0: the cap inset by `bevel` (the offset of the `expand` modifier) joined to the outline at depth `bevel` by one band (`flat`) or by bands following a quarter circle (`round`), their count from the projected size, normals from the profile.

**Drawing.** Every face is planar, so each has a projective map to the canvas and an exact depth (`1/w`) at any canvas point. The faces of one solid never cross, so the visible face at a point is the nearest. The rasteriser uses the per-px rule of [D131](decisions/D131-planes-that-cross-are-resolved-px-by-px.md): the nearest face at a px's centre and corners; where they agree, that face's colour at the centre (the cap's drawing sampled from its plane buffer; a wall's `side` at its normal), shaded by step 5; where they differ, the mean of 4 × 4 points, each its own nearest face. Faces are binned to tiles by their boxes so each px tests only the faces over it. The solid's silhouette takes its alpha from the analytic coverage of the union of its projected faces drawn as one path, so its outer edge is as smooth as a flat shape's. The solid then lays as one layer: opacity, blend mode, matte, finishes.

**Order.** A solid is one item of its 3D run, by its box's centre depth, like a plane; step 7b joins solids to crossing groups by the same per-px depth.

**Tests** (`crates/nakkash-scene/tests/unit/solid.rs`, `crates/nakkash-raster/tests/unit/solid.rs`): a unit cube seen from a known camera has the projected corners worked out by hand; walls of a circle extruded shade as `cos` of the angle to a directional light (no facets, within 1 level); a concave L-shape seen at 45° hides its inner wall correctly against a 16 × 16 supersampled reference; `extrude` 0 gives the bytes of the flat plane; bevel insets by `bevel` exactly; seams between walls show no background (max alpha deficit 0 inside the silhouette).

**Shipped as D161.** Where it differs from the plan above: the solid's leaf rides on the rasteriser's `Projection::solid` (a `SolidDraw`) rather than on `Layer`, since only a projected layer is a solid, and its outline is what the layer's display-list children fill and stroke, read by the rasteriser (`nakkash_raster::solid::outline`), so no outline is kept twice. The geometry is cast per px in the layer's own space rather than tessellated into faces: a ray enters through a cap where it crosses the cap's plane inside the outline, through a wall where its track crosses the outline (exact, winding per filled outline, an outline inside another bounding nothing), and through the bevel by a distance bound marched to the surface (`PROFILES`: `round` exact, `flat` a bound exact on its faces); the walls' normals are the curve's, from per-piece end normals. The caps are the layer's drawing on one buffer planned for every depth of the slab (`slices`), laid through the front's and the back's maps as a plane is; a px whose centre and corners meet a wall, the bevel or faces that differ is the mean of 4 × 4 points (D131's rule), its cap points read past the drawing's smoothed edge, so no seam shows. `side` is a colour row transparent at rest, laid by its alpha over the colour the front shows at the edge, rather than resting at `fill`; `bevel-shape` is a layer key whose rows are `BEVEL_SHAPES`, mirrored by the rasteriser's `PROFILES`; `round` is the default. Step 7b came with it: `nakkash_scene::solid` orders a solid by the faces of its box against planes, spheres and solids, and a solid joins crossing groups with `crossing::Nearness::Solid`. Effects run on the canvas, as a sphere's; `mask`, `finish` and `collapse` are refused on a solid; text and image solids, a back bevel, the silhouette's analytic coverage and tile binning of the walls are not in D161.

**Lottie.** Each visible face projects to a 2D polygon per frame: export as path keys per frame (hold keys where nothing moves) with a fill per face, ordered back to front for that frame. Exact for flat-shaded faces under ambient and directional light; curved walls become a gradient per face.

---

## 8. Lights on the GPU path

**Shipped as D162.** Where it differs from the plan above: the shading pass gains an accelerator method, `Accelerator::shade`, rather than a row of D74's `PLANS` (those are effects', run in an effect's space; the shading pass has a 4 × 4 matrix and lights no effect has), and its plan is `shade::ShadePlan`, every point and light measured from the eye so the kernel's single precision works on short distances. A buffer held on the GPU is shaded in place; one the rasteriser drew in 8 bits goes up as bytes, is shaded and rounded back to whole levels there, and is laid as those bytes (`Texels::Levels`). Within 1.1e-6 of the CPU on floats, one level in at most 1 of 120,000 channels rounded; whole frames of the compat scenes within one level. Spheres and solids are cast by the rasteriser, on the CPU as D74 keeps it, and laid on the GPU; casting them on the GPU, and a solid's cap buffer staying there, are left for a later step.

## What carries to Lottie (lottie-web, SVG renderer)

*Measured* by converting three illustration scenes to Lottie and comparing lottie-web's frames with nakkash's (2026-12-10): shapes, gradient fills, blend modes 0 to 15, track mattes and Gaussian blur map with a mean error under 1 level; canvas rendering is far worse (6 to 9 levels) and is not a target.

| Feature | Carries | How |
|---|---|---|
| Gradient fills (any stops) | Exactly | Lottie gradient fills hold any count of colour and opacity stops, linear or radial with highlight |
| `add` blend | No | lottie-web knows modes 0 to 15 only and draws 16 (`add`) as normal; export as `screen` (close for dim light on dark) or bake |
| Inner shadow | Nearly | Outline minus moved outline, blurred (ty 29), matted by the layer |
| Grain | Still: exactly; changing: approximately | Tiled PNG laid by `overlay`; a few tiles in turn |
| Repeating tracks | Exactly | Baked keys over the composition's length |
| Motion along a path | Exactly for linear progress | Position keys at vertices with spatial handles; else per-frame keys |
| Lights on planes | Ambient and directional: exactly; others: approximately | Fill colour per frame; gradients for point, spot, specular, rim |
| Spheres | Silhouette exactly; shading approximately | Ellipse keyed per frame; radial gradient bands |
| Extruded solids | Flat faces exactly | Projected polygons per frame, ordered per frame |

The rule for the exporter: whatever lottie-web draws exactly is exported as vector; whatever it cannot is either the nearest vector form, reported in the export's coverage list, or a baked raster, chosen per layer by a flag, never silently.

## Rules this design keeps

- **One property model.** Every new number and colour is a row in the property registry, so it animates, takes slots and edits, and shows in `at`. Light kinds, falloffs, repeat kinds and map projections are tables of rows with functions; no `match` on a kind's name.
- **Nothing changes until used.** A scene with no light, no sphere, no extrusion, no `repeat` and no `along` draws the same bytes; each step's tests include that golden.
- **Determinism.** No randomness but the seeded lattice hash; no time but the layer's own.
- **The GPU path** keeps D74: CPU first; each pass gains a plan row when its kernel exists.
