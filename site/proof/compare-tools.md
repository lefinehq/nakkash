# nakkash, HyperFrames and Remotion: the comparison's sources

Every cell of the home page's comparison (`#compare`, `src/content/compare.ts`) with where it comes from. Read on 2026-12-20. Other tools are named here and on the page only as a factual, reproducible comparison ([D18](../../docs/design/decisions/D018-naming-rule.md)). Since 2026-12-20 (Fatih) the column heads are the three tools' logos; the files, their sources and terms are under "Logos" below.

## Versions read

| Tool | Version | Where |
|---|---|---|
| nakkash | 1.0.0, `origin/development` at `54efa6a3` | this repository: `README.md`, `docs/`, `LICENSE-MIT`, `LICENSE-APACHE`, `Cargo.toml`, `nakkash --help` |
| HyperFrames | CLI 0.10.57 (npm `hyperframes`), repository `heygen-com/hyperframes` at `d80272f2` (2026-12-20) | <https://github.com/heygen-com/hyperframes>, its `LICENSE`, `README.md` and `docs/` (the source of <https://hyperframes.heygen.com>) |
| Remotion | 4.0.550 (npm `remotion`, `@remotion/cli`), repository `remotion-dev/remotion` at `f7bf0e88` (2026-12-19) | <https://github.com/remotion-dev/remotion>, its `LICENSE.md` and `packages/docs/docs/` (the source of <https://www.remotion.dev/docs>), and <https://www.remotion.dev/docs/license/pricing> |

## The rows

### You write

| | Cell | Source |
|---|---|---|
| nakkash | JSON | A scene is a JSON file: `docs/design/scene-format.md`, `examples/*.json`. |
| HyperFrames | HTML | README: "a free, open-source framework (Apache 2.0) for turning HTML, CSS, JavaScript, media and seekable animations into deterministic MP4 videos". `docs/guides/hyperframes-vs-remotion.mdx`: "Remotion asks for a React component. HyperFrames asks for an HTML file." Motion is usually a GSAP timeline (`docs/guides/gsap-animation.mdx`). |
| Remotion | React | `packages/docs/docs/getting-started.mdx`; a video is a React component that reads `useCurrentFrame()` (the scaffold made by `npx create-video --blank` is TypeScript/TSX). |

### Renders in

| | Cell | Source |
|---|---|---|
| nakkash | Rust | README: "nakkash checks it, edits it and renders it, with no browser and no runtime to install". `docs/design/rendering.md`: compositing "runs on the CPU, written once in Rust". |
| HyperFrames | Chrome | `docs/concepts/determinism.mdx`, "What happens on each frame": "Headless Chrome captures the pixels … FFmpeg turns the captured frames into the MP4". The CLI downloads `chrome-headless-shell` (`hyperframes browser ensure`, `docs/packages/cli.mdx`). |
| Remotion | Chrome | `packages/docs/docs/miscellaneous/chrome-headless-shell.mdx`: "Remotion downloads "Chrome Headless Shell" into your `node_modules` to render videos." |

### To install

| | Cell | Source |
|---|---|---|
| nakkash | One binary | `docs/guide/install.md`: "Nothing else is needed at run time: the AV1 encoder is compiled in, fonts are read by nakkash itself". On macOS H.264 comes from the system's encoder. On Linux, `nakkash codecs fetch` once downloads Cisco's OpenH264 library for H.264 (D184); without it the file is AV1. |
| HyperFrames | Node, FFmpeg | README, "By hand, with the CLI": "Requirements: Node.js 22.19+ and FFmpeg." Chrome is downloaded by the CLI. |
| Remotion | Node | `getting-started.mdx`: "To use Remotion, you need at least Node … or Bun". FFmpeg ships inside Remotion (`packages/docs/docs/acknowledgements.mdx`: "Remotion distributes a compiled FFmpeg binary"); Chrome Headless Shell is downloaded into `node_modules`. |

### Install size

