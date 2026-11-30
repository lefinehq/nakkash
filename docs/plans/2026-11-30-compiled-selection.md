Status: Accepted · 2026-11-30

# Selective runs that select

**Goal:** a selective fidelity run ([D98](../design/decisions.md#d98-the-evaluator-decides-which-frames-a-change-can-affect-from-the-code-each-frame-ran)) draws only the frames a change can reach, with every exactness gate kept ([D106](../design/decisions.md#d106-the-evaluator-selects-frames-by-the-difference-of-the-compiled-code)). A check-only change draws nothing; a change to the glow draws the glow frames.

```text
$ nakkash-eval compile --tree TB --target T --out base.compiled --cache CACHE
$ nakkash-eval compile --tree TC --target T --out cand.compiled --cache CACHE
$ nakkash-eval run … --compiled base.compiled cand.compiled
```

## Where we start

On the Mac record `ed79f700c57e-macos` (2,940 frames), every real change selects every frame: the 8 Task 22 replays and the pull requests #344 to #347, #322, #324 and #330 all select 2,940. The causes, measured: the name closure reaches 11,070 of 11,399 items from almost any name; a `use` is keyed by its place, so removing one re-keys every later one; the lock file, any manifest change, a `mod` line's visibility and every file under `site/` are global; a visibility change alone makes a plain-rule item plain. And when a run does draw everything, its 2-thread jobs pay their start, scene and font loading once each, 344 times, so a selective run that draws past about 1,350 frames is slower than a full one.

## Steps

Each is one pull request with its unit tests and changelog entry, merged when its checks pass.

| # | What | Where |
|---|---|---|
| 0 | D106 and this plan | docs |
| a | `site/` and other trees no binary is built from in `[[ignore]]` | `rules.toml` |
| b | `use` lines keyed by their content, in a module of their own | `source::items::uses` |
| c | A change of visibility alone is no change of an item's code | `source`, `change::items` |
| d | A lock or manifest change in the fallback reaches the crates whose resolved dependencies changed, and their dependants | `change::cargo`, `change::resolved` |
| e | The compiled code: `compile`, the reader, the digests, the difference and the reach; `select --compiled` and `run --compiled` | `compiled`, `select::compiled`, `run` |
| f | A run whose selection draws past a share of its frames draws them as one plain process | `run` |
| g | Measurements: the replays and the pull requests before and after, real selective runs against full runs, mutation on a sample | reports, ledger |

## Targets

Measured on the Mac: selected frames of 2,940, under the whole-process policy (ruling G1): before (the name closure), with steps a to d (the source model alone) and after (the compiled code, step e).

| Tree | Before | Steps a-d | After | What decides |
|---|---|---|---|---|
| #344 | 2,940 | 0 | 0 | `site/` only (a) |
| #345 | 2,940 | 2,940 | 2,940 | reaches `main` |
| #346 | 2,940 | 2,940 | 2,940 | scene and format code every process runs |
| #347 | 2,940 | 2,940 | 0 | check-only code no frame runs |
| #322 | 2,940 | 2,940 | 0 | no frame runs what changed |
| #324 | 2,940 | 2,940 | 0 | no frame runs what changed |
| #330 | 2,940 | 2,940 | 2,940 | gpu and audio setup, global |
| `box-first-baseline` | 2,940 | 2,940 | 2,940 | code every process runs (295 by what frames draw) |
| `box-runs` | 2,940 | 2,940 | 1,080 | the box frames |
| `color-overlay-style` | 2,940 | 2,940 | 2,940 | import code every process runs (2,679 by what frames draw) |
| `draft-blurs` | 2,940 | 2,940 | 2,940 | a plain run: frame identities change |
| `effect-regions` | 2,940 | 2,940 | 1,791 | the effect frames |
| `effect-results` | 2,940 | 2,940 | 2,673 | the effect frames |
| `glow-luma-709` | 2,940 | 2,940 | 1,043 | the glow frames |
| `glow-without-light` | 2,940 | 2,940 | 1,079 | the glow frames |

Real selective runs against full runs, on the Mac at 6 threads (3 jobs of 2), `ed79f700` plus the change, each judged IDENTICAL by `nakkash-eval compare --across-builds` to its full run with equal ledgers:

| Tree | Drawn | Wall | Phases |
|---|---|---|---|
| #347, compiled | 30 (the audit) | 232 s | prepare 105 s, draw 7 s, assemble 113 s |
| `box-runs`, compiled | 1,099 (1,080 and the audit's 19), jobs | 959 s | prepare 85 s, draw 750 s, assemble 119 s |
| `box-runs`, source model | 2,940, one process (step f) | 943 s | prepare 80 s, plain 860 s |

At 1,099 frames `box-runs` sits near the jobs' crossing: drawing by jobs costs about as much as one process drawing everything, and the assemble phase's fixed 113-119 s is now the largest cost of a small selection.

Mutation against the compiled selection (`mutate --compiled`, 12 mutations of six operators over `nakkash-raster` and `nakkash-engine`, seed 20261130): 10 built, 1,142 unaffected frames drawn, no escapes.
