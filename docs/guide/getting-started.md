# Getting started

What nakkash is for, how it differs from rendering web code in a browser, and every command with an example. For a short tour, see the [README](../../README.md).

## Why nakkash

When an AI agent makes a motion-graphics video today, it usually writes web code, and a headless browser plays that code and takes a screenshot of every frame. That works, but the agent pays for it: long scene code, whole rewrites for small changes, frames it has to look at to know whether anything is wrong, and a browser to start for every render ([measured comparison](../design/overview.md#the-problem)).

nakkash works on the scene itself:

- **The scene is data.** A scene says what should happen ("five cards fade up, six frames apart"), not where every element is on every frame. The [example scene](../../examples/launch.json) that [Your first render](first-render.md) walks through is eight lines of JSON.
- **Edits are small.** `nakkash edit scene.json 'title fill=#FF0000'` changes one value and keeps the rest of the file as it was.
- **Checks speak in numbers, not pictures.** `nakkash check` reports what is broken, such as unsafe flashing or a clip that ran out, and measures contrast, reading time, speed and position for whoever asks. Whether the film works, its frames say: one contact sheet shows them.
- **Rendering is native.** Layers are composited at float precision in the blending space the project uses (linear-light blending is planned), with true motion blur, and encoded straight to H.264, HEVC, ProRes or AV1.
- **Existing projects come in.** nakkash imports `.aep`, `.prproj`, `.fcpxml`, `.motn` and `.drp` projects, `.mogrt`, `.moti`, `.moef` and `.motr` templates, `.comp` and `.setting` compositions of nodes, also those in a `.drfx`, and Lottie files (`.json`, `.lottie`), so work that already exists can become a programmable workflow. Imports are partial, and each prints what it left out (see [compatibility](../compatibility.md)).

## What you can build with it

- **Existing projects → programmable workflows.** Import a designer's `.aep`, `.prproj`, `.fcpxml`, `.motn` or `.drp` project, find its text, colours and timings as named slots, and drive them from data.
- **One project → many formats and variations.** New copy, other languages, 9:16 and 1:1 cuts, shorter versions, all from one master.
- **AI agents → inspect, edit and render.** An agent reads what a scene holds (`roles`, `slots`, `at`), changes it with one-line edits, checks the result in text and renders it, without writing web code.
- **Motion design → automated production.** Batch a master into every variant it needs: `nakkash batch` applies each variant's edits through the master's locks, checks it, and renders those that pass. `nakkash vary` generates them instead: new palettes, faces and copy, lengths and sizes, each checked against the master.

## Try it

After the first build (which compiles the workspace once), from the repository root:

```
cargo run -q -p nakkash-cli -- check examples/launch.json
OK 21

cargo run -q -p nakkash-cli -- render examples/launch.json --out launch.mp4
120 frames written to launch.mp4 (H.264, web, 1920x1080, 30 fps, 4 s)
```

`OK 20` says the check found nothing: twenty checks, each a rule on a layer, ran and passed. The video line shows H.264 on macOS, and on Linux and Windows after `nakkash codecs fetch`, which write AV1 without it ([Install](install.md#what-each-platform-encodes)).

Open `examples/launch.json`, change a word or a colour, and render again.

## Command reference

Build the `nakkash` tool and point it at the example scene, editing a copy in a folder of your own:

```
cargo run -q -p nakkash-cli -- check examples/launch.json
OK 21

cargo run -q -p nakkash-cli -- at examples/launch.json 1s title
title x=960 y=580 w=1173.58 h=222.63

mkdir -p my-film && cp examples/launch.json my-film/launch.json
cargo run -q -p nakkash-cli -- edit my-film/launch.json 'title fill=#FF0000'
OK 16

cargo run -q -p nakkash-cli -- render examples/launch.json --frames 0-29 --out my-film/frames
30 frames written to my-film/frames

cargo run -q -p nakkash-cli -- render examples/launch.json --out my-film/launch.mp4
120 frames written to my-film/launch.mp4 (H.264, web, 1920x1080, 30 fps, 4 s)
```

A test runs these commands and holds this page to what they print, except the video line, which names the platform's codec.

`render` writes `frame-00000.png` and on into a folder, frames and the rows of each frame sharing every thread, so one frame is drawn on all of them ([D75](../design/decisions/D075-a-frame-is-drawn-on-every-thread-of-its-render.md); `--threads N` draws on at most N, which also caps the memory a render takes); `--frame N` draws one, and with neither flag every frame is drawn. `--quality fast` trades float compositing for speed in previews.

When `--out` is a video file (`.mp4` or `.mov`), the frames are encoded in order as they are drawn, with nothing else installed. `--codec` picks the codec: `h264` and `hevc` from the system's encoder on macOS, where H.264 is the default; `h264` on Linux after running `nakkash codecs fetch` ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md), with `nakkash codecs list` to inspect the cache); `prores` (ProRes 4444 with alpha, in a `.mov` file, for scenes with a clear background) on macOS; and `av1` compiled in on every platform. `--video-quality` sets what the file is for: `draft` to check timing, `web` to deliver (the default), `master` to edit or encode again. `--video-size 3MB` aims the file at a size, sound included, and `--video-bitrate 2.5M` at a bitrate; without them each quality holds noise such as grain under a ceiling of its own ([Rendering](../design/rendering.md#encoding)). `--timings` shows the `encode` step apart from drawing.

`render --gpu` opts into GPU acceleration through `wgpu` (Metal on macOS, Vulkan or DX12 elsewhere), holding device memory within a budget ([D74](../design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md), [D181](../design/decisions/D181-gpu-memory-is-held-within-a-device-budget.md)) and redrawing any faulted frame on the CPU ([D182](../design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md)). `fidelity --gpu` measures the frames the GPU draws against a CPU ledger ([D183](../design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md)).

`check` exits 1 when something is broken; `--measure` lists what it measured, none of which fails. `check --baseline template.json` prints only what the earlier version, such as the template before your edits, does not already have, so the exit code gates your changes alone. `edit` saves a valid scene and prints what the edit added to the check the same way, so it exits 1 only when the edit broke something. Every command exits 2 when the file, the time or the edit line is unusable.

`skill install` puts the agent skills the binary carries into an agent's skills folder: `--to project` for `.agents/skills` in the current folder, `--to home` for the one in your home folder, or `--dir <folder>`. It never writes over a file that differs unless given `--force`, and `--dry-run` writes nothing ([For agents](for-agents.md)).

`import` turns an `.aep`, `.prproj`, `.fcpxml`, `.motn` or `.drp` project, a `.mogrt`, `.moti`, `.moef` or `.motr` template, a `.comp` or `.setting` composition of nodes, also one in a `.drfx`, or a Lottie file (`.json`, `.lottie`) into a scene and prints what it mapped, defaulted, ignored or could not support yet; it tells the format by what the file holds. `export` writes an edited scene back into the `.aep` project it came from, with `--project`, or any scene as a draft folder a video editor opens, with `--draft`, its texts, media and motion editable there ([Draft folder export](../design/draft-export.md)).

`trace picture.png -o scene.json` turns a flat-colour picture into shape layers, one a colour, their boundaries shared, with the ink on top as tapered strokes; `--report` draws the result again and measures it against the picture ([Tracing a picture](trace.md)).
