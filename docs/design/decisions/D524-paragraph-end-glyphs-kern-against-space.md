### D524. Paragraph-end glyphs kern against space

**Status:** accepted, 2026-12-31.

**Context.** In imported project text documents, every paragraph ends with a carriage return (`\r`), which the original text composer maps to the font's space glyph (zero advance of its own at line end, stored as the closing glyph ID in the layout cache's glyph list). When metric kerning (`kerning: "font"`) is active, OpenType `GPOS` `kern` applies the pair adjustment `(last_glyph, space_glyph)` to that closing glyph's advance, narrowing the line's stored width and shifting centered and right-aligned line starts by half or all of the kern. Because `StyledText::paragraph_ranges()` strips `\n`, Parley/HarfRust shaped each paragraph without a trailing space and omitted that adjustment across 12 scored corpus samples (`m551`, `m552`, `m554`, `m566`, `m618`, `m712`, `m737`, `m739`, `m740`, `m802`, `m826`, `m837`) plus excluded samples (`m553`, `m557`, `m741`).

**Decision.**

- Add `crates/nakkash-text/src/kern.rs` providing `before_space(font, coords, size, first) -> f64`:
  - Reads horizontal `(first, space)` kerning from `GPOS` `kern` feature lookups (unwrapping `ExtensionPos` lookup type 9, deduplicating lookups shared across scripts, respecting `GPOS` `FeatureVariations` substitutions for variable fonts, and evaluating `PairPos` formats 1–4 plus `GDEF` `ItemVariationStore` deltas relative to `record.offset_data()`, matching the shaper).
  - Falls back to legacy `kern` subtables (formats 0, 2, and 3) only when `GPOS` defines no `kern` feature, so fonts carrying both tables never double-kern.
  - Returns `0.0` when the font lacks a space glyph or defines no matching horizontal pair.
- In `nakkash-text`'s `Typesetter`, apply `kern::before_space` to the logically last glyph of lines ending at a hard break (paragraph end or `\u{2028}` line separator), excluding:
  - soft word-wraps and emergency breaks (word-wraps already contain a real trailing space shaped by HarfRust),
  - full-width justified box lines (`Alignment::Justify`),
  - lines whose logically last non-continuation, non-`\u{2028}` cluster is blank or control (so an explicit trailing space is never double-kerned),
  - runs with `Kerning::None` or `Kerning::Optical`.
- Track each cluster's emitted `(run_index, glyph_range)` in `Reader::glyph_runs` and adjust `cluster.advance` (shifting any glyphs visually to its right on BiDi/RTL lines, while leaving `Glyph::advance` untouched per [D435](D435-a-paragraph-ends-kerned-with-its-break.md)) before line width, cumulative advances, and alignment are computed.

**Why.**

- It eliminates 0.7–6.0 px width errors and 0.45–2.10 px alignment shifts generically from the font's own kerning tables, scaling automatically with `horizontal-scale`, `script`, and `small-caps` via `glyph_run.size` while staying independent of `tracking` and `composer`.
- Resolving `ValueRecord::x_advance_device()` against `record.offset_data()` (`PairSet` for formats 1/3, `PairPos` for formats 2/4) matches HarfRust's variable-font positioning on fonts such as `Raleway[wght].ttf`.
- Applying the delta before `Reader::read` accumulates line metrics keeps `Line::width`, `Line::x`, `Line::advances`, `Glyph::advance`, and downstream `sourceRectAtTime` geometry consistent without touching box wrapping or RTL hanging whitespace.

**Measured locally (release build, text geometry and single-frame renders).**

- `m712`: `12/12` texts within `0.25 px` (worst `0.0581 px`): `text-placeholder-2` (`dw +4.2092 -> +0.0092`, `ds -2.1046 -> -0.0046`), `text-placeholder-1` and `text-placeholder-10` (`dw +3.4887 -> +0.0581`, `ds -1.7443 -> -0.0290`, unrounded `-28.5884` vs rounded `-29` units at `wght=800`); `f0003` (`fr=30`) full MAE `0.008734 -> 0.006545` (`-0.002189`, `mae_on_changed 0.0338 -> 0.0095` over `83,094 px`).
- `m802`: `1/1` within (`wedding-slideshow`: `dw +2.8632 -> +0.0032`).
- `m826`: `2/2` within (`merry-christmas`: `dw +3.4854 -> +0.0014`, `ds -1.7428 -> -0.0008`).
- `m837`: `3/3` within (`bouquet`: `dw +3.3166 -> +0.0046`, `ds -1.6583 -> -0.0023`).
- `m566`: `lower-third-text-1` (`dw +2.9530 -> +0.0030`, `ds -1.4767 -> -0.0017`); `f0006` (`fr=60`) full MAE `0.000331 -> 0.000330` (`mae_on_changed 0.0127 -> 0.0126`).
- `m551`, `m552`, `m554`, `m737`, `m739`, `m557`: every exact-font trailing-space line drops to `<= 0.0113 px` (`6/6`, `6/6`, `6/6`, `5/5`, `4/4`, `6/6` within `0.25 px`).
- `m740`: `keep-your-life-simple[L0]` shifts toward its exact-font metric (`f0008`, `fr=88`, `KEEP` band `ch=731 px`, `mae_on_changed 0.4168 -> 0.1169`, full MAE `0.281858 -> 0.281752`).
- `m618`: all 8 `lorem-ipsum` lines drop from `dw +0.720..+0.722` to `+0.006..+0.008 px` (`8/18` within, up from `4/18`); `f0018` (`fr=213`, `ch=8,937 px`) `mae_on_changed 0.1255 -> 0.0482`, full MAE `0.049057 -> 0.048723`. (Remaining `m618`/`m740` title-line diffs come from a different `Lato-Black` binary whose `hmtx` widths differ by up to `77` units.)
