# Advanced examples

Scenes written from scratch that use what nakkash can do: text animators, shape operations, staggered repeaters, a 2.5D camera, nested compositions with effects, an app pinned onto a moving phone, a rig of bones turned by IK, and one master that `nakkash batch` turns into several formats. Each scene uses the built-in `Inter Variable` and needs no media files.

Each scene has one small motion system, and every move in it uses the same few curves and durations:

| Curve | Used for |
|---|---|
| `cubic(.16,1,.3,1)`, 16–24 frames | entrances: fast off the mark, long settle |
| `cubic(.7,0,.84,0)`, 12–16 frames | exits: slow start, then gone |
| `in-out-cubic` / `cubic(.65,0,.35,1)` | moves from one rest to another: draws, wipes, data changes |
| `in-out-sine`, whole clip | camera moves and drifts, so the speed never jumps |
| `out-back(1)` / `cubic(.34,1.4,.64,1)` | emphasis, overshooting by about 4 % |

Staggers are 2 frames (67 ms at 30 fps). Each text stays readable for longer than it takes to read, which `check` enforces. A test checks that each scene passes `nakkash check` with nothing found and that the batch checks every variant (`crates/nakkash-cli/tests/examples.rs`), and another that the batch makes every variant (`crates/nakkash-cli/tests/examples_advanced.rs`).

To render any scene:

```sh
nakkash render examples/advanced/<scene>.json --out <scene>.mp4
```

## Kinetic typography

![Kinetic typography](../../docs/media/examples/kinetic-type.gif)

[`kinetic-type.json`](kinetic-type.json), 10 s. A short manifesto about letters: "Every letter has a job", then ENTER, HOLD and LEAVE each doing what the word says, then "Motion is meaning." filling in from its outline.

- **Text animators** with `range` selectors by `char`, `char-no-space` and `word`. An entrance and an exit on the same text are two animators, so each starts from rest.
- **Selector shapes:** a `smooth` wave with `ease-high` and `ease-low` lifts and lightens "has a job."; a `triangle` passes a colour through HOLD; a `ramp-up` on a moving `offset` makes LEAVE stream off to the right.
- **Stagger orders:** `first`, `center` (ENTER grows from its middle) and `edges` (it leaves from both ends).
- **What animators change:** `position`, `rotate`, `scale`, `opacity`, `tracking` (the first line closes up from wide spacing), `fill` (a transparent fill turns outlines solid), and the `stroke` and `paint-across` style keys.
- **`anchor-by` `word`** with `anchor-align`, so the words of the last line turn and scale as wholes about a point above their baseline.
- **Labels** (`verbs`, `close`) set the beats; spans and offsets are written against them.
- A trim-path underline and a radial `ramp` backdrop.

## Shape design

![Shape design](../../docs/media/examples/shape-mark.gif)

[`shape-mark.json`](shape-mark.json), 7 s. A mark builds itself: a ring draws on, 24 ticks count in around it, a crescent is cut from a disc, a rounded triangle turns into place, and a ripple spreads out once. Then the wordmark is wiped in and the tagline is revealed.

- **Trim paths:** the ring draws on with `end` while its `offset` turns, so the stroke sweeps round as it grows.
- **Repeater:** one tick copied 24 times about the centre. `copies` animates so the ticks fade in one by one, and `offset` turns them by a step during the hold. The fade from `start-opacity` to `end-opacity` stays where it is while the ticks move, so a darker band seems to sweep round.
- **Merge `subtract`:** a second circle slides across the disc along a curved spatial path (`path` handles on its position keys), and the crescent is what is left.
- **`round-corners`** on a `star` `polygon`.
- **`expand`** with `copies` and an animated `copy-offset`: three rings grow out of the crescent.
- **A mask** with an animated path and `feather` wipes in the wordmark.
- **A track matte** (`"matte":"wipe"`): the tagline shows only where a hidden bar is, and the bar grows from its left edge.
- A `pivot` turns the whole mark a few degrees over the clip.

## Staggered repeaters

