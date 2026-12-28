### D443. Text animator opacities blend sequentially from the glyph's current value

**Status:** accepted, 2026-12-28.

**Context.** In `crates/nakkash-scene/src/animate.rs` (`apply()`), `ANIMATOR_OPACITY`, `ANIMATOR_FILL_OPACITY`, and `ANIMATOR_STROKE_OPACITY` multiplied the glyph's accumulated opacity by `toward(1.0, target, amount)`:

```rust
effect.state.opacity =
    (effect.state.opacity * toward(1.0, item.number(prop), amount)).clamp(0.0, 1.0);
```

Because each animator blended against `1.0` and multiplied into the running value, an earlier animator that drove a glyph to `0` permanently hid it: a later animator setting `opacity: 1` (or any partial target) computed `0.0 * target = 0.0` and could never reveal the glyph again. Likewise, two animators applying the same opacity `v` with opposite selector amounts (`+1` and `-1`) produced `v * (2 - v)` instead of holding `v`.

This supersedes the derived note in [D173](D173-a-text-animator-fades-fill-and-stroke-apart.md) that multiple ink opacities multiply like `opacity` previously did. Evidence from the reference corpus confirms sequential blending from the current value:

- `m544` `f0001` (`comp:text-02/creatives-4`, `"CREATIVES"`): Animator 0 sets `opacity: 0` on `[0.3, 1.0]` (`A T I V E S`), and Animator 3 sets `opacity: 1` on `[0.4, 0.8]` (`T I V`). The reference renders `CRE   TIV`; multiplicative blending hid `T I V` and showed only `CRE` (missing `27,331` bright pixels; `full_mae = 0.01647`, `union_ce = 0.12006`).
- `m735` `f0007` (`comp:text-01sc04/october-18-20th`, 17 chars): Animators 0 and 1 drive all words to `0.5` then `0.0`, and Animator 3 sets `opacity: 1` and white fill on `[-0.08, 0.27]` (`amount = 1.0` on `O C T O`, `amount = 0.59` on `B`). The reference renders `OCTO` opaque white and `B` at measured alpha `0.587–0.591` (`[102, 160, 174]` vs predicted `[100, 160, 173]`); multiplicative blending hid `OCTOB` completely.
- `m567` `f0002`/`f0003` (`comp:text/cinematic`): Glyph `N`, selected by Animator 0 (`amount = +1`, `opacity = v`) and Animator 1 (`amount = -1`, `opacity = v`), remains at opacity `v` in the reference (`g95 = 68` vs `103` at `f0002`, `202` vs `211` at `f0003`), matching `toward(v, v, -1) = v` rather than `v * (2 - v)`.
- `m751` (`comp:title-08-pre-1/{by-mixkit-co,glitch-text}`): Three `fill-opacity` animators toggle halves and reveal the first and last characters with `fill-opacity: 1`.

**Decision.** Update the three opacity arms in `apply()` (`crates/nakkash-scene/src/animate.rs`) to blend sequentially from the glyph's current value toward the animator's target, clamped to `[0.0, 1.0]`:

- `effect.state.opacity = toward(effect.state.opacity, item.number(prop), amount).clamp(0.0, 1.0);`
- `effect.fill_opacity = toward(effect.fill_opacity, item.number(prop), amount).clamp(0.0, 1.0);`
- `effect.stroke_opacity = toward(effect.stroke_opacity, item.number(prop), amount).clamp(0.0, 1.0);`

Leave `ANIMATOR_SCALE`, `ANIMATOR_FILL`, `ANIMATOR_STROKE`, `ANIMATOR_STROKE_WIDTH`, and character changes untouched. `fill-opacity` and `stroke-opacity` remain stored apart from ink colours and still scale ink alpha after all animators run, as decided in D173.

**Why.** Sequential interpolation matches how layered text animators override earlier values in order while preserving exact backwards compatibility for common cases:

- For a single opacity animator (starting from `1.0`), `toward(1.0, target, amount)` is bit-for-bit identical to `1.0 * toward(1.0, target, amount)`.
- For any subsequent fade-to-zero animator (`target = 0.0`, for any `amount` including negative selector weights), `current + (0.0 - current) * amount` equals `current * (1.0 - amount)`.

Across the 198-sample corpus, 15 of the 21 multi-opacity samples have only `0` or only `1` targets and are mathematically invariant; only `m544`, `m567`, `m735`, `m751`, `m839` (`1 -> 0`, also invariant), and excluded `m637` contain mixed non-trivial targets.

**What is verified.**
- Unit tests in `crates/nakkash-scene/tests/unit/animate.rs` cover hide-then-reveal ranges (`"CREATIVES"`), hide-then-partial-reveal (`0 -> 0.59`), hide-then-partial-target (`0 -> 0.3`), same non-zero target under positive and negative choice (`0.65` with `amount = ±1`), repeated fade-to-zero invariance (including negative `amount`), and sequential `fill-opacity`/`stroke-opacity` overrides with a subsequent colour animator.
- Local single-frame verification on `m544` `f0001` checks that `CRE   TIV` is restored against `refs/m544/f0001.png`.

**Consequences.** Stacked text animators can now reveal previously hidden glyphs or override earlier partial opacity, fill-opacity, and stroke-opacity fades in animator order. Single-animator text layers and stacked fade-to-zero animators produce identical output.
