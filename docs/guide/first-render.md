Status: Accepted · 2026-12-19

# Your first render

This page takes an eight-line scene from the repository, checks it, changes it with one-line edits and renders it to a video. It takes about five minutes once nakkash is [built](install.md). The commands assume `nakkash` is on your `PATH`; from the repository you can write `cargo run -q -p nakkash-cli --` in its place.

## 1. Copy a scene

Every scene is a JSON file. Copy the first example into a folder of your own:

```sh
mkdir -p my-film
cp examples/launch.json my-film/launch.json
```

```json
{"nakkash":1,"size":"1080p","fps":30,"dur":"4s","bg":"#09090B",
"layers":[
{"id":"glow","at":"960 700","shapes":[{"group":[{"ellipse":[2000,2000]},{"gradient-fill":[{"stop":"#16294A"},{"stop":"#16294A","opacity":0,"offset":1}],"type":"radial","start":[0,0],"end":[1000,0]}],"scale":[1,0.62]}],"in":"fade 40f out-cubic"},
{"id":"kicker","text":"NAKKASH","font":"Inter Variable 34 600","fill":"#A9CDF2","at":"center 370","style":{"align":"center","tracking":600},"in":"fade 20f out-cubic @10f"},
{"id":"title","text":"Launch Week","font":"Inter Variable 184 700","fill":"#F1F5FF","at":"center 580","style":{"align":"center","tracking":-20},"in":"fade-up char 70px 20f out-expo stagger 1f","anim":{"scale":"1 -> 1.02 @0-4s linear"}},
{"id":"line","at":"960 690","shapes":[{"rect":[1200,3]},{"gradient-fill":[{"stop":"#CFE6FF","opacity":0},{"stop":"#EAF5FF","offset":0.5},{"stop":"#CFE6FF","opacity":0,"offset":1}],"start":[-600,0],"end":[600,0]},{"group":[{"ellipse":[900,900]},{"gradient-fill":[{"stop":"#7FB2E8","opacity":0.3},{"stop":"#7FB2E8","opacity":0,"offset":1}],"type":"radial","start":[0,0],"end":[450,0]}],"scale":[1,0.09]}],"anim":{"scale-x":"0.6 -> 1 @10f-70f in-out-sine","opacity":"0 -> 1 @10f-40f out-cubic"}},
{"id":"sub","text":"Five days. Five releases.","font":"Inter Variable 44 400","fill":"#AEB7C8","at":"center 790","style":{"align":"center"},"in":"fade-up word 24px 16f out-expo stagger 3f @38f"}
]}
```

The top line sets the canvas: 1920x1080, 30 frames a second, four seconds, a near-black background. Then five layers, the first drawn at the back:

- **`glow`** is a shape layer: a circle squeezed into a wide ellipse, filled with a radial gradient from a deep blue to nothing. It fades in over 40 frames.
- **`kicker`** is a small line of text, tracked wide, that fades in from frame 10.
- **`title`** is a text layer in the built-in `Inter Variable`, at 184 px and weight 700, centred 580 px from the top. Its characters fade up 70 px one frame apart, and the whole title grows by 2% over the four seconds.
- **`line`** is a thin rectangle whose gradient fades out at both ends, over a faint halo. It widens from 60% and fades in from frame 10.
- **`sub`** fades up word by word from frame 38.

The [scene format](../design/scene-format.md) explains every key.

## 2. Check it

```sh
nakkash check my-film/launch.json
```

`check` reads the scene without drawing a video and prints what is broken, such as unsafe flashing or a clip that ran out, one line each. It exits 1 when something is, so a script or an agent can stop on it. It also measures contrast, reading time, speed and position: `--measure` lists every number past its reference, with the edit that would bring it back. Those are facts about the scene, not faults.

## 3. Ask where things are

```sh
nakkash at my-film/launch.json 1s title
```

```text
title x=960 y=580 w=1173.58 h=222.63
```

`at` tells you where a layer is at a moment and how big it is, without rendering a frame.

## 4. Change it

Edit the file by hand, or with one-line edits that change one value and keep the rest of the file as it was:

```sh
nakkash edit my-film/launch.json 'title text="Hello, motion"' 'kicker fill=#E9C46A'
```

`edit` saves the scene only when it is still valid, and prints what the edit added to the check: it exits 1 only when the edit broke something.

## 5. Look at a few frames

```sh
nakkash render my-film/launch.json --frames 0-29 --out my-film/frames
```

This writes `frame-00000.png` to `frame-00029.png` into `my-film/frames`, the first second. `--frame 45` draws one frame. Looking at the opening, a moment after each move lands and the last frame is usually enough.

## 6. Render the video

```sh
nakkash render my-film/launch.json --out my-film/launch.mp4
```

The frames are drawn on every core and encoded in order as they are drawn. On macOS the file is H.264; on Linux and Windows it is H.264 once you run `nakkash codecs fetch` ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)), and built-in AV1 otherwise ([Install](install.md#what-each-platform-encodes)). `--video-quality draft` makes a quick file to check timing, and `--video-size 3MB` a file that fits a size, such as a page's or a post's limit: the line `render` prints gives the size it wrote. `--keyframe-every 0.5s` makes jumping to a moment in a player or an editor quicker, for a larger file.

For a small scene, encoding takes far longer than drawing when the file is AV1. AV1 is encoded in software, so it dominates a render on few cores; H.264, HEVC and ProRes use the system's encoder on macOS (and fetched OpenH264 handles H.264 elsewhere) and cost little. *Measured* on one thread, 30 frames of this scene at 1920x1080 drawn in 161 ms: AV1 took 22.1 s to encode at `--video-quality web` (the default) and 9.4 s at `draft`, H.264 0.22 s ([the runs](../../site/proof/engine-measure.txt)). For drafts:

- On macOS, or elsewhere after `nakkash codecs fetch`, keep the default codec, H.264, with `--video-quality draft`.
- Without the H.264 library, write PNG frames (`--out` a folder), which skips encoding, or pass `--video-quality draft`, which halves AV1's time. Encode at `web` once the timing is right.
- `--quality fast` draws faster too, for previews; delivered files stay at the default, `precise`.
- `--timings` prints the `encode` step apart from drawing.

## Next

- [Getting started](getting-started.md): why nakkash works this way, and every command with an example.
- [Gallery](gallery.md): films rendered from scenes that use more of the format.
- [Writing a video from scratch](from-scratch.md): the loop an agent follows, and what `check` finds and measures.
