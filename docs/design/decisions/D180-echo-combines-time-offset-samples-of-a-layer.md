### D180. Echo combines time-offset samples of a layer

**Status:** accepted, 2026-12-15.

**Context.** Projects often trail a moving layer with copies of itself sampled at earlier or later moments (`ADBE Echo`). It appears in scored sample `m649` (on two 3D shape layers that move under a rotating parent), in excluded sample `m621` (on a disabled/audio-driven layer), and in `Title #02` (`time: 0.09`, `operator: in-back`, `decay: 0.6`, disabled). Both CPU and GPU backends share the layer effect pipeline, and a layer using `echo` may have up to 60+ offset echoes in a single frame.

**Decision.**

- A new effect `echo` (`ItemKind::timed = false`) with numeric properties:
  - `count` (primary property, rest `1.0`, `0..30_000`), truncated to non-negative whole echoes.
  - `time` (rest `-1/30` s, `-30_000..30_000`), the offset in seconds between consecutive echoes.
  - `intensity` (rest `1.0`, `0..1`), weight of the current frame (`k = 0`) and base factor of echo weights.
  - `decay` (rest `1.0`, `0..100`), geometric factor per step so echo `k` (`1..=count`) has weight `intensity * decay^k`.
  - Setting `operator`: `add` (default), `maximum`, `minimum`, `screen`, `in-back`, `in-front`, and `blend` (normalized average across all `count + 1` samples).
  - Standard built-in `mix` ([D167](D167-an-effect-may-mix-its-result-with-what-came-before-it.md)) applies to the completed echo composite.
- Evaluation samples the layer's pre-`echo` content at each offset `t + k * time` for `k = 1..=count`:
  - Time-offset frames reuse `nakkash-engine`'s shared `Moments` cache across the composition and honour per-layer `span`, parent inheritance, and `posterize` time quantization ([D134](D134-a-layer-may-hold-its-time-on-steps.md)).
  - Chained effects preceding `echo` are evaluated on each echo sample; effects following `echo` run after `echo` combines them.
  - For a 3D `shapes` or `text` layer carrying `echo` ([D120](D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md)), projection happens on each sample before `echo` so trails trace motion through 3D parent/camera space in canvas coordinates rather than locking into local layer coordinates.
- Rasterisation streams samples `O(1)` in memory (`EchoAccum` per sample without caching all `count + 1` intermediate surfaces) and exposes the resulting `Pixels` via `Raster::filter` / `Frame` on CPU and GPU. Motion blur ([D057](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)) treats `echo` with `timed = false`, consistent with pre-existing layer-effects handling.
- The import maps `ADBE Echo-0001` (`time`), `-0002` (`count`), `-0003` (`intensity`), `-0004` (`decay`), `-0005` (`operator` codes `1..=7`), and `ADBE Effect Built In Params` (`mix`), ignoring `-0000` (its own layer input) and `ADBE Force CPU GPU`.

**Why.** Streaming `EchoAccum` avoids allocating dozens of full-canvas surfaces when `count` is large (such as `60` in `m649`). Reusing `Moments` ensures every parent, camera, and time-remapping rule already tested across compositions holds for offset samples, and projecting 3D shape/text layers before `echo` makes parented 3D motion trails trace the observed canvas arc.

**What is verified and what is derived.** Measured on `m649` (`echo: 60`, `time: -0.001`, 3D parented circles followed by `fill`): without projecting before `echo` or without `echo`, `f0002.png` (0.5005 s) shows only single dots (`mean 0.000420`, PSNR `36.44 dB`); with this decision, both curved trails match the reference span (`x = [474..520], y = [109..169]` vs reference `x = [472..520], y = [104..170]`; green-channel coverage ratio `0.9977`), improving `f0002.png` to `mean 0.000170` (PSNR `44.58 dB`) and lowering `m649` overall fidelity `content_error` from `0.000797` to `0.000776` (`0` unsupported, all 12 frames passing). Derived from specification and unit-tested: `intensity * decay^k` geometric weighting for `k >= 0`, `blend` dividing by `count + 1`, and the seven operator formulas (`add`, `maximum`, `minimum`, `screen`, `in-back`, `in-front`, `blend`), while only `add` at default `intensity`/`decay` occurs in local samples.

**Consequences.** Projects using `ADBE Echo` import without unsupported reports (`m649` and `m621` drop to 0 unsupported items; `Title #02` clears its echo gap). Non-default operators and decay wait for a scored corpus project that exercises them visibly.
