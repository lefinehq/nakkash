### D218. GPU uniform batching, size-class buffer pooling, off-screen mask folding, and wave effect kernels

- **Decision:**
  - Batch kernel uniforms through a dynamic-offset 1024-slot uniform chunk uploaded once per `Batch::submit` instead of allocating a new uniform buffer on every dispatch, stack-allocate each dispatch's 256-byte uniform block (`Params`), pass explicit copy and clear byte counts everywhere grids are duplicated or cleared, and round pooled storage/staging capacities to monotonic `<= 12.5%` size-class buckets above 4 KiB (`pool::bucket`).
  - Fold and skip masks whose projected path bounds never enter the layer's surface (`Painter::cut`): non-inverted off-screen masks that preserve outside pixels (`Add`, `Subtract`, `Difference`, `Lighten`, `None`) are skipped when active or accumulated into the constant coverage share before the first on-screen mask; `Intersect` and `Darken` off-screen masks clear active coverage to zero; layers remaining uniformly `1.0` after folding skip allocating a coverage buffer.
  - Support partial `effect.mix()` values (`0 < mix < 1`) on the GPU by saving a duplicate pre-effect grid before dispatch and blending back via `mix_towards`, using `Effect::moved()` so partially mixed transform effects execute on GPU while still preventing whole-layer matrix folding.
  - Add `Plan` entries and GPU kernels for `emboss` (`neighbours.wgsl`), `roughen-edges` and `add-noise` (`noise.wgsl`), `wave-warp` (`distort.wgsl`), `composite-original` (`operate.wgsl`), and `radial-fast-blur` (`fast_radial.wgsl`), with size-bounded ray batching and NVIDIA Vulkan safe guards (`pow` positive-base guards, floored integer cell lookups, and `divided` layer division).
- **Why:**
  - Profiling GPU corpus compositions showed per-frame bottlenecks from frequent small-to-medium CPU effect fallbacks forcing synchronous readbacks (`emboss`, `roughen-edges`, `radial-fast-blur`, `wave-warp`, `composite-original`), off-screen mask uploads, exact-byte buffer pool thrash across varying grid sizes, and per-dispatch uniform buffer allocation.
  - Keeping copy/clear byte ranges explicit preserves correctness when buffers are size-class bucketed without polluting adjacent padding bytes.
- **Consequences:**
  - Effects that previously fell back to CPU due to partial `mix` or missing kernels now stay resident in the GPU frame graph within D74 tolerances across Metal and Linux Vulkan (`nvidia`).
  - Every `Plan` and `Distortion` variant added in `nakkash-raster` (`PLAN` rows, `CompositeOriginal`, `RadialFastBlur`, `WaveWarp`) stays in sync with `nakkash-gpu` dispatch and WGSL validation tests (`every_kernel_parses_and_validates`).

Status: Accepted · 2026-12-17
