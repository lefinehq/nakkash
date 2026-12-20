### D241. Text animator `line-spacing` shifts subsequent lines cumulatively

**Status:** accepted, 2026-12-19.

**Context.** Corpus projects (`m619`, `m791`, `m804`) animate multi-line text using `ADBE Text Line Spacing` (`[x, y]` px) inside `ADBE Text Animator Properties` so lines expand apart and collapse back into place during reveal transitions. Previously `ADBE Text Line Spacing` was reported unsupported across all three samples (`6` total occurrences).

**Decision.** Add `line-spacing` (`Point`, default `[0, 0]`, split tracks `line-spacing-x` and `line-spacing-y`) to the `ANIMATOR` registry in `nakkash-format`, map `ADBE Text Line Spacing` to `line-spacing` in `nakkash-import`, and accumulate per-glyph chosen `line-spacing` in `nakkash-scene`'s `animate::place`: line `0` receives zero offset, and each subsequent line `l >= 1` adds the mean chosen `line-spacing` of its glyphs onto the previous line's cumulative offset (`line_offsets[l] = line_offsets[l - 1] + gap[l]`), adding `line_offsets[run.line]` to each glyph's translation.

**Why.** Both horizontal and vertical components of `line-spacing` shift successive lines cumulatively while keeping the first line anchored, matching multi-line reveal animations (`m619` `f0009`–`f0010` and `m804`). Taking the mean chosen spacing across each line handles both selector-free animators and line/character range selectors smoothly without special cases.

**What is verified and what is derived.** Verified by unit tests in `nakkash-scene` (`line_spacing_shifts_subsequent_lines_cumulatively`) and `nakkash-import` (`text_line_spacing_maps_to_animator_line_spacing`), compatibility scene `text-line-spacing.json`, and targeted fidelity across `m619`, `m791`, and `m804`: all `6` `ADBE Text Line Spacing` unsupported counts drop to `0`, `m619` improves (`all 0.0482 → 0.0481`, `settled 0.0613 → 0.0612`), and zero regressions occur.
