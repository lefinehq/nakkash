# nakkash

**An open-source, AI-native engine for programmable motion graphics and video.**

Describe a video as a small scene file. nakkash checks it, edits it and renders it, with no browser and nothing else to install.

![A scene file, the render command, and the video nakkash made from it](docs/media/demo.gif)

- **Scenes are data.** A few lines say what should happen; nakkash works out every frame.
- **Made for agents.** One-line edits, checks that answer in numbers, and no frames to look at.
- **Native rendering.** Float-precision compositing, true motion blur, H.264/HEVC/ProRes/AV1 straight out.
- **Existing work comes in.** `.aep` projects and `.mogrt` templates import as scenes ([compatibility](docs/compatibility.md)).

**Status:** early development; build from source. The project was called motion until 2026-11-17 ([why nakkash](docs/design/decisions/D073-the-project-is-named-nakkash.md)).

## Showcase

Every frame below is rendered by nakkash from a scene file in this repository.

| | | |
|:---:|:---:|:---:|
| [![Product launch](docs/media/showcase/product-launch.gif)](examples/showcase/product-launch.json) | [![Brand system](docs/media/showcase/brand-system.gif)](examples/showcase/brand-system.json) | [![Data story](docs/media/showcase/data-story.gif)](examples/showcase/data-story.json) |
| Product launch | Brand system | Data story |
| [![4K launch film](docs/media/showcase/launch-film-4k.gif)](examples/showcase/launch-film-4k.json) | [![4K comparison reel](docs/media/showcase/comparison-race-4k.gif)](examples/showcase/comparison-race-4k.json) | [![Vertical comparison reel](docs/media/showcase/comparison-split-vertical.gif)](examples/showcase/comparison-split-vertical.json) |
| 4K launch film | 4K comparison reel | Vertical comparison reel |
| [![Kinetic type](docs/media/examples/kinetic-type.gif)](examples/advanced/kinetic-type.json) | [![Shapes](docs/media/examples/shape-mark.gif)](examples/advanced/shape-mark.json) | [![Camera and depth](docs/media/examples/camera-depth.gif)](examples/advanced/camera-depth.json) |
| Kinetic type | Shapes | Camera and depth |

More: [showcase](examples/showcase/README.md) · [advanced examples](examples/advanced/README.md) · [examples](examples/README.md)

## Try it

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

Try nakkash in a browser with nothing to install in the [Colab interactive demo and benchmark notebook](notebooks/README.md), or build from source locally:

```
cargo run -q -p nakkash-cli -- render examples/launch.json --out /tmp/launch.mp4
```

The first build compiles the workspace once. Then open the scene, change a word or a colour, and render again.

## Documentation

- [Getting started](docs/guide/getting-started.md): why nakkash, use cases, every command.
- [Scene format](docs/design/scene-format.md): every key a scene can hold.
- [For agents](docs/guide/for-agents.md): install the agent skills with `nakkash skill install` (scenes, templates, and [gradient backgrounds](skills/nakkash-gradient-bg/SKILL.md)), then the loop an agent follows.
- [Writing a video from scratch](docs/guide/from-scratch.md): the guide for agents.
- [Filling a template](docs/guide/fill-a-template.md): how an agent makes a variant of a template from its brief and an instance.
- [Compatibility](docs/compatibility.md): `.aep`, `.mogrt`, vector footage, what is planned.
- [All documentation](docs/README.md) · [Architecture](ARCHITECTURE.md) · [Contributing](CONTRIBUTING.md)

Rust developers, motion designers and people who work in desktop compositing tools are all welcome: see [Contributing](CONTRIBUTING.md).

## Licence

Apache-2.0 or MIT, at your option. See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT).
