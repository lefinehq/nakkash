Status: Draft · 2026-12-24

# `.drp` import

`nakkash inspect cut.drp` prints a project's timelines with their tracks, clips and transitions, then the compositions of nodes its clips keep. `nakkash import cut.drp --out scene.json` turns one timeline into a scene ([D405](decisions/D405-the-timelines-of-a-drp-import.md)). The mapping from layers to a scene, its report and its slots are those of the [`.aep` import](aep-import.md#importing-as-a-scene), through one shared model ([D350](decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).

```text
$ nakkash inspect cut.drp
timeline "Film" 200x100, 10 fps, 50 frames from 36000
  video
    "a.mov", 20 frames from 36000, in at 5
      file "/media/a.mov"
      zoom [2, 1]
      position [0.25, 0]
    "Title", 30 frames from 36020, in at 0, Title
      a composition of nodes
    transition "Cross Dissolve", 10 frames from 36015
```

Several timelines are a choice: the import lists them, and `--comp` takes one by name or id. Timelines without a clip are not listed. A folder with a `project.drp` and its media opens as that project, and files are found as for an `.aep`.

## How a file is laid out

- The file is a zip archive of XML. `MediaPool/…/MpFolder.xml` says which files, timelines, compound and multicam clips there are; `SeqContainer/<id>.xml` holds the tracks of one of them. Elements name each other by id (`DbId`, `MediaRef`, `Sequence`).
- A number of frames is a whole number, with `|` and eight bytes for the rest where it is none. Start, length and in point of a clip are frames of the timeline, whatever the rate of the source.
- Many elements hold bytes in hexadecimal digits: numbers, tables of named values, or a message of numbered fields, plain or packed with Zstandard. What a clip changes of its picture is such a message of filters and parameters, which have numbers and no names.
- A title, generator, effect or transition made of nodes keeps its composition in its clip, packed ([D401](decisions/D401-the-compositions-of-a-project-of-timelines-import.md)). It reads and maps as a [`.comp`](comp-import.md) does.

## What becomes of each part

| Part of the project | In the scene |
|---|---|
| Timeline: frame, rate, length, tracks | A composition, the clips of a higher track over those of a lower |
| Clip: place, in point | A layer over the same time |
| Files, stills | Footage, fitted into the frame |
| Clip of nodes: title, generator | A layer that shows its composition |
| Compound clip, a timeline on another | A layer that shows that timeline's composition; its sound, a clip of its own, a composition of the sounds alone |
| Multicam clip | A layer that shows the angle the clip names |
| Zoom, position | `scale`, `position` |
| Crop on the right | `mask` |
| Composite mode | `blend` |
| Cross dissolve | Fades of the clips. The clip going out stays whole under one that covers the frame |
| Sound clips; an even crossfade of 0 dB | Audio layers; `volume` that rises and falls at every frame |

## What is reported and left out

- **Settings of a clip** other than those above, each by its number and value: keyed ones, opacity, rotation, anchor and the other sides of a crop, scaling, stabilisation, volume. No file at hand shows which number is which.
- **Speed.** A clip that does not play as fast as its source plays at 100 %; the report says how fast it should, where a straight line gives that.
- **Effects** and plug-ins, by their names.
- **Colour grades**, of a clip or of a whole timeline: that there is one, not what it does ([D411](decisions/D411-a-drp-import-says-where-it-leaves-out-a-grade.md)). Those of groups of clips, and of a generator in the media, are not looked at.
- **Adjustment clips**, and a composition of nodes over what a clip shows. The composition can be imported by itself.
- **Transitions** other than the two above, which are cuts, and the curve of any.
- **Composite modes** without a counterpart: subtract, divide, lighter and darker colour, and those that make a matte.
- **Subtitles**, clips in further layers of a track, a second sound of a file, and the switches of a track, whose meaning is not known: a track that is switched off may be drawn.

## How sure each part is

No project at hand came with an original render. What is read rests on the files.

| What | How it is known |
|---|---|
| Place, length and in point of clips, start and length of a timeline | Agree with each other in every timeline at hand, sources of another rate too |
| Which file, timeline, angle or composition a clip shows | Ids that match |
| Position, crop on the right | One project: its positions come to whole pixels, and the two halves of its split screen meet |
| Zoom | The same project, three clips: two equal numbers of the filter that holds the position |
| Composite modes | The numbers of the application's published guide for scripts. Difference and two that make a matte occur |
| That up is positive | The same guide; no frame shows it |
| That a picture fits into the frame unless set otherwise | The application's default. A project can set another, which is not read |
| That a cross dissolve is even | Assumed, from its name |
| That the 0 dB crossfade is even in level | Assumed, from its name |

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| The archive, and the compositions of nodes | `drp.rs`, `drp/kept.rs` |
| Tables of named values; packed messages | `drp/table.rs`; `drp/message.rs` |
| Timelines, tracks, clips and files from the XML | `drp/timelines.rs` |
| What a clip changes of its picture | `drp/settings.rs` |
| The model, and the tree `inspect` prints | `drp/model.rs`, `drp/tree.rs` |
| Layers from clips | `drp/layers.rs` |
| Fades, crops and files, shared with the other formats of timelines | `timeline.rs` |

To support a setting the report names by number, find files that differ in it alone, then read it in `settings.rs` and say in `layers.rs` what it does.
