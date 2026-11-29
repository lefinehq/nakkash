# Edit one line

[`edit-one-line.json`](edit-one-line.json), 1920x1080, 30 fps, 20 s (600 frames). One film, three edits made with `nakkash edit`: its words, its palette and its timing. Each edit types into the console under the frame, and when Enter lands, the edited film wipes in over the one before at the same frame of its time. The commands and their output are what the runs printed.

## The film being edited

[`edit-one-line/film.json`](edit-one-line/film.json) is a 20 s film of its own: a title and a deck line that rise out of a slot word by word, and a row of five swatches that lift 96 px in a travelling wave, each tile once a bar, 6 frames after the one before it. Its colours are three slots, `$paper`, `$ink` and `$accent`. The row is a composition drawn by the layer `row`.

The three edits were run one after another on that file, in its folder, by the nakkash build of `development` at `ed79f700`:

```text
$ nakkash check film.json
OK 13
$ nakkash edit film.json 'title text="Final cut."'
OK 11
$ nakkash edit film.json 'row stretch=0.5'
OK 11
$ nakkash edit film.json '$paper=#15171C $ink=#F1EEE7'
OK 11
$ nakkash check film.json
OK 13
```

`row stretch=0.5` plays the row's own time at twice the speed, so each tile lifts twice a bar and nothing else moves differently. The edits run from the smallest change to the largest, so the dark palette is the last thing that lands before the film fills the screen. The host scene holds the master and the file after each edit as the compositions `v0` to `v3` (their own compositions renamed `v0-row` and so on, nothing else changed), so every frame of the versions is the edited file itself.

## Beats

At 120 BPM: a beat is 15 frames, a bar 60. Every Enter falls on a bar line.

| Label | Time | What happens |
|---|---|---|
| `open` | 0 s | On paper, "Change one thing." is readable at frame 0 and drifts; "Keep the rest." rises out of its line word by word at 0.73 s. |
| `full` | 2.0 s | Hard cut on the bar line to the film, full frame; its title rises into place. |
| `desk` | 3.2 s | The camera pulls the film back onto a darker desk: a sheet with crop marks, the film's 600 frames as a bar under it with a playhead, and the console. `$ nakkash edit film.json` types. From here the desk drifts in by 3 % until the push. |
| `text` | 5.0 s | `'title text="Final cut."'` types, one character a frame. Enter at 6.0 s: `OK 11` prints and the edited film opens from the top of the sheet over 16 frames, a hard edge. The title reads "Final cut."; the wave and the playhead keep their place. |
| `timing` | 9.6 s | `'row stretch=0.5'`. Enter at 10.0 s: below the edge the tiles lift on the old beat, above it twice as often. |
| `palette` | 12.8 s | `'$paper=#15171C $ink=#F1EEE7'`. Enter at 14.0 s: the dark version opens over the light one. |
| `final` | 16.0 s | The console and bar leave and the camera pushes into the edited film, full frame. |
| `end` | 18.0 s | Hard cut on the bar line to the end card on paper: "Edit one line." and the `nakkash edit` chip, held 2 s. |

## The motion system

The brand-system film's curves:

| Curve | Used for |
|---|---|
| `cubic(.16,1,.3,1)` | words rising out of their slot, 16–18 frames, 3–4 frames apart; a tile's lift |
| `cubic(.65,0,.35,1)` | the camera between full frame and the desk, the wipes, a tile settling |
| `cubic(.45,0,.2,1)` | crop marks and the bar drawing on |
| `in-out-sine` | the statement's drift and the desk's slow push, one key pair each |

No type fades in: words rise at full opacity out of a mask that holds their line. Typing is keyed words (`anim.text`), one character a frame (30 a second, the rate measured on the reference films' terminals), with a block cursor riding the line until Enter. A wipe is two hidden mattes hung from the sheet's top edge: the incoming version's grows down while the outgoing version's top follows it, on the same frames and curve, so the two never draw over each other and the edge is hard. Scene changes are hard cuts on bar lines.

## Type and colour

Paper `#F1EEE7` for the film and the statements, a desk a shade under it (`#E4DFD5`) so the film reads as a sheet, ink `#15171C`, ink grey `#5A5F6B` for the command, the bar's labels and the count after `OK`, one accent `#E2583E` (the word "one"). Statements in Inter Variable 800 at 150 px, tracked −30; commands in IBM Plex Mono (OFL, pinned in [`edit-one-line.fonts.lock`](edit-one-line.fonts.lock); run `nakkash fonts fetch edit-one-line.json` once) at 60 and 72 px, `OK` in its SemiBold. The smallest text is the bar's frame labels at 32 px.

## Numbers

| Measure | Value |
|---|---|
| `nakkash check` on the film | `OK 13`, nothing found |
| `nakkash check` on this scene | `OK 152` and three `W overlap` lines, two frames each, where a wipe's edge crosses the title: `overlap` measures glyphs without the mattes that keep the two versions apart |
| Compositions, layers | 8 compositions (the film and its row, once per version), 29 layers in the host |
| Render | about 2.3 s a frame on one core of the render box at `--quality fast` (draft) |

```sh
nakkash fonts fetch examples/showcase/edit-one-line.json
nakkash render examples/showcase/edit-one-line.json --out edit-one-line.mp4
```

The scene is written by a generator kept outside the repository from the runs' output; the JSON is its output.
