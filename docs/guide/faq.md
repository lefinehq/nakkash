Status: Accepted · 2026-12-19

# Questions

Short answers to what people ask first, each with a link to where the full answer lives.

## What is nakkash for?

Making motion graphics and video from a scene file: titles, lower thirds, product films, social cuts, data stories, and the variants of a designed project in other languages, formats and lengths. It is built to be driven by an AI agent, and works as well from a terminal or a script ([Overview](../design/overview.md)).

## How is it different from rendering web code in a browser?

The scene is data, not code: it says what should happen, and nakkash works out every frame. An agent changes it with one-line edits instead of rewriting a file, checks it in numbers instead of looking at frames, and renders it natively, with no browser to start ([Getting started](getting-started.md#why-nakkash)).

## Is it ready to use?

`v1.3.0` ships prebuilt binaries for macOS Apple Silicon and Linux x86_64, as well as source builds ([Install](install.md)). The format is versioned and only changes in the open: a scene written today stays valid, and older versions are read through migrations ([D36](../design/decisions/D036-the-format-only-changes-in-the-open.md)). A release may correct how something draws, such as an effect that did not match the original; the [changelog](../../CHANGELOG.md) lists each such change. What is built and what is planned is listed in [Features](../design/features.md) and the [Roadmap](../design/roadmap.md).

## Which platforms does it run on?

Prebuilt binaries ship for macOS Apple Silicon (`aarch64-apple-darwin`) and Linux x86_64 (`x86_64-unknown-linux-gnu`); from `v1.4.0` also for Windows x86_64 (`x86_64-pc-windows-msvc`) ([Rendering](../design/rendering.md#install-and-distribution)). On macOS, H.264, HEVC and ProRes use the system's encoder; on Linux and Windows, H.264 uses the pinned library downloaded by `nakkash codecs fetch` ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)); AV1 and PNG frames work on all three ([Install](install.md#what-each-platform-encodes)).

## Do I need a GPU?

No. Frames are drawn on the CPU, at float precision, and the same scene, version, system and CPU type always give the same pixels. `render --gpu` hands the heaviest work to a GPU for faster previews whose frames come close to the CPU's, within measured tolerances ([D74](../design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)).

## Can it open my existing projects?

`.aep`, `.prproj`, `.fcpxml`, `.motn` and `.drp` projects, `.mogrt`, `.moti`, `.moef` and `.motr` templates, `.comp` and `.setting` compositions of nodes, also those in a `.drfx`, and Lottie files (`.json`, `.lottie`) import as scenes, and `nakkash export` writes an edited scene back into the `.aep` project it came from, or any scene as a new [draft folder](../design/draft-export.md). Import is in development and carries a project over in part: every import prints what it mapped, defaulted, ignored or could not support yet ([Compatibility](../compatibility.md)).

## Which fonts can a scene use?

`Inter Variable` ships built in. Any other font comes from files the scene lists in `fonts`, or from `nakkash fonts fetch`, which finds the faces a scene uses in open-licensed sources and pins each to an exact file in a lock beside the scene. A missing font is an error that lists the faces there are, never a silent fallback ([Scene format](../design/scene-format.md#fonts-and-assets)).

## How does an agent use it?

It reads what a scene holds (`roles`, `slots`, `brief`, `at`), changes it with `nakkash edit`, checks it with `nakkash check`, and renders it. The guide for agents is [Writing a video from scratch](from-scratch.md), which also ships as an agent skill in [`skills/nakkash/SKILL.md`](../../skills/nakkash/SKILL.md); for templates, [Filling a template](fill-a-template.md). `nakkash skill install --to project` installs both skills, and [For agents](for-agents.md) shows the rest.

## Why was it called motion?

The project was named motion until 2026-11-17. Plans, research notes, the decisions before D73 and the changelog's earlier entries keep the old name as written. The `motion` command and the `"motion": 1` key still work, with a note to use the new name ([D73](../design/decisions/D073-the-project-is-named-nakkash.md)).

## What licence is it under?

Apache-2.0 or MIT, at your option.
