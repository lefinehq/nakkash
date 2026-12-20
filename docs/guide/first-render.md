Status: Accepted · 2026-12-19

# Your first render

This page takes a five-line scene from the repository, checks it, changes it with one-line edits and renders it to a video. It takes about five minutes once nakkash is [built](install.md). The commands assume `nakkash` is on your `PATH`; from the repository you can write `cargo run -q -p nakkash-cli --` in its place.

## 1. Copy a scene

Every scene is a JSON file. Copy the first example into a folder of your own:

```sh
mkdir -p my-film
cp examples/launch.json my-film/launch.json
```

```json
{"nakkash":1,"size":"1080p","fps":30,"dur":"5s","bg":"#0B0D12",
"layers":[
{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","at":"center 260","in":"fade-up 12f"},
{"id":"card","rect":"300x400 r24","fill":"#FFFFFF","at":"center 700","in":"fade-up 60px 12f ease-out @15f"}
]}
```

The top line sets the canvas: 1920x1080, 30 frames a second, five seconds, a dark background. Then two layers:

- **`title`** is a text layer in the built-in `Inter Variable`, at 96 px and weight 700, centred 260 px from the top. It fades up into place over 12 frames.
- **`card`** is a white rectangle with rounded corners. It fades up 60 px over 12 frames, starting at frame 15.

The [scene format](../design/scene-format.md) explains every key.

## 2. Check it

```sh
nakkash check my-film/launch.json
```

`check` measures the scene without drawing a video: layers leaving the frame, text too faint or too brief to read, moves that judder, flashing. Each finding is one line, and a line with `fix:` gives the edit that fixes it. The command exits 1 when it finds an error, so a script or an agent can stop on it.

## 3. Ask where things are

```sh
nakkash at my-film/launch.json 1s title
```

```text
title x=960 y=260 w=633.42 h=116.16
```

`at` tells you where a layer is at a moment and how big it is, without rendering a frame.

## 4. Change it

Edit the file by hand, or with one-line edits that change one value and keep the rest of the file as it was:

```sh
nakkash edit my-film/launch.json 'title text="Hello, motion"' 'card fill=#E9C46A'
```

`edit` saves the scene only when it is still valid, and prints what the edit added to the check: it exits 1 only when the edit made a new error.

## 5. Look at a few frames

```sh
nakkash render my-film/launch.json --frames 0-29 --out my-film/frames
```

This writes `frame-00000.png` to `frame-00029.png` into `my-film/frames`, the first second. `--frame 45` draws one frame. Looking at the opening, a moment after each move lands and the last frame is usually enough.

## 6. Render the video

```sh
nakkash render my-film/launch.json --out my-film/launch.mp4
```

The frames are drawn on every core and encoded in order as they are drawn. On macOS the file is H.264; on Linux it is H.264 once you run `nakkash codecs fetch` ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)), and built-in AV1 otherwise ([Install](install.md#what-each-platform-encodes)). `--video-quality draft` makes a quick file to check timing, and `--video-size 3MB` a file that fits a size, such as a page's or a post's limit: the line `render` prints gives the size it wrote.

For a small scene, encoding takes far longer than drawing when the file is AV1. AV1 is encoded in software, so it dominates a render on few cores; H.264, HEVC and ProRes use the system's encoder on macOS (and fetched OpenH264 handles H.264 on Linux) and cost little. *Measured* on one thread, 30 frames of a 1920x1080 scene drawn in 72 ms: AV1 took 17.7 s to encode at `--video-quality web` (the default) and 9.1 s at `draft`, H.264 0.27 s. For drafts:

- On macOS, or on Linux after `nakkash codecs fetch`, keep the default codec, H.264, with `--video-quality draft`.
- Without the H.264 library on Linux, write PNG frames (`--out` a folder), which skips encoding, or pass `--video-quality draft`, which halves AV1's time. Encode at `web` once the timing is right.
- `--quality fast` draws faster too, for previews; delivered files stay at the default, `precise`.
- `--timings` prints the `encode` step apart from drawing.

## Next

- [Getting started](getting-started.md): why nakkash works this way, and every command with an example.
- [Gallery](gallery.md): films rendered from scenes that use more of the format.
- [Writing a video from scratch](from-scratch.md): the loop an agent follows, and the numbers `check` holds a scene to.
