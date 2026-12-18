# Cross-engine benchmark (`bench/compare`)

Reproducible comparison of **Nakkash**, **Remotion**, and **HyperFrames** on the same 5-second, 1920x1080, 30 fps (150-frame) reference scene defined in [`spec.json`](spec.json). See [D18](../../docs/design/decisions/D018-naming-rule.md) and the [quality rules](../../docs/design/quality.md#the-public-scoreboard).

## Reference scene

- Canvas: `1920x1080`, `30` fps, `5s` (`150` frames), background `#0B0D12`
- Title: `"Launch Week"`, `Inter Variable` `96` px weight `700`, `#F5F3EE`, centered at `(960, 260)`, fading up `24` px over `12` frames (`cubic-bezier(0, 0, 0.58, 1)`) from frame `0`
- Five cards: `260x380`, `r=24`, gap `40` px, `#F5F3EE`, centers `(360, 680)` through `(1560, 680)`, fading up `60` px over `12` frames (`cubic-bezier(0, 0, 0.58, 1)`) staggered by `6` frames starting at frame `15`
- Standard edit: make `card3` `#EF476F` and start it `10` frames later (`27` -> `37`)

## What is measured

- **Tokens (`o200k_base` via `tiktoken`):** scene source files, standard edit snippet/diff, and automated check output (`nakkash check`, `hyperframes check`; Remotion relies on rendered stills).
- **Render time:** one cold invocation followed by `N` warm invocations (default `3`), reporting cold seconds, warm median/min/max seconds, and effective warm FPS.
- **Peak memory:** isolated per-run child `ru_maxrss` converted to MiB (`KiB` on Linux, `bytes` on macOS).
- **Output sanity:** rendered MP4 byte size and optional `ffprobe` stream metadata.

Every run copies fixtures into `--out/work` so the repository working tree stays untouched, and records OS, CPU, RAM, GPU, commit SHA, and tool versions in `results.json`.

## Running

Token counts only (no Node or Rust build needed):

```sh
python3 bench/compare/run.py --tokens-only --out /tmp/bench-tokens
```

Full benchmark (Linux / Colab or macOS):

```sh
# 1. Build Nakkash release binary and fetch H.264 library on Linux (macOS uses the system encoder)
cargo build --release -p nakkash-cli
./target/release/nakkash codecs fetch   # Linux only

# 2. Install optional tokenizer (for exact o200k_base token counts)
python3 -m pip install tiktoken

# 3. Run all three engines into a scratch output folder
python3 bench/compare/run.py \
  --setup \
  --warm-runs 3 \
  --codec h264 \
  --out /tmp/nakkash-bench
```

Add `--nakkash-gpu` on machines with a hardware GPU (macOS Metal or Linux Vulkan) to measure `nakkash render --gpu` alongside CPU. Pass `--require-all` in CI or release gates so missing engines fail the run.

## Unit tests

```sh
python3 -m unittest bench/compare/test_run.py
```

## Fairness notes

- Keep hardware, resolution, frame rate, duration, and codec identical across engines on any given report.
- Do not compare cold/warm render times measured on different machines without labelling both machines explicitly.
- Disable competitor telemetry (`HYPERFRAMES_TELEMETRY=0` is set by `run.py`).
