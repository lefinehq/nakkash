Status: Draft · 2026-12-29

# `.comp`, `.setting` and `.drfx` import

`nakkash inspect title.comp` prints a composition of nodes as its file has it: every tool with the inputs it states, what each is wired to, the keys of its splines, and the inputs a macro publishes ([D360](decisions/D360-node-compositions-are-read-as-data.md)). A `.setting` holds some tools without a composition around them, such as a title made to be reused, and reads the same way. `nakkash import title.comp --out scene.json` turns it into a scene of layers ([D361](decisions/D361-a-composition-of-nodes-imports-as-stacks-of-layers.md)). The mapping from layers to a scene, its report and its slots are those of the [`.aep` import](aep-import.md#importing-as-a-scene), through one shared model ([D350](decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).

```text
$ nakkash inspect title.comp
composition, 25 fps, frames 10-69, saved by "Test 1.0"
  Saver "Out"
    Input <- Over.Output
  Loader "Photo"
    file "/shoot/photo.png", 1 frames
  Merge "Over"
    Blend <- Fade.Value
    Background <- Photo.Output
    Foreground <- Title.MainOutput1
    ApplyMode = choice "Screen"
  BezierSpline "Fade"
    2 keys, frames 10-25, 0 to 1
```

## How a file is laid out

- The file is text: one table, whose entries are values or further tables. It is read as data and never run. It often ends with a zero byte.
- A tool is `Name = Kind { Inputs = { … } }`. An input holds a value, or the tool and output it is wired to (`SourceOp`, `Source`), or an expression, one line that computes it. `inspect` shows its text.
- Only what differs from the application's defaults is stated.
- Times are frames, which may be fractions or negative. Positions are fractions of the picture with y up.
- A spline's handles are absolute points, a frame and a value, so a segment is a cubic from a key through its right handle and the next key's left one.
- A group or a macro holds its own `Tools`, the inputs it publishes (`InstanceInput`) and its outputs (`InstanceOutput`).

- Defaults and units, and how each was found, are in [D361](decisions/D361-a-composition-of-nodes-imports-as-stacks-of-layers.md).

## In a `.drfx` bundle

A `.drfx` is a zip archive of `.setting` files. Each is a composition under its file's name, which `--comp` chooses by where there are several ([D402](decisions/D402-an-archive-is-known-by-what-is-in-it.md)).

## In a `.drp` project

A title, generator, effect or transition of a [`.drp` project](drp-import.md) that is made of nodes keeps its composition in its clip, packed. Each imports as a `.comp` with the same content does ([D401](decisions/D401-the-compositions-of-a-project-of-timelines-import.md)):

- **On a timeline** a title or generator plays as a clip ([D405](decisions/D405-the-timelines-of-a-drp-import.md)). `--comp` with the clip's name imports it by itself; where two are called the same, their ids tell them apart.
- **A clip that keeps several versions** shows the one it says. The others are counted in the report.
- **A composition that states no size or rate** has those of its timeline.

## What becomes of each part

| Part of the composition | In the scene |
|---|---|
| `Saver`, `MediaOut` | A composition; `--comp` picks one by name. Two that take the same picture are one |
| `Merge` | Its foreground over the layers of its background: `Center`, `Size`, `Angle`, `Blend` as `position`, `scale`, `rotate`, `opacity`, `ApplyMode` as `blend` |
| `MultiMerge` | Its layers over its background, the first of `LayerOrder` lowest; `LayerEnabled` as `opacity` where it is keyed |
| `Transform` | The layer's transform about `Pivot`, sizes per axis and flips too. Those after the first are null layers it hangs from |
| `MotionBlur` of a transform, merge, text or mask | `mblur` on its layer, over its own shutter ([D408](decisions/D408-each-tool-of-a-composition-of-nodes-blurs-its-own-motion.md)) |
| `Edges` of a transform or merge | The picture repeated or mirrored past its edges by `motion-tile`, as far as the frame shows it ([D409](decisions/D409-past-its-edges-a-moved-picture-goes-on.md)) |
| `Dissolve` | Its foreground fading in by `Mix` |
| `Switch` | The picture of the input its `Source` names ([D491](decisions/D491-a-switch-shows-the-picture-its-number-names.md)) |
| `Scale`, `BetterResize` | A composition of the new size with the picture stretched to it |
| `Crop` | A composition of the window's size, `XOffset` and `YOffset` px from the bottom left of the picture |
| `SetDomain` that sets one | A mask along the domain's sides; nothing where the domain has no area |
| `Background` | A solid, or a shape with a linear or radial gradient |
| `sRectangle`, `sEllipse`, `sNGon`, `sStar`, `sPolygon` | A rectangle, an ellipse or a path in a shape layer, filled or outlined, with joins, caps and `WriteLength` as a trim |
| `sMerge`, `sTransform`, `sRender` | Groups in the shape layer, and the layer itself |
| `sBoolean`, `sGrid`, `sOutline`, `sExpand`, `sChangeStyle` | Merged outlines, a `repeater` each way, a stroke, an `expand`, and the paint of what they are wired to ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `sText` among shapes | A text layer, once for each cell of an `sGrid` ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `sDuplicate` | A `repeater` on the shape: `Copies` more of it, each a step of `XOffset`, `YOffset`, `XSize`, `YSize` and `ZRotation` further ([D400](decisions/D400-copies-of-shapes-and-texts-that-are-counted.md)) |
| `TextPlus` | A text layer: its words, keyed ones too, font, size, colour, alignment, tracking and line spacing ([D388](decisions/D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md)). Its shading elements, eight at most, are a text layer each: letters, outlines, shadows, and boxes as the style's `box`, with a gradient over letters as its `gradient` ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)). Tracking, colours, the size, slant and angle of letters and the write-on range that move are animators, a font that changes a layer for each ([D406](decisions/D406-what-moves-of-the-letters-of-a-composition-of-nodes.md)) |
| A `TextPlus` turned about X or Y, or moved in depth | A 3D text layer in a composition with a `camera` ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| A `TextPlus` in a frame, along a path or around a circle | A text placed by the frame and its scroll, or with a `path` ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `MultiText` | A text layer for each of its texts ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `RectangleMask`, `EllipseMask`, `PolylineMask`, `TriangleMask` | Masks of the layer, combined as their paint modes say, with their soft edges as `feather` and their borders as `expand`; one that is a line, as an outline with its ends apart is, is a matte ([D407](decisions/D407-masks-of-a-composition-of-nodes-move-and-may-be-lines.md)) |
| A mask where a picture is taken, such as one a `Transform` moves | White, cut to the mask ([D415](decisions/D415-a-mask-of-a-composition-of-nodes-is-a-picture-too.md)) |
| A picture as a mask, a `BitmapMask` of its alpha, a colour or its luminance, between `Low` and `High` | A matte by the picture's alpha, or by that channel made its alpha ([D421](decisions/D421-masks-made-of-pictures-and-lines-join-others.md)) |
| Such a mask, or a line, wired with others | A matte of them all, joined as their paint modes say |
| `ChannelBoolean` that adds, subtracts, multiplies, compares or mixes two pictures | The two with the `blend` that does it, for the colours and for the alpha ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `ChannelBoolean` that takes channels as they are | `shift-channels`; with an opaque alpha, its pictures added over black |
| `AlphaMultiply` after a `ChannelBoolean` that set another alpha | The picture over black, cut to that alpha |
| `MatteControl`: a garbage matte, a cleared or solid matte, the foreground's alpha | A matte or a mask, or the picture over black |
| `BrightnessContrast`, `ColorCorrector` | Gain, brightness, tone and the tint of its wheel, as `levels`, `tint` and `tritone`; with its alpha, `opacity`, or a matte of the alpha between its limits ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `Blur` | `gaussian-blur` of the picture ([D389](decisions/D389-blurs-and-soft-edges-of-a-composition-of-nodes.md)) |
| `DirectionalBlur` | `directional-blur`, over what is behind or on both sides ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `DVE` | A 3D layer before a `camera` ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `Merge` with an operator | A matte of one by the other, or both added ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `Paint` with a `PolylineStroke` | A shape layer over the picture ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) |
| `Renderer3D` over `Merge3D`, `Transform3D` and `Camera3D` | A composition of 3D layers, nulls and a `camera` ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)) |
| `Text3D` | A 3D text layer, a solid where it has a depth or a bevel, with its materials ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)) |
| `Shape3D` that is a cylinder | A 3D layer with a `roll` ([D462](decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md)) |
| `Shape3D` that is a ball or a flat sheet | A `sphere`, with its sweep as `sweep-start` and `sweep-end`, and a 3D layer ([D489](decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md)) |
| The picture on `ImageInput` of a `Camera3D` | A 3D layer before the camera, as wide as it sees at `IDepth` |
| Shadows of a `LightSpot` | `shadow`, `shadow-softness` and `shadow-bias` of its light: those of balls and sheets, not of letters or cylinders ([D488](decisions/D488-a-spot-light-casts-shadows.md)) |
| A scene of one displaced or twisted plane | The effect `sheet` ([D474](decisions/D474-a-drawing-on-a-sheet-in-space.md)) |
| `LightAmbient`, `LightDirectional`, `LightPoint`, `LightSpot` | Light layers ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)) |
| `SoftClip` | The camera's `opaque-at` and `clear-at` ([D461](decisions/D461-a-camera-cuts-what-is-too-near-and-fades-what-is-far.md)) |
| `Glow`, `SoftGlow`, `Shadow` | Blurred copies of the picture over or under it ([D463](decisions/D463-glows-a-key-of-light-and-the-tint-of-a-wheel.md)) |
| `LumaKeyer` | A matte by the light of the picture ([D463](decisions/D463-glows-a-key-of-light-and-the-tint-of-a-wheel.md)) |
| `ErodeDilate` | `minimax` ([D460](decisions/D460-a-prism-and-blocks-of-a-size.md)) |
| `TV` | `row-slip` ([D464](decisions/D464-rows-slip-as-a-television-shows-them.md)) |
| `Duplicate` | The picture once for each copy ([D457](decisions/D457-the-rest-of-the-titles-of-a-drp.md)) |
| `FilmGrain` | `grain`, new at every frame ([D404](decisions/D404-the-film-grain-of-a-composition-of-nodes.md)) |
| `FastNoise` | The effect `simplex-noise` on a layer of its own ([D465](decisions/D465-simplex-noise-and-what-it-is-for.md)) |
| `Displace` | `displacement-map` by the picture that displaces, from its resting level ([D466](decisions/D466-a-map-may-move-from-any-level-and-draw-nearer.md)) |
| `sJitter`, `PerturbNumber`, copies at random | The very numbers the original draws from the seed in the file ([D467](decisions/D467-what-a-composition-draws-by-chance-is-known.md)) |
| `Expression`, a modifier | The number or the point it computes, as an expression does; points of an outline that inputs place follow them ([D483](decisions/D483-points-an-input-places-and-an-expression-that-computes-one.md)) |
| `Loader` | Footage found as for `.aep`, each clip where it lies |
| `MediaIn`, a picture a macro takes from outside, a `Loader` without a file, the first of the loose tools of a `.setting` | A placeholder ([D420](decisions/D420-what-loose-tools-are-put-after-is-a-placeholder.md)) |
| `TimeStretcher` | `remap` |
| `BezierSpline`, `PolyPath`, `XYPath`, `Vector` | Keys with their eases; a position along a path, or with keys for each side |
| `StyledTextFollower` | An animator with a `stagger`: the letters take turns at what it does ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)) |
| `KeyStretcher`, `KeyStretcherMod` | The keys where they come to lie in a clip of its length ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)) |
| `PipeRouter`, `ChangeDepth`, a tool that is switched off | Its input as it is |
| Inputs a macro publishes | Slots, in the order of its panel, where one property follows the input, itself or through expressions that only name it |
| `LUTLookup`, `Calculation`, modifiers that give a number | Keys, as of an expression ([D414](decisions/D414-modifiers-that-compute-a-number-are-run.md)); only an `Easing` stops at its ends ([D487](decisions/D487-only-an-ease-stops-at-its-ends.md)) |
| An expression | Its value, or keys that hold it at every frame ([D362](decisions/D362-one-line-expressions-of-a-composition-of-nodes-are-evaluated.md)) |

