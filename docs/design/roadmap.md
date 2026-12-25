Status: Draft · 2026-12-20

# Roadmap

Where nakkash stands against the plan it started from, and where to read what comes next. The plan, written on 2026-11-13, is kept below as it was written.

## Where we are

No release of the plan's 0.1, 0.2 or 0.3 was cut ([D17](decisions/D017-staged-releases.md)); the first release was `v1.0.0`, on 2026-12-20, and this is `v1.1.0`. The milestones, measured against what the repository holds:

| Milestone | State |
|---|---|
| M0: Foundations | Done: the public repository and its policies, CI (formatting, lints, tests, golden images) and the benchmark harness (`nakkash bench`). |
| M1: Scenes without pixels | Built: reading, compiling and evaluating scenes, `check` and edits ([D79](decisions/D079-an-edit-checks-only-what-it-can-change.md), [D102](decisions/D102-a-fix-line-applies-as-printed-and-clears-its-finding.md)). Not built: `explain`. |
| M2: Import and first frames | Built by another route: the exporter inside the desktop tool was replaced by a direct `.aep` reader ([D24](decisions/D024-import-through-an-exporter-inside-the-desktop-tool-replaced.md) → [D30](decisions/D030-read-aep-projects-directly.md)), with an import report; drawing, compositing and encoding ([D34](decisions/D034-a-layer-tree-renderer-on-vello-cpu.md), [D46](decisions/D046-video-is-encoded-in-a-crate-of-its-own-behind-one-codec.md)); fidelity measured against reference renders ([D35](decisions/D035-fidelity-is-measured-against-reference-renders.md), [Compatibility](../compatibility.md)). |
| M3: Variants | Built: slots, roles, locks, batches and generated variants ([D44](decisions/D044-slots-are-named-values-that-layers-follow.md), [D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md), [D50](decisions/D050-roles-name-what-a-master-layers-do.md), [D51](decisions/D051-locks-are-refused-in-the-edit.md), [D52](decisions/D052-a-batch-makes-every-variant-from-one-master.md), [D78](decisions/D078-generated-variants-move-along-measured-axes-and-pass-when.md)). Not built: beats and the style profile. |
| M4: Proof on a real campaign | No results are recorded in the repository. |

Shipped beyond the plan's "Next": scenes written from scratch with choreography as data ([D72](decisions/D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md)), `.mogrt` templates ([D53](decisions/D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md)), export back into the project ([D45](decisions/D045-export-patches-the-project-it-came-from.md)), much of the extended tier ([Features](features.md#shipped)), the GPU path ([D74](decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md)) and H.264 on Linux ([D184](decisions/D184-h-264-on-linux-from-a-fetched-library.md)). The project's name is settled ([D73](decisions/D073-the-project-is-named-nakkash.md)). What each change did is in the [changelog](../../CHANGELOG.md).

## Next

What is planned is listed in [Features](features.md#planned) and [Scope](scope.md#later-planned-not-in-v1).

## The plan as written on 2026-11-13

v1 is a variant engine: designed projects come in, and professional variants go out. We start with a short proof phase on real projects, then build in four milestones. Each milestone ends with a public release. Creating videos from scratch gets its own roadmap once variants work.

### Proof phase (about two weeks, before M0)

These are throwaway tests on 3–5 of the lead designer's real projects. Each test has a pass line agreed before it runs. If a test fails, we change the design before building on it.

| Test | Pass line |
|---|---|
| Export 3 projects through a minimal exporter | ≥ 80% of layers and properties map exactly; the gaps are listed |
| Render the 3 hardest frames with Vello and a small compositor | The designer judges them on par with the tool's own render |
| Render a full master and encode it | Faster than real time, including encoding, on this machine |
| Make one variant by hand-written edits: German, 9:16, 15 s | Done in under 30 edit lines, and `check` catches every problem we planted |
| Shape Latin, Arabic, CJK and emoji text | Glyph positions within 0.5 px of HarfBuzz |

### M0: Foundations

- The public repository, with its licence, contributing guide, code of conduct, security policy and templates.
- Continuous integration: formatting, lints, tests and golden-image comparisons.
- The benchmark harness.

### M1: Scenes without pixels

**Builds:**
- reading, compiling and evaluating scenes
- `check`, edits and `explain`

**Done when:**
- the token targets are met (see [Overview](overview.md#goals));
- `check` catches every planted defect.

**Release:** 0.1.

### M2: Import and first frames

**Builds:**
- the exporter
- the coverage report
- drawing, compositing and encoding for every core-tier feature the reference projects use

**Done when:**
- imported masters match the tool's renders within the fidelity limits (see [Quality](quality.md#fidelity));
- the text-shaping tests pass;
- the designer signs off.

**Release:** 0.2.

### M3: Variants

**Builds:**
- the variant surface: roles, beats, style profile, locks
- swap, reframe, cut down, localise and reinterpret
- batch rendering

See [Variants](variants.md). Roles, locks and batches are done ([plan](../plans/2026-11-18-variant-surface.md)). Every imported template names its words, palette, media and timing as slots next ([plan](../plans/2026-11-24-template-slots.md), [D77](decisions/D077-every-imported-template-names-what-a-designer-would-vary.md)); beats and the style profile come after.

**Release:** 0.3.

### M4: Proof on a real campaign

Several masters, each turned into a full set of variants. We measure:
- the designer's approval rate;
- blind votes comparing AI variants with hand-made ones;
- tokens and time per variant.

**Release:** 1.0.

### Next (as planned then)

- A roadmap for creating videos from scratch. Its first plan gives agents choreography as data, examples and a guide ([plan](../plans/2026-11-23-choreography.md), [D72](decisions/D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md)).
- The extended tier (see [Features](features.md)).
- A direct `.aep` reader.
- `.mogrt` templates, read as the project inside them ([plan](../plans/2026-11-19-mogrt.md)).

### Benchmarks

Quality work at each milestone is described in [Quality](quality.md#when). The `bench/` folder holds:

- **Reference projects:** the designer's masters, with the tool's own renders as ground truth.
- **Coverage per project:** the share of layers and properties that import exactly.
- **Fidelity per frame** against the tool's render.
- **Variant costs:** tokens, edits and wall-clock time per variant, and render time.
- **Approval rate:** the share of variants approved without changes.
- **Text-shaping tests:** Latin, CJK, Arabic, Hebrew, emoji.
- **A planted-defect set** that `check` must catch.
- **Competitor baselines:** the reference scene in HyperFrames and Remotion, for tokens and render speed.

### Risks

| Risk | What we do about it |
|---|---|
| The reference projects use features beyond the core tier | The coverage report shows the gaps early; the most common gaps move into v1 |
| Vello's API changes quickly | Pin versions; keep Vello behind a small interface |
| Text looks worse than the tool's | Text-shaping tests from M2; compare against the tool's renders |
| Expressions can't be mapped | Bake them to keyframes; report them in the coverage report |
| The tool's scripting API changes between versions | Test the exporter against each major version |
| Reinterpretation drifts off-style | Limit it to the style profile; the designer's approval rate gates releases |
| The name collides with an existing product | See [Q1](decisions.md#q1-name-and-packages-answered) |
