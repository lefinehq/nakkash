### D445. Measure text fits and stored box breaks before layout passes

**Status:** accepted, 2026-12-28.

**Context.** In `crates/nakkash-engine/src/import.rs`, `measure_layouts()` ran its multi-pass measurement loop (`measure(...)` -> re-import -> `substitute_fonts`) before calling `measure_fits(import, fonts)`, which only ran once at the end of `measure_layouts()`.

Before `measure_fits` ran:

1. Point text layers carried provisional `fit` bounds from `nakkash_import::map::variable::covers` (height `size * 1.2 * lines` and project-stored segment widths). Whenever the font's actual line height exceeded `1.2 * size` (for example, `140 > 120` in `m570` and `m748`, `121 > 120` in `m569` and `m636`, `120.01 > 120` in `m566`, `1.22 > 1.2` in `m586` and `m633`, `80.45 > 73.2` in `m808`) or its shaped width exceeded the provisional width, `nakkash_scene::compile` inside `measure()` shrank the text (for example, `scale = 120/140 = 0.8571` in `m570` and `m748`, shifting glyphs via `Keep::Middle`).
2. Box text layers had not yet had `keep_stored_breaks` widen their boxes, so wider fonts wrapped lines prematurely during `measure()`.

Expressions reading `sourceRectAtTime` therefore baked shrunk or mis-wrapped rectangles into layer anchors and dependent shapes, while the trailing `measure_fits` then enlarged `fit` and widened boxes so the final rendered scene drew at `scale = 1.0`. The baked anchors and dependent geometry disagreed with the rendered text.

**Decision.** Extract a private `measure_pass(import, fonts, layouts)` helper in `crates/nakkash-engine/src/import.rs` and call it on every iteration of `measure_layouts()`:

- Return `Ok(false)` immediately when `import.unmeasured` is empty.
- Run `measure_fits(import, fonts)?` before selecting `to_measure(&import.unmeasured)` and calling `measure(...)`, so every `sourceRectAtTime` query reads text fits and widened boxes matching the final rendered layout.
- Keep the early `if import.unmeasured.is_empty()` guard in `measure_layouts()` so projects without `sourceRectAtTime` do not re-open the project file, and keep the trailing `measure_fits(import, fonts)` call so the final re-imported scene carries finalized fits and stored-break box widths.
- Leave `measure(...)`'s signature unchanged.

**Why.** `sourceRectAtTime` must measure the same text layout the renderer draws across all imported project formats. Updating fits and stored-break box widths ahead of every measurement pass removes the mismatch between provisional import estimates and final rendered geometry without any format-specific or sample-specific special cases.

**What is verified.**
- Unit tests in `crates/nakkash-engine/tests/unit/import.rs`: `measure_pass_updates_provisional_fit_before_measuring_content_rect`, `measure_pass_widens_box_for_stored_breaks_before_measuring_content_rect`, and `measure_pass_returns_false_when_nothing_is_unmeasured` pass (`import::tests` 19/19).
- Single-frame renders after re-importing with the rebuilt release binary:
  - `m570`: baked anchors move to un-shrunk ink centres (`out-out` `anchor[1]: -35.767 -> -35.900`, `out-in-2` `-39.003 -> -39.676`, `in-out-2` `-40.773 -> -41.740`); `f0005` `mae 0.00182 -> 0.00109` (`cmae 0.08664 -> 0.05234`), `f0009` `mae 0.00011 -> 0.00004` (`cmae 0.04131 -> 0.01479`), `f0010` `mae 0.00140 -> 0.00062` (`cmae 0.05345 -> 0.02364`).
  - `m748`: `f0004` `mae 0.00100 -> 0.00056` (`cmae 0.02505 -> 0.01395`).
  - `m636`: `f0009` `cmae 0.38725 -> 0.38460` (`mae 0.01035 -> 0.01036`), dependent box rects update to `[1766.59375, 159.578125]`.

**Consequences.** Projects using `sourceRectAtTime` alongside fitted point text or widened box text now bake anchors and dependent shapes from final text dimensions. Projects without `sourceRectAtTime` take the exact same fast path as before.
