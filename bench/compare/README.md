# The comparison suite

A reproducible comparison of nakkash with two browser-based tools that also turn code into video, Remotion and HyperFrames, on six motion-graphics briefs that each of them can make. Each brief is written once in each tool, as that tool is normally used, and checked in, so every render time below is measured on the same scene. The suite records:

- **cold render time:** a fresh process with the tool's caches empty;
- **warm render time:** a fresh process after a first run has filled them;
- **CPU time** of the whole process tree;
- **peak memory** of the whole process tree, headless browsers and encoders included;
- **output size;**
- **a validity check:** the output is a video of the brief's size, frame rate and length that decodes from end to end and is not blank;
- **tokens** of each brief's reference in each tool, with one fixed tokenizer;
- **the machine and every version** it ran with.

Each measurement is repeated (3 times by default) and reported as the median and the range. An agent mode measures what a model spends to write each brief in each tool, on [`nakkash bench`](../README.md).

It is a measurement, not a verdict: the numbers say what each run cost on one machine, nothing about which video is better ([D22](../../docs/design/decisions/D022-no-ai-judge.md)). Other tools are named here only because the comparison is about them ([D18](../../docs/design/decisions/D018-naming-rule.md)).

## The briefs

| Brief | Length | What it holds |
|---|---|---|
| [`01-title-card`](briefs/01-title-card.md) | 5 s | A card that grows in, a title that rises, a rule that grows from its centre, a subtitle, all fading out |
| [`02-kinetic-type`](briefs/02-kinetic-type.md) | 6 s | A line whose seven words rise in one by one, one word changing colour, an attribution |
| [`03-lower-third`](briefs/03-lower-third.md) | 5 s | A plate that wipes open from its left edge, an accent bar, a name and a role that slide in and out |
| [`04-chart-build`](briefs/04-chart-build.md) | 6 s | A bar chart: a title, a baseline that draws, five bars that grow in turn, values and labels |
| [`05-logo-sting`](briefs/05-logo-sting.md) | 4 s | A mark that pops in with overshoot, a ring that expands and fades, a turning square, a wordmark whose spacing closes |
| [`06-product-promo`](briefs/06-product-promo.md) | 10 s | A promo in three beats around one product picture that slides in and slowly grows, with a background change and a button that pops |

All are 1920x1080 at 30 fps. Each brief gives positions in pixels and times in seconds. "Easing out" is a cubic ease out, "easing in" a cubic ease in, and an overshoot is the usual back curve (1.70158), so the three references move alike. Text is set in Inter from the same file in every tool ([`crates/nakkash-text/fonts/InterVariable.ttf`](../../crates/nakkash-text/fonts/InterVariable.ttf)). The product picture, [`assets/product.png`](assets/product.png), is drawn by nakkash from [`assets/product.scene.json`](assets/product.scene.json) (`nakkash render assets/product.scene.json --out DIR`).

The references:

| Tool | Where | Rendered with |
|---|---|---|
| nakkash | [`nakkash/<brief>.json`](nakkash/) | `nakkash render <brief>.json --out out.mp4` |
| Remotion | [`remotion/`](remotion/): one project, a composition per brief in [`src/briefs/`](remotion/src/briefs/), registered by `src/Root.tsx` | `remotion render src/index.ts <brief> out.mp4` |
| HyperFrames | [`hyperframes/<brief>/index.html`](hyperframes/), one project per brief, animated with GSAP | `hyperframes render <brief> -o out.mp4` |

Every render is the tool's own command with its own defaults for quality and encoding; the runs never touch the network (GSAP is loaded from the project, not a CDN). A sanity check compares each output with nakkash's: the mean grey difference of three small thumbnails, which stays within a few levels of 255 when the tools drew the same scene.

## Running it

```sh
bench/compare/install.sh                 # the pinned tools, into ~/.cache/nakkash-bench
cargo build --release --bin nakkash
python3 bench/compare/run.py run         # every brief, every tool, cold and warm, 3 times each
python3 bench/compare/run.py summary ~/.cache/nakkash-bench/runs/<label>/results.json
```

Or all of it in one step, which also writes `summary.md`: `bench/compare/suite.sh [--out DIR] [run.py options]`.

- **`--repeat N`:** how many cold and how many warm runs per tool and brief (3).
- **`--jobs N`:** the same parallelism for every tool: `nakkash --threads`, Remotion `--concurrency`, HyperFrames `--workers`. Without it each tool takes its default.
- **`--tools`, `--briefs`, `--modes`:** a subset, comma-separated.
- **`--args TOOL=ARGS`:** arguments added to one tool's render command, recorded with the results; for instance `--args "nakkash=--video-quality draft"`. Repeatable.
- **`--render-timeout S`:** a render still running after S seconds (600) is stopped with every process it started, and recorded as timed out.
- `run.py tokens` prints the token table alone.

