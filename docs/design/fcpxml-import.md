Status: Draft · 2026-12-23

# `.fcpxml` import

`nakkash inspect cut.fcpxml` prints a project's sequences, the clips on their spines, what is changed of each clip and what hangs on it, as the file has them ([D356](decisions/D356-a-fcpxml-is-read-as-spines-of-clips.md)). A folder saved as `.fcpxmld` reads the same way. `nakkash import cut.fcpxml --out scene.json` turns one project into a scene ([D357](decisions/D357-a-fcpxml-imports-as-its-timelines.md)); of several, `--comp` picks one. The mapping from layers to a scene, its report and its slots are those of the [`.aep` import](aep-import.md#importing-as-a-scene), through one shared model ([D350](decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).

**Nothing here was checked against the original application.** The layout was read from openly licensed files, none of which came with a render. Whether a scene looks as the project did is not known.

```text
$ nakkash inspect cut.fcpxml
project 1.13
sequence "Main" 200x100, 25 fps
  file "/shoot/a.mov" "Opening", 0s-2s from 1s
    transform position [10, -5] scale 2 keys 1s-2s, [0.5, 0.5] to [1, 1]
    opacity 0.8, mode "4 (Multiply)"
    title "Basic Title" "Hello", 1s-2s from 3600s, lane 2
      text "Hello there", Helvetica 24
  gap "Gap", 2s-3s
  transition "Cross Dissolve", 1.5s-2.5s
```

## How a file is laid out

- **Resources** hold the formats (frame and rate), the assets (files, one each; a photo is held whatever length it is given, [D419](decisions/D419-a-still-of-an-fcpxml-is-held.md)), the effects (templates of titles, generators, transitions and filters, by the path or code the application knows them by) and the media (the sequences of compound and multicam clips). Clips name them by `id`.
- **A sequence** has one spine: clips and gaps one after another. A clip can have others connected to it, in lanes over (positive) or under it, and a connected spine is a storyline.
- **Times** are seconds as ratios, `1001/30000s`. A clip's `offset` is when it begins, on the clock of what it is in or connected to. Its `start` is what its own clock shows then; its keys, the points of its `timeMap`, its markers and the offsets of what hangs on it are on that clock.
- **A `timeMap`** gives what the source shows at moments of the clip's clock. A `conform-rate` plays a source of another rate frame for frame unless it says `scaleEnabled="0"`.
- **Positions, anchors and crops** are per cent of the frame's height, with y up and the origin in the middle. Scales are factors, turns degrees, levels of sound decibels.
- **Titles, generators and most effects are templates** the file names and does not hold. It has the words of a title with their fonts, sizes and colours, and the values given to the template.
- **Keys** state how they ease by a word (`linear`, `ease`, `easeIn`, `easeOut`, or a `curve` that is `linear` or `smooth`), never by a curve.

## What becomes of each part

| Part of the project | In the scene |
|---|---|
| Project: frame, rate, length | A composition |
| Clip, in a spine, a storyline or a lane | A layer over the time it plays. Lanes lie over one another across the whole timeline, whichever clip each hangs on |
| Compound clip, multicam clip | A layer showing the composition of that sequence, or of the chosen angle. Its sound plays with it, or from a layer of the sequence's sounds alone where the two are cut apart |
| Synchronised or joined clip | A layer of the one file in it where nothing in it is changed, else of a composition of what was joined |
| Audition | The clip that was picked |
| `timeMap`, `conform-rate` | The layer's speed, or `remap` where the speed changes |
| Fit, transform | `position`, `scale`, `rotate`, `anchor` and their keys. A picture is fitted to the frame unless its clip says otherwise |
| Crop | `trim` is a mask; `crop` and `pan` fill the frame with what is left, in a composition of the clip's own |
| Corners | The corner pin effect |
| Opacity, blend mode, fades | `opacity`, `blend` |
| Volume and its fades | `volume`; that of the only channel or role a clip plays is the clip's |
| Title | A composition of its texts, each a text layer: runs with their font, size, colour, outline, spacing; alignment; margins; a shadow. A text without a place of its own is a line under the one before |
| Dissolve, fade to a colour | Fades of the clips, or black laid over both. The clip going out stays whole under one that covers the frame |
| Transition of sound | `volume` that rises and falls at every frame |
| Generator of one colour | A solid |
| Generator of one rectangle that states its corners, colour and opacity | A composition of that rectangle ([D387](decisions/D387-a-generator-that-states-its-rectangle-is-drawn.md)) |
| Markers and chapters | The scene's `labels` |
| Files | Footage found as for `.aep`, and slots |

## What the file does not say

Each of these is a choice of ours, which no source or render confirms. The report says where one was made.

- **Eased keys.** The file has a word for an ease and no curve. An eased side leaves its key at rest; a smooth key passes at the slope of its neighbours, never past them; both reach a third into the segment.
- **Paths.** A position's path bends through the keys between its ends unless they say `linear`: each leaves its key along the line between its neighbours.
- **Fades.** `linear` is even, `easeIn` a sine that starts fast, `easeOut` one that starts slowly, `easeInOut` slow at both ends.
- **Changing speed.** Speeds change at once at the points of a `timeMap`; those marked smooth ease into one another there.
- **A pan** over a picture moves evenly.
- **Sounds that cross** rise as a sine and fall as its cosine, so the power stays the same. A dissolve of pictures is even.
- **Titles.** Sizes, places and margins are px of the frame, from its middle, and a text's first baseline is at its place. A family with a face is looked for as one name (`HelveticaNeue-Medium`), a regular face by its family. An outline is as wide as the file says whichever sign it has. Of several texts and several places in one title, the first belongs to the first.
- **A rectangle's corners** are fractions of the frame from its bottom left. In the files at hand it then frames the line of text over it, by the text's own stated place and size. How round its corners are is on a scale the file does not state: anything but 0 is drawn square. How it comes in and goes out is not stated either.
- **Not in the report, since every file has them:** that positions, anchors and crops are per cent of the frame's height, that turns are counter-clockwise, and that of two overlapping clips in one lane the later is on top.

## What is reported and left out

- **Templates.** Titles, generators, transitions and effects are drawn by templates the file names and does not hold. A title keeps its words, without what the template draws around them or how it moves them; a generator that does not state its whole picture is left out; a transition is a cut.
- **Effects**, by name. A file gives a blur its amount and a colour effect the places of its sliders, on scales no source at hand states: how many px a blur of 12 spreads, or what an exposure of 0.52 or -19 does to a level. The curves of a colour effect are data of the application's own, applied while keeping the luma, in a way that is not published. None is mapped by a guess. A shape's or a chosen colour's name (`4 (Rectangle)`, `5 (Bright White)`) does not give its size or its colour.
- **Titles.** Values of a template that change over time, text that shrinks into its margins, tab stops, underlines.
- **Captions**, which are counted.
- **Settings of clips** by the name of their element: stabilisation, colour, noise reduction, panning, loudness, several channels or roles that are changed apart.
- **Time.** Frames made between those of the source where a speed changes; the nearest is shown.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Hardened XML | `xml.rs` |
| Times, colours, addresses and the names of formats | `fcpxml/value.rs` |
| Which element holds what | `fcpxml/decode.rs` |
| The model, and the tree `inspect` prints | `fcpxml/model.rs`, `fcpxml/tree.rs` |
| Layers from clips: when, what, where, how loud | `fcpxml/layers.rs`, `fcpxml/layers/` |
| A generator's rectangle | `fcpxml/layers/rectangle.rs` |
| What it shares with `.prproj` | `timeline.rs` |
