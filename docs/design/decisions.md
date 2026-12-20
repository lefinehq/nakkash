Status: Draft · 2026-12-20

# Decisions

This is the record of every design decision: what we chose, and why. Other documents link here instead of repeating the reasoning. To change a decision, add a new entry that supersedes the old one. Do not edit the old entry.

The project was named motion until 2026-11-17 and is now nakkash ([D73](decisions/D073-the-project-is-named-nakkash.md)). The entries before D73 keep the old name, crate names (`motion-format`) and commands (`motion render`) as they were written; read them as nakkash's.

## Set by the maintainers

These came from the project's direction, not from analysis.

- **nakkash makes video.** It is not an interactive animation runtime.
- **The pilot is an AI.** The aim is a professional-grade compositing engine for motion design, driven by an agent.
- **The tools to beat are HyperFrames and Remotion,** on tokens and on render speed.
- **No editor in v1.** Anything an agent can do must be easy to offer in an editor later.
- **3D is in scope.**
- **The repository is public** under the `lefinehq` GitHub organisation and must read as a serious, standalone project.

## Approach

We considered three ways to build nakkash.

**A. Our own format, checks and compositor, with an existing open-source rasteriser.** *Chosen.*
nakkash's value lies in the parts the agent touches: the format, the edits and the checks. We build those ourselves and let a proven library turn shapes into pixels.

**B. Build on the Rive runtime.** *Rejected.*
- It is designed for files made in Rive's editor, and for interactive use.
- It has no general blur.

**C. Build everything, including the rasteriser.** *Rejected.*
- A high-quality rasteriser takes years.
- It is not where nakkash's value lies.

## Design decisions

Each decision is a file of its own in [decisions/](decisions/), named by its number and title, such as `D073-the-project-is-named-nakkash.md`, and links point at that file. The folder lists the records in order; the site lists them here. A new decision takes the next free number, which `cargo xtask decisions next` prints (see [Contributing](../../CONTRIBUTING.md#decisions-and-the-changelog)). A number missing from the folder belongs to a pull request that has not merged yet.

<!-- decision records -->

## Open questions

### Q1. Name and packages (answered)

The npm package `motion` and the Rust crate `motion` are taken, and "Motion" is another company's brand (motion.dev).

**Answered by [D73](decisions/D073-the-project-is-named-nakkash.md):** the project, its repository (`lefinehq/nakkash`), its crates and its binary are named nakkash. Publishing to npm and crates.io is planned (see [Rendering](rendering.md#install-and-distribution)).

### Q2. Which 3D (answered)

D1 covers 2.5D in v1: card flips, perspective, camera moves, parallax. The question was whether true 3D (models, lights) was needed earlier.

**Answered by [D159](decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md)–[D162](decisions/D162-lights-shade-a-plane-on-the-gpu-where-its-buffer-is.md) and [D191](decisions/D191-extrude-casts-a-layers-alpha-outline-into-a-lit-solid.md):** lights, spheres and extruded solids shipped on top of 2.5D; 3D models (glTF) are not built.
