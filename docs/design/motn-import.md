Status: Draft · 2026-12-23

# `.motn` import

`nakkash inspect title.moti` prints what a `.motn` project, or a `.moti`, `.moef` or `.motr` template, holds: its objects as they are nested, each with the parameters that differ from their defaults, the behaviours, filters and masks on it, and what the file publishes ([D380](decisions/D380-a-motn-is-read-as-objects-inside-one-another.md)). `nakkash import title.moti --out scene.json` turns one into a scene ([D381](decisions/D381-a-motn-imports-as-layers-hung-from-its-groups.md)). The mapping from layers to a scene, its report and its slots are those of the [`.aep` import](aep-import.md#importing-as-a-scene), through one shared model ([D350](decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).

**Nothing here was checked against the original application.** The layout was read from openly licensed files, none of which came with a render. Whether a scene looks as the project did is not known.

```text
$ nakkash inspect title.moti
project 5.7 200x100, 25 fps, 50 frames
publishes "Words": 2/369 of #30
Group "Boxes" #21, 0s-1.96s
  Shape "Box" #10, 0s-1.96s
    Transform/Position/X 2 keys 0s-1.96s, -50 to 50, codes [15]
    Shape/Size/Width 40
    Fade In/Fade Out "Fade" #11, 0s-1.96s
      Fade In Time 5
```

## How a file is laid out

- **Kinds.** The top of the file lists the kinds of object it uses, each with a code and a number. The code is the same in every file and language; the number is this file's own, and objects refer to it.
- **Objects** are inside one another, the first on top. A group holds objects; behaviours, filters and masks are on the object they change. The files a project uses are clips in a list at its end, and pictures refer to them by number.
- **Times** are ratios, `302080 153600 1 0`: a value and how many of them make a second. An object has the first and the last frame it shows in, on the clock of the whole project however deep it is, and where the 0 of its own clock is. Its keys are on that clock.
- **Parameters** have a number, a name in the application's language, a value and what it is by default. Those that lead to one another are its path: `1/100/101/1` is the position's first side in every file.
- **Keys** have a time, a value, handles as offsets from the key, and most a code for how they move on.
- **Space** is px with y up. The origin of a group is the middle of what it is in, that of the project the middle of the frame. Angles are radians against the clock, scales and opacities factors.
- **Rigs** hold controls: a checkbox, a menu or a slider. A rig behaviour on an object keeps the value of one parameter for each state of a control.
- **Links** set a parameter by another one, or by the size of an object.

## What becomes of each part

| Part of the file | In the scene |
|---|---|
| Project: frame, rate, length, background | A composition |
| Group | A null its objects hang from; nothing where it does not move. One that fades, mixes, casts a shadow or is cut is a composition |
| Rectangle, circle | `rect`, `ellipse`, with a fill, a line and round corners |
| Outline | A path, straight or curved, whose points may move |
| Fill | A colour, or a gradient along a line |
| Line | Width, colour, opacity, joints, ends, arrowheads, and the part of it that is drawn |
| Soft edge | A feathered mask, for a shape that is only filled |
| Mask | A mask of the layer, with its own place, softness and inverse |
| Image mask | A matte: the picture of the other object, hidden |
| Text | Text: runs with their font, size, colour, outline, spacing, baseline and capitals; alignment; its box and where it stands in that; a shadow |
| Field of one colour | A rectangle, its colour a slot |
| Picture, clip | Footage found as for `.aep`, at its own pace, or `remap` where the frames it shows say another |
| Drop zone, or a file without a path | A placeholder, and a slot for media |
| Clone | The other object's picture, without its own place, opacity and blend mode |
| Transform | `position`, `scale`, `rotate`, `anchor` and their keys, each side by itself; in depth where the file has it |
| Opacity, blend mode, shadow | `opacity`, `blend`, a shadow effect |
| Times | When a layer shows. A group's bounds what is in it |
| Rig: checkbox, menu, slider | The values it keeps for the state it is in; for a slider between two, the stored value ([D382](decisions/D382-links-controls-and-behaviours-of-a-motn-become-keys.md)) |
| Link | The value or the keys it makes, of a parameter or of the size of an object |
| Fade, ramp, rate, spin, swing, stop, straight path | Keys |
| Object beside another, box around a text | Measured once the text is laid out |
| Published parameter | A slot of that name, for all that repeats it ([D383](decisions/D383-what-a-motn-publishes-becomes-slots.md)) |

## What the file does not say

Each of these is a choice of ours, which no source or render confirms. The report names those marked with a star where a file made us take one.

- **Key codes\*.** Nobody has explained the codes 0, 6 and 13 to 17. Keys with one keep their values and go straight from one to the next; the report has the number and the parameter. 1 is taken as a straight line too, on weak evidence, and is not in the report, since nearly every file has it.
- **The size of a text\*** is that of its font's em, and lines are 1.2 em apart, plus the spacing the file states.
- **How lines are aligned.** 0 left, 1 centred, 2 right; 3 to 6 justified, with the last line left, centred, right or justified too.
- **A text in a box** stands in its middle, or at its foot, by the ink of its letters.
- **Round corners\*.** The number is the radius in px, at most half the shorter side.
- **Soft edges\*** reach from the outline as many px as stated, outwards, or inwards below 0. Many files have the value on a parameter marked as switched off, on shapes called a glow or a vignette; it is used.
- **Shadows\*.** The blur is in px. The angle is where the shadow falls, against the clock from the right.
- **Ends of a line.** 0 is flat, 1 (which files leave out) square, 2 round. An arrowhead\* is as many widths of its line long and broad as the file says.
- **Turns about several axes\*** go x, y, z, and how far off the frame a scene in depth is seen from\* is as usual for a layer here.
- **A clone** shows its object without the place, opacity and blend mode that has.
- **A mask's mode.** Only 0, which adds, is in the files at hand; another is named and adds.

- **Links.** The source is bounded, shifted, multiplied, then put in place of the value, added to it or multiplied with it. Places count in frames, sizes and round corners in thousands of px. Where a link between units gives another value than the file stores\*, the stored one stays.
- **Sliders\*** go evenly between two states only where the stored value agrees. Most do not, so what those set is as the file stores it.
- **Several that set one parameter** apply from the last in the file to the first.
- **A swing** is a sine, so often a minute; where it starts\* is in radians.
- **A path** of one straight line is slow at both ends\*, whatever its pace is called.
- **An object beside another\*** has its own place on the middle of that side.

## What is reported and left out

- **Behaviours without a closed form:** springs, drag, overshoot, moves with a random part, letters that appear one by one, tracked points. The parameter has the value stored beside it.
- **Links and controls** that set something the scene lacks, such as a filter, or that read what the file does not state.
- **What a slot does not reach,** because a sum or a measure stands between: it stays as it is in the file.
- **Controls without a slot:** checkboxes, menus, and sliders that set several parameters.
- **Replicators, emitters, cameras, text a program writes** (counters, timecodes), **filters and generators** other than one colour, by name.
- **Sounds.**
- **Texts.** Glows, letters with depth, letters along a path, a colour that changes inside a style, letters that appear one by one; a slant is that of a made-up italic.
- **Shapes.** Pictures that fill them, B-splines (straight from point to point), how a brush spreads.
- **A soft edge** of a shape that has a line or a mask as well.
- **Any other parameter** that differs from its default, by its name in the file.

## Where it is

| What | File in `crates/nakkash-import/src/` |
|---|---|
| Hardened XML | `xml.rs` |
| Times, numbers and paths | `motn/value.rs` |
| The kinds of object by their codes | `motn/kinds.rs` |
| Which element holds what | `motn/decode.rs` |
| The model, and the tree `inspect` prints | `motn/model.rs`, `motn/tree.rs` |
| Groups, order, times, and what is named | `motn/layers.rs`, `motn/layers/unseen.rs` |
| Transform, opacity, blend, shadow | `motn/layers/place.rs` |
| Shapes; masks and mattes; texts; pictures | `motn/layers/shape.rs`, `mask.rs`, `text.rs`, `media.rs` |
| Links, controls, behaviours; what is published | `motn/layers/drive.rs`, `motn/layers/slots.rs`, `marks.rs` |
| Numbers over time, outlines | `channel.rs`, `outline.rs` |
