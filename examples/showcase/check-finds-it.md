# The check finds it

[`check-finds-it.json`](check-finds-it.json), 1920x1080, 30 fps, 18 s (540 frames). A film with a planted defect plays: one line of copy changes and runs off the frame. `nakkash check` names it, the frames and the distance without anyone watching; the fix it prints is applied with `nakkash edit`; the check runs again and prints `OK`. Every line on screen is what the runs printed.

## The film with the defect

[`check-finds-it/film.json`](check-finds-it/film.json), 20 s (600 frames), the same family as the film in [Edit one line](edit-one-line.md): a title with a rule and a deck line under it, and the swatch row in its wave. At 37f the title's words change (keyed words) from "Every frame." to "Every frame, checked.", and the longer line runs past the right edge; the rule and the deck are the title's children, so they move with it. Which defects the check reports was found first on single-defect scenes at one thread: `offscreen` and `contrast` are errors with frames and a measure, `judder` a warning with a fix, `flash` an error on `scene`. The overflow was picked because a viewer sees it at card size and its line carries a fix that `nakkash edit` applies as printed.

Run in its folder by the nakkash build of `development` at `ed79f700`:

```text
$ nakkash check film.json
E offscreen title 37-599f +200px; fix: title at="661 270"
OK 13
$ nakkash edit film.json 'title at="661 270"'
OK 13
$ nakkash check film.json
OK 15
```

The film shows the error line, set in two lines at the `; `, and the fix; it leaves out the `OK 13` printed after the error (the count of what passed beside it), which would read as a pass. The host scene holds the film before and after the edit as the compositions `v0` and `v1`, both at the host's own time, so the wipe lands on the same frame of the film. It draws the defect inside the sheet: a composition clips what it holds to its canvas, so the host itself is not cut.

## Beats

At 120 BPM: a beat is 15 frames, a bar 60; the film is 9 bars. Every Enter and the cut to the end card fall on bar lines.

| Label | Time | What happens |
|---|---|---|
| `defect` | 0 s | The film plays full frame, "Every frame." readable at frame 0 while its rule draws and the swatches start their wave. |
| `desk` | 0.2 s | The camera pulls it back onto the desk as a sheet with crop marks. At 1.23 s (37f) the line changes and runs off the sheet's right edge. |
| `check` | 2.8 s | `$ nakkash check film.json` types. Enter at 4.0 s: the error prints, its `E` in the accent, then the fix. What the sheet cuts off appears beyond its edge as an outline in the accent; a bracket as long as the measured `+200px` draws from the edge and the number rises over it; under the sheet a bar of the film's 600 frames draws, the failing frames 37–599 fill in the accent, and a playhead follows the film. |
| `fix` | 8.5 s | `$ nakkash edit film.json` and the fix type. Enter at 10.0 s: `OK 13`, and the fixed film opens from the sheet's top at the same frame; the outline and the bracket go. |
| `recheck` | 12.6 s | `$ nakkash check film.json` again. Enter at 14.0 s: `OK 15`, and the failing frames clear from the bar. |
| `end` | 16.0 s | Hard cut on the bar line to the end card on paper: "The check finds it." and the `nakkash check` chip, held 2 s. |

## The motion system, type and colour

The same as [Edit one line](edit-one-line.md): the desk, the brand-system curves, words rising out of a slot, typing at one character a frame with a riding cursor, hard wipes from two hidden mattes, hard cuts on bar lines, paper and ink with one accent (`#E2583E`: the `E`, the outline of what is cut off, the bracket, the failing frames), Inter Variable 800 for statements and IBM Plex Mono for the console ([`check-finds-it.fonts.lock`](check-finds-it.fonts.lock)). The bar is trimmed strokes: the failing frames (drawn on from 37f, cleared from the left after the second check) over the track, and the playhead, a trim end keyed to the film's frame. The outline of the cut-off words is a copy of the title's text drawn under the sheet at 60 % opacity, so only what runs past the edge shows.

## Numbers

| Measure | Value |
|---|---|
| `nakkash check` on the fixed film | `OK 15`, nothing found |
| `nakkash check` on this scene | `OK 133` and one `W overlap v1/title 308-309f`, where the wipe's edge crosses the title (see Edit one line) |
| Render | 37 min 21 s for 540 frames on one core of the render box, full quality (4.1 s a frame) |

```sh
nakkash fonts fetch examples/showcase/check-finds-it.json
nakkash render examples/showcase/check-finds-it.json --out check-finds-it.mp4
```

The scene is written by a generator kept outside the repository from the runs' output; the JSON is its output.
