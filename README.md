# nakkash

**An open-source, AI-native engine for programmable motion graphics and video.**

Describe a video as a small scene file. nakkash checks it, edits it and renders it, with no browser and no runtime to install (on Linux, `nakkash codecs fetch` once adds fast H.264).

![A scene file, the render command, and the video nakkash made from it](docs/media/demo.gif)

- **Scenes are data.** A few lines say what should happen; nakkash works out every frame.
- **Made for agents.** One-line edits, checks that answer in numbers, and no frames to look at.
- **Native rendering.** Float-precision compositing, true motion blur, H.264/HEVC/ProRes/AV1 straight out.
- **Existing work comes in.** `.aep`, `.prproj`, `.fcpxml`, `.motn` and `.drp` projects, `.mogrt` and `.moti` templates, and `.comp`, `.setting` and `.drfx` compositions of nodes import as scenes. Imports are partial: each one prints what it carried over and what it left out ([compatibility](docs/compatibility.md)).

**Status:** `v1.1.0` — prebuilt binaries for macOS Apple Silicon (`aarch64-apple-darwin`) and Linux x86_64 (`x86_64-unknown-linux-gnu`) on [GitHub Releases](https://github.com/lefinehq/nakkash/releases), [crates.io](https://crates.io/crates/nakkash) (`cargo install --locked nakkash`), zero-install Colab notebook, or build from source. The project was called motion until 2026-11-17 ([why nakkash](docs/design/decisions/D073-the-project-is-named-nakkash.md)).

## Showcase

Every frame below is rendered natively by nakkash.

| | | |
|:---:|:---:|:---:|
| [![Velo](docs/media/showcase/velo.gif)](examples/showcase/velo.json) | [![Solis](docs/media/showcase/solis.gif)](examples/showcase/solis.json) | [![Lumen](docs/media/showcase/lumen.gif)](examples/showcase/lumen.json) |
| [Velo](examples/showcase/README.md#velo) | [Solis](examples/showcase/README.md#solis) | [Lumen](examples/showcase/README.md#lumen) |

| | |
|:---:|:---:|
| [![Koma](docs/media/showcase/koma.gif)](examples/showcase/koma.json) | [![Forma](docs/media/showcase/forma.gif)](examples/showcase/forma.json) |
| [Koma](examples/showcase/README.md#koma) | [Forma](examples/showcase/README.md#forma) |

### Short reels

9:16 vertical cuts rendered with nakkash (watch with voice-over and music in the [gallery](docs/guide/gallery.md#short-reels)).

| | | | |
|:---:|:---:|:---:|:---:|
| [![Scenes are JSON](docs/media/showcase/wj-json.gif)](docs/guide/gallery.md#short-reels) | [![Native engine](docs/media/showcase/wj-native.gif)](docs/guide/gallery.md#short-reels) | [![Auto check](docs/media/showcase/wj-check.gif)](docs/guide/gallery.md#short-reels) | [![Made for agents](docs/media/showcase/wj-agents.gif)](docs/guide/gallery.md#short-reels) |
| [Scenes are JSON](docs/guide/gallery.md#short-reels) | [Native engine](docs/guide/gallery.md#short-reels) | [Auto check](docs/guide/gallery.md#short-reels) | [Made for agents](docs/guide/gallery.md#short-reels) |

## Try it

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

Try nakkash in a browser with nothing to install in the [Colab interactive demo and benchmark notebook](notebooks/README.md), install from [crates.io](https://crates.io/crates/nakkash), download a `v1.1.0` binary from [GitHub Releases](https://github.com/lefinehq/nakkash/releases) (`nakkash-v1.1.0-<target>.tar.gz` verified with `SHA256SUMS.txt`; run `nakkash codecs fetch` on Linux to enable H.264), or run from source locally:

```sh
cargo install --locked nakkash
nakkash render examples/launch.json --out /tmp/launch.mp4
```

Or run directly from a checkout without installing:

```sh
cargo run -q -p nakkash-cli -- render examples/launch.json --out /tmp/launch.mp4
```

See [Install](docs/guide/install.md) for prebuilt archive verification and platform codec support. The first source build compiles the workspace once. Then open the scene, change a word or a colour, and render again.

## Documentation

- [Install](docs/guide/install.md): prebuilt binaries for macOS Apple Silicon and Linux x86_64, checksum verification, and source builds.
- [Getting started](docs/guide/getting-started.md): why nakkash, use cases, every command.
- [Scene format](docs/design/scene-format.md): every key a scene can hold.
- [For agents](docs/guide/for-agents.md): install the agent skills with `nakkash skill install` (scenes, templates, and [gradient backgrounds](skills/nakkash-gradient-bg/SKILL.md)), then the loop an agent follows.
- [Writing a video from scratch](docs/guide/from-scratch.md): the guide for agents.
- [Filling a template](docs/guide/fill-a-template.md): how an agent makes a variant of a template from its brief and an instance.
- [Compatibility](docs/compatibility.md): `.aep`, `.prproj`, `.fcpxml`, `.motn`, `.drp`, `.mogrt`, `.comp`, `.setting`, `.drfx`, vector footage, what is planned.
- [Fidelity ledger](docs/research/fidelity/README.md): `v1.0.0` corpus measurement numbers and ledger format.
- [All documentation](docs/README.md) · [Architecture](ARCHITECTURE.md) · [Contributing](CONTRIBUTING.md)

Rust developers, motion designers and people who work in desktop compositing tools are all welcome: see [Contributing](CONTRIBUTING.md).

## Licence

The `nakkash` source code is dual-licensed under Apache-2.0 or MIT, at your option. See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT).

Prebuilt binaries statically link third-party libraries (including Apache-2.0, BSD, ISC, Unicode-3.0, CDLA-Permissive-2.0, and the Alliance for Open Media Patent License 1.0 for `rav1e`), embed the SIL OFL 1.1 `InterVariable` font, and on Linux may optionally download Cisco's OpenH264 binary at runtime via `nakkash codecs fetch`. See [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) for full third-party notices.
