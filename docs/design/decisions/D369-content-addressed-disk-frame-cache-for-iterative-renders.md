### D369. Content-addressed disk frame cache for iterative renders

**Status:** accepted, 2026-12-23.

**Context.** During multi-act video iteration, editing a single beat (text, timing, or colour in Act 4) still re-rasterized every unchanged beat on the next full render or contact-sheet pass, forcing authors and agents either to wait for full re-renders or to maintain fragile per-act frame-copying scripts. Meanwhile, `nakkash-raster` already computes a bit-exact `frame_identity` ([D90](D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md)) covering background, blending, every node, dimensions, quality, SIMD mode, and dither, and `nakkash-engine` already depends on `lz4_flex`.

**Decision.**

1. Add `nakkash_engine::FrameCache` (`crates/nakkash-engine/src/frame_cache.rs`) and `Session::set_frame_cache` / `Session::cache_stats`: stores LZ4-compressed RGBA8 frame blobs (`NKF1` header + width + height + `lz4_flex` payload) in a 2-hex-sharded directory keyed by `{cpu|gpu}-{frame_identity:032x}.nkf`, written atomically through sibling temp files and falling back cleanly to re-drawing on any unreadable or corrupted entry.
2. Expose `--cache <DIR>` on `nakkash render` (working across video, PNGs, `--sheet`, `--beat`, `--scale`, and `--digest`) and report hit/miss counts to stderr (`cache: H hits, M misses (P% reused)`).

**Why.** Keying on `(backend, frame_identity)` guarantees zero staleness across edits and isolates approximate GPU preview pixels from CPU reference renders, while LZ4 raw-RGBA storage avoids PNG encode/decode overhead during rapid iterative loops.

**Consequences.** Caching is strictly opt-in via `--cache <DIR>`, so default renders write nothing extra to disk. Unchanged beats in multi-act films reuse their exact prior frames without external scripts.
