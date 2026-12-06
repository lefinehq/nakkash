Status: Draft · 2026-11-14

# `.aep` import

nakkash reads `.aep` projects itself, into a typed model that keeps everything it found: what it cannot decode yet stays in the model as an opaque value with its reason, and every chunk it passes over is counted in the import report ([D30](decisions/D030-read-aep-projects-directly.md)). Mapping the model into a scene comes later.

```
$ nakkash inspect Star.aep
project 88.1, 8 bits per channel
composition 1 "Star" 400x400, 60 fps, 4s, work area 0s-4s
  layer 13 "Shape Layer 1" shape, 0s-4s
    ADBE Root Vectors Group
      ADBE Vector Group "Polystar 1"
        ...
            ADBE Vector Star Points: 2 keyframes 0s-3.98s
    ADBE Transform Group
      ADBE Position = [203, 208, 0]
      ADBE Orientation = [0, 0, 0]
report
  items: composition 1
  layers: shape 1
  effects: none
  opaque: none
  skipped: LIST:CLay 3, LIST:CPPl 1, ...
```

A text layer's document prints as its text, line count, box, and the style it starts with:

```
ADBE Text Document = text "Keep\nyour life\nsimple" (3 lines), Lato-Black 55, fill [1, 1, 1, 1], center
```

`nakkash inspect --json` prints the same model and report as JSON.

## What is decoded

| Part | Read from |
|---|---|
| File version and colour depth | `head`, `nhed` or `nnhd` |
| Folders, compositions and footage, with their folder | `LIST:Fold`, `LIST:Item`, `idta`, `cdta` |
| Footage: solids (colour), files (path), placeholders; size, rate, duration | `LIST:Pin `, `sspc`, `opti`, `LIST:Als2` |
| Layers: name, kind, source, parent, timing in composition seconds, switches, how they turn by themselves (along their path, towards the camera, towards a point of interest), blend mode, track matte | `LIST:Layr`, `ldta` |
| A composition's 3D renderer | `LIST:PRin`, `prin` |
| The property tree: groups, effects, masks, names; enabled, hidden (does not apply to the layer as it is) and separated dimensions | `LIST:tdgp`, `tdmn`, `tdsn`, `tdsb`, `LIST:sspc` |
| Effect definitions: each parameter's control, default and bounds | `LIST:EfdG`, `EfDC`, `LIST:EfDf`, `LIST:parT`, `parn`, `pard`, `pdnm`, `fnam` |
| Numbers, vectors and colours, static or keyframed with interpolation, eases and spatial tangents | `LIST:tdbs`, `tdb4`, `cdat`, `LIST:list`, `lhd3`, `ldat` |
| Expressions, ranges | `Utf8` or `expr`, `tdum`, `tduM` |
| Mask and shape paths, static or keyframed | `LIST:om-s`, `LIST:omks`, `LIST:shap`, `shph` |
| 3D orientation angles, static or keyframed | `LIST:otst`, `LIST:otky`, `otda` |
| Text documents, static or one per keyframe | `LIST:btds`, `LIST:btdk` |

Names and expressions are read as UTF-8 inside `Utf8` from file version 92, and as raw, NUL-terminated text before it.

### Text documents

A text document's body is not a chunk list but a PDF-style object syntax: dictionaries, arrays, names, numbers and strings, with numbered keys. `crates/nakkash-import/src/cos.rs` reads it with a `winnow` grammar into a tree, and `cos/de.rs` lets serde read typed records out of that tree, so each record in `decode/text.rs` is the table of the keys it uses (`#[serde(rename = "53")] fill`).

| Part of a `TextDocument` | Keys |
|---|---|
| The text, paragraphs separated by `\n` | `/1/1/i/0/0` |
| Paragraph runs: justification, indents, spacing, leading type, hyphenation, composer | `/1/1/i/0/5` |
| Character runs: font (PostScript name), size, faux styles, leading, scales, tracking, baseline shift, kerning, caps, super- and subscript, ligatures, tsume, no-break, fill and stroke colours, stroke width and join | `/1/1/i/0/6`, fonts at `/0/1/0` |
| Point or box text, with the box | `/0/8/0`, `/1/1/i/1/0` |
| The layout the project stored: each line's origin and baseline, each segment's characters, origin, width, advances and glyph ids | `/1/1/i/1/2` |

