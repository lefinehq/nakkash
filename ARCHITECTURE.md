# Architecture

nakkash turns a scene into video in five steps. Steps 1 to 3 never touch pixels. Checks, edits and the command-line tool are a side branch that works on the output of steps 2 and 3. Every tool (the command line today, an agent server and a Node binding later) reaches the pipeline through one entry point, the engine's `Session`. The full reasoning is in [docs/design/rendering.md](docs/design/rendering.md).

```
tools (CLI, later MCP and Node) ──▶ Session (nakkash-engine) ──▶ the steps below
scene.json
   │
   ▼
 1. Read      parse the JSON (serde), read short strings (winnow grammars), validate
   │
   ▼
 2. Compile   expand repeats, nested comps and layout; shape text
   │
   ▼
 3. Evaluate  for frame t: every layer's exact position, size, colour and opacity ──┐
   │                                                                                │
   ▼                                                                                ▼
 4. Draw      rasterise each layer, then composite:             side branch: checks, edits and the CLI
   │          effects, masks, mattes, blend modes, depth        work on the output of steps 2 and 3;
   ▼                                                            they are not a numbered rendering step
 5. Encode    turn frames into MP4, WebM, MOV or PNG files, and mix in audio
```

## Crates

Each crate has one job and a list of things it must never do. Keeping those rules is what keeps the pipeline testable.