[`stagger-wave.json`](stagger-wave.json), 4 s. A row of 24 bars rises from its middle outward and settles, turning from ink to orange as it goes; then a grid of 64 dots pops in as a diagonal wave. One bar and one dot are keyed; repeaters do the rest ([D108](../../docs/design/decisions.md#d108-a-repeaters-copies-may-take-turns-in-time)).

- **`stagger` with `order` `center`:** each bar plays the one keyed group, its scale and its fill's colour, 2 frames after its inner neighbour, so the wave leaves from the middle. The repeater's own step stays where it is; only what it copies waits.
- **Two staggered repeaters in a row:** the second copies the first with its copies, so their waits add up, 2 frames a column and 2 a row: a diagonal wave.
- **Holds at both ends:** a bar that has not had its turn holds its first key, and one that is done holds its last.
- Written by hand, with a group per bar and an ellipse per dot, the same scene is 18 times the size: 13,973 bytes against 752, both minified.

## Cut-outs

[`cut-outs.json`](cut-outs.json), 4 s. Flat props in a 3D set, a cushion, a can and a pile, while the camera swings across; a paper plane flies over them.

- **`"auto-orient":"camera"`** ([D129](../../docs/design/decisions.md#d129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the-camera)) turns each prop to face the camera from wherever it stands, with no keys, so none shows edge-on.
- **`"auto-orient":"path"`** points the plane's nose the way it flies along its curved path, with `mblur`.
## Crossing planes

[`crossing-planes.json`](crossing-planes.json), 4 s. Two signs turn about one post, crossing each other and the post.

- **Planes that cross** ([D131](../../docs/design/decisions.md#d131-planes-that-cross-are-resolved-px-by-px)) are resolved px by px: each sign hides the other on its own side of the line where they meet, at every angle.

## Camera and depth

![Camera and depth](../../docs/media/examples/camera-depth.gif)

[`camera-depth.json`](camera-depth.json), 8 s (the GIF shows the first 5 s). Dusk over four ridges. The camera moves in and across while it keeps looking at one point, so each ridge slides past the others at its own speed.

- **`3d` layers** at depths from 300 to 3200 px, with the near ridges drawn in front of the far ones.
- **A `camera`** whose `position` and `z` move over the whole clip with `in-out-sine`. It keeps looking at a fixed `target`, which turns it gently, and it rolls slightly through `orient`.
- **`rotate-x`** flips the title up into place and **`rotate-y`** swings the subtitle in, both in the scene's 3D space.
- **Motion blur:** a comet crosses the sky with `mblur`, under the scene's `shutter`.
- **Atmosphere:** a haze plane between the ridges, with a `ramp` from clear to warm and `blend` `screen`, and a `glow` on the sun.
- The ridges are smooth curves: no join between two curves turns.

## Product and UI reveal

![Product and UI reveal](../../docs/media/examples/ui-reveal.gif)

[`ui-reveal.json`](ui-reveal.json), 8 s. A weekly-summary card comes into focus beside its headline. A bar chart grows and its rows slide in, a sheen crosses the card, and two call-outs pop out at its corners. Later the chart moves on to new numbers.

- **Nested compositions:** `screen` holds `chart` and three `row` instances; each row and each `chip` call-out sets its composition's slots through `overrides` (`"$label"`, `"$value"`, `"$tone"`).
- **`collapse`** on the screen, so its layers draw straight into the scene under the card's transform.
- **Time remap:** the chart composition plays once, holds on its first state, then moves on to its second state in one second (`remap` keys with `hold` and `in-out-cubic`).
- **Effects:** `gaussian-blur` racks the card into focus; `drop-shadow`, `glow` on the highlighted bar and the call-out dots, a `four-color` gradient backdrop, and a `beam` that draws the headline's underline.
- **Blend modes and mattes:** the sheen is `add`-blended and matted to a hidden copy of the card's shape; a soft blurred orb is blended with `screen`.
- **A `pivot`** carries the card, its sheen and the call-outs, and floats them as one.
- **`in` behaviours** on words and whole layers (`fade-up word … stagger 2f`, `pop`), and `mblur` on the moves that would otherwise judder.

## App on a tracked phone

[`screen-pin.json`](screen-pin.json), 6 s. A phone drifts in the hand, turning a little in perspective, and the app on its screen follows it exactly while its rows come in, beside a headline.

- **`corner-pin` on tracked corners:** `phone-tl`, `-tr`, `-br` and `-bl` are corner pivots with a linear key every third frame, parented to a `footage` layer, as `nakkash ml track scene.json footage.tracks[phone] --to phone --corners` writes them from a clip; here they stand in for a tracked phone, so the scene needs no media. `{"corner-pin":[0,0],"pivots":"phone"}` lays each comp's box onto them, the phone's body and the app alike, so the screen's bezel, drawn inside the app's box, stays where the body has it in every frame. With footage, only the app would be pinned.
- **Sharp pinned text:** the 13–18 px text of the app is drawn at twice the size it lands and laid with the pin's box filter, so it neither aliases nor blurs as the phone turns.
- **Effects after the pin:** the body's `drop-shadow` follows the corner pin, so it falls from the pinned outline.
- **Motion blur** (`mblur`) lays each pin through its corners at each moment of the shutter.
- **Inside the app:** each message is a `row` composition whose slots (`$who`, `$what`, `$when`, `$tone`) its instance sets through `overrides`; the rows `fade-up` 4 frames apart and the button pops, at the app's own labels (`rows`, `cta`), so they play in the pinned app's time.

To pin onto real footage instead, give the video layer a `tracks` entry with the phone's `corners` on its first frame, run `nakkash ml bake` and `nakkash ml track scene.json <video>.tracks[phone] --to phone --corners`, and keep only the `ui` layer.

## Programmable variants

![Four variants of one master](../../docs/media/examples/variants.gif)

[`variants/master.json`](variants/master.json) and [`variants/batch.json`](variants/batch.json), 6 s each. One master announcement, and a batch that makes four variants from it: the original, new copy and colours, a square cut and a 9:16 cut.

- **`slots`** hold what changes: `$headline`, `$details`, `$cta`, `$accent` and `$ink`. Every value written `"$accent"` (the mark, the ring of dots and the button) follows one edit.
- **`roles`** say what the layers and slots do, at any depth: `cta` is `button/label`, inside a composition.
- **`locks`** keep `@mark` and `typefaces` as the designer set them.
- **One project, many formats:** the content sits under a centred `stage` pivot, so `scene size=1080x1920` puts it in the middle of the new canvas and `@stage scale=0.86` fits it.

```sh
nakkash roles examples/advanced/variants/master.json
nakkash slots examples/advanced/variants/master.json
nakkash batch examples/advanced/variants/batch.json          # writes variants/out/<id>.mp4 and .json
nakkash batch examples/advanced/variants/batch.json --check  # applies and checks, renders nothing
```

```text
wide            0 edits  check OK  out/wide.mp4  0.5 s
wide-teal       4 edits  check OK  out/wide-teal.mp4  0.4 s
square          3 edits  check OK  out/square.mp4  0.3 s
vertical-teal   6 edits  check OK  out/vertical-teal.mp4  0.4 s
4 rendered, 0 refused, 0 failed their check
```

Each variant is checked before it renders, so a headline too long for the square cut is reported (`check failed: E offscreen headline …`) and that variant is not rendered. The batch runs the scene's rules but not yet the pixel gates, `contrast` and `flash`, so run `nakkash check` on a variant's `out/<id>.json` for those. Edits that touch a lock are refused:

```text
$ nakkash edit master.json '@mark scale=1.4'
error: `mark` is locked by `@mark`; expected an edit of what the scene does not lock; the designer changes `locks`
$ nakkash edit master.json '@headline font="Georgia 150 700"'
error: `Georgia` is not one of the scene's typefaces, which are locked by `typefaces`; expected an edit of what the scene does not lock; the designer changes `locks`
```

## Ink set

[`ink-set.json`](ink-set.json), 4 s. A cushion in front of a window, a shelf and a line of hills, each a flat plane at its own depth, while the camera dollies in and across.

- **Strokes measured on the screen** ([D128](../../docs/design/decisions.md#d128-a-strokes-width-may-be-measured-on-the-screen)): every line has `"width-space":"screen"`, so the set's lines stay 2.75 px and the cushion's 5 px (the set at 55 % of the prop's weight) at every distance, though the planes grow as the camera nears.

## Ink lines

[`ink-lines.json`](ink-lines.json), 5 s. A stem, four leaves, a ring and two underlines drawn as if by a brush.

- **Tapered strokes** ([D124](../../docs/design/decisions.md#d124-a-stroke-may-taper-and-wave-as-after-effects-strokes-do)): each line narrows to a point or a nib at its ends, with a rounded or pointed ramp, and a growing `trim` draws the line as it tapers.
- **A wave** of nine `cycles` swells the orange underline; its `wave-phase` runs the swells along it.
- **Tapered dashes:** each dash of the stitched line tapers along its own length, and the dash offset moves them.
- **A closed ring** tapers from its first point around back to it, so it opens and closes on a hairline.

## Puppet bends

[`puppet.json`](puppet.json), 6 s. A torso that breathes and an arm that bends at its elbow and straightens, twice.

- **A `puppet`** after each part's outline and before its paints bends the outline over a mesh ([D130](../../docs/design/decisions.md#d130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are-drawn)). The stroke is drawn over the bent outline, so it keeps its 6 px and stays sharp.
- **The torso:** a pin holds its waist, the shoulder pins rise and part a little, and a pin that `holds` only its `turn` swells the chest by `scale`; `starch` keeps the belly from bending.
- **The arm:** pins at the shoulder and the elbow hold still and the hand's pin swings 70 degrees about the elbow, so the arm bends there and its forearm follows; starch on the upper arm and forearm keeps them straighter than the elbow.

## On twos

[`on-twos.json`](on-twos.json), 6 s at 24 fps. A figure walks across a dusk landscape, drawn on twos, while the camera drifts and pushes in on every frame.

- **`posterize-time`** at 12 steps a second on the figure's layer holds it on twos ([D134](../../docs/design/decisions.md#d134-a-layer-may-hold-its-time-on-steps)): its legs swing and it walks only on even frames, its composition's time and its own position held together.
- **The camera is not held.** It is another layer, so the hills and the ground slide past on every frame, and the stepped figure reads as hand-drawn animation laid over a smooth camera move.
- The figure is a nested composition, `collapse`d so it stays sharp as the camera pushes in.

## What shows

[`what-shows.json`](what-shows.json), 5 s. A frame built to cross its edges on purpose, which `nakkash check` passes as it is ([D132](../../docs/design/decisions.md#d132-check-measures-what-can-show-tells-copies-once-and-skips-what-is-intended)).

- **A cropped photo:** its box runs 150 px past the right edge, and its mask keeps only what lies inside the title-safe area, so nothing that shows is past the edge.
- **A bleeding orb** in the top corner says so: `"check":{"offscreen":"intended","unsafe":"intended"}`.
- **A ticker** runs a strip and its shadow across the bottom; the `comp` layer that draws them says the strip's bleed is intended, and the rule holds for the layers inside it. Without it the strip's finding is printed once, naming its shadow as a copy.
- **A white caption ringed in a dark outline** on the white ground reads against its outline, so `contrast` passes it.

## Cutaway

[`cutaway.json`](cutaway.json), 6 s. A room seen through a wide camera, then cut to a camera straight above it, which looks through its ceiling and walls ([D133](../../docs/design/decisions.md#d133-a-layer-may-be-seen-through-some-cameras-only)).

- **The cut** is written once, on the cameras' spans: `wide` for the first 3 s, `top` for the rest.
- **`hidden-from`:** the ceiling and the two walls name `top`, so the top view shows the floor, the rug and the table, with no opacity keys at the cut.
- **`seen-by`:** the plan's caption names `top` alone, so it shows only in the top view, and its entrance plays as the shot opens.

## A reaching lamp

[`reaching-lamp.json`](reaching-lamp.json), 6 s. A desk lamp whose arm follows a point around the room, its shade always on it, a ball beside it.

- **Bones and two-bone IK** ([D127](../../docs/design/decisions.md#d127-bones-and-two-bone-ik-are-solved-before-layers-are-placed)): the arm is two bones, `upper` on the base and `lower` on its tip (`"at":"380 0"`), and `"ik":"aim cw"` on the lower bone turns both so its tip lands on the `aim` pivot. Only `aim` is animated; the arm's turns are solved at every frame.
- **A stable elbow:** `cw` keeps the elbow above the line from the base to the point at every frame, and the limits (`-170 -10` and `10 170`) keep the arm off the floor and the joint from folding flat.
- **Layers bound to bones:** the arm's bars, the hinges and the shade are ordinary `rect` and `shapes` layers whose `parent` is a bone.
- **Motion blur on a rig:** `mblur` on the bones blurs what they carry, posed at each moment of the shutter as the frame poses it.

## Glow by alpha

[`alpha-glow.json`](alpha-glow.json), 4 s. A dark badge that glows past its edges in two colours.

- **`"based-on":"alpha"`** ([D140](../../docs/design/decisions.md#d140-a-glow-may-be-based-on-alpha)) takes the glow's light from the badge's opacity, not its colours: the badge is near black, which a glow based on colour channels would leave dark.
- **`"colors":"a-and-b"`** colours the light by a ramp read at its spread alpha: `sawtooth-b-a` runs from violet (`color-b`) where the light is faint, far out, to amber (`color-a`) where it is whole, at the badge's edge. With `behind-original` and `normal` the badge is laid over its light and covers it, so only the halo shows.