Run ranges are byte ranges into the text, converted from the file's UTF-16 counts. A run stores only the keys that differ from its style sheet, and a sheet only the keys that differ from its parent sheet, so each run's style is resolved before it is read: the document's default style (`/1/2`, `/1/3`), then each sheet from the root down, then the run.

The stored layout is what the project last drew, so our own text layout can be measured against it. The segment origins, widths and glyph ids are inferred from the samples; per-character advances are read where a file stores them, which none of the local samples do.

Layer and composition markers (`LIST:mrst`) are a stream whose keyframe times are the markers' times, and one `LIST:Nmrd` per keyframe in `LIST:mrky`: an `NmHd` (flags, cue-point parameter count, duration as a dividend over a divisor, label) and the `Utf8` comment, chapter, URL, frame target, cue-point name and parameter pairs. A stream whose last marker was removed is static with an empty `LIST:mrky`; it reads as no key. Expressions read them as marker keys: `marker.numKeys`, `marker.key(2).time`, `marker.key("Out").duration`.

## What is opaque

A property whose value the reader keeps but cannot read yet is `opaque` with one of these reasons:

| Reason | What it is |
|---|---|
| `gradient` | Gradient colours (`LIST:GCst`) whose map is laid out other than the reader knows |
| `valueless` | A stream with no value, such as a layer reference |
| `dimensions` | A stream whose dimension count the reader does not handle |
| `other_body` | A property body not in the table |

Chunks outside the property tree that the reader does not need yet (views, render settings, guides, caches) are passed over and listed under `skipped`. Across the 37 local sample projects, 674 properties are keyframed, 11,371 are static, and 28 were opaque (17 markers, read since, 5 gradients, 6 other bodies), down from 613 before orientations (538) and the 47 text documents were decoded.


## Importing as a scene

`nakkash import project.aep --out scene.json` maps the decoded project to an ordinary scene ([plan](../plans/2026-11-14-import-mapping.md)) and prints what it mapped, left at its default, ignored and could not support, with where. The tables in `crates/nakkash-import/src/map/rows.rs` say, for every group that becomes a scene item, where each property goes, how its value converts and what it is when the project leaves it out; supporting a property is adding a row. The scene is read back with `parse_document` before it is written, so an import never yields a scene the format rejects. It then lays out every text layer it wrote and holds each line against the line the project stored for it (start, baseline, width, characters, and advances where stored), and prints how far off each text is ([D35](decisions/D035-fidelity-is-measured-against-reference-renders.md)).

