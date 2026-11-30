Status: Accepted · 2026-11-30

# A minimal-repro factory and a scene fuzzer

**Goal:** nakkash finds and shrinks its own bugs ([D103](../design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations)). `nakkash reduce` turns a scene and a predicate into the smallest scene that keeps it, written as a case a test replays; `nakkash fuzz` generates and mutates scenes from the format's tables, judges them by metamorphic relations, keeps the ones that reach new code and hands every violation to `reduce`.

```text
$ nakkash reduce film.json --predicate 'relation still-blur' --out cases/keyed-text-blur
reduced 1,204 nodes to 4 in 212 tests (31 cached, 0 refused), 9.8 s
$ nakkash fuzz run --out runs/r1 --jobs 2 --production-threads 2 --minutes 60 --coverage-bin target-cov/release/nakkash --profile-tools "$TOOLS" --stats
```

## Where we start

The triage of the showcase films (2026-11-30) found 19 engine findings by watching frames, and cut each to a repro by hand: 20 scenes of 212 to 757 bytes. Nothing in the repository makes a repro, generates a scene, or checks a relation between two renders; the only frame-level oracles are the golden images, the thread-count test of [D75](../design/decisions.md#d75-a-frame-is-drawn-on-every-thread-of-its-render) on a fixed set, and the fidelity corpus against references. The evaluator ([D98](../design/decisions.md#d98-the-evaluator-decides-which-frames-a-change-can-affect-from-the-code-each-frame-ran)) counts the functions a frame runs, with a build made with coverage counters.

A child `nakkash render --digest` of a small scene takes 10 to 20 ms on the Mac (release, one thread), so a probe per test is affordable.

## Steps

Each is one pull request, merged when its checks pass and the touched crates' tests pass locally.

| # | What | Crates |
|---|---|---|
| 0 | D103 and this plan | docs |
| a | The reduce core: generic `ddmin` and hierarchical delta debugging; the scene as a tree from the format's tables with its references; the reducers, valid by construction; the predicate interface; the case and its fixture; the replay test of `tests/cases/` | `nakkash-fuzz` (new) |
| b | `nakkash reduce` and `nakkash probe`; the predicates `crash`, `finding`, `threads`, `builds` and `region`; bounded child probes; `--localise` for fidelity; measured on the showcase repros | `nakkash-fuzz`, `nakkash-cli` |
| c | The generator from the format's tables, with its form table checked against `LAYER_KEYS` and `CONTENT_KEYS`, and scene mutation | `nakkash-fuzz`, `nakkash-format` (tables made public) |
| d | The metamorphic relations, each calibrated, and the `relation` predicate | `nakkash-fuzz` |
| e | The fuzz loop: corpus, features from coverage through `nakkash-profile` (the evaluator's reader, moved), handoff to `reduce`, dedupe, bounds and `--stats` | `nakkash-fuzz`, `nakkash-profile` (new), `nakkash-eval`, `nakkash-cli` |
| f | The first campaign on the Mac, 4 jobs; findings filed with their cases | reports only |

## Targets

Measured on the Mac (`nice -n 10`, at most 4 probes at once), each filled in by the step that reaches it.

| Target | Before | Goal | Measured |
|---|---|---|---|
| Showcase repros reduced automatically, each from the hand-made repro and from its film where the film still shows it on the build it was found on | 0 of 20 (by hand) | every one that a predicate of D103 can express | step b: 10 of the hand-made repros, by `finding` with a witness (2), `builds` by digests (2) and `builds --check` (6); the four of motion blur and quality (`keyed-text-mblur`, `remap-blur`, `stagger-range`, `rect`) wait for the relations of step d, `pretty` is the layout `edit` writes, which no predicate reads, and the rest are controls. Of the films, the two overlap findings are refused as true on their build (the titles share 3,246 px of ink at frame 308), and `one-file`'s `builds --check` reduction ran past an hour, each candidate costing a `check` of the 130 KB film on both builds |
| Reduced size against the hand-made repro, in nodes | hand-made | no larger, median | never larger: nodes 2 of 6, 6 of 13, 3 of 4, the other seven as many; bytes a median 0.62 of the hand-made (0.22 to 0.88) |
| Time per reduction | a person's session | median under 60 s | median 1.2 s, 0.5 to 6.2 s, at 4 threads |
| Candidates refused by validation | — | under 5 % | 2 of 454 (0.4 %), both on `comp-bg-override` |
| Generated scenes the validation accepts | — | 99 %, every refusal filed | step c: 3,000 of 3,000 seeds drawn with nothing refused, 89,455 keys; the last refusals found (three `collapse` beside `adjust` in 3,000) are now a row, and what validation knew that no table said is now a format table (`ONLY_ON`, `Prop::PLAYED`, `PART_PROPS`); mutants: 19 of 2,759 (0.7 %) refused, for cycles |
| Relations implemented, calibrated, each with a test that catches a seeded violation | 0 | 12 of the 15 of D103 | step d: 14 of 15 (`vary-seed` needs a variation spec); calibrated on 200 generated scenes in 12 minutes at 3 jobs. Two rules were widened by one level for the arithmetic that explains it (`reorder`: the ink seen is 8-bit; `remap-identity`: laid through `precomp`'s composition), and `supersample` was narrowed to what was measured. The seeded tests perturb the other side of every relation that draws both sides (all three views), and an edit's inverse; `threads`, `split` and `fix-clears` are tested through their verdicts. The rest of the calibration's violations are findings: 8 reduced, in 0.6 to 264 s, and filed as open cases |
| Known findings found again by the fuzzer on the build before their fixes (`cf908b77`): a fix line the edit refuses, a fix line that leaves the layer unsafe (both fixed by #347), an instance's value not reaching its composition's `bg` (#346), `fast` quality losing colour under motion blur, keyed text ghosting through the shutter, `edit` rewriting the file's layout | 0 | 3 of 6 within one CPU-hour | step f: 1 of the 4 the build can show, within its first minute. The build is development at #367 with #346, #349 and #353 reverted; #347 could not be reverted, as #351 builds on it, so its two fix-line findings were not measured. In 25 minutes guided (1.3 processor-hours) the loop reduced `fast` losing colour under motion blur, at case 29, to `{"text":"f","mblur":true}`. That scene holds on the build and not on development; step d's calibration had found the same bug as `relation-quality-31`, now flipped to fixed. `fast` broke `quality` on 41 of 101 judgements there, against 67 of 354 on development. Not found: `edit` rewriting the layout, since a generated scene is already written in the format writer's layout, so a rewrite changes no byte; keyed text ghosting through the shutter, since no relation draws a key that jumps under motion blur; and the instance `bg`, since the generator writes no slots, leaving `override-inline` unresolved on all 448 scenes |
| New functions reached per hour, guided against unguided, first hour | — | guided 1.5 × unguided | step f, an hour each at 2 jobs of 2 threads, on a coverage build of the workspace's crates: guided 3,705 functions (14,784 features, 5,208 cases, corpus 378), unguided 3,728 (14,719 features, 6,300 cases): 0.99 ×, the goal not met. Both reach 3,500 functions within 5 minutes and add about 200 in the next 55. The generator from the tables reaches nearly all the code its scenes can reach, and the code left is behind what the generator does not write (slots, files, variation specs) |
| Bugs found per CPU-hour, distinct signatures | — | reported | step f: guided 7 signatures and 10 reduced findings in 2.4 processor-hours (2.9 and 4.1 per processor-hour); unguided 9 signatures and 12 findings in 3.0 (3.0 and 4.0). New bugs, not filed before: two crashes (an unwrap in the rasteriser's dependency when a blurred word scales to 0 under motion blur; an unwrap in the path boolean dependency under a repeater's `exclude` merge), a fix line under a camera, an identity remap of a bare text, three `supersample` violations (`bevel`, `polar-coordinates`, a fine dash), and two limits: a scene that holds 5.8 GiB within a 512 MiB budget, and one that runs past 60 s. Each reduced bug is an open case in `tests/cases/`. Limits are not reduced, as no predicate holds one |
| Swap growth, frames written to disk | — | none | step f: no swap added over 2 hours 25 minutes and no frame written. Peak 2,711 MiB: a child at its 2,048 MiB limit beside the run. 6 % of cases (313 guided, 323 unguided) were stopped by a limit (30 s, 2,048 MiB) |

## Rules for the campaign

- At most 4 probes at once under `nice -n 10`, each within a memory budget and a resident-memory limit, with a wall-time limit; the run stops itself when swap grows.
- No frame is written; the corpus is scene files, the findings are case folders.
- A violation is a finding only after its case is reduced and replays from its folder alone. Engine bugs found are listed, with their cases, in the run's findings; they are fixed in pull requests of their own, never in this work.
