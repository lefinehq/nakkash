### D165. A collapsed composition shows a time its remap expression makes one frame late

**Status:** accepted, 2026-12-14. Inferred from the corpus's references, not from the reference renderer's behaviour as documented or rendered for this purpose: revisit it with a fresh reference render (issue #414).

**Context.** The references of m622, m623 and m624, three samples of one template family, show their nested composition one frame of the composition it sits in (1/29.97 s) later than nakkash drew it (issue #414). In each, the layer that shows it collapses its transformations, and its time remap is an expression that builds the time from `time` and three sliders on the same layer, through `linear()` and `framesToTime()`: intro, hold and outro segments. Our import evaluates that expression as its maths says (about t × 1.001 over m623's intro), so the lag is not in our remap, nesting or frame rounding. The measurements are in the issue: the rig samples lag 0.95–1.12 frames (outline ring scale) and 0.82–1.00 frames (moving-pixel correlation); shifting m624's remap one frame later, as f(t − 1/fps), halves the moving-pixel error over its intro (42.2 → 19.3).

The samples that do not lag rule out the broader rules:

- **m806, m808, m813** render the same nested composition at its own time, with no remap above it.
- **m565** has a collapsed layer whose remap expression returns its keyed `value` (it reads `numKeys`, `key()` and the markers, and falls back to `value`).
- **m750** has a remap expression on a layer that does not collapse.
- Layer start and stretch, frame blending, motion blur, frame rounding of the remapped time, the encode's frame-pair phase and the compositions' settings were each checked and are equal or ruled out (issue #414).

No cause is known. What sets the rig apart from every sample without lag is the conjunction: the layer collapses its composition, and its remap expression makes the time from other things than the property's own keys.

**Decision.**

- When a composition layer collapses its transformations and its time remap expression reads neither its own keys nor the value under it (`value`, `valueAtTime`, `key()`, `numKeys`) in any frame the bake runs, and does not give one value at every frame, the import writes the remap one frame of the layer's composition late: the value the expression gives at `t` is shown at `t + 1/fps`, and the first frame's value holds from the first frame (`map::expressions::remap_lag`, `delayed`). This is f(t − 1/fps), probe A of the issue.
- The bake records which expressions read their own keys or value (`Samples::reads_own`): a read with `own`, or a read of the keys of the property whose expression is running.
- Every other remap, keyed or expressed, is written as before.

**Measured** on the Mac, release builds of `development` e05ec438 and of this change, per-sample fonts, all frames, under the pre-registered adoption rule:

- **Which scenes change.** Every sample of the manifest (198) imported by both builds (`nakkash fidelity --prepare`): the scenes of m622, m623 and m624 change and the other 195 are byte for byte the same, so their frames are too.
- **The three that change,** failing content and mean content error: m622 73.19 → 73.12 % (0.10477 → 0.10195), m623 71.21 → 71.20 % (0.11285 → 0.11162), m624 60.62 → 59.62 % (0.10254 → 0.10271). Together 68.34 → 67.98 % (−0.36 points), error 0.10672 → 0.10543: rule 1 passes. No sample is worse beyond the band (m624's error rises 0.00017, within 0.0005): rule 2 passes. No sample passed under D69 before, and none is lost: rule 3 passes.
- The scored frames are two a second, so only a few of them fall in the intros the lag moves; the issue's 29.97 fps probe is the finer measure.

**Why this rule and not another.**

- **Narrowest rule the samples allow.** The conjunction holds on m622–m624 and on no other sample of the corpus: the only other collapsed layers with remap expressions are m565 (reads `value` and its keys) and m591 (reads `valueAtTime` of its keys; excluded from the score). m571–m575, m779 and m783 run `linear(time, …)` between their own keys on layers that do not collapse, and m571, m573 and m783 pass every frame as drawn; m750 and m751 read a slider on layers that do not collapse.
- **Not a per-sample offset.** A time offset in the manifest for m622–m624 would hide the gap from the score without saying what draws it. The rule is in the import, where it acts on any scene of the same kind, and it says so here so that it can be removed in one place.
- **A rather than B.** Probe B, f(t) − 1/fps, scores within noise of A on m624 (21.0 against 19.3 over the intro); m623's lag of a whole composition frame where its slope is 1.001 fits both. A delays the shown frame, which is what a lag of the composition's own frame is; B would also move a held frame of the nested composition.

**Rejected.**

- A lag for every collapsed composition with a remap expression: m565 shows none.
- A lag for every remap expression that reads `time`: m750 and the logo samples show none.
- A lag tied to effects on the collapsed layer: m565's layer has effects too.

**Revisit** with a fresh reference render of m623's rig composition, frames 0–40, as shipped, then with collapse off, and with the expression replaced by its baked keys. If the fresh render is not late, the references came from another state of the projects and this rule goes; if collapse or the expression alone makes the difference, the rule narrows to it.