## What is reported and left out

- **Expressions that are not evaluated**, each with its input and why; the value stored beside it is used. The report counts those that are.
- **Tools without a counterpart.** Their input goes through as it is; one that draws from nothing draws nothing.
- **Inputs a drawn tool states that the import does not read**, by name.
- **Of a text**: styles of single characters, lines broken by a frame, the own pivots of words and lines, keys on how it hangs, and the size of one that moves or has several parts where an expression reads it. A gradient on a box is laid over the box, which the original does not do.
- **Channels and mattes** in any other form: an alpha changed without its colours, `AlphaMultiply` on a picture whose alpha is its own, mattes made of one colour or combined by an operation ([D385](decisions/D385-windows-stacks-and-mattes-of-a-composition-of-nodes.md)).
- **Of a `MultiMerge`**: any setting of a layer besides its picture and its switch.
- **Of a mask**: the soft edge of one made of a picture.
- **A blur of some channels alone**, and what a `ColorCorrector` does besides gain, brightness and one wheel for all of the picture.
- **Of a scene**: the shadows of letters, of cylinders and of lights other than spots, a soft edge that widens the farther a shadow falls, reflections, textures of letters and of balls, shapes other than letters, balls, sheets and cylinders, and turns in another order than about X, Y and Z ([D458](decisions/D458-scenes-of-letters-and-lights-in-space.md)).
- **What the file leaves open**: a `.setting` states no length, and often no rate or size. The length is taken from its last key or `GlobalOut`, else 5 seconds.
- **Published inputs** that no single property follows, such as the width of a rectangle alone.

