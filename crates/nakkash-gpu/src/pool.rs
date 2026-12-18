//! Buffers kept for reuse: a frame makes and drops many frame-sized grids,
//! and making a buffer costs more than reusing one (the GPU clears a new
//! buffer before it is first read).
//!
//! The pool counts every buffer it made and has not dropped, in use or
//! idle, against the device budget ([D181]): before a new buffer would take
//! what it holds past the budget, idle buffers go first, those idle longest
//! first. Buffers in use are never taken back; what keeps them within the
//! budget is how many frames are drawn at once, which the engine decides
//! from what each frame held on its thread ([`frame_start`],
//! [`frame_peak`]) and what the pool holds now ([`Pool::held`]).
//!
//! [D181]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D181-gpu-memory-is-held-within-a-device-budget.md

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use nakkash_raster::DeviceHeld;

use crate::block::block_on;
use crate::fault::Faults;

/// The most bytes of idle buffers kept, whatever the budget; past it, the
/// buffers idle longest are dropped. Two 4K grids of float pixels per
/// processor thread fit.
const IDLE_BYTES: u64 = 4 << 30;

thread_local! {
    /// Bytes of pooled buffers this thread took and that are not given
    /// back, and the most since its frame started.
    static FRAME: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// Starts counting a frame on this thread: what it takes from now on.
pub(crate) fn frame_start() {
    FRAME.with(|f| f.set((0, 0)));
}

/// The most bytes of buffers this thread held at once since its frame
/// started. A buffer given back on another thread than took it counts
/// against the one that gives it back: the raster takes and lets go of a
/// frame's grids on the thread drawing the frame.
pub(crate) fn frame_peak() -> u64 {
    FRAME.with(|f| f.get().1)
}

fn taken(bytes: u64) {
    FRAME.with(|f| {
        let (held, peak) = f.get();
        let held = held + bytes;
        f.set((held, peak.max(held)));
    });
}

fn given(bytes: u64) {
    FRAME.with(|f| {
        let (held, peak) = f.get();
        f.set((held.saturating_sub(bytes), peak));
    });
}

/// Rounds `bytes` up to a size-class bucket (~12.5% steps above 4 KiB) so
/// slight resolution changes reuse idle buffers instead of thrashing, while
/// keeping any allocation within `max_binding` under that cap.
pub(crate) fn bucket(bytes: u64, max_binding: u64) -> u64 {
    if bytes <= 4096 {
        let rounded = bytes.max(16).next_multiple_of(256);
        return if bytes <= max_binding && rounded > max_binding {
            bytes.next_multiple_of(4)
        } else {
            rounded
        };
    }
    let shift = (63 - bytes.leading_zeros()).saturating_sub(3);
    let step = 1u64 << shift;
    let rounded = bytes.next_multiple_of(step);
    if bytes <= max_binding && rounded > max_binding {
        bytes.next_multiple_of(4)
    } else {
        rounded
    }
}

/// Idle buffers by their size and use, within a budget.
pub(crate) struct Pool {
    /// The most bytes of buffers made and not dropped that new buffers may
    /// take it to while idle ones are left to drop. It comes down to what
    /// the pool held when the device could not make a buffer ([D182]).
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    budget: AtomicU64,
    /// The errors the device reported ([D182]). A buffer in use when one
    /// was reported may be one the device could not make, or one whose
    /// contents are lost: it is dropped when given back, not kept.
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    faults: Arc<Faults>,
    /// The count of [`Pool::faults`] when the idle buffers were last let
    /// go for one.
    faults_seen: AtomicU64,
    idle: Mutex<Idle>,
    /// Whether buffers were dropped for the budget since the work recorded
    /// was last submitted ([`Pool::pressed`]).
    pressed: AtomicBool,
    /// Whether buffers were dropped for the budget since the device's work
    /// was last waited for: they may still be in its memory.
    dropped: AtomicBool,
}

#[derive(Default)]
struct Idle {
    /// The idle buffers of each size and use, the one given back last at
    /// the end.
    buffers: HashMap<(u64, Kind), Vec<wgpu::Buffer>>,
    /// The size and use of every idle buffer, in the order they were given
    /// back: the first has been idle longest.
    order: VecDeque<(u64, Kind)>,
    /// Bytes of the idle buffers.
    bytes: u64,
    /// Bytes of every buffer made and not dropped, idle or in use.
    made: u64,
    /// The most `made` has been.
    peak: u64,
}

impl Idle {
    /// Drops idle buffers, those idle longest first, while `over` holds and
    /// some are left; they are handed back to be dropped outside the lock,
    /// as a buffer's destruction may wait on the device.
    fn drop_while(&mut self, over: impl Fn(&Idle) -> bool) -> Vec<wgpu::Buffer> {
        let mut dropped = Vec::new();
        while over(self) {
            let Some(key) = self.order.pop_front() else {
                break;
            };
            let Some(list) = self.buffers.get_mut(&key) else {
                continue;
            };
            if list.is_empty() {
                continue;
            }
            // The one of that size idle longest.
            dropped.push(list.remove(0));
            self.bytes -= key.0;
            self.made -= key.0;
        }
        dropped
    }
}

/// What a pooled buffer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Pixels and shares that kernels read and write.
    Storage,
    /// Pixels copied back to the CPU.
    Readback,
}

