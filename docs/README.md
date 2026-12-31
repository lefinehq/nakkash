# Write a scene, render the film

nakkash is an open-source engine for motion graphics and video, built to be driven by an AI agent. You or your agent write a scene file; one binary checks it, edits it and renders the film. These pages cover installing it, your first render, handing it to an agent and the scene format.

## New here

1. [Install](guide/install.md): prebuilt binaries for macOS Apple Silicon and Linux x86_64, or build from source.
2. [Your first render](guide/first-render.md): check, edit and render a scene in five minutes.
3. [For agents](guide/for-agents.md): install the agent skill, and the loop, exit codes and output an agent works with.
4. [Films in TypeScript](guide/sdk.md): write a film with `@nakkash/sdk`, in two sizes or from data.
5. [Gallery](guide/gallery.md): films made with nakkash.
6. [Questions](guide/faq.md) and [Troubleshooting](guide/troubleshooting.md).
7. [Interactive Colab notebook](../notebooks/README.md): try nakkash in a browser with no local install and run the benchmarks.

The command line and the scene catalogue are also published as reference pages generated from the code, on the documentation site, which `site/` builds from this folder.

## Start here

Read these in order.

1. [Overview](design/overview.md): what nakkash is, who it is for, and what we are aiming for.
2. [Scope](design/scope.md): what is in v1, what comes later, and what nakkash will not do.
3. [Scene format](design/scene-format.md): how a video is described.
4. [Edits and checks](design/edits-and-checks.md): how an agent changes a scene and checks it without watching it.
5. [Rendering](design/rendering.md): how a scene becomes a video file, and how we keep that fast.
6. [Features](design/features.md): what nakkash can do, and what is planned.
7. [Variants](design/variants.md): how a designed project becomes many professional variants (the v1 focus).
8. [Quality](design/quality.md): how we judge clips and run a fair public scoreboard.
9. [Roadmap](design/roadmap.md): where nakkash stands against its first plan, and where to read what is next.
10. [Decisions](design/decisions.md): every design decision, with its reason, one file each.

Reference:

- [Getting started](guide/getting-started.md): why nakkash, use cases, and every command with an example.
- [Illustration features](design/illustration-features.md): lights, spheres, extruded solids, grain, inner shadow, repeating tracks and motion along a path, and the order they ship in.
- [Compatibility](compatibility.md): which project and footage formats nakkash reads today, and what is planned.
- [The name](design/decisions/D073-the-project-is-named-nakkash.md): the project was named motion until 2026-11-17. Plans, research notes, decisions D1 to D72 and the changelog's earlier entries keep the old name as written.
- [Writing a video from scratch](guide/from-scratch.md): the guide for agents, also shipped as the agent skill in `skills/nakkash/SKILL.md`.
- [`@nakkash/sdk`](../packages/sdk/README.md): what the TypeScript package exports.
- [Tracing a picture](guide/trace.md): `nakkash trace`, a flat-colour picture into layered shapes, and how to read its report.
- [Glossary](glossary.md): the words we use and what they mean.
- [`.aep` import](design/aep-import.md): what the project reader decodes, what it keeps opaque, and how to add a decoder.
- [`.prproj` import](design/prproj-import.md): how a `.prproj` project is laid out, what becomes of each part, and what is left out.
- [`.fcpxml` import](design/fcpxml-import.md): how an `.fcpxml` project is laid out, what becomes of each part, and what is left out.
- [`.motn` import](design/motn-import.md): how a `.motn` project and the `.moti`, `.moef` and `.motr` templates are laid out, what becomes of each part, and what is left out.
- [`.comp`, `.setting` and `.drfx` import](design/comp-import.md): how a composition of nodes is laid out, and what is read of it.
- [`.drp` import](design/drp-import.md): how a `.drp` project is laid out, what becomes of its timelines, what is left out, and how sure each part is.
- [Draft folder export](design/draft-export.md): what becomes of each part of a scene, and how sure what is known of the format is.
- [Lottie import](design/lottie-import.md): what becomes of each part of a `.json` or `.lottie` file, where the player decides, and what is left out.
- [Research: baselines, 2026-11-13](research/2026-11-13-baselines.md): the measurements behind our goals.
- [Research: quality measurement, 2026-11-13](research/2026-11-13-quality-measurement.md): how quality is measured elsewhere, and what we should adopt.
- [Research: fidelity of the first sample, 2026-11-14](research/2026-11-14-fidelity-first-sample.md): `nakkash diff` against a reference render, and what the numbers show.
- [Research: architecture audit, 2026-11-15](research/2026-11-15-architecture-audit.md): what to change before the variant work, in fix order.
- [Fidelity ledger](research/fidelity/README.md): every local sample's numbers, kept by `nakkash fidelity`.

## How we write docs

Every document in this folder follows these rules.

- **One topic per file.** If a document needs a table of contents, split it.
- **Lead with the point.** The first two or three sentences say what the document covers and the one thing to remember.
- **Example first, rules second.** Show a scene, a command or an output before explaining it.
- **Plain words.** Define a term the first time it appears, or link to the [glossary](glossary.md).
- **Every number has a source.** Mark it as *measured*, *target* or *estimate*. Measured numbers link to the research note that produced them.
- **Decisions live in one place.** [decisions/](design/decisions/) holds each decision in a file of its own, with a number, a date and a reason, and [decisions.md](design/decisions.md) lists them. Other documents link to it (for example "see D5") instead of repeating the argument.
- **A status line on top.** Each document starts with `Status: Draft`, `Accepted` or `Superseded`, and a date.
- **Our own vocabulary.** We do not use other products' names or trademarks for features. Other tools are named only in factual, reproducible benchmark comparisons (see [D18](design/decisions/D018-naming-rule.md)).
