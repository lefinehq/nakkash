//! The optional GPU backend ([D74]), behind the engine's `gpu` feature: a
//! tool asks for it here and hands it to a [`Session`](crate::Session).
//!
//! [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md

use std::sync::Arc;

use nakkash_raster::Accelerator;

pub use nakkash_gpu::{Adapter, DEFAULT_BUDGET, Refusal};

/// A GPU opened for renders, and the adapter it is on.
pub struct Opened {
    /// What renders hand their work to.
    pub accelerator: Arc<dyn Accelerator>,
    /// The adapter it draws on.
    pub adapter: Adapter,
}

/// Opens the best hardware GPU for renders, logging a warning with the
/// reason when there is none: a machine without one, such as a render
/// server, stays on the CPU.
///
/// # Errors
/// The [`Refusal`] that keeps renders on the CPU.
pub fn open() -> Result<Opened, Refusal> {
    open_within(DEFAULT_BUDGET)
}

/// Opens the best hardware GPU for renders as [`open`] does, what frames
/// drawn at once have it hold kept within `budget` bytes ([D181]).
///
/// # Errors
/// The [`Refusal`] that keeps renders on the CPU.
///
/// [D181]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D181-gpu-memory-is-held-within-a-device-budget.md
pub fn open_within(budget: u64) -> Result<Opened, Refusal> {
    match nakkash_gpu::Gpu::open_within(budget) {
        Ok(gpu) => {
            let adapter = gpu.adapter().clone();
            tracing::info!(adapter = %adapter, "the GPU draws approximate frames (D74)");
            Ok(Opened {
                accelerator: Arc::new(gpu),
                adapter,
            })
        }
        Err(refusal) => {
            tracing::warn!("{refusal}; drawing on the CPU");
            Err(refusal)
        }
    }
}
