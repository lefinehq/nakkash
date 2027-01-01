Status: Accepted · 2026-12-19

# Install

Download a prebuilt `nakkash` binary for macOS Apple Silicon, Linux x86_64 or, from `v1.4.0`, Windows x86_64 from [GitHub Releases](https://github.com/lefinehq/nakkash/releases), install from [crates.io](https://crates.io/crates/nakkash) with Cargo, try it in Google Colab with nothing to install, or build from source with the Rust toolchain. The result is one binary that checks, edits and renders scenes, with nothing else to install ([Rendering](../design/rendering.md#install-and-distribution)).

## Install with Cargo (`crates.io`)

With a Rust toolchain (`>= 1.92`) and a C compiler installed:

```sh
cargo install --locked nakkash
nakkash --version
```

On Linux and Windows, run `nakkash codecs fetch` once afterwards to enable fast H.264 encoding ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)). To include the optional learned-model commands (`nakkash ml`), pass `--features ml`.

## Prebuilt binaries

Each release publishes archives (`.tar.gz`, and `.zip` for Windows) containing the `nakkash` binary, `README.md`, licences and `CHANGELOG.md`, along with per-archive `.sha256` sidecars and a combined `SHA256SUMS.txt`.

**macOS Apple Silicon (`aarch64-apple-darwin`):**

```sh
curl -fsSLO https://github.com/lefinehq/nakkash/releases/download/v1.3.0/nakkash-v1.3.0-aarch64-apple-darwin.tar.gz
curl -fsSLO https://github.com/lefinehq/nakkash/releases/download/v1.3.0/SHA256SUMS.txt
grep nakkash-v1.3.0-aarch64-apple-darwin.tar.gz SHA256SUMS.txt | shasum -a 256 -c -
tar -xzf nakkash-v1.3.0-aarch64-apple-darwin.tar.gz
install -m 755 nakkash-v1.3.0-aarch64-apple-darwin/nakkash /usr/local/bin/nakkash
nakkash --version
```

**Linux x86_64 (`x86_64-unknown-linux-gnu`):**

```sh
curl -fsSLO https://github.com/lefinehq/nakkash/releases/download/v1.3.0/nakkash-v1.3.0-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/lefinehq/nakkash/releases/download/v1.3.0/SHA256SUMS.txt
grep nakkash-v1.3.0-x86_64-unknown-linux-gnu.tar.gz SHA256SUMS.txt | sha256sum -c -
tar -xzf nakkash-v1.3.0-x86_64-unknown-linux-gnu.tar.gz
install -m 755 nakkash-v1.3.0-x86_64-unknown-linux-gnu/nakkash /usr/local/bin/nakkash
nakkash --version
nakkash codecs fetch
```

**Windows x86_64 (`x86_64-pc-windows-msvc`), from `v1.4.0`, in PowerShell:**

```powershell
$v = "1.4.0"
$name = "nakkash-v$v-x86_64-pc-windows-msvc"
Invoke-WebRequest "https://github.com/lefinehq/nakkash/releases/download/v$v/$name.zip" -OutFile "$name.zip"
Invoke-WebRequest "https://github.com/lefinehq/nakkash/releases/download/v$v/$name.zip.sha256" -OutFile "$name.zip.sha256"
(Get-FileHash "$name.zip").Hash -eq (Get-Content "$name.zip.sha256").Split(" ")[0]   # True
Expand-Archive "$name.zip" -DestinationPath .
& ".\$name\nakkash.exe" --version
& ".\$name\nakkash.exe" codecs fetch
```

The program needs nothing else installed, not the Visual C++ runtime either ([D543](../design/decisions/D543-windows-is-a-platform-of-its-own-release-and-tests.md)). It is not signed, so Windows may ask before it runs it the first time. Put its folder on your `Path` to call it as `nakkash`.

`nakkash codecs fetch` downloads the pinned Cisco OpenH264 library once into the user cache for fast H.264 encoding on Linux and Windows ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)). Run `nakkash codecs list` to check its status.

## Try in Google Colab (zero install)

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

Open the [interactive Colab notebook](../../notebooks/README.md) to try nakkash in a browser with no local setup. On Linux runtimes it fetches a prebuilt binary when published (or builds once from source) and runs `nakkash codecs fetch` ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)) for fast H.264 encoding.

## What you need

- **Git**, to clone the repository.
- **A Rust toolchain from `rustup`.** The repository pins its version in [`rust-toolchain.toml`](../../rust-toolchain.toml), so `rustup` installs the right one the first time you build.
- **A C compiler**, which a few dependencies use to build their native parts: the command line tools on macOS (`xcode-select --install`), or `build-essential` or your distribution's equivalent on Linux, or the "Desktop development with C++" workload of the Visual Studio Build Tools on Windows.

```sh tab="macOS"
xcode-select --install
```

```sh tab="Debian, Ubuntu"
sudo apt install build-essential
```

```sh tab="Fedora"
sudo dnf install gcc
```

Nothing else is needed at run time: the AV1 encoder is compiled in, fonts are read by nakkash itself, and the family `Inter Variable` ships built in. On Linux and Windows, `nakkash codecs fetch` once adds H.264, 25–50 times faster to encode than AV1 ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)).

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
| Linux, Windows | H.264 via `nakkash codecs fetch` (the default once fetched; [D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)); AV1 compiled in (the default otherwise) |

PNG frames work on every platform: give `--out` a folder instead of a file name.

H.264 and H.265 footage in a scene or an imported project decodes through the system's decoder on macOS ([D431](../design/decisions/D431-h-265-footage-decodes-through-the-system-decoder.md)). On Linux and Windows H.265 does not decode, and H.264 decodes through Cisco's OpenH264 library once `nakkash codecs fetch` has put it in the codec store; without it, such footage is reported and drawn as nothing ([D225](../design/decisions/D225-h-264-footage-decodes-through-the-fetched-library-off-macos.md)).

Sound in an MP4 file needs the system's AAC encoder, which nakkash uses on macOS today. Elsewhere a scene with sound is refused in MP4. On Linux and Windows a `.mov` file holds it once `nakkash codecs fetch` has brought H.264, and a `.wav` file takes the sound alone on every platform.

## Optional: learned models

The commands that use learned models, `nakkash ml`, are behind the CLI's `ml` feature, which the default build leaves off so that it links no inference runtime ([D80](../design/decisions/D080-learned-models-run-in-a-bake-never-in-a-render.md)):

```sh
cargo build --release --locked -p nakkash-cli --features ml
```

## TypeScript SDK (`@nakkash/sdk`)

To write films in TypeScript, add [`@nakkash/sdk`](https://www.npmjs.com/package/@nakkash/sdk) to a project ([Films in TypeScript](sdk.md)):

```sh
npm install @nakkash/sdk   # or: bun add @nakkash/sdk
```

## Next

[Make your first render](first-render.md).
