### D107. Every shipped example passes the whole check on every pull request

- **Decision:** every scene in `examples/`, the showcase films included, passes `nakkash check` with nothing found, its pixel gates included, in every build profile, and CI holds it on every pull request ([D72](D072-scenes-written-from-scratch-get-choreography-as-data-and-a.md) promised "each passing `check` in CI").
  - **One test, the files as its cases.** `crates/nakkash-cli/tests/examples.rs` runs the whole command on each scene `#[files]` finds under `examples/`, held to a single `OK` line and exit code 0, and `batch --check` on each batch there. A new example is checked without being listed; a batch and the compositions of a split scene are not scenes, and are left out by name.
  - **The same check in every profile.** The crates that draw a frame (`nakkash-raster`, `nakkash-fill`, `nakkash-scene`, `nakkash-engine`) and the path operations under `merge` (`linesweeper`, `polycool`, `kurbo`) are compiled optimised in debug builds, with their overflow checks and debug assertions.
  - **A job on pull requests.** `examples` runs `cargo nextest run -p nakkash-cli --test examples` on every pull request and push, with a build cache the job's runs share.
- **Why:**
  - The test ran only the rules in a debug build, and pull requests ran no tests, so no run ever drew the films: `product-launch.json` and `brand-system.json` failed their check in a release build of `development` (two and six contrast errors, four `unsafe` warnings), while the test said every film passed.
  - A plain debug build drew 50 to 110 times slower than a release one (`screen-pin.json`: 299 s against 5.9 s; the brand-system film over 20 minutes). With these seven crates optimised it takes 14 s, the brand-system film 224 s against 66 s, and the whole test file 245 s on four test threads, on a loaded 14-core Mac. A rebuild after an edit to `nakkash-raster` takes 4.6 s instead of 3.6 s.
- **Rejected:**
  - Running the examples only in a release build, in a job of its own: a second full build in CI, and a test that checks less in the build everyone runs, which is how the films came to fail unseen.
  - Optimising them only for tests (`[profile.test.package]`): Cargo builds a test's library dependencies with the `dev` profile, so it changes nothing there.
  - A list of the examples in the test: an example added without its case would go unchecked.
- **Not now:** the rest of the workspace's tests on pull requests; they still run on push.