## Sizes, and what confirms them

| What the file states | What it is, `w` being the picture's width in px | Confirmed by |
|---|---|---|
| `Size` of a text | A line, the font's ascent and descent, is `0.8 * Size * w` px high | A recording of the original: seven fonts, five sizes |
| `LineSpacing` | Lines are that many of those apart | Five spacings |
| `CharacterSpacing` | `(CharacterSpacing - 1) * Size * w` px between letters | Seven settings |
| A text that hangs from its bottom | The foot of its last line is on its centre | Every frame measured |
| A text that hangs from its top or middle | The foot of its first line is an em, less the font's descent, below its centre, or half of that | Ten fonts, by the original's own frames ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)) |
| `BorderWidth` of a filled mask | Grows it by half of it on each side | The same, one mask |
| A text that hangs from its right | Its last letter ends on its centre | Seven trackings |
| `Copies` of an `sDuplicate` | How many are drawn besides the shape itself | Dashes along the sides of boxes, which only then reach the dashes of the corners evenly |
| `SoftEdge` of a mask | A Gaussian of `0.435 * SoftEdge * w` px standard deviation | One edge, in one frame; two masks, by the original's own frames |
| `XBlurSize` of a `Blur` | The same, of `XBlurSize / 720` | The 720 by the application's guide; the rest by two texts in one frame |