| | Cell | Source |
|---|---|---|
| nakkash | 51 MB | measured, "Measuring install size" below: the `nakkash` binary, 51.3 MB |
| HyperFrames | 342 MB | measured, "Measuring install size" below: the CLI's package and the Chrome it downloads, 341.7 MB; Node and FFmpeg are not counted |
| Remotion | 882 MB | measured, "Measuring install size" below: the project's `node_modules` with its Chrome, 882.3 MB; Node is not counted |

This row replaced ".aep import" on 2026-12-20 (Fatih). What that row said, for the record: nakkash imports `.aep` projects and `.mogrt` templates (`nakkash import`, Beta); HyperFrames has no `.aep` reader; Remotion's `after-effects.mdx` goes through Lottie exported with Bodymovin, so neither browser tool reads the project file.

### Pre-render check

| | Cell | Source |
|---|---|---|
| nakkash | Yes | `nakkash check`: "Check a scene for problems such as layers leaving the frame, text too faint to read or flashing; exits 1 on errors" (`nakkash check --help`); each finding with a `fix:` edit (`docs/guide/from-scratch.md`). No browser and no images. |
| HyperFrames | Yes | `docs/packages/cli.mdx`: `hyperframes lint` ("No browser, so it is fast") and `hyperframes check` (the browser gate: runtime errors, layout, contrast, motion, audio; `--json`; exit non-zero on errors, `--strict` on warnings). Findings carry a fix. It is as thorough as ours or more; the difference is that it loads the page in Chrome. |
| Remotion | Code lint | The template made by `create-video` runs ESLint (`@remotion/eslint-config-flat`) and `tsc` (`npm run lint`). No check of the frames themselves in its docs; an agent renders stills to look (`npx remotion still`). |

### Visual editor (not on the page)

Taken off the table on Fatih's review (2026-12-21: "visual editor maddesini çıkart"). Kept here as read.

| | Cell | Source |
|---|---|---|
| nakkash | No | None shipped. `docs/design/scope.md`, "Later": "Live preview … A timeline editor … Will sit on top of the edit language". |
| HyperFrames | Yes | HyperFrames Studio, in the browser and as an app (README, "Four ways to use it"). |
| Remotion | Yes | Remotion Studio (`npm run dev`, `remotion studio`; `packages/docs/docs/studio/`). |

### Free for companies

| | Cell | Source |
|---|---|---|
| nakkash | Yes | `MIT OR Apache-2.0` (`Cargo.toml`, `LICENSE-MIT`, `LICENSE-APACHE`). |
| HyperFrames | Yes | Apache License 2.0 (`LICENSE`). Its hosted Studio has paid plans; the framework and CLI do not. |
| Remotion | Up to 3 people | The Remotion License (`LICENSE.md`), quoted below. |

The Remotion License, `LICENSE.md` at `f7bf0e88`, exactly:

> You are eligible to use Remotion for free if you are:
>
> - an individual
> - a for-profit organization with up to 3 employees
> - a non-profit or not-for-profit organization
> - evaluating whether Remotion is a good fit, and are not yet using it in a commercial way

> You are required to obtain a Company License to use Remotion if you are not within the group of entities eligible for a Free License.

Remotion's pricing page (<https://www.remotion.dev/docs/license/pricing>, read 2026-12-20), exactly:

- Free License: "For individuals and companies of up to 3 people." "Create and automate, all features included, unlimited commercial use."
- Company License, "Remotion for Automators": "$0.01 per render, charged in increments of 1000 renders ($10), with a minimum of $100 per month." "Developers working on automation projects do not need a Remotion for Creators seat."
- Company License, "Remotion for Creators": "$25 per month per seat." "Get 1 seat per user."
- Enterprise License: "Starting at $500 per month."

Remotion 5.0 will change the licence (`packages/docs/docs/license/5-0-changes.mdx`): "Companies with a headcount of 4 or more need a Company License", contractors and founders counted, and Automators customers "must set up usage reporting". The page's cell, "Up to 3 people", holds under both.

### Renders 10 s at 1080p

The benchmark below: the median wall-clock time of five renders of the same scene to H.264.

## Benchmark

`site/proof/compare-bench.txt` has the numbers; `site/proof/compare-bench/` has the three scenes, the harness, the plans and every run as JSON, and `frames.jpg` the same frames from each tool.