impl Pool {
    /// An empty pool whose buffers are held within `budget` bytes.
    pub(crate) fn new(budget: u64) -> Pool {
        Pool {
            budget: AtomicU64::new(budget),
            faults: Arc::default(),
            faults_seen: AtomicU64::new(0),
            idle: Mutex::new(Idle::default()),
            pressed: AtomicBool::new(false),
            dropped: AtomicBool::new(false),
        }
    }

    /// A buffer of `bytes` for `kind`: the idle one given back last, or a
    /// new one, for which idle buffers are dropped first while what the
    /// pool holds would pass the budget. A buffer dropped stays in the
    /// device's memory until the work submitted that reads it is done, so
    /// when any is dropped for the budget, the device's work is waited for
    /// first: else a pool held within its budget lets the device's memory
    /// grow with the work queued. Work recorded and not yet submitted keeps
    /// them too, so the operation being recorded is submitted once it ends
    /// ([`Pool::pressed`]).
    pub(crate) fn take(&self, device: &wgpu::Device, bytes: u64, kind: Kind) -> wgpu::Buffer {
        self.after_fault();
        let (reused, dropped) = {
            let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
            let found = idle.buffers.get_mut(&(bytes, kind)).and_then(Vec::pop);
            let mut dropped = Vec::new();
            if found.is_some() {
                idle.bytes -= bytes;
                if let Some(at) = idle.order.iter().rposition(|&k| k == (bytes, kind)) {
                    idle.order.remove(at);
                }
            } else {
                let budget = self.budget();
                dropped = idle.drop_while(|i| i.made + bytes > budget && i.bytes > 0);
                idle.made += bytes;
                idle.peak = idle.peak.max(idle.made);
            }
            (found, dropped)
        };
        self.dropped_for_budget(dropped);
        if reused.is_none() && self.dropped.swap(false, Ordering::Relaxed) {
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            });
        }
        reused.unwrap_or_else(|| self.make(device, bytes, kind))
    }

    /// A new buffer of `bytes` for `kind`, already counted. When the device
    /// has not the memory for it, the error is counted ([`Pool::faults`]),
    /// the budget comes down to what the pool held without it, and the
    /// buffer handed back is one the device could not make: the work that
    /// uses it fails, and the frame is drawn on the CPU ([D182]).
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    fn make(&self, device: &wgpu::Device, bytes: u64, kind: Kind) -> wgpu::Buffer {
        let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage: match kind {
                Kind::Storage => {
                    wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_SRC
                        | wgpu::BufferUsages::COPY_DST
                }
                Kind::Readback => wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            },
            mapped_at_creation: false,
        });
        if let Some(error) = block_on(scope.pop()) {
            let without = {
                let idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
                idle.made.saturating_sub(bytes)
            };
            self.budget.fetch_min(without, Ordering::AcqRel);
            self.faults.note(&error);
        }
        buffer
    }

    /// Lets every idle buffer go once after each error the device reported:
    /// after it ran out of memory, what it held is what to give back first.
    fn after_fault(&self) {
        let count = self.faults.count();
        if self.faults_seen.swap(count, Ordering::AcqRel) != count {
            self.trim(0);
        }
    }

    /// The errors the device reported.
    pub(crate) fn faults(&self) -> &Arc<Faults> {
        &self.faults
    }

    /// The budget in force.
    fn budget(&self) -> u64 {
        self.budget.load(Ordering::Acquire)
    }

    /// Drops `buffer`, in use when the device reported an error, instead of
    /// keeping it for reuse.
    fn forget(&self, buffer: wgpu::Buffer) {
        {
            let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
            idle.made = idle.made.saturating_sub(buffer.size());
        }
        drop(buffer);
    }

    /// Keeps `buffer` for reuse, dropping those idle longest while the
    /// idle ones hold more than [`IDLE_BYTES`] or the pool more than the
    /// budget: the sizes a frame uses now are the ones it will ask for
    /// next.
    pub(crate) fn give(&self, buffer: wgpu::Buffer, kind: Kind) {
        let bytes = buffer.size();
        let dropped = {
            let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
            idle.bytes += bytes;
            idle.buffers.entry((bytes, kind)).or_default().push(buffer);
            idle.order.push_back((bytes, kind));
            let budget = self.budget();
            idle.drop_while(|i| i.bytes > IDLE_BYTES || i.made > budget)
        };
        self.dropped_for_budget(dropped);
    }

    /// Drops `buffers`, dropped from the idle ones to keep the pool within
    /// its budget or the idle ones within [`IDLE_BYTES`], and notes it: the
    /// next buffer made waits for the device first, and the operation being
    /// recorded is submitted once it ends.
    fn dropped_for_budget(&self, buffers: Vec<wgpu::Buffer>) {
        if !buffers.is_empty() {
            self.pressed.store(true, Ordering::Relaxed);
            self.dropped.store(true, Ordering::Relaxed);
            drop(buffers);
        }
    }

    /// Whether buffers were dropped for the budget since this was last
    /// asked: the work recorded, which may still read them, is then
    /// submitted at the end of the operation, so that waiting for the
    /// device frees them.
    pub(crate) fn pressed(&self) -> bool {
        self.pressed.swap(false, Ordering::Relaxed)
    }

    /// Drops idle buffers, those idle longest first, until they hold at
    /// most `keep` bytes.
    pub(crate) fn trim(&self, keep: u64) {
        let dropped = {
            let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
            idle.drop_while(|i| i.bytes > keep)
        };
        self.dropped_for_budget(dropped);
    }

    /// What the pool holds now, the most it held, and its budget.
    pub(crate) fn held(&self) -> DeviceHeld {
        let idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        DeviceHeld {
            held: idle.made,
            idle: idle.bytes,
            peak: idle.peak,
            budget: self.budget(),
        }
    }
}