| Crate | What it does | What it must never do |
|---|---|---|
| `nakkash-format` | Reads the scene format: a serde document for the JSON shape, `winnow` grammars for the shorthands, then validation and writing (step 1). Also holds the one error type, `Diagnostic`, and the shared grammar pieces. | Touch pixels, read files, or format an error outside `Diagnostic`. |
| `nakkash-scene` | Compiles a scene into a scene graph with resolved sizes and tracks, setting text with `nakkash-text` (step 2), and works out every node's position, size, opacity and content at a frame (step 3). | Touch pixels or read files. |
| `nakkash-query` | Side branch: `check` and `at` answer questions about a scene with numbers. | Write files or touch pixels. |
| `nakkash-edit` | Side branch: parses one-line edits and applies them to a parsed scene's raw JSON. | Write files or touch pixels. |
| `nakkash-engine` | `Session`: the only entry point for tools. It reads, parses, compiles, evaluates and renders a scene (reading and decoding, once, the picture files its image layers draw) and runs `check`, `at` and edits, and `import` reads a project file, each step inside a `tracing` span. Its `render` module maps an evaluated frame to the rasteriser's display list, the one place that knows both scenes and pixels. Its `telemetry` module installs the stderr subscriber for logs and step timings. | Print, read arguments, let a tool bypass it to call a step directly, or install a subscriber itself (only binaries and tests call `telemetry::init`). |
| `nakkash-import` | Reads project files, each format into a model of its own chosen by what the file holds, and maps them into scenes through one layered model ([D350](docs/design/decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md)). `.prproj` is compressed XML ([design](docs/design/prproj-import.md)). Lottie files are JSON, alone or in an archive ([design](docs/design/lottie-import.md)). `.aep` is read as the RIFX chunk tree, then items, compositions, layers, the property tree, keyframes and paths, (text documents through a `winnow` grammar for their object syntax) into a typed model that keeps whatever it cannot decode yet as an opaque value with its reason, and counts it in the import report ([D30](docs/design/decisions/D030-read-aep-projects-directly.md), [design](docs/design/aep-import.md)). It maps a project to a scene, with its expressions evaluated through `nakkash-expr` and fitted into keys ([D38](docs/design/decisions/D038-expressions-are-baked-at-import.md)); evaluating sits behind its `bake` feature, which only the CLI turns on (through `nakkash-engine`'s own). | Read files, panic or index out of bounds on any input, or drop a chunk silently: every chunk it passes over is counted. |
| `nakkash-raster` | Draws one frame's display list (a tree of layers with paths, glyph runs and pictures as leaves) into an RGBA image with `vello_cpu`, decodes PNG and JPEG pictures from bytes, and encodes PNG files (step 4). Layers carry a transform, opacity, blend mode, clip and effects; effects, blend modes, caps, joins and fill rules are tables ([D34](docs/design/decisions/D034-a-layer-tree-renderer-on-vello-cpu.md)). | Know about scenes, time or animation, read files, or keep state between frames beyond its pool of freed grids, which its memory budget bounds (D90). |
| `nakkash-gpu` | An optional GPU backend for the rasteriser's float canvas, on `wgpu` (Metal, Vulkan or DX12): it implements the rasteriser's `Accelerator`, laying layers by every blend mode with their clips, masks and mattes, mixing filter layers, moving pixels, and running the effects that have a plan (blurs, glow, drop shadow). Only `render --gpu` reaches it, through the engine's `gpu` feature; its frames approximate the CPU's within the tolerances [D74](docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md) sets. | Be the reference or the default, open a software adapter, read an effect's parameters itself (it runs the plan the rasteriser gives), or draw paths and glyphs. |
| `nakkash-vector` | Reads vector footage (PDF, and the `.ai` files that are PDF inside) into the rasteriser's own display list: a PDF reader and interpreter behind a device that paints on one drawing model, the `Canvas`, which other vector readers share; a `Drawing` is laid over a box as vectors or drawn into a picture once per size ([D70](docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md)). Formats are rows of one table, recognised by their first bytes. | Read files, convert footage outside the engine, or let the PDF engine's types into its API. |
| `nakkash-trace` | Traces a flat-colour raster picture into a scene of shape layers ([D125](docs/design/decisions/D125-a-raster-picture-is-traced-into-shared-boundary-colour.md)): a palette in Lab, regions cleaned of fringes and specks, ink told from dark fills by width, one planar map of shared boundaries placed between pixels and fitted with béziers, and traps under them; and measures a trace against the picture. | Render, read files, or use a dependency's tracer. |
| `nakkash-text` | Finds fonts in the files and folders it is given (never the system's, never the network; Inter is built in) and lays out styled text with Parley and HarfRust: paragraphs, character runs, point or box text, justification, tracking and capitals, into lines and positioned glyph runs whose font data the renderer draws with ([D33](docs/design/decisions/D033-text-is-shaped-from-font-assets.md)). Chooses the face an import writes in place of a font it lacks ([D40](docs/design/decisions/D040-missing-fonts-are-substituted-at-import.md)). | Read the system's fonts, fall back to another font or glyph silently, or depend on the scene crates. |
| `nakkash-expr` | Evaluates the expressions of imported projects with an embedded JavaScript engine behind its own types: a source rewrite (arithmetic as array-aware helpers, the legacy engine's forms), the language's objects over a host the importer gives, deterministic runs (no clock, our own randomness, `libm` maths), and a fitter from samples to keys ([D38](docs/design/decisions/D038-expressions-are-baked-at-import.md)). The engine and the rewrite sit behind its `engine` feature; the host vocabulary and the fitter need none. | Be linked by anything that draws, read the clock or the network, or let one run's state reach the next. |
| `nakkash-fonts` | Resolves fonts before a render: the lock that pins each face to an exact file, the cache that keeps files by their SHA-256, and, behind its `fetch` feature, the sources (as data), the download of candidates and the choice of a release per family against a judge ([D39](docs/design/decisions/D039-fonts-are-resolved-before-a-render.md)). | Reach the network outside `fetch`, fetch a font that is not under an open licence, or change a cached file. |
| `nakkash-machine` | Says what the machine a render runs on holds and how it is doing: its memory and its container's limit, memory pressure, the default thread count, and what the process used (time, peak and current resident memory, swap, bytes written), for the render's one memory budget and `--stats` ([D90](docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md)); the free space of a file system, which caps fidelity records; and the system's version (macOS product version and build, or the glibc version and Linux kernel release), which a fidelity record names ([D94](docs/design/decisions/D094-a-fidelity-run-reuses-what-it-drew-by-identity-and-a-pinned.md)). For the evaluator's runner of child processes, it gives the memory a new process could have now, a signal to a child's whole process group, a wait for a child's exit that leaves it unreaped, and the stop signals caught for the length of a run, their handling put back after. A platform binding: its few C library calls are its only unsafe code ([D48](docs/design/decisions/D048-unsafe-code-lives-only-in-platform-bindings.md)). | Allocate, draw, write files, signal any process but a child's group, or guess where the system does not say. |
| `nakkash-hash` | The one keyed 128-bit content hash (SipHash 1-3, fixed key): the rasteriser's frame identities, the pixel and mask hashes of fidelity records, the build's tree hash, which the CLI's build script makes, and the code generation hash, which the engine's build script makes, so every side of a comparison hashes with the same code. It depends on no other nakkash crate, so a build script can use it. | Hash with a random key, or by anything but content. |
| `nakkash-stroke` | The outline of a stroke and the dashes of a pattern, cut and stroked by kurbo, with a dash that covers a whole closed outline left whole. The rasteriser, the PostScript interpreter and the vector files all stroke through it. | Know what is drawn, or with what paint. |
| `nakkash-checkout` | Says what a git checkout's code is: the commit, and a hash of the tree's changes from it. The `nakkash` build script names the binary by it, a fidelity record keeps it, and the evaluator asks it of a tree to check that a binary was built from that tree (D94). Asking git is kept apart from deciding what its answer means. | Change the checkout, or name a tree by anything but its commit and its changes. |
| `nakkash-profile` | Reads what the toolchain's coverage tools write ([D103](docs/design/decisions/D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)): the text form of a merged profile (each function's counters, by its symbol), the JSON export of a binary's coverage map (each function's symbol, file and lines), and the crate a symbol's v0 mangling defines it in, each with `winnow` or serde. The evaluator and the fuzzer both read coverage through it, so the fuzzer never links the evaluator. | Link the evaluator or anything it judges, guess at a record or symbol of another form, or match a profile against another binary's export. |
| `nakkash-eval` | The evaluator, a binary of its own (D94, D98): its rules, compiled in, say what a change between two trees makes a run do; it makes a base record sample by sample and records which functions each frame runs under every run condition, from a binary built with coverage counters, each frame checked bit for bit against the record. It models every item of the code the binary is built from, judges a change item by item, and selects the frames that ran what the change reaches, through the names that reach it. Its runner starts child processes longest first within the memory it may use, each in a process group of its own, and stops only them. | Judge with a candidate's own code or rules, run inside a tree it judges, signal any process but its own children's groups, or read a profile that is not wholly the binary's own; call a frame unaffected by code it cannot see into. |
| `nakkash-fuzz` | Finds and shrinks bugs with nakkash alone ([D103](docs/design/decisions/D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)): hierarchical delta debugging over a scene's own tree, read from the format's tables (layers, compositions, items, tracks, keys, runs and named entries), with every reference the tables declare repaired after a removal, so each candidate is a scene the format accepts before a predicate sees it; probes, one nakkash process observing one candidate (findings, digests, regions, ink, distance from a stored frame), run here or in a child of any binary under a wall-time and resident-memory limit; the predicates a case keeps, tested by probes; localising a region's difference from a reference; the case, a scene with its predicate, frames and signature, as a folder a test replays; and the generator, which draws scenes from the format's tables, each key validated as it is added, and mutates them with the same pieces. | Show a predicate a candidate the format refuses, follow a predicate to another signature, or write anywhere but the folders it is given. |
| `xtask` | The repository's own chores, run as `cargo xtask`: the decision records' checks and links, and the changelog fragments' check and assembly. Not shipped. |
| `nakkash-cli` | The `nakkash` command: reads the arguments, runs each command through a `Session`, prints its output, and writes the PNG files `render` draws. | Hold engine logic. It is the only place that prints, and it reaches scenes only through `Session` and `.aep` projects only through `nakkash_engine::import`. |

Crates are added task by task, and only when a piece has its own dependencies or its own users. This table lists only crates that exist.

### Planned crates (not yet created)

| Crate | What it will do |
|---|---|
| `nakkash-encode` | Write video and audio files (step 5). |
| `nakkash-variants` | Turn one designed project into many variants. |

## Parsing, validation and errors

Libraries never print: they return a `Diagnostic` or log with `tracing`, and only `nakkash-cli` writes to stdout and stderr.

| What | Where |
|---|---|
| The error type, its kinds and exit codes | `crates/nakkash-format/src/diagnostic.rs` |
| Shared grammar pieces and the failure-to-`Diagnostic` mapping | `crates/nakkash-format/src/grammar.rs` |
| The scene's JSON shape, as serde types (`SceneDoc`, `LayerDoc`) | `crates/nakkash-format/src/doc.rs` |
| Shorthand grammars: units, rect, font, position, behaviour, tracks | `crates/nakkash-format/src/units.rs`, `shorthand/`, `anim.rs`, `curve.rs` |
| Validation: every rule beyond the shape | `crates/nakkash-format/src/validate.rs` |
| The edit line grammar and path edits | `crates/nakkash-edit/src/parse.rs`, `apply.rs` |
| Writing a saved file: the canonical form for a new file, and an edited value written over the text it was read from, split scenes back to their files (D105) | `crates/nakkash-format/src/write.rs`, `rewrite/`, `crates/nakkash-engine/src/includes.rs` |
| The project formats an import reads, and the choice between them | `crates/nakkash-import/src/format.rs` |
| The objects of a `.prproj` project, its model, and what each part becomes | `crates/nakkash-import/src/prproj/graph.rs`, `decode.rs`, `model.rs`, `layers.rs` |
| What an `.fcpxml` project holds, its model, and what each part becomes | `crates/nakkash-import/src/fcpxml/decode.rs`, `model.rs`, `layers.rs` |
| What a `.motn` project or one of its templates holds, its model, and what each part becomes | `crates/nakkash-import/src/motn/decode.rs`, `kinds.rs`, `model.rs`, `layers.rs` |
| The clips of a `.drp` project that keep a composition of nodes | `crates/nakkash-import/src/drp.rs`, `drp/kept.rs` |
| What a Lottie file holds, its model, and what each part becomes | `crates/nakkash-import/src/lottie/decode.rs`, `kinds.rs`, `model.rs`, `layers.rs`, `layers/` |
| The files a project holds itself, saved beside the scene | `crates/nakkash-engine/src/embedded.rs` |
| What timelines of every format share: fades, levels, nesting | `crates/nakkash-import/src/timeline.rs` |
| `.aep` chunks, binary records and the one binrw-to-`Diagnostic` mapping | `crates/nakkash-import/src/rifx.rs`, `record.rs` |
| The object syntax of `.aep` text documents, and serde records over it | `crates/nakkash-import/src/cos.rs`, `cos/de.rs`, `decode/text.rs` |
| The `.aep` model, and the table of property bodies | `crates/nakkash-import/src/model.rs`, `decode/property.rs` |
| A property's value from its keys, as an expression reads it, eased by the scene's own curves and paths | `crates/nakkash-import/src/eval.rs` |
| Expressions baked at import: the project as the expression host, the evaluation order, then samples fitted into scene keys | `crates/nakkash-import/src/bake/`, `map/expressions.rs` |
| Export by patching the project: where values came from and where the map wrote them, the chunk writer, the plan, patch and check | `crates/nakkash-import/src/map/sources.rs`, `rifx.rs`, `export.rs`, `crates/nakkash-engine/src/export.rs` |
| A scene as a draft folder: its layers sampled at every frame, keys fitted to them, what is drawn, the files and the report ([D495](docs/design/decisions/D495-a-scene-is-written-as-a-draft-folder.md)) | `crates/nakkash-engine/src/draft/` |
| Fonts: faces and their names, the font set, the fallback for a missing font, and text layout | `crates/nakkash-text/src/font.rs`, `set.rs`, `fallback.rs`, `typeset.rs` |
| The entry point and its step spans | `crates/nakkash-engine/src/session.rs`, `stage.rs` |
| From an evaluated frame to a display list: layers, shapes, text with faux bold and italic, compositions, effects joined by name | `crates/nakkash-engine/src/render/` |

See [Contributing](CONTRIBUTING.md#how-errors-work) for how to add a shorthand or a field.

## One property model

Every animatable value is a registered property with a keyframe track (see [D27](docs/design/decisions/D027-one-generic-property-model.md)). Values are typed, a number, a point or a colour, and keys ease in value space, so any ease and any motion path survives import ([D31](docs/design/decisions/D031-typed-values-and-value-space-keys.md)). The pieces live here:

| What | Where |
|---|---|
| The property registry: name, type, resting value, components, range, meaning, whether effects read its running total (`integral`, as particles read `rate`); and targets (a property or one component) | `crates/nakkash-format/src/property.rs` |
| Typed values and their string forms | `crates/nakkash-format/src/value.rs` |
| Curves: the named table, `cubic(...)`, `speed(...)` and `hold` | `crates/nakkash-format/src/curve.rs` |
| Presets, as data (a scene can add its own) | `crates/nakkash-format/src/presets.json`, read by `preset.rs` |
| `anim` tracks and keyframes, as written | `crates/nakkash-format/src/anim.rs` |
| Tracks: one property's keys, compiled and sampled; spatial spans (`PathSpan`, which the import's bake reads too) move along a bézier path by arc length; a number track's running total (`Integral`), which reaches the rasteriser as data (`Effect::with_total`) | `crates/nakkash-scene/src/track.rs` |
| Easing in value space: the handles every curve compiles to | `crates/nakkash-scene/src/curve.rs` |
| Transforms: anchor, scale, rotation, position, and the parent chain | `crates/nakkash-scene/src/evaluate.rs` |

The rule: **names are data; add a row, not a branch.** A new property is a row in the registry, which covers parsing, `anim`, presets, edits, `at` output and clamping (a property with a geometric or visual effect also needs code in `NodeState::bounds()` and the renderer), a new preset is an entry in `presets.json`, a new curve name is a row in the curve table. Code reads these tables and never lists the names itself, and errors about an unknown name list the allowed ones from the same table.

## Where to start reading

1. `crates/nakkash-format/src/lib.rs`: the scene format and its units.
2. `crates/nakkash-scene/src/evaluate.rs`: how a frame's values are worked out.
3. `crates/nakkash-import/src/decode.rs`: how an `.aep` project is read, then `record.rs` for the records it reads.
