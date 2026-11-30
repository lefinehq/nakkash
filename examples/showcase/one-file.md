# One file

[`one-file.json`](one-file.json), 1920x1080, 30 fps, 45 s; [`one-file-9x16.json`](one-file-9x16.json) is the same film laid out again for 1080x1920. The launch film: a scene file becomes a film, and the file is the protagonist. It is written, one line of it is edited, the check finds what is wrong in numbers, it renders, and `vary` makes it in other formats; then its own words become the film's last line, and the film ends on how to build nakkash and the lockup.

Every command, output line and number on screen comes from real runs of nakkash on the small scene the film is about, `film.json` (a band, a card and two words, seven lines): the edit and its output, the check's `W judder title 1-4f 28px/f >11; fix: title mblur=true`, the title's `y` at frames 0 to 4 as `nakkash at` prints them (the px/f under each frame are their differences), the render's line, and the three `vary` runs whose variants the set piece shows. `film.json` is drawn by its own layers everywhere it appears: the 18 frames of the opening are its frames 0 to 17, the preview and the check's frames are compositions holding exactly the layers the file has at that point, and the variants are the scenes `vary` wrote, unchanged. The install lines are the repository's own (`docs/guide/install.md`).

The film uses the built-in `Inter Variable` and IBM Plex Mono, pinned in [`one-file.fonts.lock`](one-file.fonts.lock) (`nakkash fonts fetch` downloads it into the font cache). The Fan mark and wordmark on the end card are drawn as shapes. There are no media files; the sound is mixed outside the scene.

```sh
nakkash fonts fetch examples/showcase/one-file.json
nakkash render examples/showcase/one-file.json --out one-file.mp4
```

## Beats

The film is cut on a 120 BPM grid: a beat is 15 frames, a bar 60, and every act starts on a beat. The acts are root `labels`; each is a composition drawn by one `comp` layer. Ground means who is speaking: paper for the film's own statements and the file, ink for the machine (check, render, vary, the set piece, the build).

| Act | Label | Time | What happens |
|---|---|---|---|
| Problem | `problem` | 0–4.5 s | "150 frames." is readable at frame 0 while film.json's frames stream down and land in rows, each numbered; "Which one is wrong?" rises at 0.9 s. Frames 0001–0004 are outlined in the accent. The camera goes through frame 0002. |
| Turn | `turn` | 4.5–7.5 s | Carrying the zoom on: "Don’t look at frames." / "Read the file.", *file* in the accent. It leaves to the left, accelerating. |
| Write | `write` | 7.5–12.5 s | Carrying that motion, film.json arrives written: its rows land two frames apart, numbered, keys in a second ink, and as each layer's line lands the preview plays that layer's entrance. Then a tour: each layer's line is marked, its box draws in the preview and the layer plays again. |
| Edit | `edit` | 12.5–16.5 s | The camera pushes into the title's lines while the rest leaves and the preview becomes an inset. `nakkash edit film.json 'title fill=#E2583E'` is typed; the old value rises out and the new one drops in; then the preview follows; the edit's output prints. |
| Check | `check` | 16.5–24.5 s | Pushed up onto ink. `nakkash check` prints the judder warning; a ruler of the 150 frames marks 1–4; the title at frames 1–4 is shown with how far it moved into each (27.91, 21.55, 15.93, 11.07 px/f, the three over 11 in the accent). The fix is applied with `nakkash edit`, the same frames are drawn again with the title's motion blur, the check comes back clean and a playhead runs the 150 frames. The camera goes through frame 2. |
| Render | `render` | 24.5–28 s | `nakkash --timings render` is typed; 150 cells fill row by row while film.json plays beside them and the count runs to 150; the render's line and its timings print. |
| Vary | `vary` | 28–33 s | The three `vary` commands that made the variants; as each is typed, its variants land in place of the render's frames. Everything leaves to the left, accelerating. |
| Set piece | `setpiece` | 33–37 s | Eight hard cuts, one a beat: the master, then variants of the 9:16, 1:1 and look runs in turn, each the scene `vary` wrote. |
| Payoff | `payoff` | 37–39 s | "Fix the file." / "Every frame follows.", *file* in the accent: the answer to the opening's question. |
| Build | `install` | 39–42 s | Ink wipes across; the three commands that build nakkash from source slide in, landed by 39.6 s. |
| Lockup | `lockup` | 42–45 s | The Fan mark's strips fly in on motion blur and fan open; the wordmark slides out from behind them; `github.com/lefinehq/nakkash`, `OPEN SOURCE · APACHE-2.0 / MIT`. Complete at 42.6 s and held. |

A HUD stays on every frame but the end card: the chapter at top left, the file's state in the middle, bar, beat and timecode at top right, and a progress rule along the bottom.

## Motion system

The brand-system film's system: every move uses one of five curves, each starting from rest.

| Curve | Used for |
|---|---|
| `cubic(.16,1,.3,1)` | entrances: fast off the mark, long settle (the incoming half of every cut-the-curve) |
| `cubic(.7,0,.84,0)` | exits: slow start, gone at speed (the outgoing half, and the zooms through a frame) |
| `cubic(.65,0,.35,1)` | moves from rest to rest: the push into the line, chips opening, recolouring |
| `cubic(.45,0,.2,1)` | line draws: the outlines of the flagged frames, the file's rule |
| `in-out-sine` | drifts and camera holds, one key pair each |

Statements rise into place through a window at their own line, never fading in. Scene changes keep the motion going: two zooms through a frame (frame 2, out of the problem and out of the check), cut-the-curve to the left twice (turn → write, vary → set piece), a matched push up onto ink (edit → check) and an ink wipe (payoff → build). Typing is linear by character (the one place a constant rate is right); everything that moves through space has motion blur.

Type: Inter Variable 800 for statements (150 to 300 px), IBM Plex Mono for every command, file line and output, nothing under 28 px. Paper `#F1EEE7`, ink `#15171C`, one accent `#E2583E`, used on one word or one value at a time.

## Numbers

Filled in from the final render.
