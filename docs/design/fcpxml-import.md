Status: Draft · 2026-12-23

# `.fcpxml` import

`nakkash inspect cut.fcpxml` prints a project's sequences, the clips on their spines, what is changed of each clip and what hangs on it, as the file has them ([D356](decisions/D356-a-fcpxml-is-read-as-spines-of-clips.md)). A folder saved as `.fcpxmld` reads the same way. Turning one into a scene is not built yet.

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

- **Resources** hold the formats (frame and rate), the assets (files), the effects (templates of titles, generators, transitions and filters, by the path or code the application knows them by) and the media (the sequences of compound and multicam clips). Clips name them by `id`.
- **A sequence** has one spine: clips and gaps one after another. A clip can have others connected to it, in lanes over (positive) or under it, and a connected spine is a storyline.
- **Times** are seconds as ratios, `1001/30000s`. A clip's `offset` is when it begins, on the clock of what it is in or connected to. Its `start` is what its own clock shows then; its keys, the points of its `timeMap`, its markers and the offsets of what hangs on it are on that clock.
- **A `timeMap`** gives what the source shows at moments of the clip's clock. A `conform-rate` plays a source of another rate frame for frame unless it says `scaleEnabled="0"`.
- **Positions, anchors and crops** are per cent of the frame's height, with y up and the origin in the middle. Scales are factors, turns degrees, levels of sound decibels.
- **Titles, generators and most effects are templates** the file names and does not hold. It has the words of a title with their fonts, sizes and colours, and the values given to the template.
- **Keys** state how they ease by a word (`linear`, `ease`, `easeIn`, `easeOut`, or a `curve` that is `linear` or `smooth`), never by a curve.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Hardened XML | `xml.rs` |
| Times, colours, addresses and the names of formats | `fcpxml/value.rs` |
| Which element holds what | `fcpxml/decode.rs` |
| The model, and the tree `inspect` prints | `fcpxml/model.rs`, `fcpxml/tree.rs` |
