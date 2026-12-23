### D367. Native contact sheets, scaled sparse previews, and structured check

**Status:** accepted, 2026-12-23.

**Context.** Measuring real agentic video-production sessions revealed that the dominant bottlenecks are LLM turn count and glue overhead rather than raw engine speed:

- Agents spent 11–33% of shell commands writing ad-hoc external tiling scripts and spawning `nakkash render --frame N` once per frame (re-parsing scenes and fonts at full resolution every time) because `render` accepted only `--frame N` or a single contiguous `--frames A-B` range and had no native contact-sheet output.
- 99.7% of preview renders ran in full 32-bit `precise` mode at full canvas size because `--quality` defaulted to `precise` everywhere and `render` exposed no preview scale factor or beat-range selection.
- `nakkash check --json` worked only on template instances (standalone scenes had no structured JSON report), and applying `fix:` hints required extra check → edit → re-check turns.
- Passing `-o` instead of `--out`, or passing `--frame N --out frame.png` (which created a `frame.png/` folder), caused avoidable CLI retries.

**Decision.**

1. Add `Session::render_frame_list` and `Session::render_in_order_list` in `nakkash-engine` for parallel rendering of arbitrary sparse frame slices with optional preview scaling (`scale` in `(0, 1]`), plus a pure-Rust `nakkash_engine::sheet` module (`contact_sheet`, `sample_tiles`, `beat_range`, `beat_names`) that renders tiles directly at target width inside one `Session`, lays them out in a grid, and stamps crisp bitmap HUD labels (`fNNNN T.TTs  <beat>`) with no external tools or font lookups.
2. Extend `nakkash render`:
   - accept comma-separated frame lists and ranges in `--frames` (e.g. `0,24,48` or `0-10,30`);
   - add `--beat <LABEL>` (resolving root `labels` or top-level `comp` layer ids), `--scale <FACTOR>`, and `--sheet <FILE>` (`--tile-width`, `--columns`, `--no-labels`; defaults to `--quality fast` and auto-samples beat midpoints when no frames are given);
   - add `-o` as a short alias for `--out`, and write directly to `FILE.png` when drawing one frame to a `.png` path.
3. Extend `nakkash check` on standalone scenes to support `--json` (structured report with counts, numeric measures, and `fix` lines) and `--fix` (applies reported `fix:` lines via `Session::edit`, saves the scene, and prints the post-fix report).

**Why.** Everything lives natively in `nakkash-engine` and `nakkash-cli` with zero external dependencies, keeping preview contact sheets single-session and parallel while cutting check → fix → visual-QA round-trips in agentic workflows.

**Consequences.** Existing `--frames A-B`, `--frame N --out dir/`, and instance `check --json` behaviours remain backwards-compatible. The CLI reference snapshots (`@macos` and `@linux`) document the new flags.
