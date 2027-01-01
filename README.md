<img src="docs/media/logo.svg" width="64" alt="">

# nakkash

**Motion graphics from a JSON file. Built for AI agents, open source, written in Rust.**

Change one line, render again, get a new video. No browser, no timeline.

[![crates.io](https://img.shields.io/crates/v/nakkash?color=black)](https://crates.io/crates/nakkash) [![npm](https://img.shields.io/npm/v/%40nakkash%2Fsdk?color=black)](https://www.npmjs.com/package/@nakkash/sdk) [![CI](https://github.com/lefinehq/nakkash/actions/workflows/ci.yml/badge.svg)](https://github.com/lefinehq/nakkash/actions/workflows/ci.yml) [![Licence: MIT or Apache-2.0](https://img.shields.io/badge/licence-MIT%20or%20Apache--2.0-black)](#licence)

![A scene file, the render command, and the video nakkash made from it](docs/media/demo.gif)

```sh
cargo install --locked nakkash
```

Needs Rust 1.92 or newer (`rustup update`).

[Try it in Colab](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb) · [Install](docs/guide/install.md) · [Gallery](docs/guide/gallery.md) · [Docs](docs/README.md) · [nakkash.lefine.ai](https://nakkash.lefine.ai)

## Made with nakkash

Each film is one JSON scene and the pictures it plays, rendered by nakkash. Click one to see its scene.

[![Forma](docs/media/showcase/forma-wide.gif)](examples/showcase/forma.json)

[![Solis](docs/media/showcase/solis-wide.gif)](examples/showcase/solis.json)

[![Velo](docs/media/showcase/velo-wide.gif)](examples/showcase/velo.json)

| | |
|:---:|:---:|
| [![Lumen](docs/media/showcase/lumen.gif)](examples/showcase/lumen.json) | [![Koma](docs/media/showcase/koma.gif)](examples/showcase/koma.json) |

How each was made: [showcase notes](examples/showcase/README.md).

## Use it with your agent

Install the skill in your project once:

```sh
nakkash skill install --to claude-project   # Claude Code
nakkash skill install --to project          # Codex and other agents that read .agents/skills
```

Then ask for a video:

> Use the nakkash skill to make a 6-second title that says "Launch Week" on a dark background. Check the scene, look at a sheet of its frames, then render it to launch.mp4.

For a whole film from a short brief, add the [`nakkash-film`](skills/nakkash-film/SKILL.md) skill. It directs the argument, the words, the cuts and the pace, and brings eight cuts to build on:

```sh
npx skills add lefinehq/nakkash --skill nakkash nakkash-film
```

> Use the nakkash-film skill to make a 20-second launch film for our app. It tells home bakers when to start so the bread is ready for lunch.

More skills to add the same way:

- [`nakkash-launch`](skills/nakkash-launch/SKILL.md) reads your project or website and makes its launch video.
- [`nakkash-shots`](skills/nakkash-shots/SKILL.md) has 22 ready shots, such as a crane shot, a snap zoom and a logo close.
- [`nakkash-data`](skills/nakkash-data/SKILL.md) turns a small table into a chart film.
- [`nakkash-sound`](skills/nakkash-sound/SKILL.md) makes sound effects and lays each on its frame.

The agent writes the scene, `nakkash check` answers with one line for each thing that is broken, and a contact sheet shows the agent the rest. For parametric multi-beat scenes in TypeScript (Bun or Node 22+), install [`@nakkash/sdk`](https://www.npmjs.com/package/@nakkash/sdk) (`bun add @nakkash/sdk` or `npm install @nakkash/sdk`). [For agents](docs/guide/for-agents.md) shows the whole loop.

## What you can make

| Video | Start from |
|---|---|
| Launch and product films | [Velo](examples/showcase/velo.json), [Koma](examples/showcase/koma.json) |
| Title cards | [`title-card.json`](examples/title-card.json) |
| Lower thirds | [`lower-third.json`](examples/lower-third.json) |
| Vertical social clips | [`social-916.json`](examples/social-916.json) |
| Many versions of one template | [Filling a template](docs/guide/fill-a-template.md) |
| Parametric TypeScript scenes | [`@nakkash/sdk`](packages/sdk/README.md) (`bun add @nakkash/sdk`) |

## What it does

- **Scenes are data.** A few lines say what should happen; nakkash works out every frame.
- **Made for agents.** One-line edits, checks that answer in numbers, and one sheet to look at.
- **Native rendering.** Float-precision compositing, true motion blur, H.264/HEVC/ProRes/AV1 straight out.
- **Existing work comes in.** `.aep`, `.prproj`, `.fcpxml`, `.motn` and `.drp` projects, `.mogrt` and `.moti` templates, `.comp`, `.setting` and `.drfx` compositions of nodes, and Lottie files (`.json`, `.lottie`) import as scenes. Imports are partial: each one prints what it carried over and what it left out ([compatibility](docs/compatibility.md)).

### Short reels

9:16 vertical cuts rendered with nakkash (watch with voice-over and music in the [gallery](docs/guide/gallery.md#short-reels)).

| | | | |
|:---:|:---:|:---:|:---:|
| [![Scenes are JSON](docs/media/showcase/wj-json.gif)](docs/guide/gallery.md#short-reels) | [![Native engine](docs/media/showcase/wj-native.gif)](docs/guide/gallery.md#short-reels) | [![Auto check](docs/media/showcase/wj-check.gif)](docs/guide/gallery.md#short-reels) | [![Made for agents](docs/media/showcase/wj-agents.gif)](docs/guide/gallery.md#short-reels) |
| [Scenes are JSON](docs/guide/gallery.md#short-reels) | [Native engine](docs/guide/gallery.md#short-reels) | [Auto check](docs/guide/gallery.md#short-reels) | [Made for agents](docs/guide/gallery.md#short-reels) |

## Try it

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

```sh
cargo install --locked nakkash
curl -LO https://raw.githubusercontent.com/lefinehq/nakkash/main/examples/launch.json
nakkash render launch.json --out launch.mp4
```

Then open `launch.json`, change a word or a colour, and render again.

<details>
<summary>Binaries, platforms and building from source</summary>

**Status:** `v1.3.0` — prebuilt binaries for macOS Apple Silicon (`aarch64-apple-darwin`) and Linux x86_64 (`x86_64-unknown-linux-gnu`) on [GitHub Releases](https://github.com/lefinehq/nakkash/releases), [crates.io](https://crates.io/crates/nakkash) (`cargo install --locked nakkash`), zero-install Colab notebook, or build from source. The project was called motion until 2026-11-17 ([why nakkash](docs/design/decisions/D073-the-project-is-named-nakkash.md)).

Try nakkash in a browser with nothing to install in the [Colab interactive demo and benchmark notebook](notebooks/README.md), install from [crates.io](https://crates.io/crates/nakkash), download a `v1.3.0` binary from [GitHub Releases](https://github.com/lefinehq/nakkash/releases) (`nakkash-v1.3.0-<target>.tar.gz` verified with `SHA256SUMS.txt`; run `nakkash codecs fetch` on Linux and Windows to enable H.264).

Or run directly from a checkout without installing:

```sh
cargo run -q -p nakkash-cli -- render examples/launch.json --out /tmp/launch.mp4
```

See [Install](docs/guide/install.md) for prebuilt archive verification and platform codec support. The first source build compiles the workspace once.

</details>

## Documentation

- [Install](docs/guide/install.md): prebuilt binaries for macOS Apple Silicon, Linux x86_64 and Windows x86_64, checksum verification, and source builds.
- [Getting started](docs/guide/getting-started.md): why nakkash, use cases, every command.
- [Scene format](docs/design/scene-format.md): every key a scene can hold.
- [For agents](docs/guide/for-agents.md): install the agent skills with `nakkash skill install` (scenes, films and templates), then the loop an agent follows.
- [TypeScript SDK (`@nakkash/sdk`)](packages/sdk/README.md): zero-dependency scene builder and `--verify` runner on [npm](https://www.npmjs.com/package/@nakkash/sdk) for Bun and Node 22+.
- [Writing a video from scratch](docs/guide/from-scratch.md): the guide for agents.
- [Filling a template](docs/guide/fill-a-template.md): how an agent makes a variant of a template from its brief and an instance.
- [Compatibility](docs/compatibility.md): `.aep`, `.prproj`, `.fcpxml`, `.motn`, `.drp`, `.mogrt`, `.comp`, `.setting`, `.drfx`, Lottie, vector footage, what is planned.
- [Fidelity ledger](docs/research/fidelity/README.md): `v1.0.0` corpus measurement numbers and ledger format.
- [All documentation](docs/README.md) · [Architecture](ARCHITECTURE.md) · [Contributing](CONTRIBUTING.md)

Rust developers, motion designers and people who work in desktop compositing tools are all welcome: see [Contributing](CONTRIBUTING.md).

## Licence

The `nakkash` source code is dual-licensed under Apache-2.0 or MIT, at your option. See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT).

Prebuilt binaries statically link third-party libraries (including Apache-2.0, BSD, ISC, Unicode-3.0, CDLA-Permissive-2.0, and the Alliance for Open Media Patent License 1.0 for `rav1e`), embed the SIL OFL 1.1 `InterVariable` font, and on Linux and Windows may optionally download Cisco's OpenH264 binary at runtime via `nakkash codecs fetch`. See [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) for full third-party notices.
