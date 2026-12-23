Status: Draft · 2026-12-23

# `.prproj` import

`nakkash inspect project.prproj` prints a project's sequences, tracks, clips and components as the file has them. `nakkash import project.prproj --out scene.json` turns one sequence into a scene ([D351](decisions/D351-a-prproj-imports-as-its-sequences.md)). The mapping from layers to a scene, its report and its slots are those of the [`.aep` import](aep-import.md#importing-as-a-scene), through one shared model ([D350](decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).

```text
$ nakkash inspect intro.prproj
project 40
sequence "Main" 400x200, 25 fps, 6s
  video 1
    file "/shoot/a.mov" "a.mov", 0s-3s from 0s
      ADBE Opacity
        1: 2 keys 0s-1s, 0 to 100
        3 = choice 10
      ADBE Motion
        1: 2 keys 1s-2s, [0.25, 0.5] to [0.75, 0.5]
        2 = 50
      ADBE Gaussian Blur 2
        1 = 12
```

There is no published description of the format. What follows was worked out from openly licensed projects and checked against original renders where those exist.

## How a file is laid out

- The file is gzip-compressed XML with the root `PremiereData`. Its direct children are the project's objects, each with an `ObjectID` (a number) or an `ObjectUID` (a UUID). Other elements name them by `ObjectRef` or `ObjectURef`. Settings nested deeper hold objects numbered over again, which nothing outside them names.
- Times are ticks, 254,016,000,000 a second; a rate is the ticks of one frame. A start or an in point the file leaves out is zero.
- A packed value (base64) has a `BinaryHash`. Of several with one hash only the first is written out.
- A key is one text: `time,value,mode,…,speed in,influence in,speed out,influence out`, and for a point the handles of its path. Mode 0 is straight, 4 holds, 5 eases.

## What becomes of each part

| Part of the project | In the scene |
|---|---|
| Sequence: frame, rate, tracks | A composition. A track that is switched off keeps its clips, hidden |
| Clip: place, in point, speed, direction | A layer over the same time, its content playing at that speed. A clip played backwards counts its in point from the end of its source |
| Speed that varies, a held frame | `remap` |
| Nested sequence, one camera of several | A layer showing that sequence's composition, or one of its tracks alone |
| The sound of a nested sequence | Plays in the layer of its picture; where it is cut apart from it, a layer of the sequence's sounds alone ([D353](decisions/D353-the-sound-of-a-nested-sequence-may-play-by-itself.md)) |
| Adjustment clip | An adjustment layer: its motion and masks say where it applies, not what moves. In a dissolve it lies under the picture ([D354](decisions/D354-an-adjustment-clip-lies-under-the-picture-it-dissolves-with.md)) |
| Motion | `position`, `scale`, `rotate`, `anchor`, keys and eases; a clip fitted to the frame is scaled to it |
| Opacity, blend mode, masks on opacity | `opacity`, `blend`, `mask`. The masks cut what the effects made, so a clip with both is a layer in a composition of its own |
| Effects | Those of the [`.aep` mapping](aep-import.md#importing-as-a-scene), by match name and parameter number, the last of the chain first; a crop is a wipe from each cropped side |
| Masks on an effect | The effect is an adjusting layer with those masks, over the clip as it is so far, in a composition of the clip's own; of an adjustment clip, one adjusting layer over the other ([D386](decisions/D386-effects-within-masks-levels-and-curves-of-an-editing-project.md)) |
| Levels (`ADBE Levels`), Black & White | `levels`, one item for each channel that changes anything, then one for all; `tint` from black to white |
| Colour panel (`ADBE Lumetri`) | Basic correction and vibrance as `grade`, curves of red, green and blue as `curves`, vignette as `vignette` ([D377](decisions/D377-one-grading-effect-imports-as-the-items-it-draws.md), [D386](decisions/D386-effects-within-masks-levels-and-curves-of-an-editing-project.md)) |
| Track matte | A matte layer showing the other track; that track's clips are not drawn themselves |
| Cross, film and additive dissolve | Fades of the clips. The clip going out stays whole under one that covers the frame. The film and additive ones are drawn as plain ones, which is reported |
| Dip to black or white | A layer of the colour over both clips |
| Text | A text layer: runs with their font, size, colours, tracking, caps, stroke; alignment; a box; a shadow |
| Shape | A shape layer: its outline, a colour or a gradient, strokes, a shadow |
| Groups in a graphic, a text or shape that masks | A parent layer that moves what is in it; a matte over what is below it in its group |
| Files, colour mattes, black | Footage found as for `.aep`, and solids |
| Sound clips and their volume | Audio layers with `volume`, keys too |
| Transitions of sound | `volume` that rises and falls at every frame, evenly for constant gain and as a sine for constant power; the exponential and custom fades as that too, which is reported ([D355](decisions/D355-a-transition-of-sound-is-a-volume-keyed-at-every-frame.md)) |

## What is reported and left out

- **Colour and light.** Of the colour panel: colour tables and looks, a curve of luma, curves by hue, luma or saturation, wheels, faded film, sharpening, a tint of shadows and highlights, the correction of one range of colour, and high dynamic range, each by name; other colour effects without a row in the mapping; a dissolve in linear light, and sequences set to blend in linear light, which are blended as stored values.
- **Effects.** Those without a row in the mapping; the blend mode of an adjustment clip that has none; a mask on a crop, or on one of several effects of an adjustment clip that fades, blends or is cut, which apply everywhere; how sound effects and uneven channels change a sound, and transitions of sound other than those above.
- **Time.** Blended or interpolated frames where a speed changes, and transitions other than those above, which are cuts. A dissolve between two adjustment clips lets some of what is below show at half way.
- **Graphics.** The box of colour behind a text, strokes past a text's first, a stroke inside or outside a shape, the size of a shadow, sides pinned to another layer, underlines, kerning between two characters.
- **Other tracks.** Captions and data. Pictures the editing tool makes other than mattes and black, such as bars.
- **Clip settings the reader has not met**, by name.

## What no render confirms

No project at hand with these parts came with an original render, so they rest on published measurements, or on our reading where it says so.

- **Masks on an effect** show the filtered picture inside and the unfiltered one outside: the effect reads the whole clip, not only what is in the mask.
- **Curves** of red, green and blue act on their channel alone, as a natural cubic spline through their points. A curve of luma equals one of every channel on greys and leaves strong colours as they are, which no effect here does, so it is reported. A curve that ends before the edge of the levels is drawn only where it has already reached black or white, since what it does past its end is not known.
- **Levels** count from 0 to 255 and their gamma in hundredths. Where a clip changes all channels and single ones at once, the single ones apply first: our choice, which the report names. A black point at or above the white one is drawn as the scene's `levels` draw it, also unconfirmed.
- **Black & White** weighs its greys by Rec. 601.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Unpacking and XML, bounded | `unpack.rs`, `xml.rs` |
| Objects and their links | `prproj/graph.rs` |
| Which element holds what | `prproj/decode.rs` |
| Texts, paints and outlines; the tables of newer files | `prproj/graphic.rs`, `prproj/graphic/tables.rs`, `prproj/flat.rs` |
| The model, and the tree `inspect` prints | `prproj/model.rs`, `prproj/tree.rs` |
| Layers from clips; their sound | `prproj/layers.rs`, `prproj/layers/`; `prproj/layers/sound.rs` |
| Masks and crops; levels | `prproj/layers/cut.rs`; `prproj/layers/colour.rs` |

To support an element the report names, read it in `decode.rs` into the model, then say in `layers.rs` what it does. An effect needs only a row in `map/rows.rs`, which `.aep` projects then have too.
