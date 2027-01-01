Status: Draft · 2026-12-20

# Edits and checks

An agent changes a scene with one-line commands, and checks it by asking nakkash questions that come back as numbers. Neither step needs the agent to rewrite the scene or look at a single frame. This is where most of nakkash's token savings come from.

## Edits

### Examples

Each line is one edit of [`examples/advanced/variants/master.json`](../../examples/advanced/variants/master.json):

```
headline fill=#FFD166
orbit anim.rotate="0 -> 90 @0-6s linear"
stage anim={"scale":[[0,1],["6s",1.05,"in-out-sine"]]}
button/label text="Sale"
@headline text="Sommerschluss"
$accent=#2A9D8F
scene dur=8s
```

Given to one call on a copy of the scene, `nakkash edit master.json 'headline fill=#FFD166' 'orbit anim.rotate="0 -> 90 @0-6s linear"' …`, they are applied in order and print `OK 29`: together they added no finding to the scene's check.

### How an edit is written

An edit names a **target**, then one or more **changes**.

Targets can be:

- **a layer's address:** `title`, or `card/title` for the layer `title` inside the composition `card` draws ([D43](decisions/D043-one-layer-address-and-edits-per-instance.md))
- **the scene itself:** `scene`
- **a role:** `@headline`, whatever the role names (see [Editing a role](#editing-a-role))
- **a slot**, which needs no target: `$accent=#2A9D8F` (see [Editing a slot](#editing-a-slot))

A change is `key=value`: it sets the value, and the value `none` removes the key. One line may hold several changes, `details fill=#FFFFFF at="0 110"`, applied in order.

The operators `+=`, `-=` and `*=`, and the structural commands `add`, `rm` (remove), `mv` (move) and `dup` (duplicate), are designed but not built. `details offset+=10f` is refused with `` error: operator `+=` is not supported yet; expected `<key>=<value>` ``, and `rm details` with `` error: `details` is not a change; expected `<key>=<value>`, with quotes around a value that has spaces ``.

### Nested paths and JSON values

A key can be a dotted path, such as `anim.opacity`, and a list element is chosen by its `id` or index in brackets: `fx[glow].radius`, `scene comps.card.layers[title].text=Hi`. The edit sets that one leaf and creates the objects on the way, so `card anim.opacity="0 -> 1 @0-20f"` adds an `anim` object if the layer has none. A value that starts with `[` or `{` is read as JSON, up to its balanced end, and may contain spaces. Any other value is a number, `true`, `false`, `none` or a string; quote a string that would otherwise look like one of those. A quoted value may contain spaces and four escapes: `\"` for a quote, `\\` for a backslash, `\n` for a new line and `\t` for a tab, so `title text="Make\nit move"` sets two lines.

`none` removes the key. If that leaves its parent object empty, the parent is removed too, up the path, so `card anim.opacity=none` on a layer whose only animation is opacity also removes `anim`.

### Editing one instance of a composition

`card/title text="Sale"` changes the title of the composition only where `card` draws it. The change is written into `overrides` on the scene's layer the address starts at, so `card` gets `"overrides":{"title":{"text":"Sale"}}`, and every other layer drawing the same composition is unchanged. A deeper address writes `overrides["label/title"]` on its first layer. An override replaces whole keys, so a change inside a key, such as `card/title anim.x=…`, starts from the key as that instance draws it and keeps its other tracks.

`none` on an instance takes back the instance's own value. A key the composition itself gives the layer cannot be removed through one instance; the error says so and shows the edit of the composition, which changes every instance: `scene comps.label.layers[title].fill=none`.

### Editing a slot

A key written `$id` edits a slot ([D44](decisions/D044-slots-are-named-values-that-layers-follow.md)). On the scene it sets the value the scene's slot declares, and a line that starts with one needs no target: `$accent=#2A9D8F` is `scene $accent=#2A9D8F`. The slot keeps the form it is written in, its label too; a value of another type is written out, `{"number":"Sale"}`, so the check names the slot's type. On a `comp` layer, `card-2 $title=Sale` gives that instance its own value, written as `overrides["$title"]`, and `card-2 $title=none` takes it back. `$accent=none` removes a slot only when no value follows it; otherwise the error lists the values that do. A composition's own slots are keys like any other: `scene comps.card.slots.title.text=Hi`.

`nakkash slots scene.json` lists every slot of the scene and of each composition, with its type, value, label and role, and how many values follow it. `--json` prints the same as data, with the place of each value that follows, such as `plate.fill`, and for a text slot its font, size and `fit`, for a file slot its box and `fit` ([D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md)).

- `--coverage` counts what the scene draws that no slot holds: text layers, distinct colours that can show (a colour is held when every use of it follows a slot), and image and video layers, and lists where each loose one is.
- `--verify` changes each slot of the scene alone, a composition's own slots too (longer words, the colour's hue turned half round or a neutral made a colour, a number moved or a share halved, a test card for an image, `--clip` for a video), draws it at half size where what follows it shows, at up to eight frames chosen from 96 by how many of its layers show there, at any depth, and reports the pixels that moved; a `dur` slot is checked by the length it gives. It then changes every slot at once and checks that the scene still draws and its check finds no more errors. It exits 1 when a slot changes nothing, does not apply, or the scene breaks with all of them. With `--mark` it writes what it saw into the scene: `"seen": false` on each slot that changed nothing, so variants skip it, and no mark on each it saw change; `--coverage` counts the slots marked so. A slot is most often unseen because what follows it is drawn under something or not drawn yet, so the count falls as the renderer closes those gaps.

### Editing a role

A target written `@role` is what the scene's role names ([D50](decisions/D050-roles-name-what-a-master-layers-do.md)): `@headline text="Sale"` is `title text="Sale"` when `headline` is `title`, and `@accent=#2A9D8F` is `$accent=#2A9D8F` when `accent` is the slot `$accent`. A brief written against roles runs on any master that has them. A layer's role takes keys and a slot's role takes a value; the error says which. `nakkash roles scene.json` lists each role with what it holds, and `--json` gives the same as data.

### Locks

An edit that touches what the scene's `locks` hold is refused, and the scene is left as it was ([D51](decisions/D051-locks-are-refused-in-the-edit.md)). A locked layer cannot be edited, nor anything inside it, nor reached from outside: an override into it, the composition one of the layers on the way to it draws, or the scene's `layers`. A locked slot cannot be set. With `palette` locked, an edit may only set colours the scene already has, compared as 8-bit colours; with `typefaces` locked, only font families it already uses. The message names the lock, `` `logo` is locked by `@logo` ``. `locks` and `roles` are scene keys like any other, which the designer edits; a batch cannot.

### Batches of variants

`nakkash batch variants.json` makes every variant of one master ([D52](decisions/D052-a-batch-makes-every-variant-from-one-master.md)). The file names the master and an output folder, relative to itself, and lists the variants, each an `id`, its `edits` and optional `render` settings (`codec`, `quality`, `bitrate`, `size`, `frames`, as `nakkash render` takes them; the report gives each video's `bytes`):

```json
{"master":"launch.json","out":"out","variants":[
  {"id":"de-sale","edits":["@headline text=\"Sommerschluss\"","@accent=#2A9D8F"]},
  {"id":"fr-sale","edits":["@headline text=\"Fin de l'été\""],"render":{"codec":"hevc","size":"3MB"}}]}
```

Each variant starts from the master. Its edits are applied in order, through the locks, then the scene is checked, rules and pixel gates, against the master's own report, which is computed once ([D78](decisions/D078-generated-variants-move-along-measured-axes-and-pass-when.md)): what the master already has, measured as bad or worse, is counted as `KNOWN`, not held against the variant, as `check --baseline` does. A refused edit or an error the master does not have is reported and the variant is not rendered; the others render, one at a time, to `out/<id>.mp4` (`.mov` for a codec that keeps alpha), with the variant's scene beside it as `out/<id>.json`. A variant cannot edit `roles` or `locks`. The report is one line per variant and a count; `--json` gives each variant's outcome as data, and `--check` applies and checks without writing anything. The command exits 1 when any variant is refused or fails its check.

```text
de-sale   2 edits  check OK  KNOWN 1  out/de-sale.mp4  2.1 s
fr-sale    1 edit  refused: `#00FF00` is not one of the scene's colours, which are locked by `palette` (edit 1)
1 rendered, 1 refused, 0 failed their check
```

### Generated variants

`nakkash vary scene.json` makes variants of a master without a list of edits: it walks the master along axes and checks each variant against it ([D78](decisions/D078-generated-variants-move-along-measured-axes-and-pass-when.md), [plan](../plans/2026-11-25-vary.md)).

```text
$ nakkash vary launch.json --seed 7 -n 4 --apart --axis palette --axis copy=long --axis timing=67% --axis format=9:16
v1   type Playfair Display 700 / Inter, long copy      check OK  KNOWN 3  vary/v1/film.mp4
v2   palette complementary 78°                         check OK  KNOWN 3  vary/v2/film.mp4
v3   timing 20.1s                                      check OK  KNOWN 2  vary/v3/film.mp4
v4   format 1080x1920                                  new: E offscreen vary-2/end/cta 40-52f +18px
3 passed, 1 failed  ·  41.2 s  ·  vary
```

- **Axes**, as `--axis` or in a spec file (`--spec vary.json`): `palette[=rotate|analogous|complementary|invert]` and `brand=#0F62FE`; `type[=contrast|same]`, `copy=long|<text>` and `fonts=<folder>`; `rows=<file>`, a CSV or JSON file of rows whose columns name a `$slot`, an `@role` or an `address.key`; `timing=15s|67%`, `bpm=120`, `music=<file>` and `pace=snappy|calm`; `format=9:16|1:1|4:5|<w>x<h>`. Each variant takes one value of every axis given, or with `--apart` one axis alone, in turn. An axis given more than once (`--axis format=9:16 --axis format=1:1`, or `look=riso,ember`) offers each value as a choice, and the variants take its choices in turn, so every one is made before any is made twice; what a choice leaves open (a hue, an angle, a face) is drawn from the seed. Folders of fonts and brand colours add up; `copy`, `rows`, `bpm` and `music` take one value and refuse a second. `nakkash vary --help` lists each axis and the names it takes from the engine's own table, and a name it does not have is refused. In a new format, a rectangle or a picture that rests across the whole canvas on one axis only, such as a band across the frame behind a line, spans the new canvas on that axis and rides with the group that sits on it on the other, instead of making everything on it one group as wide as the canvas. `--improve` applies the check's repairs after the axes, and on its own improves the master. A text that changes family keeps how thick its strokes are, not its weight's number: the new family's weight whose strokes (twice their ink over their outline's length, on `H`, `O`, `n` and `o`) are nearest its own, so a condensed poster face at 400 becomes a text face's 800 and an effect that splits a title into offset copies still finds their strokes overlapping.
- **Looks.** `look[=aurora|riso|ember]` makes the same template read as another film by deciding each element, not by passing the frames through one colour map. A look reads what each layer draws: the field (a noise and what colours it), the title (text, a logo and the copies and effects drawn with them) and the ground (a plain dark rect as large as its canvas). A composition that draws neither noise nor text, such as a shine of plain fills coloured by the curves of the layer placing it, takes the role of the composition it sits in. The ground becomes the look's radial gradient; each field layer whose curves or fills colour it takes the look's field colours in turn, so layers the master coloured alike part; the title's chromatic copies take the look's split colours by the primary they were nearest; text takes the look's colour, case and tracking, filled, outlined or extruded, in the first of the look's faces from `look-fonts=<dir>` whose heaviest weight draws strokes within a tenth as thick as the master's heaviest text (else the first of the folders' other families that does, else the heaviest), fitted into its boxes. Neutral fills, levels curves, mattes and logos stay, and so does a composition drawn only to be read: a hidden layer another names as its matte or its displacement map draws data (where the title shows, how far it moves), and a look restyling that noise would cut and shift the title. The material moves too: the noise's kind and fractal, its cells (wrapped into rays, how many and how long), how fast it travels along its offset keys and evolves, its contrast a tenth at most; glow and blur per element (the field's, the title's, 0 switches them off) and the title's glitch (its displacements and channel shifts) kept or dropped; the rings (layers that subtract one mask from another) dropped, widened or echoed; grain as a layer of fine noise blended `overlay` over the film; the motion: the title's moves (position, scale, rotation, opacity) take the look's curve between keys (`aurora` `in-out-sine`, `riso` `out-expo`, `ember` `out-back`) and the pace of every move goes through the timing axis. `aurora` is an indigo ground opening in the middle, a smooth silk noise in teal, pink and periwinkle layer by layer (as light as each other, so they part by hue), glowing, no rings, a clean light-teal spaced capital title and a calm pace; `riso` a charcoal ground, the master's blocky noise in blue, green and orange inks, flat, tall thin cells, rings a little wider, a yellow capital title whose split copies print in pink and yellow, its glitch off, like a print, with a soft ink bleed (a glitched title without any glow reads as the field where its pieces moved away), grain and a snappy pace; `ember` a dark warm ground, a smeared noise in orange and raspberry with teal sparks against them, long low cells, echoed rings, an extruded gold title in small letters, its split copies raspberry and gold over a cream key. A title's back copies take the light split colour: they lie over the field, and a dark ink there reads as the ground (1:1 in riso and ember's first pass). A composition some layer reads by one of its colour channels (`set-matte` red, green or blue) carries data in its colours, not colour, and keeps them: a split title built from pure-channel copies is coloured where the channels are read back, each piece taking the hue of its channel's split colour at about the master's lightness (`PIECE_LIGHT`, 0.9 of it): the pieces light the letters, a white piece blurred wide is their glow, and a darker one left the letters' bodies as dark as the ground (1:1) and a full `tint` (the title drawn grey from its channels' luminance) takes the look's text colour at its light end and keeps the master's dark end: another layer may read the pass as a luminance matte for a shadow, and a lighter dark end would lay that shadow over the whole of each letter. Only a headline (a text at least 0.6 of the largest's size) takes the treatment, an extrusion as deep as a share of its size; the title's displacements move by the look's amount (riso 0.4), so a texture leaves the letterforms whole. A look's texts are fitted into the master's boxes after its case and tracking. A look without glitch keeps a displacement that settles to nothing, the title's way in or out, and drops only the texture. The looks' text colours keep one channel well below full (`aurora` a light teal, `ember` a gold), so the lit copies stay below clipping, and `ember`'s field glows at half strength, since a bright field behind the title reads it lower than the master. A title's copies add up where they overlap, so a look sets how light their curves run at their top (all three at the look's colour) and how strong the title's glow stays. A look must also keep its highlights: `clipped` is the share of its texts' boxes its samples show with every channel at 250 or up, and a look may show at most 5 points more than the master (`CLIPPED_MORE`), so a title bloomed to a white slab fails. A look a filter could have made fails the gate. Its moves (cells, speed, noise kind, rings, type, ease, pace, grain) shift pixels, and a shifted pixel would pass any colour test, so `filter` is measured on the look's colour-only twin: the master with only the look's colour and effect decisions, saved beside the variant as `twin.json`, whose pixels sit where the master's do. It is the mean OKLab distance left between the twin's samples and the best colour transform of the master's (a table from each master colour, 16 levels a channel, to the mean twin colour it becomes, fitted over all samples), over what the same bins leave of the master itself: about 1 for any frame-wide map, curve or LUT, whatever it does, since each gives a master colour one colour. A look must leave at least `FILTER_FLOOR`, twice the master's own. *Measured* on the two Speed Digital shots: the old looks' gradient maps 1.07 to 1.28, the designed looks 2.8 to 10. `--distance` measures each variant against the master on 8 frames at 180 px: OKLab palette distance, mean per-pixel distance, structure (one less the correlation of their edge maps, 0 for the same drawing recoloured or inverted) and `filter`. `--no-check` writes the scenes unchecked, to draw stills before the gate runs.
- **Gating.** A variant passes when its report, rules and pixel gates, has no error its master's lacks, measured as bad or worse at the master's scale, with the noise of measuring at other moments and sizes (1 px, 0.1 of a ratio) taken off in its favour. A contrast error the variant adds is repaired first: the text's fill moves to the lightest or darkest of its hue, or of the scene's own colours under a `palette` lock, whichever clears it and adds nothing.
- **Wrapping.** Timing and format turn the master's root into the composition `vary-master`, drawn by `vary-1`, `vary-2`… A finding on `vary-2/title` is the master's `title`.
- **Output:** `<out>/master.check.txt`, `report.json` and `sheet.png` (the master and each variant, a row of frames each); for each variant `<id>/scene.json`, `recipe.json`, `check.txt` (the report, then what is new), `film.mp4` and `sheet.png`. `--dry-run` writes the scenes and reports only; `--json` prints the report.
- **Determinism.** The same master, spec and seed give the same scenes.
- **Held.** What a lock holds no axis moves. A slot `nakkash slots --verify --mark` found changes nothing drawn (`"seen": false`) is held the same way: the palette leaves its colour and a row's value for it is refused, since moving it would show nothing.

### Copies of a repeater

A `repeater`'s copies are not addressed one by one: they are drawn from the items above it, so an edit of those items changes every copy ([D67](decisions/D067-a-repeater-copies-the-items-above-it-as-groups.md)).

### What comes back

An edit saves the scene and prints what it added to the scene's check, against the check before it: the new findings, each with its fix, then an `OK` line, which is all it prints when it added nothing; when the scene already had findings, a `KNOWN` line counts them first. The check after an edit reads again only the layers the edit can change ([D79](decisions/D079-an-edit-checks-only-what-it-can-change.md)); the pixel gates, `contrast` and `flash`, are not run by an edit, so run `nakkash check` for them. On [`examples/launch.json`](../../examples/launch.json):

```text
$ nakkash edit launch.json 'sub at="center 1100"'
M offscreen sub 0-119f +63px; edit: sub at="center 983"
OK 14
```

The `M` line is a measurement, told because the edit changed it ([D493](decisions/D493-check-says-what-is-broken-and-measures-the-rest.md)). The command exits 1 when the edit broke something, and the agent sees at once what the edit did.

### Cost

We measured the edit "make card 3 red and bring it in 10 frames later" in three ways, on the planned form of the edit language (`card3 fill=red delay+=10f`, with a repeat copy and the `+=` operator, neither built yet):

| How the edit is made | Tokens |
|---|---|
| Rewriting the whole scene | 203–2,053 |
| JSON Patch | 29 |
| A nakkash edit | 9 |

All three figures are measured. `nakkash edit` does not read JSON Patch.

## Checks

The goal of checks is that an agent knows what is broken without watching the video, and can ask for any number about it. Whether the film works is read from its frames.

### Analytic checks

Analytic checks are computed directly from the scene, for every frame. Nothing is rendered.

Built:

| Command | What it answers |
|---|---|
| `check` | Runs every rule over the whole clip, then the pixel gates, reports what is broken and counts what was measured; `--measure` lists the measurements |
| `at 2s title card` | Where these layers are at 2 s, and what differs from their defaults there |
| `diff` | How far the scene's frames are from a reference render's |

Designed but not built: `assert` (whether a statement such as `before(title.in, cards.in)` holds, and on which frames it fails), `timeline` (one line per element: when it enters, settles and leaves), a motion query (how fast a layer moves at its peak, whether its motion is smooth, when it comes to rest) and `explain` (the final, fully worked-out values). `assert` is to understand three kinds of statement:

- **Time:** `before`, `during`, `overlaps`.
- **Position:** `above`, `left-of`, `aligned`, `inside`.
- **Measurement:** `gap(cards)=40±2`, `dir(card3.in)=up`, `visible(card3, 1s..5s)`.

`at` prints `id x=… y=… w=… h=…` for each element, then only the other properties that differ from where they rest by default, in registry order, such as `rotate=-8`, `scale=0.8,0.8` or `opacity=0.68`. An element at rest shows nothing extra, so the line stays short.

### What `check` looks for

- **Placement:**
  - elements off-screen or outside the safe area
  - elements hidden behind others by accident
  - edges that are almost aligned (2–5 px off)
- **Text:**
  - text that overflows or is cut off
  - text on screen too briefly to read for its length
- **Visibility:**
  - elements that never become visible
  - elements that end up hidden by mistake
- **Motion:**
  - sudden jumps or jitter
  - a motion cut off by the end of the clip
  - an uneven stagger
- **Pacing:**
  - stretches where nothing happens
  - too many things moving at once
- **Colour:** text without enough contrast against what is behind it.
- **Assets:** missing fonts or files.

**Broken and measured.** `flash` and `pin` (errors) and `no_frame`, `unseen`, `sound_cut`, `overload` and `no_sound` (warnings) are broken in any scene, but for an `unseen` layer that is see-through or off the canvas throughout, or covered within a composition, which is measured, as is a `sound_cut` of music far longer than the scene. Every other rule measures a choice, and its number is told without a verdict ([D493](decisions/D493-check-says-what-is-broken-and-measures-the-rest.md)): counted on one line, `MEASURED 4: offscreen 2, contrast 2; list them with --measure`, and listed as `M` lines when asked for, `--measure` for all or `--measure=contrast,judder` for some. `batch`, `vary` and the check of an instance hold a scene to the master or template it was made from instead, where `offscreen`, `contrast`, `flash` and `pin` are errors and the rest warnings. Before all of them `nakkash check` names each key the file writes more than once in one object, `W layers[title].fill is written 2 times, and only the last one counts` ([D532](decisions/D532-check-tells-a-key-written-twice.md)); `--json` lists them as `repeated_keys`.

**Built so far:** `offscreen`, `unseen` and `pin`, `unsafe`, the craft rules of [D59](decisions/D059-craft-lint-measures-motion-from-the-scene-and-reports.md) that read the scene, `judder`, `jump`, `text_hold`, `easing`, `crowd` and `overlap`, its pixel gates, `contrast` and `flash`, and the rules that need the files a scene draws, `no_frame` and `upscale`, or plays, `sound_cut`, `overload` and `no_sound`, and the two of what a viewer meets, `still` and `small_text`, all of which `nakkash check` runs after them. Each finding is one line: severity, rule, layer, frames, then what was measured. A layout rule prints how far the layer leaves its area, `+12px`. A layer is measured by the part of it that can show: cut to the canvases of the compositions around it, to its track matte's box, and to what its masks and theirs keep, so a photo a mask crops at the edge is not past it ([D132](decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md)). A shape wider or taller than the rule's area, before its masks cut it, is bleed and is not measured on that axis, so a backdrop an iris closes on still bleeds; a text that size is cut, and `offscreen` and `unsafe` report how far it reaches past the area on its farther side. An adjustment layer is not measured by `offscreen` or `unsafe`: it draws nothing of its own, and past the edge it only adjusts less of the canvas. Under a pivot that pushes in, in its own composition or in one around it, its scale above its laid-out scale (where its track starts, or 1 when it starts lower), a layer is measured where it would land at that scale, inside the canvases of its compositions as they would land then: a push-in crops what sits next to its focus on purpose, and what the layout itself puts across the edge is still reported, by its overshoot at the laid-out scale ([D95](decisions/D095-a-push-in-and-a-matched-push-are-checked-as-the-layout-and.md)). A craft rule prints the worst value with its unit, then the limit it misses, `24px/f >11`, `0.4s <1.3`, `6 >4` or `2.1:1 <4.5`. A fix follows when one edit clears it, and the last line counts the rules that ran and found nothing:

```
M offscreen card 0-12f +40px; edit: card at="center 980"
M judder badge 1-10f 150px/f >11; edit: badge mblur=true
M text_hold title 0-9f 0.3s <0.6
M easing card 0-20f 1 <1.4
M crowd scene 4-18f 5 >4
M overlap title 0-29f +6px over sub
OK 12
```

Copies of one finding are told once ([D132](decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md)): a layout finding (`offscreen`, `unsafe`) on a layer that covered the same box over the same frames, measured the same, as an earlier one, such as a shadow or shading layer repeating its source, is named after the first, `E offscreen hero 0-29f +40px (the same on hero-shadow, hero-shade)`, and not printed again. A layer may say it breaks a rule on purpose: `"check":{"offscreen":"intended"}` on a prop meant to bleed past the frame. Its findings of that rule are not reported, nor those of the layers inside it when it is a `comp` layer, nor an `overlap` with it; the rules a layer may name are `offscreen`, `unsafe`, `judder`, `text_hold`, `easing`, `contrast`, `overlap`, `no_frame`, `upscale`, `small_text`, `unseen`, `jump`, `sound_cut` and `no_sound`, each set to `"intended"`, while `crowd`, `flash` and `overload`, the scene's, and `pin`, which draws nothing whatever was meant, cannot be.

- **`pin`:** a `corner-pin` whose corners make no quad at a frame where its layer shows: crossed (two sides meet), bent (a corner inside the other three), flat (three corners on a line, or two at one point) or unplaced (the layer has no inverse, or a pivot lies past its horizon). The layer draws nothing there ([D89](decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md)). The line names the first fault of each run of frames, `E pin app 11-20f crossed: top-right–bottom-right meets bottom-left–top-left`; there is no fix, since which corner is wrong is a choice. It runs only on layers with a corner pin.
- **`judder`:** a layer that moves on its own steps farther in one frame than 11 px on a canvas whose short side is 1080 px ([D539](decisions/D539-a-move-is-measured-by-the-short-side.md)), for 1/8 s or more: the peak of an ease passes. Its own box's corners are measured on the canvas, and a layer moved only by its parent or composition is left to that one. A layer with `mblur` under an open shutter is smooth, so it is skipped, and turning `mblur` on is the fix.
- **`text_hold`:** a text layer stays readable (shown, at least 90% opaque, moving no faster than the judder limit) for less than its characters at 20 a second, or at the speed its script is read at ([D538](decisions/D538-words-are-timed-and-broken-by-their-script.md)), and never less than 0.5 s. Its longest readable stretch is judged: a text read long enough once has been read, so the slow start of a push it rides does not count against it.
- **`easing`:** a move at one speed. A move is a run of at least 6 frames in which a layer's own transform carries the centre of its box; its peak speed over its mean speed is at least 1.4 when it eases (constant speed is 1). A drift slower than 2 px a frame is left alone. No fix is printed yet, since an edit cannot set a key's curve.
- **`crowd`:** more than 4 layers moving on their own at once, each faster than 2 px a frame. It is the scene's, printed on `scene`, and counted only once something moves. No fix: which layers to hold back is a choice.
- **`overlap`:** two text layers read at once whose glyphs run into each other, such as one line's descenders on the next line's capitals. Each glyph is the box its outline covers on the canvas, after its animators, cut to where it can show: the canvas, the canvas of each composition around it, the box its `alpha` or `luma` track matte's layer draws, and the box the masks of its layer and of each `comp` layer around it keep (an added or intersected mask's outline, grown by its expansion and feather; a subtracted or inverted one does not cut). A glyph cut to nothing is not read, so two texts a wipe's mattes keep apart do not overlap ([D104](decisions/D104-the-checks-measure-text-where-it-can-show.md)). Two glyphs overlapping by more than 1 px on a 1080-px-tall canvas on both axes run in, and the deepest pair is printed. Read means as `text_hold` reads it, and a glyph its animators leave under 90% opaque is not read. It is printed on the layer drawn on top, with the other after it: `M overlap title 0-29f +6px over sub`. No fix: which one moves is a choice. Over the frames of a matched push, an `out` and an `in` of one list with the same push preset, curve and frames, text one side carries is not compared with text the other carries: the two move as one, and their crossing is the push ([D95](decisions/D095-a-push-in-and-a-matched-push-are-checked-as-the-layout-and.md)).
- **`contrast`:** a readable text layer's glyphs against what is drawn behind them, by WCAG 2's contrast ratio: at least 4.5:1, or 3:1 for text of 24 px and up on a canvas whose short side is 1080 px (a portrait canvas is measured by its width, as a screen shows it). Twice a second, the scene is drawn at a quarter of its size whole, without the layer, and with only the layer's glyphs (no effect of its own or of its compositions, where its drawing reaches, so a wipe or a matte that takes the text away leaves no glyph); the ratio 90% of the glyphs' coverage reaches is measured, the text's colour read off the whole frame where its glyphs are, so a title a template draws through fills, tints, glows and blend modes, or under what is drawn over it, reads as it shows. What is drawn over the text hides it by its alpha: the scene is also drawn with only what is painted after the text, at its level and outside each composition around it (with no background of the compositions it sits in), and each glyph px counts by its coverage times what that leaves through, so the 90% is of the coverage that shows, and a text that shows less than a px at a sample is not measured there. A layer over it in a blend mode other than `normal`, or one that adjusts, mixes with the text rather than hiding it, and the text under it is read as the frame shows it ([D104](decisions/D104-the-checks-measure-text-where-it-can-show.md)). A text with an outline thick enough to frame its letters (a stroke at least 3 px wide on a 1080 px short side and a fiftieth of its size, opaque, on every glyph) is also read against its outline: the frame is drawn once more with the text's fill alone, its px are the fill's and the glyphs' other px the outline's, each read off the frame as above, and the text's ratio is the better of the two, the frame behind or the fill's middle luminance against the outline's, so white captions ringed in black read over a white sky ([D132](decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md)). Copies of one text, the same words over most of the same box or the same text layer drawn through instances of the same compositions wherever each is moved, as a template stacks them for a split, an echo, a glow or a glitch, are one text: drawn together and measured once against what is behind them all, since against each other every copy would read 1:1. No fix: which colour to change is a choice.
- **`flash`:** a quarter or more of the frame flashing more than 3 times in a second ([D530](decisions/D530-flashing-is-measured-by-its-area-and-red-counts.md)). Every frame is drawn at a quarter of its size and read in square cells, 64 along its longer side, and the px of the cells that flash are added up. A cell changes when its mean relative luminance moves at least 0.1 from its last turn, with the darker side below 0.8, or when it goes into a saturated red or out of one (80 % or more of its light red, and the other colour more than 0.2 away on the CIE 1976 chromaticity diagram). A change counts where a quarter of the frame changes the same way on the same frame, so words or a texture running past are no flash. A flash is a change and its return. It is the scene's, printed on `scene`.
- **`no_frame`:** a `video` layer shows at a time its clip, or its picture sequence, has no frame for: before it starts, or from its end on. The layer draws nothing there ([D428](decisions/D428-a-video-layer-with-nothing-to-draw-is-reported.md)). The line names the frames that stay empty and how long they last: `W no_frame shot 30-79f 1.7s >0`. No fix: a shorter span, a slower clip or another clip is a choice.
- **`unseen`:** a layer that draws and that no frame shows ([D531](decisions/D531-a-layer-no-frame-shows-is-reported.md)): its span lies outside its composition's time, `W unseen late 0-49f starts at 75f, the end is at 50f`; its opacity is 0 throughout; it stays off the canvas throughout; or it is a text and every frame it draws in is the same picture without it, because something covers it or it has the colour of what is behind it. The second and the third are measured, and so is a covered text within a composition, since a layer of controls is kept see-through, a spare one beside the canvas and a label under its picture on purpose: `M unseen controls 0-250f opacity 0 at every frame`. A `hidden` layer is not reported, nor one that others use, as a parent, a matte or an effect's source, nor an effect that may draw outside its layer's box. A layer inside a composition is judged by its own span and opacity, not by the part of the composition an instance shows.
- **`sound_cut`:** a sound is still to be heard for more than 0.1 s where what plays it ends, the scene, its composition or the span of a `comp` layer around it: `W sound_cut voice 299-299f 1.4s >0.1` ([D534](decisions/D534-check-hears-the-sound.md)). A layer that ends by its own `span`, or has faded its `volume` to 0, is not reported, and what would go on for longer than the whole scene lasts, as music laid under it does, is measured. No fix: a longer scene, an earlier `offset` or a fade is a choice.
- **`overload`:** the mix peaks more than 1 dB above full scale, `W overload scene 96-99f 2.3dB >1`, and is distorted in the file it is written to. It is the scene's, printed once on `scene`, where the mix is loudest.
- **`no_sound`:** an audio layer's file cannot be read or is in no format there is a decoder for: `W no_sound music 0-299f its file cannot be read`.
- **`jump`:** in the middle of a move, one step more than 6 times as long as both its neighbours and farther than `judder`'s limit: `M jump card 45-45f 12x >6` ([D535](decisions/D535-a-hitch-in-a-move-is-measured.md)).
- **`upscale`:** a picture or a clip drawn at more than 2 times its own size, `M upscale shot 12-40f 3x >2`: canvas px across which one px of the file is drawn, in the direction it is stretched most, at the middle of what the layer draws, through its `crop` and `fit`, its transform, its pivots, the compositions around it and their cameras ([D429](decisions/D429-a-picture-drawn-far-above-its-own-size-is-reported.md)). Vector footage has no size of its own and is not measured. When more than three layers of one composition break it, such as the pictures of a film's frames each on its own layer, the `comp` layer they are in is named instead, once for each stretch of frames. Both rules measure a layer only at the frames where some of it can show on the canvas.
- **`still`:** in a scene of 10 s and longer, the picture does not change at all for more than 1.5 s: `M still scene 899-999f 1.7s >1.5`. Two frames are the same when their drawings at a quarter of the size are, px for px, so a slow drift or a blinking caret counts as alive. A scene that never changes is a card and passes. It is the scene's, printed on `scene` ([D432](decisions/D432-a-picture-that-stands-still-and-text-too-small-are.md)). No fix: what stays alive through a hold is a choice.
- **`small_text`:** for more than 1 s there is text on screen and none of it is as large as 32 px on a canvas whose short side is 1080 px: `M small_text eta 120-300f 22px <32`. The size is the type's as drawn, through its layer's scale, its pivots, the compositions around it and their cameras; a text counts when it is at least 90 % opaque and some of it shows. Small labels beside a line that can be read are left alone. The line names the text that comes closest ([D432](decisions/D432-a-picture-that-stands-still-and-text-too-small-are.md)).

**A baseline.** A template has findings before anyone edits it. `nakkash check scene.json --baseline template.json` checks both and prints only what the baseline does not already have, measurements too, after a line `KNOWN 3` counting what it left out; it exits 1 when something printed is broken. A finding is known when the baseline has one by the same rule on the same layer measured as bad or worse, whatever its frames: an edit that moves a problem in time does not make it new, one that pushes a layer farther out does. `nakkash edit` reports the same way against the scene before the edit, so it exits 1 only when the edit broke something.

`Session::check` reads the scene and takes milliseconds, so edits print it; `Session::gates` runs the pixel gates and the rules of the files, and draws every frame, a fraction of a render's time (a 40 s 1080p scene gates in about a second on 10 threads).

Placement checks use the **transformed bounding box**: the layer's size times `scale`, turned by `rotate`, at every frame. A card that is on screen at rest but swings out while it rotates, for longer than half a second, is reported.

They measure only the part that draws, and a pivot, a bone, a camera, a light, a filter or a sound, which draws nothing, may sit anywhere. A layer showing a composition is not measured by its box, the composition's whole canvas, which may reach past what it draws: its own layers are measured where they land, at any depth, so a composition placed, scaled or cropped whole is judged by what it draws. A composition clips what it holds to its canvas, and an alpha or luma matte clips the layer to the box its matte layer draws, so a title rising inside a matte slot is measured inside the slot; an inverted matte limits nothing. A layer wholly off the canvas is not checked while it waits there, nor while it passes through the edge on a move in from there or out to there, as a push or slide does. Nor is one that moves across the edge for half a second or less and then leaves it, back inside or out of sight, as a zoom through the frame or a glitch's copies do: half a second is the least time any text is held to be read, so nothing crossing for less is read cut off. A layer at rest across the edge is reported from the frame it stops, as is one that moves across it for longer, and one that never comes onto the canvas is reported at every frame it waits off it. Passing through depends on where a layer moves and for how long, never on its size, so a zoom of copies through the frame is judged alike at any scale, as in a master and its copy in another format.

### What a report looks like

```text
$ nakkash check launch.json
E offscreen sub 0-119f +63px; fix: sub at="center 983"
E contrast kicker 30-105f 1:1 <3
OK 16
```

That is [`examples/launch.json`](../../examples/launch.json) with its subline moved to `center 1100` and its kicker filled `#1A1D24`, a near-black on the dark background.

Each line gives:

- **the severity:** `E` is an error, `W` is a warning
- **the rule** that failed
- **the layer** involved (`scene` for the scene's own rules)
- **the frames** where it fails
- **the measured value**, and for a craft rule the limit it misses
- **a fix**, written as an edit the agent can apply directly

A fix is an edit line that `nakkash edit` applies as printed and that clears its finding ([D102](decisions/D102-a-fix-line-applies-as-printed-and-clears-its-finding.md)). A layout fix moves the layer in the key that places it, `at` or `position`, so that every frame it shows lands in the safe area: `card at="center 980"`, `title position=[155,600]`. It is given when one edit moves every frame alike: the layer's parents may move but not scale or turn over its frames, and an axis an `anim` track drives, which moving the layer would not change, must need no move. Text wider or taller than the safe area is scaled to fit in the same line, `title at="960 520" scale=0.98`, when its scale rests and is the same on both axes. When no one edit clears the finding, the line has no fix.

A clean scene reports one short line, for example `OK 42`.

The fix suggestion matters. In published research on checking AI-made animations (MoVer), giving the model a detailed report instead of pass/fail cut the remaining failures from 22% to 6%.

### Pixel checks

Some things cannot be judged from geometry alone: how strong a glow is, how an effect turns out, or text contrast over a photo or gradient. Two pixel gates are built, `contrast` and `flash`, which draw the scene at a quarter of its size (see [What `check` looks for](#what-check-looks-for)). The rest is designed: nakkash would do the following:

1. It renders a few frames at thumbnail size, for example 160×90.
2. It measures them.
3. It returns only numbers: brightness and contrast per region, blank frames, flicker between frames, blown-out highlights, and the real contrast of text over its background.

The agent still never sees an image.
