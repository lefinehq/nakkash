### D521. Faux bold inflates a text's content rectangle

**Status:** accepted, 2026-12-30.

**Context.** `NodeState::content_rect` (`crates/nakkash-scene/src/rect.rs`), which supplies `sourceRectAtTime` during import, previously unioned each glyph's unthickened outline box shifted by animator tracking ([D237](D237-animator-tracking-widens-a-texts-rectangle.md)). When a text run sets `faux-bold`, the original expands its reported rectangle proportionally to font size, whereas our drawn glyphs already match the reference outlines within 0.25 px. Across the 198-sample corpus, 15 projects call `sourceRectAtTime`, and 5 have faux-bold text layers: `m808`, `m813`, and `m624` (54 px box text callouts sized to the title's rectangle), `m633` (90 px and 39 px point text pills, excluded because of stock video), and `m778` (143 px centered anchor `[left + width/2, top + height/2]`, invariant to symmetric inflation).

Measured against native 1080p reference frames:
- `m808` (54 px): `Δtop = −3.03`, `Δbottom = +3.07` (`ΔH = +6.10`, `0.113 × 54`), `Δleft = −3.01`, `Δright = +1.62` (`ΔW = +4.63`).
- `m813` (54 px): `Δtop = −2.96`, `Δbottom = +3.22` (`ΔH = +6.18`, `0.114 × 54`), `Δleft = −3.68`, `Δright = +0.57` (`ΔW = +4.25`).
- `m624` (54 px): `Δleft = −3.48`, `Δright = +2.04` (`ΔW = +5.52`).
- `m633` (90 px): `Δtop = −5.02`, `Δbottom = +4.99` (`ΔH = +10.01`, `0.111 × 90`), `Δleft = −2.85`, `Δright = +2.69` (`ΔW = +5.54`, `0.062 × 90`).

**Decision.**
- Add `FAUX_BOLD_MARGIN = 2.0 * FAUX_BOLD_TRACKING / 1000.0` (`0.054`) in `crates/nakkash-scene/src/rect.rs`, reusing `nakkash_text::FAUX_BOLD_TRACKING` (`27.0` thousandths of an em, measured across 69 corpus lines).
- In `NodeState::content_rect`, for each run whose `CharacterStyle::faux_bold` is true, inflate each non-empty glyph outline rectangle (after animator tracking) by `(run.size * FAUX_BOLD_MARGIN, run.size * FAUX_BOLD_MARGIN * run.stretch)`, matching the run's horizontal and vertical scales.
- Plain runs skip inflation without changing floating-point output; whitespace glyphs (`None`) stay skipped while keeping glyph indices aligned with `glyphs`; box text with `extents: true` continues to return its frame.

**Why.** A synthetic stroke of half-width `0.0135` em (`FAUX_BOLD_TRACKING / 2 / 1000`, belief F2) under a default miter limit of `4.0` yields a conservative bounding-box margin of `4.0 × 0.0135 = 0.054` of the run's size per side (`+0.108 × size` total: `±2.916 px` at 54 px, `±4.86 px` at 90 px, `±5.40 px` at 100 px). This tracks the measured height expansion closely at both 54 px (`+6.10` / `+6.18` vs `+5.83 px`) and 90 px (`+10.01` vs `+9.72 px`) without introducing a new empirical constant. On `m633`'s 90 px pill, horizontal growth measured `+5.54 px` rather than `+9.72 px`; even so, symmetric `0.054` reduces the pill's mask XOR error by two-thirds and improves all three scored samples cleanly.

**What is verified.**
- Unit and integration tests: `nakkash-scene` (`770` passed, including 3 new `faux_bold` tests in `rect.rs`), `nakkash-import` (`1705` lib + `11` fixtures + `3` import passed), and `nakkash-fuzz --test cases --release` (`1` passed). `nakkash-engine --test compat` stopped only on the pre-existing missing `compat__v1__media-alpha.snap` from D513 (`.snap.new` removed).
- Checks: `cargo fmt -p nakkash-scene -- --check`, `cargo clippy -p nakkash-scene -p nakkash-import -p nakkash-engine --tests --no-deps -- -D warnings`, `cargo xtask decisions check` (`432` records, next `D522`), `cargo xtask changelog check --base origin/development` (`37` fragments), and `cargo xtask d18 check` (zero findings on tracked or new files; 2 pre-existing untracked findings in `site/` and `vary/`).
- Local re-imported before/after single-frame renders at `f0006` (`fr=75`, `m778` `fr=60`, RGB content MAE over `max > 0.016`):
  - `m808`: `0.06051 → 0.03480` (`−0.02572`, `−42.5%`); box `928.573×39.683 → 934.405×45.515` (`ΔW=+5.832`, `ΔH=+5.832`), anchor `[−469.148, −249.386] → [−472.064, −252.302]`.
  - `m813`: `0.06159 → 0.05146` (`−0.01013`, `−16.5%`); box `504.800×39.630 → 510.632×45.462` (`ΔW=+5.832`, `ΔH=+5.832`), anchor `[−469.148, −249.334] → [−472.064, −252.250]`.
  - `m624`: `0.09380 → 0.08448` (`−0.00931`, `−9.9%`); box `794.338×39.630 → 800.170×45.462` (`ΔW=+5.832`, `ΔH=+5.832`), anchor `[−474.000, −249.334] → [−476.916, −252.250]`.
  - `m633`: pill+ring mask XOR `15178 → 5071` (`−10107`, `−66.6%`); pill rect `896.572×63.441 → 906.292×73.161` (`ΔW=+9.720`, `ΔH=+9.720`).
  - `m778`: `0.04852 → 0.04852` (`+0.00000`, `max_px_diff=0.00000`), anchor `[−0.534, −78.652]` unchanged.

**Consequences.** Text layers with `faux-bold` report larger `sourceRectAtTime` rectangles proportional to font size and axis scales, widening callout and banner boxes sized to them (`m808`, `m813`, `m624`, `m633`). Non-faux-bold layers and centered-anchor rigs (`m778`) are unchanged. The narrower horizontal growth measured on `m633` (`+5.54 px` at 90 px) remains open for direct probing.