- Transform defaults follow the project's: position at the composition's centre, anchor at the source's centre (0 without a source, and at the top-left corner of a null, as its children are placed from there), scale 1, rotation 0, opacity 1. A layer with a source stores its anchor point in fractions of the source's size, as it stores its masks, so the import multiplies it by that size, keys and motion-path handles too, and the expression bake reads it in px ([evidence](aep-evidence.md#anchor-points)). An effect parameter's default comes from the project's own effect definitions. An effect stores its points in fractions of its layer's effect space: its source's box, else a box the size of its composition. A layer with a source has its origin at that box's top left; a shape or text layer, whose content is drawn about its own origin, has it in the box's middle, so the import measures a point from there (a ramp on a shape layer at `[0.5, 0]` starts at `[0, -540]` in a 1920 by 1080 composition). A collapsed composition, which the import writes as `collapse`, measures them in the box of the composition it sits in, from its top left. The expression bake gives expressions the box's pixels, as the original does, and the import turns what they give into the layer's.
- Masks become the layer's `mask` list ([D55](decisions/D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md)), each `ADBE Mask Atom` one item:
  - **Settings.** Its mode and whether it is inverted come from its `mkif`, as `mode` and `keep`.
  - **Id.** The `mkif` also holds the id an effect's path parameter names the mask by, which is neither its index nor the number in its name ([evidence](aep-evidence.md#effects-that-follow-a-mask)). A mask an effect follows gets a scene `id` made from its name (`Mask 5` becomes `mask-5`), and the effect names it as `along`.
  - **Path.** The path is stored in the mask space: fractions of the source's size on a layer with a source, and px on a text or shape layer. The import scales it to the layer's px, and keyed paths key for key.
  - **Defaults.** A mask that stores no path covers its whole mask space. Feather 0, opacity 100% and expansion 0 are the defaults the project leaves out.
  - **Reported.** Mask motion blur that is switched on, and a linear feather falloff on a feathered mask.
- Gradient colours (`LIST:GCst`) are a `LIST:GCky` with one `Utf8` per keyframe, each an XML property map (`prop.map`) that keeps colour stops and alpha stops apart, each stop an array of floats: offset, midpoint, then red, green, blue and alpha, or the alpha. They decode as `gradient` values; a map laid out otherwise stays opaque.
- Shape paints ([D96](decisions/D096-gradient-paints-hold-their-stops-as-items-and-dashes-are.md)):
  - **Dashes.** The properties of a stroke's `ADBE Vector Stroke Dashes`, `Dash 1`, `Gap 1` up to `Gap 3` and `Offset`, become its `dash`, `gap` up to `gap-3` and `dash-offset`, keys and expressions as any property's. The project keeps only the lengths it was given, and an odd count repeats, as SVG's dashes do: a lone `Dash 1` of 10 is a dash and gap of 10, three lengths repeat to six. Five repeat to ten, more than the scene's six, and are reported.
  - **Taper and wave** ([D124](decisions/D124-a-stroke-may-taper-and-wave-as-after-effects-strokes-do.md)). The properties of a stroke's `ADBE Vector Stroke Taper` and `ADBE Vector Stroke Wave` become its own: `Length Units` its `taper-units` (1, percent, `share`; 2 `px`), which also decides whether `Start Length` and `End Length` are percent, read as shares, or px; `Start Width`, `End Width`, `Start Ease`, `End Ease` and the wave's `Amount` from percent to shares; `Units` its `wave-units` (1 `px`, 2 `cycles`); `Wavelength` and `Phase` (degrees) as they are. Keys and expressions as any property's.
  - **Gradients.** `ADBE Vector Graphic - G-Fill` and `G-Stroke` become `gradient-fill` and `gradient-stroke`: type, start and end points, highlight length (a share) and angle, and a fill's or stroke's other properties as the solid paint's. Their colours become `stop` items, one at every offset where a colour stop or an alpha stop lies, each with the colour and the alpha both have there. A pair of neighbouring stops mixes half and half at its midpoint; where that is not halfway the import follows the curve `t^(ln 0.5 / ln m)` in 8 straight steps (an assumption, not yet measured against the original). Keyed colours key each stop's offset, colour and opacity at the gradient's key times when every key makes as many stops; otherwise every key is read at every offset any key has a stop at, and the offsets hold still. Colours the reader could not decode are reported, and the paint draws nothing.
- A layer's blend mode becomes `blend` where the scene has the same mode: add and linear dodge become `add`, and classic difference becomes `difference`. Dissolve, the stencil and silhouette modes, luminescent premultiply, alpha add, classic dodge and burn, the linear, vivid, pin and hard-mix lights, lighter and darker colour, subtract and divide are reported.
- A layer whose motion blur switch is on, in a composition with motion blur enabled, becomes `"mblur":true`. The composition's shutter angle, phase and samples per frame (`cdta`) become its `shutter` when they differ from the default `"180 -90 16"`, on the scene and on each composition.
- Time remapping becomes `remap` on a composition or video layer, its keys in the layer's own time and its values in seconds of the content ([D62](decisions/D062-a-layer-may-remap-the-time-of-its-content.md)); an expression on it is baked like any other. On a layer whose content does not play in time (a still, a solid, a null) it changes nothing a frame shows, and is ignored.
- A flat shape layer with effects is written `collapse`d: After Effects rasterises such a layer continuously and runs its effects after its transform, so their points are the composition's px from its top left ([D120](decisions/D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md)). A 3D one keeps its effects in its own box, measured from its middle. Text layers are not collapsed yet: the measurement that chose the effect space was made on shape layers alone.
- Effects: the transform effect becomes `transform`, its uniform scale or its two scales as the project sets them (skew is reported). CC Particle Systems II becomes `particles`, its units turned into px and seconds by factors read off the corpus ([D110](decisions/D110-line-and-star-particles-and-the-particle-speed-read-off-m827.md)); its Particle Type, Line when the project leaves it out, becomes `shape`, Line `line` with `streak` one frame of the composition and Star `star`; textured particles and the other types, other animations, colour maps and inherited velocity are reported. Displacement Map becomes `displacement-map`, its map layer named by the id the project keeps beside the parameter (`tdpi`). Motion Tile, Offset and Turbulent Displace become `motion-tile`, `wrap` and `turbulent-displace`; a cycled evolution, a resized layer, or pinning only one edge is reported. Mirror becomes `mirror`, its reflection centre in px of the layer and its angle in degrees ([evidence](aep-evidence.md#distortions)). Polar Coordinates becomes `polar-coordinates`, its interpolation a share and its type of conversion the setting `conversion` ([evidence](aep-evidence.md#distortions)). A setting the project leaves out takes the default of the effect's definition, as a property does. CC RepeTile becomes `repeat-tile`, its expansions in px and its tiling repeat, unfold, brick or none; the other tilings and blended borders are reported ([evidence](aep-evidence.md#distortions)). Gradient Ramp, 4-Color Gradient, Grid, Venetian Blinds and Fractal Noise become `ramp`, `four-color`, `grid`, `venetian-blinds` and `fractal-noise`, their points in px of the layer; a scatter, jitter, feather, perspective offset or cycled evolution is reported; their blending modes are read by each generator's own menu ([evidence N1](aep-evidence.md#generator-blending-modes)). Gaussian Blur and Fast Blur become `gaussian-blur`, Fast Box Blur `box-blur`, and Drop Shadow, Glow and Sharpen the effects of the same names; a glow in its own A and B colours carries them and its ramp (D137); a glow based on alpha carries it as `based-on` (D140); a glow with no operation or with an arbitrary colour map is reported. Tint, Black & White, Hue/Saturation, Exposure and Invert become the colour effects of the same names. Brightness & Contrast becomes `brightness-contrast`, its sliders as shares and Use Legacy as `legacy` ([evidence B1–B4](aep-evidence.md#brightness-and-contrast)). Solid Composite becomes `solid-composite`, its opacities as shares and its blending mode by the project's menu ([evidence S1–S2](aep-evidence.md#solid-composites)). Levels become `levels` from the five sets the project keeps in the effect's histogram data, one item for each of red, green, blue and alpha that changes anything, then one for RGB; the channel menu and the sliders only show one set and change nothing, and data laid out otherwise or keyed is reported ([evidence L1](aep-evidence.md#levels)). Audio Spectrum becomes `audio-spectrum`, reading the layer its Audio Layer names as `audio`, its display, side and checkboxes as settings and its points in px of the layer, and the mask its Path parameter names (`tdli`, 0 for none) as `along`; a path naming a mask the layer does not have, blending overlapping bands and a hue phase that follows the loudest band are reported. Curves become `curves` from the points the project keeps beside the effect's tables (`aRbp`), which the scene's spline reproduces level for level; animated curves keep their first and are reported. Pseudo effects, made only of controls, are expression controls. An effect that draws something sparse in place of what its layer draws (particles, beams, grids, audio shapes) and that the scene cannot draw yet leaves its layer drawing nothing, reported as `layers whose `<effect>` draws in their place (drawn as nothing)`, instead of the solid it would have covered.
- Keys are written in the layer's own seconds, eases as `speed(…)` with the project's speeds and influences, a linear side reaching nowhere into its span, and spatial tangents as the key's `path`.
- A colour is written opaque, its alpha 1, whatever alpha the project stores or an expression gives: the original draws its colours opaque and keeps opacity in properties of their own ([evidence](aep-evidence.md#colours)). An export writes a changed colour's red, green and blue and keeps the alpha the project stored.
- A value outside the range its property takes is clamped into it, as the original draws it: an opacity a wiggle drives past 100%, a negative roundness, a colour channel above 1 (a project that computes in floating point keeps such a colour, which the scene cannot hold yet). What an expression gives is clamped at each frame before it is fitted into keys, so the frames match. A stored key is clamped as a key; where the motion leaving or reaching it is a curve, the original interpolates first and clamps after, so the frames between can differ, and the report says so. Each clamp is reported under `clamped` with where.
- Properties marked hidden (3D-only on a 2D layer, the unused half of a separable position) are ignored. Expressions are reported and the keys under them kept, until they are evaluated. The expression bake reads a 2D layer's anchor point, position and scale as two components, as the original gives them; a 3D layer's, a camera's and a light's as three. A layer's markers read as marker keys: their time, `comment`, `duration`, `chapter`, `url`, `frameTarget`, `cuePointName`, `eventCuePoint`, `protectedRegion` and `parameters`, and `marker.key(name)` finds one by its comment.
- An expression whose whole body reads one control, `thisComp.layer("Controls").effect("Accent")("Color")`, `comp("Main").layer(…)…` or `effect("Size")(1)`, becomes a reference to a slot ([D44](decisions/D044-slots-are-named-values-that-layers-follow.md)) when the value it reads never changes. The slot is declared in the composition that reads its own control, or on the scene when the control is in the composition imported as the scene; a read of another composition stays baked. The slot holds the value most of the control's reads gave, in the scene's units for their property, so the scene draws as it did with the values written out; a read in other units, such as an opacity in percent beside rotations, keeps its baked value. Slot ids come from the control's name, `<layer>-<control>` for a control on a layer that has other effects, and are unique over the scene. A layer of controls only that draws nothing (a null, a guide, an adjustment or a switched-off layer) and that no layer has as parent or matte is left out, and the report says so. Strings the scene would read as references, such as a text `$name`, are written escaped, `$$name`.
- Roles are proposed ([D50](decisions/D050-roles-name-what-a-master-layers-do.md)): a layer named `@headline Big Title` takes the role `headline` and the id `big-title`, for the roles `headline`, `subhead`, `body`, `cta`, `logo`, `product`, `background`, `price` and `date`. Otherwise a role takes the one layer, at any depth, whose id has a part that is one of its words (`title`, `logo`, `bg`, …); two such layers propose nothing. The report lists each proposal, `roles, to confirm: headline title (from its name)`, and an edit confirms or changes it, `scene roles.headline=card/title`. The import writes no locks ([D51](decisions/D051-locks-are-refused-in-the-edit.md)): every value of a template is meant to vary, and whoever makes the variants locks what a brand keeps.
- Still footage (`.png`, `.jpg`, `.jpeg` that last no time) becomes an image layer filling the footage's size ([D41](decisions/D041-image-layers-name-their-file-and-carry-their-box.md)). The import reads no files, so the engine finds them first: a stored path that exists is taken as it is, else the file of the same name under the project's folder (eight folders deep) whose path ends with the most of the stored path's folders. `nakkash import` names it relative to the scene it writes. Footage it cannot find, image sequences, audio and other formats are reported under unsupported with why, such as `image footage it cannot find (drawn as nothing)`, at the layer's place.
- Video footage found the same way becomes a video layer filling the footage's size ([D47](decisions/D047-video-layers-play-their-clip-in-their-own-time.md)) when its codec decodes. The engine reads each found clip far enough to know its codec and hands that to the import with the paths, since the import reads no files. A clip in another codec is reported by it, `video footage in H.264 (drawn as nothing)`, so the report says what each decoder would unlock; a file that is not an MP4 or QuickTime clip stays `video footage (drawn as nothing)`. Either is written as a video layer with no file yet, `"video": null` and the footage's box, so a variant can give it one ([D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md)); footage the scene cannot draw and a placeholder are written the same way, as `"image": null`.
- Audio footage (footage without a picture) found the same way becomes an audio layer naming its file ([D56](decisions/D056-audio-layers-mixed-at-48-khz-and-read-by-effects.md)), with no box and no transform. The engine reads the first 16 KiB of each found file that is not a clip to tell its sound format; a sound in a format without a decoder (AAC in an MP4 container, AIFF) is reported by its format. The layer's audio levels, in decibels for left and right, become its `volume`, a gain of 10^(dB/20) up to +12 dB. Levels that move are keyed every frame of the composition, since the original moves between keys in decibels. Different levels for left and right play at their mean and are reported. The audio switch mutes an audio layer (`hidden`), and a composition layer whose composition plays a sound (`volume` 0). Effects on a sound are reported. The sound of video footage is not played yet.
- 3D layers and cameras ([D58](decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md)):
  - **The switch.** A layer with the 3D switch becomes `"3d":true`. On a flat layer, what only a 3D layer takes is ignored, as the original ignores it: the depth of its anchor point, position and scale, its X and Y rotation and its orientation.
  - **The transform of a 3D layer.** The rows of `TRANSFORM_3D` (`To::Split`) split each 3D vector into a point and its depth:

    | Project | Scene |
    |---|---|
    | `ADBE Anchor Point` x, y / z | `anchor` / `anchor-z` |
    | `ADBE Position` x, y / z | `position` / `z` |
    | `ADBE Position_0`, `_1`, `_2` (separated) | `x`, `y`, `z` |
    | `ADBE Scale` x, y / z | `scale` / `scale-z` |
    | `ADBE Rotate X`, `ADBE Rotate Y`, `ADBE Rotate Z` | `rotate-x`, `rotate-y`, `rotate` |
    | `ADBE Orientation` | `orient`, keys with one ease over the turn, as the original keeps them |

  - **A position's path in space.** A spatial span is written as it is when it stays at one depth: its flat path is its path. A straight span, whose handles lie on the line between its ends (within 0.001 px), keeps its keys and ease; the speed along the line in space is shared out to `position` and `z` by how far each moves. A span whose path bends in depth cannot be carried by the scene's flat spatial track and a `z` track: its `position` and `z` are keyed at every frame of the composition between its keys, from our evaluation of the path in space, timed along its length (`eval::Path3`). An expression on such a position is baked into `x`, `y` and `z`; an expression on an orientation is keyed at every frame, since its keys turn the shortest way.
  - **Cameras.** A camera layer becomes `"camera":true` with its `zoom` (`ADBE Camera Zoom`). Its anchor point is its point of interest: on a camera that turns towards it (ldta flags B bit 6, [evidence](aep-evidence.md#cameras)) it becomes `target` and `target-z`, which make the scene's camera aim; on one that does not, it is ignored. A camera's scale and opacity change nothing. A camera that leaves out its zoom has a 50 mm lens on 36 mm film over its composition's width, `width · 50/36`, and one that leaves out its position sits at the composition's centre, that far in front of it ([evidence](aep-evidence.md#cameras)). Both are written, so the scene's own rests, which depend on the box `at` resolves in, never stand in for them.
  - **Reported.** Depth of field that is switched on, `depth of field (drawn sharp)`; its focus distance, aperture, blur level and iris are ignored. Lights, `lights (drawn as nothing)`. A layer that turns along its motion path or to face the camera, and characters that turn to face it. A renderer other than the classic one, in a composition with 3D layers or cameras: the classic renderer's planes sorted by depth are what the scene draws. Extrusion is ignored, since only those renderers draw it, and materials, since only lights change them.
- A layer the scene cannot draw yet (footage it cannot find or draw, lights, adjustment layers) becomes a `pivot`, so its children keep their parent. A light is a 3D pivot that moves its children as the light moves.
- A font the project names by another name of a face the import has is that face ([D61](decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md)): a face answers to its PostScript name, its full name and its family with its style, typographic and legacy, as its own `name` table gives them, compared without case, spaces or punctuation, with a `Regular` style left out (`OpenSans-Extrabold` is `OpenSans-ExtraBold`, `IBMPlexSans` is `IBMPlexSans-Regular`). The scene names it by its own PostScript name and the report lists it under `renamed_fonts` (`fonts under another name of their face`), not as unsupported.
- A font the import does not have (the `--font` files and folders, any `--fetch-fonts` locked, and the built-in Inter) is replaced by the closest face it has: one of the same family if any, else Inter, at the same slant and the nearest weight. A missing font's weight and slant come from its PostScript name's style suffix, through the table in `crates/nakkash-text/src/fallback.rs`. Each use is reported under unsupported, such as `missing fonts, substituted (`Brand-Bold → InterVariable-Bold`)`, with where ([D40](decisions/D040-missing-fonts-are-substituted-at-import.md)).

### `.mogrt` templates

`nakkash import template.mogrt --out scene.json` opens the archive ([D53](decisions/D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md), [plan](../plans/2026-11-19-mogrt.md)), reads the project inside it as above, and imports the composition the template was made from. `nakkash inspect` prints that project.

- **The archive.** The reader reads only `definition.json`, the panel, and the project in the nested `.aegraphic` archive. Each entry is capped at 1 GiB inflated. A template with no project inside, such as one made in an editing app, is refused with why.
- **Controls become slots.** Each control of the panel becomes a slot of the scene, in the panel's order:
  - a text control becomes `text`;
  - a colour control becomes `color`;
  - a slider, angle or checkbox becomes `number`;
  - a point or scale becomes `point`.
- **Ids and labels.** The slot's id comes from the control's name, and its label is that name, `Group / Name` inside a group.
- **What follows the slot.** The project names each control's target by composition, layer and match-name path.
  - A still property the control drives follows the slot. So does a transform value the project leaves out at its default, which the import finds by its layer.
  - An expression control merges with the slot its plain reads already made, whichever composition reads it.
  - A control nothing in the scene follows, because its expressions do more than read it, is left out. The report says so: `template: 9 controls, 3 slots`, then `left out: <name> (why)`.
- **Roles.** A role of text (`headline`, `subhead`, `body`, `cta`, `price`, `date`) whose words only one text control's name has is proposed on that slot, `headline $title (from its control's name)`. This comes after a layer named for a role and before a layer id that matches.
- **Export.** `nakkash export` refuses a `.mogrt` as the project to write into until writing a template back has a reason.

The report has four counts per match name (mapped, defaulted, ignored, unsupported), the reasons things were ignored, the values clamped into range, and every unsupported feature with where it was met, substituted fonts among them, and the fonts found under another name of their face.

## What a designer would vary

Once the scene is written, the import names the values a designer would vary as slots, each with a `role` ([D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md), [plan](../plans/2026-11-24-template-slots.md)). `Options::plain` leaves them out, for tests that look at the values as written.

- **Text.** Every text layer's words become a `text` slot, except a copy of a text already met in the same composition and font, which follows its slot. The role comes from the layer's name (or a D50 `@role`), then the words (`url`, `email`, `phone`, `date`, `price`, `number`), then the size among the texts of its composition (`title`, `subtitle`, `body`, `label`). A composition named for editing (`EDIT`, `CHANGE`, `YOUR TEXT`, `PLACE`, `REPLACE`, …) comes first. Each layer gets a `fit`: `shrink` for box text, and for point text `shrink WxH`, or `wrap WxH` for several lines, where `W` by `H` is the size its lines cover as the scene's own layout sets them, measured last in the step `layout`, so the text as imported draws as before.
- **Colour.** Every place the format types as a colour (`colors::places`) is a use: fills, strokes, text runs and animators, effect and shape colours, keys of keyed colours, `bg`. Uses within `TOLERANCE` (0.04 in OKLab) of each other are one palette entry, held by the colour most used; a use that is not its entry exactly is written as a changed reference, `"$accent l-0.021 c+0.004 h+1.6 / 0.5"`. A colour track keyed frame by frame (more than 6 keys) follows its nearest entry. An expression control's colour seeds an entry of its own. Entries are named by role, `background` (the scene's `bg`, or its bottom layer covering the canvas), `text`, `accent`, `light`, `dark` and `grey`, and labelled by hue and hex, `red #E63946`.
- **Media.** Every footage file becomes an `image` or `video` slot that every layer drawing it follows, `logo` when its name or its composition's says so, `texture` when it is blended over what is below, with `"fit": "contain"` on its layers. Footage the scene cannot draw is a slot of `null`.
- **Placeholders.** An empty composition (no layers, or only nulls, cameras and hidden ones) that a visible composition layer draws, named for editing or a screen (`Placeholder`, `Screen`, `Your image`, …), is where the designer meant a picture to go. Each distinct name becomes one `image` slot of `null`, `kind` `screen` (or `logo` when its name says so), `accepts` image and video, with the `aspect` and `min-px` of the composition's size; an image layer `{"image":"$screen","box":[w,h],"fit":"cover"}` is put at the bottom of the composition, so it draws nothing until an instance gives it a file ([D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)).
- **What an instance may give.** Each slot gets a `uid` from the project (`text:<comp>/<layer>`, `footage:<item>`, `comp:<item>`, `color:#RRGGBBAA`, `duration`), so an instance stays pinned across imports. A text slot gets `overflow` (its fit's), `min-size` (three quarters of its size) and `max-lines` (the lines it takes); the `text` colour is paired with `background` at contrast 4.5; footage gets its `kind`, `aspect` and `min-px`.
- **Timing.** The scene's `dur` follows a `duration` slot in seconds, and each composition's markers within its length become its `labels`: named from the marker's comment, chapter or cue point (`Logo In` → `logo_in`), else `m1`, `m2` by order, with `<name>_end` after a marker that lasts.

The report ends with `slots to vary: 4 text, 5 colour, 1 media, 2 placeholder, 1 timing` and the compositions for editing. `nakkash slots --coverage` counts what no slot holds and `nakkash slots --verify` changes each slot and renders it.
## How to add a decoder

1. Write the record as a `binrw` struct in `crates/nakkash-import/src/record.rs`, with each field at its offset (`#[br(seek_before = at(0x..))]`) and a doc comment linking the section of the format notes it comes from. Read it with `parse`, which is the only place a `binrw` error becomes a `Diagnostic`.
2. If the record is the body of a property, add a row to `BODIES` in `crates/nakkash-import/src/decode/property.rs`. A wrapper that holds its stream's values next to the stream (paths, orientations, text documents, gradient colours) gets a `Wrapper` that lists them, one per keyframe; a value it cannot read is `Value::Opaque` with a reason from `Reason` in `model.rs`. Codes that become enums go through the `coded!` macro, so a new code is a new variant, not a new branch. A new text-document key is a field on its record in `decode/text.rs`, named by `#[serde(rename = "..")]`.
3. Read it from its list with the `Scan` methods in `decode.rs` (`require`, `optional`, `lists`), so that chunks it passes over are still counted.
4. Add a unit test that builds the chunk by hand in `tests/unit/`, check that no fixture snapshot changed by accident (`cargo test -p nakkash-import --test fixtures`), and run the local sweep: `NAKKASH_AEP_SAMPLES=<folder> cargo test -p nakkash-import -- --ignored --nocapture`. Its summed report shows how often the new part appears.

The reader must never panic or read out of bounds on any input. The property tests in `tests/unit/rifx.rs`, `tests/unit/cos.rs`, `tests/unit/decode/text.rs` and `tests/fixtures.rs` check this on random, truncated and corrupted files and text-document bodies.
