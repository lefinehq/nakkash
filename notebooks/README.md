Status: Accepted · 2026-12-18

# Interactive Colab Notebook

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb)

[`nakkash_colab.ipynb`](nakkash_colab.ipynb) runs `nakkash` in Google Colab with nothing installed locally: it fetches a prebuilt release binary (or builds from source when a release asset is unavailable), installs the H.264 codec library on Linux ([D184](../docs/design/decisions/D184-h-264-on-linux-from-a-fetched-library.md)), and lets you edit, check, batch, and benchmark scenes inside the browser.

## What the notebook covers

1. **Zero-install setup & H.264 codec** — probes CPU, RAM, and NVIDIA/Vulkan availability; resolves `nakkash` from a prebuilt GitHub release asset (verified by SHA-256 when published) or a one-time `cargo build --release --locked`; runs `nakkash codecs fetch` so Linux renders encode H.264 by default instead of falling back to software AV1.
2. **Interactive scene playground & defect loop** — edits [`examples/title-card.json`](../examples/title-card.json) through Colab form fields (`nakkash edit`), inspects positions (`nakkash at`), renders inline MP4 playback, then plants an off-screen defect on [`examples/launch.json`](../examples/launch.json) to demonstrate `nakkash check` catching and verifying the repair.
3. **Programmable templates (`roles`, `slots`, `locks`, `batch`)** — inspects [`examples/advanced/variants/master.json`](../examples/advanced/variants/master.json), verifies lock refusal (`@mark`), and renders four aspect-ratio variants (`16:9`, `1:1`, `9:16`) with `nakkash batch`.
4. **Showcase & advanced gallery** — renders any shipped scene under [`examples/`](../examples/README.md) with optional frame slicing (`--frames`) and optional GPU execution (`--gpu`, [D74](../docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)).
5. **Reproducible benchmarks** — measures cold/warm render time, `--timings` (`render` vs. `encode`), peak RSS/PSS memory, output size, and CPU vs. GPU runtime across shipped scenes (5A), plus an optional toggle for the pinned comparison suite (`bench/compare/`, comparing `nakkash`, Remotion, and HyperFrames — see [D18](../docs/design/decisions/D018-naming-rule.md) and [D22](../docs/design/decisions/D022-no-ai-judge.md)) when present in the checked-out branch (5B).

## Local validation

Run the static schema, syntax, D18 hygiene, and helper unit tests (Python 3.9+ standard library only):

```sh
python3 -I notebooks/validate_notebook.py -v
```

Execute the live end-to-end smoke check (playground, defect loop, 4-variant batch, preview slice, and scene benchmark) against a built `nakkash` binary:

```sh
python3 -I notebooks/validate_notebook.py --run --nakkash target/release/nakkash
```
