Status: Draft · 2026-11-29

# Install

nakkash is built from source for now: clone the repository and build the `nakkash` command with the Rust toolchain. The result is one binary that checks, edits and renders scenes, with nothing else to install. Published binaries and packages are planned ([Rendering](../design/rendering.md#install-and-distribution)).

## Try in Google Colab (zero install)

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

Open the [interactive Colab notebook](../../notebooks/README.md) to try nakkash in a browser with no local setup. On Linux runtimes it fetches a prebuilt binary when published (or builds once from source) and runs `nakkash codecs fetch` ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)) for fast H.264 encoding.

## What you need

- **Git**, to clone the repository.
- **A Rust toolchain from `rustup`.** The repository pins its version in [`rust-toolchain.toml`](../../rust-toolchain.toml), so `rustup` installs the right one the first time you build.
- **A C compiler**, which a few dependencies use to build their native parts: the command line tools on macOS (`xcode-select --install`), or `build-essential` or your distribution's equivalent on Linux.

Nothing else is needed at run time: the AV1 encoder is compiled in, fonts are read by nakkash itself, and the family `Inter Variable` ships built in.

## Build

```sh
git clone https://github.com/lefinehq/nakkash.git
cd nakkash
cargo build --release --locked -p nakkash-cli
```

The first build compiles the command and everything it depends on, and takes a while; later builds only compile what changed. The binary is `target/release/nakkash`. Put it on your `PATH`, or call it by its path:

```sh
./target/release/nakkash --version
```

To run it without building a release binary first, as the [README](../../README.md) does, use `cargo run`, which builds what is missing and passes everything after `--` to `nakkash`:

```sh
cargo run -q -p nakkash-cli -- check examples/launch.json
```

## What each platform encodes

`nakkash render --out film.mp4` encodes the video itself, with the system's encoder where there is one ([Rendering](../design/rendering.md)):

| Platform | Codecs today |
|---|---|
| macOS | H.264 (the default), HEVC and ProRes 4444 with alpha from the system's encoder; AV1 compiled in |
| Linux | AV1, compiled in (the default) |

Windows is not built or tested yet. H.264 on Linux is planned. PNG frames work on both: give `--out` a folder instead of a file name.

Sound in an MP4 file needs the system's AAC encoder, which nakkash uses on macOS today. Elsewhere a scene with sound is refused in MP4, and `.mov` or `.wav` is offered instead.

## Optional: learned models

The commands that use learned models, `nakkash ml`, are behind the CLI's `ml` feature, which the default build leaves off so that it links no inference runtime ([D80](../design/decisions/D080-learned-models-run-in-a-bake-never-in-a-render.md)):

```sh
cargo build --release --locked -p nakkash-cli --features ml
```

## Next

[Make your first render](first-render.md).
