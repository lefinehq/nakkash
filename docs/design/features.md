Status: Draft · 2026-12-20

# Features

nakkash aims to match professional motion-design software for the work most videos need: layered composition, precise animation, effects and depth. This page lists what is shipped and what is planned; the [scene catalogue](scene-format.md#validation) on the documentation site lists every key, generated from the code. It was first written on 2026-11-13 as two tiers, a core tier for v1 and an extended tier for phase 2; much of the extended tier has shipped since, and is listed with the decision that shipped it.

Words in *italics* are defined in the [glossary](../glossary.md).

## Shipped

**Composition**
- Layers, *nested comps*, *pivots* and parenting
- *Bones* with two-bone *IK*: a pole or a bend, limits and stretch ([D127](decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md))
- *Filter layers*

**Animation**
- Behaviours, property tracks and keyframes with bezier easing (see [Scene format](scene-format.md#animation-at-three-levels-of-detail))
- Tracks that repeat their keys ([D149](decisions/D149-a-track-may-repeat-its-keys-lap-after-lap.md)), and tracks that follow a sound's level
- Per-character, per-word and per-line text motion
- Retiming: time remapping ([D62](decisions/D062-a-layer-may-remap-the-time-of-its-content.md)), held time on steps ([D134](decisions/D134-a-layer-may-hold-its-time-on-steps.md)) and echo ([D180](decisions/D180-echo-combines-time-offset-samples-of-a-layer.md))

**Shapes and paths**
- Rectangles, ellipses, stars and polygons, and paths
- Path operations:
  - *draw-on*, where a stroke draws itself
  - clone arrays (repeaters, [D67](decisions/D067-a-repeater-copies-the-items-above-it-as-groups.md), [D108](decisions/D108-a-repeater-copies-may-take-turns-in-time.md))
  - inset and outset ([D68](decisions/D068-an-expansion-moves-outlines-out-by-an-amount.md))
  - corner rounding ([D66](decisions/D066-round-corners-cut-sharp-corners-back-along-their-sides.md))
  - boolean combine ([D65](decisions/D065-a-merge-replaces-the-outlines-above-it-by-one.md))
  - *puppet* bends: pins over a mesh, with starch ([D130](decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md))

**Compositing**
- Masks with feather, expansion and modes ([D55](decisions/D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md))
- *Mattes*: alpha, luma and their inverses
- All standard blend modes
- Motion blur, controlled by *shutter angle* ([D57](decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md))
- Layer finishes: shadow, outer glow, inset shadow, inner glow, outline, bevel and emboss, gradient overlay and colour overlay ([D99](decisions/D099-layer-finishes-draw-where-the-layer-lands.md), [D171](decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md), [D226](decisions/D226-outline-inner-shadow-and-glow-finishes.md), [D278](decisions/D278-layer-styles-outer-glow-bevel-emboss-and-gradient-overlay-land-as-finishes.md))

**Depth and 3D**
- Layers that rotate and move in depth (`rotate-x`, `rotate-y`, `orient`, `z`), seen through a camera with perspective, dolly and orbit ([D58](decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md))
- Depth of field on the camera ([D244](decisions/D244-camera-depth-of-field-blurs-out-of-focus-3d-layers.md))
- Lights that shade 3D planes, spheres, and layers extruded into lit solids ([D159](decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md), [D160](decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md), [D161](decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md), [D191](decisions/D191-extrude-casts-a-layers-alpha-outline-into-a-lit-solid.md))

**Effects**
- **Blur:** Gaussian, box, directional, radial, vector and lens blur
- **Light and depth:** glow, drop shadow, inner shadow, bevel
- **Outline and colour:** stroke, fill, tint, tritone
- **Colour correction:** levels, curves, hue and saturation, exposure, brightness and contrast, a grade of white balance, tones and saturation ([D375](decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md))
- **Generators:** ramp, four-colour gradient, fractal noise, cell pattern, grain, grid, vignette ([D291](decisions/D291-optical-vignette-effect.md), [D376](decisions/D376-a-vignette-may-follow-its-layer-s-box.md))
- **Particles:** a particle system ([D110](decisions/D110-line-and-star-particles-and-the-particle-speed-read-off-m827.md)), a 3D particle world ([D281](decisions/D281-particle-world-simulates-3d-particles-through-a-virtual-camera.md)) and a starfield ([D138](decisions/D138-a-starfield-flies-its-layer-grid-towards-the-viewer.md))
- **Distortion:** displacement maps, turbulent displacement, wave warp ([D166](decisions/D166-wave-warp-displaces-pixels-along-a-periodic-wave.md)), spherize ([D144](decisions/D144-a-spherize-wraps-a-disc-onto-a-sphere-by-arc-length.md)), lens ([D156](decisions/D156-a-lens-bends-a-disc-by-a-share-of-the-sphere-and-cuts-the-rest.md)), corner pin ([D89](decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md)) and more

**Footage**
- Pictures (PNG, JPEG, TIFF, WebP, BMP; [D418](decisions/D418-more-still-formats.md)) and vector footage (PDF, `.ai`, EPS; [D70](decisions/D070-vector-footage-is-drawn-from-its-outlines.md), [D71](decisions/D071-eps-footage-is-drawn-by-our-own-postscript-interpreter.md))
- Video layers, played in their own time ([D47](decisions/D047-video-layers-play-their-clip-in-their-own-time.md))

**Audio**
- Place, trim, volume and fades
- Mixed into the output file
- Spectrum and waveform effects, and animation following a sound's level ([D56](decisions/D056-audio-layers-mixed-at-48-khz-and-read-by-effects.md))

**Checks**
- Analytic checks and pixel checks (see [Edits and checks](edits-and-checks.md))

**Import and variants**
- `.prproj`, `.fcpxml`, `.motn` and `.drp` projects, and `.comp`, `.setting` and `.drfx` compositions of nodes, imported in part, with a report of what was left out ([Compatibility](../compatibility.md))
- `.aep` projects read directly ([D30](decisions/D030-read-aep-projects-directly.md)), `.mogrt` templates ([D53](decisions/D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md)), and edits written back into the project ([D45](decisions/D045-export-patches-the-project-it-came-from.md))
- The variant surface: slots, roles and locks ([D44](decisions/D044-slots-are-named-values-that-layers-follow.md), [D50](decisions/D050-roles-name-what-a-master-layers-do.md), [D51](decisions/D051-locks-are-refused-in-the-edit.md)); batches and generated variants ([D52](decisions/D052-a-batch-makes-every-variant-from-one-master.md), [D78](decisions/D078-generated-variants-move-along-measured-axes-and-pass-when.md)) (see [Variants](variants.md))

**Speed**
- An opt-in GPU path for previews, within set tolerances of the CPU's frames ([D74](decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md))

## Planned

- Layout in rows, columns and grids
- More *modifiers*: jitter, link and follow
- Frame interpolation
- Colour lookup tables (LUTs)
- True 3D models (glTF)
- Lottie import, so existing animations can be brought in
- HDR output (compositing is already 32-bit float)
- A beat and style profile for variants (see [Variants](variants.md))

## 3D, in two steps

The plan of [D1](decisions/D001-3d-in-two-steps.md) was 2.5D in v1 and true 3D later. 2.5D shipped first: flat layers move and turn in 3D space, seen through a camera. Lights, spheres and extruded solids followed; models (glTF) are not built.

## Left out on purpose

See [Scope](scope.md#out-of-scope).