**What is pinned.** [`versions.json`](versions.json) holds Node.js (with the SHA-256 of each platform's archive, checked by `install.sh`) and the tools' versions; each project's `package-lock.json` holds every package. Each tool downloads its own pinned headless browser. nakkash is the repository's own build at the commit that is checked out. Every result records the commit, every version (browsers and ffmpeg included), the OS, the CPU model, its physical and logical cores, memory, GPU, load average, process priority and power source.

**Where it installs.** Into `$NAKKASH_BENCH_WORK`, else `~/.cache/nakkash-bench`, never system-wide on macOS. It is outside the repository on purpose: on macOS a headless browser kept under Desktop, Documents or Downloads aborts as it starts, as its sandboxed helpers may not read their own data there. On Ubuntu 24.04 (a Colab VM, as root) `install.sh` adds the browsers' shared libraries and ffmpeg from apt when they are missing; `--no-apt` skips that.

**On a Colab VM** the loop's controller runs it as a time-boxed job: `ctl.sh submit <sha> cmd --box 2h --name bench-suite -- bash bench/compare/suite.sh`. The job's state folder keeps the installs between jobs, and the results come back in the job's `out/`. A box that ends the run keeps what was measured until then (`"interrupted": true`).

## How each number is taken

- **Cold.** Before each cold run the harness empties the tool's caches: nakkash's `NAKKASH_CACHE`; Remotion's bundler cache (`node_modules/.cache`) and its bundle (written under `TMPDIR`); HyperFrames' cache folder (`HYPERFRAMES_CACHE_DIR`: compile cache, extracted frames) and what a render leaves in the project. Every run gets a `TMPDIR` of its own, empty for a cold run. On Linux as root it also drops the OS file cache; on macOS it can only do that when `sudo -n purge` works, and the result says which (`os_cache`). The tools' installed packages and browsers are not caches: they stay.
- **Warm.** One untimed run of each brief fills the caches, then the timed runs keep them.
- **Order.** The tools take turns brief by brief, and each round starts with another tool, so a slow minute on the machine does not fall on one tool alone.
- **Time** is the wall-clock time from starting the process to its exit; **CPU time** the user and system time of the whole tree. After each render every process it started is stopped, a browser that outlives its tool included, so none runs on into the next render.
- **Memory** is sampled every 50 ms over the process and all its descendants: `peak_rss_mib`, the largest sum of resident memory; on macOS `peak_footprint_mib`, the largest sum of each process's physical footprint, and on Linux `peak_pss_mib`, the proportional set size, which counts a page shared by two processes once. The sum of resident memory counts shared pages in every process that maps them, so it overstates a tree of browser processes; the footprint or PSS is the closer number. `largest_process_rss_mib` is the exact peak of the largest single process, from the kernel. A spike shorter than 50 ms can be missed.
- **Steps** a tool reports itself go with each run: nakkash renders with `--timings`, which splits its time into drawing (`render`) and encoding (`encode`).
- **Validity** reads the output with ffprobe: width, height, frame rate, frame count within one of the brief's, a full decode without errors, and contrast in three frames.

**Read with care.**

- The tools encode differently, each by its own default: on macOS nakkash encodes H.264 on the hardware encoder, and on Linux H.264 in software with the codec library `suite.sh` installs (`nakkash codecs fetch`; without it, AV1 in software, which is most of its time); the two browser-based tools encode H.264 with ffmpeg in software on both. Output sizes therefore compare encoders and quality settings as much as tools, and the result records each output's codec. nakkash's own `encode` step says how much of its time the encoder takes.
- Browser-based tools on a machine without a display draw with a software renderer.
- Numbers from two machines are not comparable with each other; compare tools within one run.
- A run on a busy machine is noisy: the result records the load at its start and end and each measurement's range.

## Agent mode

The references measure render cost on equal scenes. The agent mode measures what a model spends to write each brief in each tool: [`agent/run-agents.sh`](agent/run-agents.sh) runs `nakkash bench` once per tool over the same briefs, with the same prompt and model, and measures what the agent wrote with `nakkash bench --measure` ([D217](../../docs/design/decisions/D217-a-bench-measures-an-agent-work-with-a-command-of-the-caller.md)): `run.py measure` renders it once and checks it against the brief.

- [`agent/prompt.md`](agent/prompt.md) is the prompt, the same for every tool; [`agent/<tool>.md`](agent/) is each tool's part of it: where the video's source goes and the command that renders it. Each agent starts in an empty folder with the assets, the tool installed and the tool's own documentation; the suite installs no agent skills for any tool.
- [`agent/author.sh`](agent/author.sh) lays out that starting point and hands the prompt on stdin to `$NAKKASH_BENCH_AGENT`, any command whose last line of output is a JSON object with `usage` and `num_turns` (or `tokens` and `steps`), so any model or provider plugs in. The default is a headless Claude Code run (`claude -p --output-format json`) without web tools or MCP servers.
- Results: `<out>/<tool>/results.jsonl`, one record per brief, with the agent's time, tokens and steps and the render's time, memory and validity.

Keep the model, the prompt and the agent's settings the same across tools, and run each brief several times: one agent run varies a lot.

## Licences

Checked on 2026-12-15 against each project's own licence text. None of them forbids benchmarking or publishing the results.

| Component | Version | Licence | What it means here |
|---|---|---|---|
| Remotion | 4.0.550 | Remotion License: source-available, not open source | Free for individuals, for-profit organisations of up to three employees, non-profits, and for evaluating whether it fits; any other company needs a Company License to use it. It forbids copying or modifying Remotion's code to sell or relicense it, and running a rendering service for other people's Remotion code. It says nothing about benchmarks. The suite installs it from npm and redistributes none of its code; whoever runs the suite needs a licence that covers that use. |
| HyperFrames | 0.10.46 | Apache-2.0 | No restriction on benchmarking or publishing. |
| GSAP | 3.15.1 | GSAP Standard "no charge" License | Used by the HyperFrames references, as that tool's own documentation does; nakkash does not use or ship it. The licence says nothing about benchmarks; it forbids use in no-code visual animation builders and reverse engineering for a competing product without consent. |
| Node.js | 24.24.0 | MIT | |
| js-tiktoken | 1.0.21 | MIT | The tokenizer (`o200k_base`) of the token counts. |
| Headless browsers | each tool's pin | Chromium's licences | Downloaded by each tool's own command. |

The briefs, references, scripts and the product picture are this repository's, under its licence. Inter is under the SIL Open Font License.