## What the file does not say

Each of these is a choice of ours, which no source or original frame confirms:

- **The last letter of a write-on range** fades in as the range reaches over it.
- **A motion blur that states no `ShutterAngle`** has a shutter that is open for half a frame. The report names it.
- **Filters of a blur** other than a Gaussian are drawn as one of the same size. Each is named in the report.
- **A film grain** has its strength as the standard deviation of the levels, from 0 to 1, in cells of 1 px. It is as strong in the dark and the light as between them. Each is named in the report.
- **Copies of a shape that move and turn or grow at once**: copy `n` takes `n` times the move and `n` times the turn, both from the first. Each is named in the report.
- **A picture as a mask** cuts by its alpha, unless the file names another channel, which is reported.
- **The layers of a `MultiMerge`** lie in the order it states, from the lowest up. Every file at hand states them as they count.

## Expressions

An expression is one line that computes an input from the frame, numbers and other inputs. It is run by a small evaluator, never as a script:

| Form | Examples |
|---|---|
| Arithmetic, on points too | `0.5 + 0.1*2^3`, `7 % 3`, `Point(0.5, 0.5) + Shift * 2` |
| Conditions | `iif(time > 12, 1, 0)`, `Mode == 0 and 1 or 0`, `not (A.Size < 1)` |
| The frame and the composition | `time`, `comp.RenderStart`, `comp:GetPrefs().Comp.FrameFormat.Rate` |
| Other inputs | `Title.Center.Y`, `self.Size`, `Width`, `Title.Size[time - 5]`, `Title:GetValue("Size", time - 5)` |
| The size of a picture | `Title.Output.Width`, `Over.Background.OriginalHeight` |
| Functions, with or without `math.` | `sin cos tan asin acos atan atan2 deg rad exp log log10 pow sqrt abs floor ceil min max fmod`, and `pi` |
| Texts | `Text("Take " .. Take.Value)`, `tonumber("3")`, `#Title.StyledText.Value`, `Title.StyledText.Value:gsub("\n", "")` |

Angles are in radians. `gsub` takes plain characters, not patterns that stand for others. What the form does not have, such as `random`, another method of a text, or a script that starts with a colon, is not evaluated.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Text into tables, bounded | `nodes/table.rs` |
| Which entry holds what | `nodes/decode.rs` |
| The model, and the tree `inspect` prints | `nodes/model.rs`, `nodes/tree.rs` |
| Names, wires, groups and instances | `nodes/graph.rs` |
| Splines into streams with eases | `channel.rs` |
| One-line expressions | `nodes/formula.rs`, `nodes/layers/computed.rs` |
| Modifiers that compute a number | `nodes/modifier.rs`, `nodes/layers/computed.rs` |
| Outputs into compositions, and the report | `nodes/layers.rs` |
| The compositions on the clips of a `.drp` | `drp.rs`, `drp/kept.rs` |
| The files of a `.drfx` | `drfx.rs` |
| Several compositions as one project | `nodes/several.rs` |
| Merges and transforms, windows, colours and files, shapes, texts and their letters, masks, mattes and channels, effects, time, slots | `nodes/layers/` |