**Scene.** 10 s at 1920x1080, 30 fps (300 frames), ground `#0B0B10`: a 320 px rounded square (r48) that crosses the frame and back while turning 180°, a 200 px disc that pops in and travels down and back, an 800x24 px bar that grows from its centre, and the line "Write a scene." in Inter Variable 600 at 96 px that rises and fades in, then fades out. Every move uses the same exact curves in all three: cubic ease-out and cubic ease-in-out (nakkash `out-cubic` and `in-out-cubic`, GSAP `power2.out` and `power2.inOut`, Remotion `Easing.out(Easing.cubic)` and `Easing.inOut(Easing.cubic)`). The font file is the same (`InterVariable.ttf` from `crates/nakkash-text/fonts/`), loaded by each tool. GSAP 3.15.0 was copied into the HyperFrames project, so no render fetched anything.

**Equivalence.** Frames 0, 30, 45, 90, 150, 210, 270 and 299 of the three files match by eye (`frames.jpg`: nakkash, HyperFrames, Remotion from top to bottom). Over all 300 frames, SSIM against nakkash is 0.990 (HyperFrames) and 0.990 (Remotion), 0.998 between the two browser tools; the difference is the text line, whose glyph positions differ by a few pixels between nakkash's shaper and Chrome's. The shapes' motion matches.

