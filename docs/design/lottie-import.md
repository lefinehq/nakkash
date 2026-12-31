Status: Draft · 2026-12-27

# Lottie import

`nakkash inspect card.json` prints what a Lottie file holds: its layers with their times, parents and mattes, the shapes, masks and effects on them, its assets and its slots ([D440](decisions/D440-a-lottie-file-is-read-by-what-it-holds.md)). `nakkash import card.json --out scene.json` turns one into a scene ([D441](decisions/D441-a-lottie-file-imports-as-its-player-draws-it.md)). Both take a plain `.json` file and a `.lottie` archive. The mapping from layers to a scene, its report and its slots are those of the [`.aep` import](aep-import.md#importing-as-a-scene), through one shared model ([D350](decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).

**The picture to match is the original player's.** A file is drawn as [lottie-web](https://github.com/airbnb/lottie-web) 5.13.0 draws it with SVG, also where the [specification](https://lottie.github.io/lottie-spec/) or the project it was exported from says more.

```text
$ nakkash inspect card.json
animation "Card" version 5.7.4 200x100, 30 fps, frames 0-60
  slot "ink"
  shapes "Drawn" #2, frames 0-60, in #3, matte 1, keyed p
    effect "Shadow"
  text "Title" #4, frames 0-60 "aa\na" in Own-Bold 20
  asset "photo", 4x4 "photo.png"
```

## What becomes of each part

| Part of the file | In the scene |
|---|---|
| Animation | A composition on a transparent background. An archive gives one for each animation it lists; `--comp` picks |
| Shape layer | Shapes: rectangle, ellipse, star, path; fill, line with dashes, gradients with their own opacity stops; groups, trim, repeater, round corners, zigzag, offset, pucker and bloat ([D451](decisions/D451-a-bloat-swells-the-sides-of-an-outline.md)) |
| Text layer | Live text with its ranges and animators, set in the outlines the file keeps ([D442](decisions/D442-a-text-is-set-in-the-outlines-its-file-keeps.md)) |
| Picture, sound | Footage. What is inside the file is saved beside the scene ([D438](decisions/D438-files-inside-a-project-are-saved-beside-its-scene.md)) |
| Solid, null | A rectangle, a null |
| Composition | A composition, one for each size it is cut to; its start, stretch and time remap |
| Transform | `position`, `scale`, `rotate`, `anchor`, `opacity`, each side by itself where the file has it so; in space for layers turned out of the plane |
| Key | A key with the file's own ease, `cubic(…)` ([D439](decisions/D439-a-key-may-keep-its-ease-as-a-curve-of-its-own.md)), and its path |
| Parent, matte, blend mode | The same |
| Mask | A mask: add, subtract, intersect, none; its opacity, inverse and offset |
| Effect | Tint, fill, stroke, tritone, drop shadow, set matte, Gaussian blur |
| Expression | Evaluated and fitted into keys ([D38](decisions/D038-expressions-are-baked-at-import.md)). Controls it reads are kept for that |
| Marker | A label |
| Slot | A slot of that name for a number, a point or a colour. Texts, colours and pictures without one get slots as in every import |

## What the player decides

Each of these was read from the player's behaviour, and none is in the specification.

- **Frames.** The first frame drawn is the first whole one, and the length is rounded down to whole frames. Keys inside a composition count from its own start.
- **Layers without a start time** (`st`) never show.
- **Hidden shapes.** `hd` hides a path or a style, but neither a group nor a modifier.
- **Mattes and merged paths.** A matte is the layer above unless the file names one. Merged paths are drawn one by one.
- **Masks.** An open path cuts away everything. Modes other than subtract and intersect add. Feather does nothing.
- **Space.** No perspective, no camera, and layers in their order whatever their depth.
- **Fills as effects** cover the whole layer, whatever mask and feather they name.
- **Blurs average light** ([D446](decisions/D446-a-blur-may-average-light.md)). A shadow's standard deviation is a quarter of its softness.
- **Blend modes** other than the sixteen of the web draw as normal, and nothing blends with the page behind the file.
- **Compositions** are cut to their size and blended as one, yet stay sharp when enlarged ([D445](decisions/D445-a-composition-may-be-drawn-where-it-lands-and-stay-whole.md)).
- **A rounded star** has handles of a quarter of the arc between its points. The import scales its roundness to that where the number of points does not move.
- **Colours** are cut to whole levels of 255. A gradient's stops stand at whole percents, and its colours and opacities mix apart ([D447](decisions/D447-a-gradient-may-mix-colour-and-opacity-apart.md)).
- **Texts.** A carriage return ends a line, a line feed does nothing, and a justified text is set from the left.
- **The stroke effect** paints with a hard edge, whatever hardness the file names.
- **Repeaters.** The last copy has the end opacity. A scene's repeater reaches it one copy later, so the import writes the value that makes up for it, where neither the number of copies nor the fade moves; the report names the others.

## Where the import does better than the player

These are faults of the player that show in few files. The import draws what the file says, so the measurement counts them against it.

- **Letters of files older than 4.8** are built and then left hidden. The import draws them, as the player of their time did.
- **An inverted mask** is inverted only inside a box of the composition's size that starts at the layer's origin. A centred layer keeps what its mask should cut away. The import inverts everywhere.
- **An offset** moves a curve by its handles, near its true parallel but not on it, rounds a corner by one curve, and measures the limit of a miter in px, not in amounts. The import draws the parallel, an arc, and the limit as the file means it.
- **A zigzag** moves the ends of an open path across the line that would close it, and spaces the ridges of a curve by its parameter. The import moves the ends across the path and spaces the ridges evenly.
- **A repeater of a repeater** draws copies too many.
- **`loopIn('cycle')`**, and `'pingpong'` in every second round, reads the wrong time where the first key is not at 0, so a limb that should already walk stands still until then. The import loops it.
- **A key whose ease goes below its start** on a curved path leaves the layer where it was in the frame drawn before. The import carries it on past the start.

## What is reported and left out

- **What the player does not draw either:** merged paths, a mask's feather, the mask modes lighten, darken and difference, cameras, layer styles, motion blur, twist, and effects other than those above.
- **What the player draws and a scene does not get:** a fill's own blend mode, the effects levels and transform, a skewed layer, characters drawn as compositions, themes and state machines of an archive.
- **Expressions** that fail, or that read what the import does not offer, keep the value stored beside them.
- **References to a layer, a matte or an asset that is not there.**
- **Every key the reader does not know,** by its name and how often it is there.

## How it is measured

| 516 openly licensed files, 504 of them drawable by the player | First version | 1.3.0 |
|---|---|---|
| Files that pass | 151 | 320 |
| Frames that pass, of 8020 | 3081 | 6049 |
| Mean error | 0.0141 | 0.0049 |

Of the 184 files that do not pass, 91 have a middle frame that lies, but for 1 % of it, between the reference and what the player draws at its own size. What is left there are fine edges and edges that lie on each other, which the eye does not see. The others are led by the parts left out above, by the faults of the player the import does not repeat, by zigzags, offset paths and turned pictures that come close without passing, and by more of those edges.

The reference is the player itself, in a browser, held at one frame at a time. Eight frames of each file are compared, spread over its length, once over white and once over black, with the rule of [Quality](quality.md): a frame passes when at most 1 % of what it draws is more than 4 of 255 levels off. A file passes when all sixteen do. Five things about the reference matter:

- **It is drawn up to 16 times larger and averaged down.** At its own size a browser is off by more than the rule allows on small round shapes.
- **Edges that lie on each other** then cover exactly what they cover. At its own size the player lets the shape below shine through such an edge, and so does nakkash. This counts against us.
- **Pictures** keep their pixels as squares, unless the file enlarges them.
- **Blurs** are given the spread they ask for. A browser that draws in software makes them 6 % narrower than one with a graphics card.
- **Shadows** are drawn whole. By default the player cuts them at the box of their layer, which a page can change.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Recognising a file, archives, media inside | `lottie.rs` |
| Numbers, flags and colours as exporters wrote them | `lottie/value.rs` |
| The kinds of shape and their properties | `lottie/kinds.rs` |
| Which key holds what, and the differences between versions | `lottie/decode.rs` |
| The model, and the tree `inspect` prints | `lottie/model.rs`, `lottie/tree.rs` |
| Layers, compositions, transforms, masks, slots | `lottie/layers.rs` |
| Keys and eases | `lottie/layers/stream.rs` |
| Shapes; effects; texts | `lottie/layers/shape.rs`, `effect.rs`, `text.rs` |
| The font made of a file's outlines | `lottie/layers/glyphs.rs` |
| Expressions as exporters write them | `lottie/layers/expression.rs` |