/// A pooled buffer, given back to its pool when dropped.
pub(crate) struct Pooled {
    buffer: Option<wgpu::Buffer>,
    kind: Kind,
    pool: Arc<Pool>,
    /// How many errors the device had reported before it was taken.
    faults: u64,
}

impl Pooled {
    /// A buffer of `bytes` for `kind` from `pool`, counted against this
    /// thread's frame.
    pub(crate) fn new(pool: &Arc<Pool>, device: &wgpu::Device, bytes: u64, kind: Kind) -> Pooled {
        // Counted before it is taken: an error making it is one it was in
        // use for.
        let faults = pool.faults.count();
        let buffer = pool.take(device, bytes, kind);
        taken(buffer.size());
        Pooled {
            buffer: Some(buffer),
            kind,
            pool: Arc::clone(pool),
            faults,
        }
    }

    /// The buffer.
    pub(crate) fn buffer(&self) -> &wgpu::Buffer {
        self.buffer
            .as_ref()
            .expect("a pooled buffer is held until dropped")
    }
}

impl Drop for Pooled {
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take() {
            given(buffer.size());
            if self.pool.faults.count() == self.faults {
                self.pool.give(buffer, self.kind);
            } else {
                self.pool.forget(buffer);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/pool.rs"]
mod tests;
