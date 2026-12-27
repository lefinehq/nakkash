### D438. Shrunk fine-reach layers draw whole at fast quality

**Status:** accepted, 2026-12-27.

**Context.** The fuzz relation `quality` holds a scene drawn at `Quality::Fast` within 2 premultiplied levels of the same scene drawn at `Quality::Precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). `nakkash fuzz calibrate --relation quality --seeds 200` violated on seed `50` (`largest: 21`, `mean: 0.0136`, `past: 0.00231` on frames `0,8,17`; up to `25` levels on frame `14` and `24` levels with `2581` channels past 2 on frame `1`). Reducing seed `50` yields a single text layer with animator blur `[-0.2, -0.26]` under a shrinking anisotropic scale (`[31, 1] -> [0, -0.55]`), with `21–25` levels of difference disappearing when the blur is removed.

The same mismatch hits normal scenes during contact-sheet previews (which render shrunk at `Quality::Fast`):
- `examples/styled-cards.json` contact sheet (`480` px wide tiles): `max: 32`, `past > 2: 3606` channels between `fast` and `precise`.
- A `400x200` precomp shrunk `0.5x` with `box-blur: 4`: `max: 9`, `past > 2: 5448`.
- Text with `blur: [0.2, 0.26]` scaled `[29, 0.9]`: `max: 45`, `past > 2: 1265`; scaled `[0.5, 0.5]`: `max: 37`, `past > 2: 221`.

[D76](D076-a-composition-is-drawn-at-the-size-it-lands-at.md) introduced `projected::whole_scale` to draw a shrunk layer at its own size when its effects are all `Reach::Within` and at least one reads fewer than `8` px (`LANDED_REACH`) where it lands, because narrow kernels change shape on a coarser grid. However, `Painter::layer_body` gated `whole_scale` behind `self.floats() && self.open == 0`, leaving `Quality::Fast` to draw those layers at the coarser landed size. [D393](D393-magnified-uncollapsed-compositions-resample-at-fast.md) fixed the symmetric gap for magnified uncollapsed compositions (`own_px` / `holds_own_px`), leaving `whole_scale` `Precise`-only.

**Decision.** Enable `projected::whole_scale` at either quality whenever `self.open == 0` in `Painter::layer_body` (`crates/nakkash-raster/src/render.rs`), and promote isolated ancestors of such layers onto the float canvas via a new `projected::holds_whole_scale` alongside `holds_own_px`:
- `projected::whole_scale` excludes `layer.adjust` and `layer.crossing` alongside `layer.motion` and `layer.projection`.
- `projected::leading_move` folds leading movement effects into child transforms (matching `Steps::of`, stopping when any effect `reads_original` or `is_echo`), used by both `holds_own_px` and `holds_whole_scale` in `Painter::layer_body`; `Painter::on_plane_in` passes `local * steps.moved.transform`.
- Both `holds_own_px` and `holds_whole_scale` skip `adjust`, `crossing`, finished (`!layer.finishes.is_empty()`), and invisible (`layer.opacity <= 0.0`) layers; `holds_whole_scale` stops recursing past `layer.projection.is_some()` and `own_px(layer, transform).is_some()` because those children render inside their own buffer.
- `self.projected` continues to use `in_floats = self.floats() || blend.steep()`, so `Quality::Fast` keeps 8-bit buffers when blends are not steep.

**Why.** Shrunk fine-reach effects differ sharply between landed-size and own-size grids (9–45 levels on thin text blurs, small box blurs, and scaled drop shadows in contact sheets). Running `whole_scale` at `Quality::Fast` matches [D393](D393-magnified-uncollapsed-compositions-resample-at-fast.md) and keeps fast previews and contact sheets faithful to delivered `Precise` frames without altering any `Quality::Precise` behaviour or adding special cases to the fuzzer.

**What is verified.** Reduced fuzz case `crates/nakkash-fuzz/tests/cases/relation-quality-whole-scale-50/` reproduces as `open` before this change and replays as `fixed` after. `nakkash fuzz calibrate --relation quality --seeds 200` drops from `violated 1` (seed `50`) to `violated 0`. Unit tests in `crates/nakkash-raster/tests/unit/projected.rs` verify uniform and anisotropic fine-reach blurs, quarter-scale `drop-shadow` cards, translucent and leading-move wrappers, clipped magnified wrappers (`on_plane_in`), a `multiply` sibling above a promoted wrapper, and skipping `adjust`/`crossing`/`opacity: 0` layers. `Quality::Precise` is unchanged (every non-movement effect with positive `Reach::Within` already has `reads_pixels() == true`), and `nakkash-engine --test compat` and `--test landed_size` pass unchanged.

**Consequences.** `Quality::Fast` previews and contact sheets now match `Quality::Precise` on shrunk fine-reach layers (fixing seed `50` and `examples/styled-cards.json`) at a modest preview cost for those layers. `Quality::Precise` output and corpus fidelity are byte-identical.