**Commands** (each tool's documented render command, the parallelism capped equally):

```sh
nakkash render scene.json --out nk.mp4 --threads 5
npx hyperframes render --output hf.mp4 --workers 5          # run as `node <npx cache>/hyperframes`
npx remotion render MyComp rm.mp4 --concurrency=5           # run as `node node_modules/.bin/remotion`
```

The binaries were called directly, without `npx`'s lookup. The cap of 5 is the machine's shared job limit (`mac-run`, which also runs every job at `nice 10`); it applies to all three. HyperFrames' default chooses its own worker count and Remotion's defaults to half the cores, at most 8 (7 here; `packages/renderer/src/get-concurrency.ts`), so both ran with fewer workers than they would choose; nakkash's default would use every performance core.

**Method.** `bench.py` starts the command, samples the summed resident memory of its whole process tree every 50 ms, and times it on a monotonic clock. Six rounds, the order rotated each round so no tool always runs first; round 1 is a warm-up and is not counted. Each tool had rendered once before (Chrome downloaded, HyperFrames' GPU calibration cached), so the times are warm. Remotion bundles the project (Rspack) on every render; that is part of its render command and is counted.

**Machine.** Apple M4 Max (14 cores, 36 GB), macOS 26.3, Node 24.22.1, system FFmpeg 9.0.1 (Homebrew; HyperFrames uses it, Remotion uses its own). nakkash built from `origin/development` at `54efa6a3` with `cargo build --release -p nakkash-cli`.

**Fairness notes.**

- Encoders differ by default: nakkash writes H.264 with the system's hardware encoder (VideoToolbox), HyperFrames and Remotion with libx264 in software. Rendered again with their hardware options (`--gpu`; `--hardware-acceleration=if-possible`), the browser tools were no faster (medians in `compare-bench.txt`), so the encoder is not where the time goes: HyperFrames' own summary puts 2.0–2.1 s of its 3.3–3.5 s in frame capture and 0.5–0.8 s in browser setup.
- A 10 s film is short, so start-up (launching Chrome, bundling) is a large share of the browser tools' time: there nakkash is 4.5 to 4.8 times faster. On the same scene played for 60 s (1,800 frames, `compare-bench.txt`) the medians were 5.2 s, 17.6 s and 17.8 s, 3.4 times, measured while other jobs loaded the machine. The page shows the 10 s row only, and says so.
- Memory is the sum of every process's resident size; Chrome's processes share pages, so the browser tools' peaks are overstated by an unknown amount. The page shows no memory figure for that reason.
- One scene, one machine. A scene heavy in effects, video or 3D would measure something else.

## Logos

The column heads show each tool's logo, named for the tool (an `<img alt>`, or an SVG with `role="img"` and `aria-label`), so the table keeps named columns. Read 2026-12-20. The other tools' files are copied byte for byte into `site/public/media/compare/`; none is recoloured, redrawn or cropped.

| File on the site | Source | Commit | SHA-256 |
|---|---|---|---|
| `hyperframes-dark.svg` (lockup) | <https://github.com/heygen-com/hyperframes/blob/a784bad052dde4912725867c09f490ff6160881c/docs/logo/dark.svg>, the file the project's README shows on a dark background (`<source media="(prefers-color-scheme: dark)" srcset="docs/logo/dark.svg">`) | `a784bad0` | `2501965bacf385b4…` |
| `remotion-withtitle-white.png` (lockup) | <https://github.com/remotion-dev/brand/blob/f55359daeace072d45a1f0cf3f05abf3a05fffa1/withtitle-dark/logo-dark.png>, "With title (dark mode)" in the brand repository's README ("Remotion Brand Assets: This repo includes the logo, logo with title, and a social preview image") | `f55359da` | `7ccf5c526d3b6f6e…` |

nakkash's head is the site's own L17 key tile beside the wordmark W22 (`src/brand/`).

**Terms.**

- **HyperFrames.** The repository is Apache License 2.0, whose section 6 says: "This License does not grant permission to use the trade names, trademarks, service marks, or product names of the Licensor, except as required for reasonable and customary use in describing the origin of the Work". The project publishes no logo guidelines of its own. HeyGen's brand kit (<https://www.heygen.com/brand-kit>) covers HeyGen's brand assets and does not name HyperFrames; it forbids altering them ("change colors, distort proportions, crop, or add effects"), combining them with one's own branding, and using them "in a way that suggests sponsorship, endorsement, or partnership without written permission". It states no minimum size. HyperFrames publishes no monochrome logo, only the light and dark versions in colour, so the dark version is shown as published: its cyan-to-green mark (`#06E3FA` to `#4FDB5E`) and white wordmark, outside the site's one hue. Shown next to ours in a factual comparison, with no claim of partnership.
- **Remotion.** `remotion-dev/brand` has no licence file and publishes no usage rules; <https://www.remotion.dev/brand> showed no terms when read. The repository offers white versions for dark backgrounds, which are used unchanged. The lockup PNG has wide transparent margins; the page frames it to its ink with an SVG `viewBox` (`61 141 920 217`, the box of every pixel above alpha 8) and leaves the file as published. Remotion's licence (`LICENSE.md`) is about the software and does not cover its marks.
- **Sizes.** Neither project states a minimum size. The heads balance the three wordmarks by x-height (`styles/compare.css`, "the logos in the column heads"): nakkash's tile is 15 px (13 px on phones) and the others follow from it: HyperFrames' lockup is 0.92 of that tall, Remotion's framed lockup 1.12.

## Measuring install size

What the "Install size" row counts: the disk taken by each tool once installed for the benchmark above, on the same Mac.

| Tool | What is counted | Measured | Shown |
|---|---|---|---|
| nakkash | the `nakkash` binary (release build); nothing else is needed to render | 51.3 MB | 51 MB |
| HyperFrames | the CLI's `npx` package with its dependencies (118.3 MB) and the `chrome-headless-shell` 158 it downloads (223.4 MB) | 341.7 MB | 342 MB |
| Remotion | `node_modules` of the `npx create-video --blank` project, its development tools included, with the Chrome Headless Shell it downloads (481.5 MB of it); FFmpeg ships inside it | 882.3 MB | 882 MB |

Not counted: Node, which both HyperFrames and Remotion need, and FFmpeg, which HyperFrames needs installed separately. Their sizes depend on how they were installed (a package manager, an installer, a version manager), so no one figure is fair; with them, both browser tools would be larger than shown. The page does not carry this note (the word budget has no room for it); its "Install size" label links here.

Shown on the page, rounded to whole MB: nakkash 51 MB, HyperFrames 342 MB, Remotion 882 MB.

Measured with `du -sk` on APFS, 1 MB = 1,000,000 bytes (`compare-bench.txt`).
