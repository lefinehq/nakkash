Status: Draft · 2026-12-20

# Scope

This document says what nakkash does in v1, what comes later, and what it will not do. It keeps the lists; the reasons are in the decision records it links. What is built is what the binary and the decision records say: where this page lags behind them, they win and this page is corrected.

## The scope test

A request is in scope only if it passes all three tests:

1. **It helps turn a scene into a video file.** nakkash produces video. It is not a player, an app runtime or a service.
2. **It can be written in the scene format, and checks still work on it.** If the agent can't describe it compactly, or nakkash can't answer questions about it, it doesn't fit.
3. **Rendering stays offline.** The render needs no browser, no network and no AI model.

## In scope for v1

### Output

- **Video** (see [Rendering](rendering.md#encoding) for which platform encodes what):
  - MP4 (H.264, HEVC, AV1)
  - MOV (H.264, HEVC, ProRes 4444 with transparency)
  - WebM (VP9, AV1) is planned
- **Sound:** the mix as WAV, and inside MP4 (AAC, on macOS) and MOV (PCM) ([D56](decisions/D056-audio-layers-mixed-at-48-khz-and-read-by-effects.md)).
- **Images:**
  - PNG sequences
  - single stills (`nakkash render scene.json --frame N --out <folder>`)
- **Canvas:**
  - any size up to 4K, any aspect ratio
  - up to 60 fps
- **Length:** tuned for clips up to about 5 minutes. Longer clips work but are not optimised.

### Input

- **The scene:** a JSON file.
- **Fonts:**
  - Inter, built in
  - font files
  - fonts fetched from open-licensed sources and locked with `nakkash fonts fetch` ([D39](decisions/D039-fonts-are-resolved-before-a-render.md))
- **Images:** PNG and JPEG pictures, and PDF, `.ai` and EPS vector footage ([D70](decisions/D070-vector-footage-is-drawn-from-its-outlines.md), [D71](decisions/D071-eps-footage-is-drawn-by-our-own-postscript-interpreter.md)). WebP and SVG are not read.
- **Video footage:** clips played in Lottie import ([D441](decisions/D441-a-lottie-file-imports-as-its-player-draws-it.md)), video layers ([D47](decisions/D047-video-layers-play-their-clip-in-their-own-time.md); see [Compatibility](../compatibility.md)).
- **Audio:** WAV, MP3, FLAC and Ogg Vorbis, told by their first bytes, not their names. AAC (`.m4a`, and the sound of video files) will come through the operating system (audio plan step 4).
- **Data and variables:** a template's slots are filled per variant, through `nakkash batch` (a manifest of edits, [D52](decisions/D052-a-batch-makes-every-variant-from-one-master.md)), `nakkash vary --axis rows=<file>` (a CSV or JSON file of rows, [D78](decisions/D078-generated-variants-move-along-measured-axes-and-pass-when.md)), or an instance (`nakkash slots --as-instance`, then `nakkash edit '$headline=…'`, [D91](decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)). There is no `render --data` and no `data` key.

### Import and variants (the v1 focus)

- **Import:** desktop project files (`.aep`, and the other formats listed in [Compatibility](../compatibility.md)) read directly ([D30](decisions/D030-read-aep-projects-directly.md)), and `.mogrt` templates as the project inside them ([D53](decisions/D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md)), with a report of what was mapped, defaulted, ignored or not supported.
- **Export:** an edited scene written back into the project it came from ([D45](decisions/D045-export-patches-the-project-it-came-from.md)).
- **Variants:** swap, reframe, cut down, localise, and reinterpret within the master's style. See [Variants](variants.md).

### Features

Everything [shipped](features.md#shipped):

- layers, nested comps, pivots, bones and IK
- the three animation levels, repeating tracks and text motion
- shapes and path operations
- masks, mattes and blend modes
- motion blur
- 2.5D depth with a camera, lights, spheres and extruded solids ([D159](decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)–[D161](decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md), [D191](decisions/D191-extrude-casts-a-layers-alpha-outline-into-a-lit-solid.md))
- the core effects, and particles, retiming and distortion (see [Features](features.md#shipped))
- Lottie import ([D441](decisions/D441-a-lottie-file-imports-as-its-player-draws-it.md)), video layers ([D47](decisions/D047-video-layers-play-their-clip-in-their-own-time.md))
- an opt-in GPU path for previews ([D74](decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md))
- basic audio, and effects and animation that read it ([D56](decisions/D056-audio-layers-mixed-at-48-khz-and-read-by-effects.md))
- checks

### Ways to drive nakkash

- **The command-line tool:** `check`, `at`, `edit`, `render`, `batch`, `vary`, `slots`, `roles`, `brief`, `migrate`, `compact`, `split`, `flatten`, `import`, `export`, `inspect`, `trace`, `diff`, `fidelity`, `frames`, `fonts fetch`, `codecs`, `skill`, `bench`, `reduce` and `fuzz`; `ml` in a build with `--features ml`. The command line reference on the documentation site is generated from the parser.
- **The agent skill:** `nakkash skill install` puts the guide for writing scenes into an agent's skills folder ([For agents](../guide/for-agents.md)).
- **Planned:** an MCP server with the same operations, a Node library with TypeScript types, and the commands `still`, `assert`, `explain` and `prompt` (the core prompt and topic pages that teach an agent).

### Platforms and languages

- **Operating systems:** macOS and Linux; Windows is planned.
- **Scripts:** text in any script, including right-to-left scripts, CJK and emoji.

## Later (planned, not in v1)

Shipped since this list was first written (2026-11-13), and moved to the lists above: creating videos from scratch ([D72](decisions/D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md)), reading `.aep` files without the tool ([D30](decisions/D030-read-aep-projects-directly.md)), writing variants back to the tool's format ([D45](decisions/D045-export-patches-the-project-it-came-from.md)), Lottie import ([D441](decisions/D441-a-lottie-file-imports-as-its-player-draws-it.md)), video layers ([D47](decisions/D047-video-layers-play-their-clip-in-their-own-time.md)), lights and materials ([D159](decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)–[D161](decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md)), particles, retiming and distortion, and GPU acceleration ([D74](decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)).

| Item | Why it waits |
|---|---|
| True 3D models (glTF) | 2.5D planes, lights, spheres and extruded solids cover most motion graphics |
| LUTs, HDR | Extended tier; compositing is already 32-bit float (`--quality precise`), and frames are packed to 8 bits a channel |
| Caption import (SRT, VTT) | Captions can already be built from text layers |
| GIF output | Low priority, and a separate encoder |
| Live preview (a player that reloads as the scene changes) | Agents don't need it, but people will |
| Browser preview or player (WebAssembly) | The core is kept ready for it (see [D15](decisions/D015-webassembly-ready-core.md)) |
| A timeline editor | Will sit on top of the edit language |
| Publishing Rust crates | Only if people ask to embed nakkash in Rust |

## Out of scope

These are deliberate choices, not gaps.

| nakkash will not… | Because |
|---|---|
| **Generate media with AI**: video from text, images, voices, music | nakkash arranges and animates assets. Agents bring the assets from other tools. |
| **Call AI models** or run an agent itself | nakkash is the engine an agent drives. It stays neutral and has no API costs (see [D7](decisions/D007-motion-does-not-call-models.md)). |
| **Be interactive**: UI animation in apps, state machines, input handling | nakkash makes video files |
| **Edit footage**: long-form cutting, keying, stabilisation | That is a video editor's job, not a motion-design engine's. Object mattes and tracks are baked by `nakkash ml` in a build with `--features ml`, and never run in a render ([D80](decisions/D080-learned-models-run-in-a-bake-never-in-a-render.md), [D87](decisions/D087-an-object-matte-is-its-segmentation-refined-at-its-edge.md), [D88](decisions/D088-a-track-is-baked-once-and-applied-as-keys-on-pivots.md)) |
| **Run web content**: HTML, web pages, JavaScript libraries inside scenes | It would need a browser and would break the checks |
| **Run arbitrary scripts** inside scenes | Modifiers cover the need, and stay checkable (see [D10](decisions/D010-modifiers-instead-of-scripts.md)); imported expressions are baked to keys ([D38](decisions/D038-expressions-are-baked-at-import.md)) |
| **Support third-party effect plugins** | Effects are written for nakkash and checked by nakkash |
| **Stream live** or render in real time for broadcast | nakkash renders files offline |
| **Do advanced audio production**: effects, EQ, mastering | v1 places, trims, fades and mixes. That is enough for video. |
| **Be a hosted service**: accounts, cloud rendering, billing | The open-source project is the engine. Chunked rendering makes it easy for others to run it at scale. |
| **Ship an asset or template marketplace** | Out of the engine's job |
| **Provide mobile or embedded runtimes** | There is nothing to embed: the output is a video file |

## Changing scope

To move an item between these lists:

1. Add a decision record to [decisions/](decisions/) with the reason.
2. Update this document.

Requests that fail the scope test above are closed with a link to this page.
