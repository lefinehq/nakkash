//! Errors the device reports, counted instead of panicking ([D182]).
//!
//! wgpu reports an error that no scope catches to a handler, which by
//! default panics: an allocation the device cannot satisfy would end the
//! run. The GPU installs [`Faults::note`] as that handler, and a frame
//! during which the count moved is drawn again on the CPU by the engine.
//!
//! [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// The errors a device reported, and the first of them.
#[derive(Default)]
pub(crate) struct Faults {
    count: AtomicU64,
    first: Mutex<Option<String>>,
}

impl Faults {
    /// Counts `error`, keeping its words if it is the first.
    pub(crate) fn note(&self, error: &wgpu::Error) {
        let words = match error {
            wgpu::Error::OutOfMemory { .. } => "out of memory".to_owned(),
            other => other.to_string(),
        };
        self.note_words(words);
    }

    /// Counts an error said in `words`, keeping them if it is the first.
    pub(crate) fn note_words(&self, words: String) {
        {
            let mut first = self.first.lock().unwrap_or_else(PoisonError::into_inner);
            if first.is_none() {
                *first = Some(words);
            }
        }
        self.count.fetch_add(1, Ordering::AcqRel);
    }

    /// How many errors were reported so far.
    pub(crate) fn count(&self) -> u64 {
        self.count.load(Ordering::Acquire)
    }

    /// The first error reported, if any.
    pub(crate) fn first(&self) -> Option<String> {
        self.first
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
