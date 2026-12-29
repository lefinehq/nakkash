Status: Draft · 2026-12-29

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
| Files, stills | Footage, laid into the frame as the clip says: fitted, filling it, stretched or as large as it is |
| Clip of nodes: title, generator | A layer that shows its composition |
| Compound clip, a timeline on another | A layer that shows that timeline's composition; its sound, a clip of its own, a composition of the sounds alone |
| Multicam clip | A layer that shows the angle the clip names |
| Position, zoom, anchor, rotation, flips | `position`, `scale`, `anchor`, `rotate` |
| Pitch, yaw | A `corner-pin` |
| Crop and its softness | `mask` and its `feather` |
| Opacity, composite mode | `opacity`, `blend` |
| Fades of a clip | Keys of `opacity` |
| Speed, backwards and still too | `stretch`, or a keyed `time-remap` where it changes |
| Dissolves | Fades of the clips; one that adds or takes the lighter of both is a layer of its own with that `blend`; one that blurs has a `gaussian-blur` |
| Wipes and irises | A keyed `mask` on the clip that comes in |
| Push, slide, split, barn door | Keys of `position`; a clip that parts is a layer for each part |
| Dip to colour | A black over both |
| Sound clips; an even crossfade of 0 dB | Audio layers; `volume` that rises and falls at every frame |

## What is reported and left out

- **Settings of a clip** other than those above, each by its number and value: keyed ones, a lens correction, stabilisation, volume.
- **Speed of a sound**, which plays at 100 %, and a change of speed along a curve.
- **Effects** and plug-ins, by their names.
- **Colour grades**, of a clip or of a whole timeline: that there is one, not what it does ([D411](decisions/D411-a-drp-import-says-where-it-leaves-out-a-grade.md)). Those of groups of clips, and of a generator in the media, are not looked at.
- **Adjustment clips**.
- **Parts of a composition of nodes** that have no counterpart, each by its name: noise and what it displaces, what shakes or jitters at random, shadows thrown in a scene, plug-ins ([`.comp` import](comp-import.md)).
- **Transitions** made of nodes or by a plug-in, which are cuts, and what is changed of any: its angle, border or curve. A wipe between pictures of which one leans is a cut too.
- **Composite modes** that make a matte.
- **Subtitles**, clips in further layers of a track and a second sound of a file.

## How sure each part is

Projects made for it in the original application, each clip different in one setting, are compared with the application's own frames without loss ([D455](decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md)). What such a pair shows is certain; the rest rests on the files.

A case is the same where in none of its compared frames more than 0.3 % of the pixels differ by more than 40 of 255 levels in a channel, nor the largest channel by 1.5 levels on average. Titles are mostly black, so for them it also takes that less than 1 % of what is drawn differs so by more than its edges.

| What | Cases | The same | What differs |
|---|---|---|---|
| Settings of a clip: opacity, rotation, position, zoom, anchor, flips, crop, lean, how it is fitted | 38 | 37 | A lens correction |
| The same, stronger and together | 29 | 28 | A lean past the eye |
| Composite modes | 32 | 30 | Hue and saturation, by 2 levels |
| Transitions, 16 to 9 | 26 | 25 | The edge of a spiral, by its smoothing |
| Transitions, 9 to 16 | 19 | 17 | The edges of a spiral and a push |
| Transitions between clips that do not fill the frame, over other tracks | 23 | 23 | |
| Speed, frame rates, mixed frames, fades | 14 | 14 | |
| Timelines in timelines, compound clips, clips and tracks that are off | 29 | 29 | |
| Plain texts: ten fonts, sides, lines, tracking | 53 | 53 | |
| Compositions of nodes: backgrounds, shapes, masks, merges, blurs, colours | 60 | 59 | A `BrightnessContrast` of everything at once, by 2 levels |
| Keys, paths and modifiers, and compositions over a clip | 19 | 19 | |
| Shading elements: outlines, shadows, boxes, softness | 48 | 45 | A glow without an end, a gradient on a box or on a whole text |
| Offsets, see-through colours, slanted faces | 44 | 44 | |
| Eases, letters in turns, masks on a tool, channel operations | 44 | 42 | A division by nothing; letters that take turns over two lines |
| Gradients, dashes, sizes and slants of letters | 47 | 41 | Gradients on boxes, a glow without an end, the dots of one dotted line |
| Alignment, frames, vectors, lean of texts | 32 | 31 | Lines a frame wraps |
| Fades and offsets of what has a hole or an alpha | 44 | 44 | |
| One setting each of a text, a follower, a merge, a shape or a filter ([D456](decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md)) | 312 | 267 | Noise and displacement as tools; a gradient on a box (11); and others |
| The titles the application comes with, as they are | 111 | 101 | Seven that draw at random or by a noise; a scene whose light throws shadows; an outline as thick on the frame as in the text, of a text turned in depth; lines that lead to a place on the picture |

Not compared, since the application's interface for scripts makes none or the free version draws none: adjustment clips, keys on a clip's own settings, changed transitions, subtitles, colour grades, sound, a lens correction, and titles of the application that nobody changed, of which a file holds the name alone.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| The archive, and the compositions of nodes | `drp.rs`, `drp/kept.rs` |
| Tables of named values; packed messages | `drp/table.rs`; `drp/message.rs` |
| Timelines, tracks, clips and files from the XML | `drp/timelines.rs` |
| What a clip changes of its picture | `drp/settings.rs` |
| The model, and the tree `inspect` prints | `drp/model.rs`, `drp/tree.rs` |
| Layers from clips | `drp/layers.rs` |
| The shapes of transitions | `drp/joins.rs` |
| Fades, crops and files, shared with the other formats of timelines | `timeline.rs` |

To support a setting the report names by number, make projects that differ in it alone and render them in the original, then read it in `settings.rs` and say in `layers.rs` what it does.
