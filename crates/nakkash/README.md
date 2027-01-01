# nakkash

**An open-source, AI-native engine for programmable motion graphics and video.**

Describe a video as a small scene file. nakkash checks it, edits it and renders it, with no browser and no runtime to install (on Linux and Windows, `nakkash codecs fetch` once adds fast H.264).

![A scene file, the render command, and the video nakkash made from it](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/demo.gif)

- **Scenes are data.** A few lines say what should happen; nakkash works out every frame.
- **Made for agents.** One-line edits, checks that answer in numbers, and no frames to look at.
- **Native rendering.** Float-precision compositing, true motion blur, H.264/HEVC/ProRes/AV1 straight out.
- **Existing work comes in.** `.aep`, `.prproj`, `.fcpxml`, `.motn` and `.drp` projects, `.mogrt` and `.moti` templates, `.comp`, `.setting` and `.drfx` compositions of nodes, and Lottie files (`.json`, `.lottie`) import as scenes. Imports are partial: each one prints what it carried over and what it left out ([compatibility](https://github.com/lefinehq/nakkash/blob/main/docs/compatibility.md)).

**Status:** `v1.3.0` — install with `cargo install --locked nakkash`, download prebuilt binaries for macOS Apple Silicon (`aarch64-apple-darwin`) and Linux x86_64 (`x86_64-unknown-linux-gnu`) on [GitHub Releases](https://github.com/lefinehq/nakkash/releases), try the zero-install Colab notebook, or build from source. The project was called motion until 2026-11-17 ([why nakkash](https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D073-the-project-is-named-nakkash.md)).

## Showcase

Every frame below is rendered natively by nakkash.

| | | |
|:---:|:---:|:---:|
| [![Velo](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/velo.gif)](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/velo.json) | [![Solis](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/solis.gif)](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/solis.json) | [![Lumen](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/lumen.gif)](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/lumen.json) |
| [Velo](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/README.md#velo) | [Solis](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/README.md#solis) | [Lumen](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/README.md#lumen) |

| | |
|:---:|:---:|
| [![Koma](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/koma.gif)](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/koma.json) | [![Forma](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/forma.gif)](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/forma.json) |
| [Koma](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/README.md#koma) | [Forma](https://github.com/lefinehq/nakkash/blob/main/examples/showcase/README.md#forma) |

### Short reels

9:16 vertical cuts rendered with nakkash (watch with voice-over and music in the [gallery](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels)).

| | | | |
|:---:|:---:|:---:|:---:|
| [![Scenes are JSON](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/wj-json.gif)](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) | [![Native engine](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/wj-native.gif)](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) | [![Auto check](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/wj-check.gif)](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) | [![Made for agents](https://raw.githubusercontent.com/lefinehq/nakkash/main/docs/media/showcase/wj-agents.gif)](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) |
| [Scenes are JSON](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) | [Native engine](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) | [Auto check](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) | [Made for agents](https://github.com/lefinehq/nakkash/blob/main/docs/guide/gallery.md#short-reels) |

## Try it

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

Install from [crates.io](https://crates.io/crates/nakkash), try nakkash in a browser in the [Colab interactive demo and benchmark notebook](https://github.com/lefinehq/nakkash/blob/main/notebooks/README.md), or download a `v1.3.0` binary from [GitHub Releases](https://github.com/lefinehq/nakkash/releases):

```sh
cargo install --locked nakkash
nakkash --version
```

On Linux and Windows, run `nakkash codecs fetch` once afterwards to enable fast H.264 encoding. See [Install](https://github.com/lefinehq/nakkash/blob/main/docs/guide/install.md) for prebuilt archive verification and platform codec support.

## Documentation

- [Install](https://github.com/lefinehq/nakkash/blob/main/docs/guide/install.md): `cargo install`, prebuilt binaries for macOS Apple Silicon, Linux x86_64 and Windows x86_64, checksum verification, and source builds.
- [Getting started](https://github.com/lefinehq/nakkash/blob/main/docs/guide/getting-started.md): why nakkash, use cases, every command.
- [Scene format](https://github.com/lefinehq/nakkash/blob/main/docs/design/scene-format.md): every key a scene can hold.
- [For agents](https://github.com/lefinehq/nakkash/blob/main/docs/guide/for-agents.md): install the agent skills with `nakkash skill install` (scenes and templates), then the loop an agent follows.
- [TypeScript SDK (`@nakkash/sdk`)](https://www.npmjs.com/package/@nakkash/sdk): zero-dependency scene builder and `--verify` runner for Bun and Node 22+ ([docs](https://github.com/lefinehq/nakkash/blob/main/packages/sdk/README.md)).
- [Writing a video from scratch](https://github.com/lefinehq/nakkash/blob/main/docs/guide/from-scratch.md): the guide for agents.
- [Filling a template](https://github.com/lefinehq/nakkash/blob/main/docs/guide/fill-a-template.md): how an agent makes a variant of a template from its brief and an instance.
- [Compatibility](https://github.com/lefinehq/nakkash/blob/main/docs/compatibility.md): `.aep`, `.prproj`, `.fcpxml`, `.motn`, `.drp`, `.mogrt`, `.comp`, `.setting`, `.drfx`, Lottie, vector footage, what is planned.
- [Fidelity ledger](https://github.com/lefinehq/nakkash/blob/main/docs/research/fidelity/README.md): `v1.0.0` corpus measurement numbers and ledger format.
- [All documentation](https://github.com/lefinehq/nakkash/blob/main/docs/README.md) · [Architecture](https://github.com/lefinehq/nakkash/blob/main/ARCHITECTURE.md) · [Contributing](https://github.com/lefinehq/nakkash/blob/main/CONTRIBUTING.md)

## Licence

Dual-licensed under Apache-2.0 or MIT, at your option. See [LICENSE-APACHE](https://github.com/lefinehq/nakkash/blob/main/LICENSE-APACHE) and [LICENSE-MIT](https://github.com/lefinehq/nakkash/blob/main/LICENSE-MIT).
