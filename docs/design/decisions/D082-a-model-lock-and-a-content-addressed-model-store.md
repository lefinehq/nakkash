### D82. A model lock and a content-addressed model store

- **Decision:** `crates/nakkash-ml/models.lock`, built into nakkash, names every model by a key that says what it does (`segment.video`, `matte.edges`, `points.video`, `flow.dense`) and pins every file it needs by SHA-256 and size: graphs, constant tensors and the runtime library. A key groups the graphs of one model and says where each runs (D81). Each file says how it is obtained:
  - `download`: a URL of the upstream's own release;
  - `member`: a file inside a downloaded archive, the archive pinned by its own hash;
  - `export`: a graph we exported from upstream weights, with the weights' URL and hash, the exporter's hash, the toolchain and the parity measured against the upstream implementation. Upstreams publish weights, not these graphs, so they are taken in with `nakkash ml models import <folder>`, which keeps only files whose hash the lock has.
  Files are kept in the store, `ml/files/<sha256>` in the nakkash cache (`$NAKKASH_CACHE` or the platform's cache folder), written whole and read with their hash checked. `nakkash ml models fetch` is the only command of the set that reaches the network; `nakkash ml models verify` hashes the store again. Scenes never name a model, a file or a path.
- **Why:**
  - It is the font lock's design ([D39](D039-fonts-are-resolved-before-a-render.md)): the hash is the identity, the name only a pointer, renders and bakes stay offline, and a mirror or a renamed upstream cannot swap the bytes.
  - Pinning an export by its hash makes any exporter's output acceptable exactly when it is the same bytes. Our exports are byte-identical across toolchains where measured (the edge model's normalised graph from two ONNX versions).
- **Not now:** hosting our exported graphs, which is the maintainers' decision; signatures beyond the package registry's; compiling a model ahead of its first bake.
