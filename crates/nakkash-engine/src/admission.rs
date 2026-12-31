//! Frames drawn side by side under the memory budget ([D90] step 3, in
//! every frame loop by [D97]): a render's, a diff's and a fidelity run's
//! frames all go through [`frames_admitted`].
//!
//! Every thread of the drawing pool takes the next frame from one shared
//! counter, so no thread sits idle while frames are left, and starts it
//! beside the frames being drawn only while what they may hold fits the
//! budget; else it works their rows until one ends. The answers are kept
//! by index, so they come back in frame order however the threads took
//! them: ledgers, exact errors and records are assembled as a run on one
//! thread assembles them.
//!
//! **What a frame costs.** A frame works with the more of the grids it
//! held at once ([`nakkash_raster::memory::frame_peak`]) and the big blocks
//! its thread held at once ([`nakkash_machine::held`]), both counted from
//! the frame's start on the thread that draws it, which makes its buffers
//! even when other threads work its rows (as the raster draws today; see
//! the limits below). Drawings it keeps for later uses
//! leave both counts once kept, and are counted apart
//! ([`nakkash_raster::memory::frame_kept_peak`]): the budget lets every
//! frame at once keep drawings in one share, at most half of it, so they
//! are planned as that share, not once a frame. The cost a frame is
//! admitted by is the most any frame of the loop worked with and kept so
//! far, noted as each frame ends, before its place is given up: a frame
//! that holds more than every frame before it raises the cost for every
//! frame started after it. No count reads the process's peak, which an
//! earlier job in the same process sets, nor counts the blocks the store
//! keeps. Until a frame has ended its cost is unknown, and frames start
//! one at a time.
//!
//! **What it does not bound.** A frame that will hold more than every
//! frame before it is admitted on their cost; no count made before a
//! frame is drawn can know it. Two things cover it: the quarter more than
//! measured that every frame is planned at, and the reading of what is
//! resident at every decision, which stops new frames from starting as
//! soon as the growth shows. Blocks below a mebibyte are not counted per
//! frame; they are in what is resident, and in what the budget's room
//! leaves beside the grids. The counts are kept per thread, and a frame
//! is the work its thread does between its start and its end, so:
//! - a thread that gives back, during the frame, blocks taken before the
//!   frame started (an earlier pass's masks, an earlier frame's buffers)
//!   or taken by another thread counts less than it holds, by at most the
//!   bytes of such blocks it gives back, as the grids' count per frame
//!   always has;
//! - rows of other frames that the frame's thread works while it waits
//!   for its own rows count against this frame, which counts it more;
//! - big blocks the frame's own rows make on other threads count against
//!   whatever those threads draw, not this frame, which counts it less:
//!   that the frame's thread makes its buffers is how the raster draws
//!   today (its rows fill buffers the frame's thread made), not a rule the
//!   count can hold, and the reading of what is resident covers the rest.
//!
//! **The accelerator's memory.** When the frames draw with an accelerator
//! that counts what it holds in its own memory ([`Accelerator::held`]), a
//! frame also starts beside others only while what they hold there fits
//! its budget ([D181]), planned the same way: a frame's cost there is the
//! most its thread held at once ([`Accelerator::frame_peak`]), with a
//! quarter more, and what the accelerator keeps for reuse is let go
//! before a frame waits. A frame that alone holds more than the budget
//! is still drawn, by itself: frames go one at a time, never dropped.
//!
//! **One frame loop at a time.** Each loop plans against the whole budget.
//! Two loops in one process at once (a library caller's, or tests) each
//! hold the budget alone, so together they may hold twice it; and a pool
//! thread waiting in one loop may take up the other loop's frames on top
//! of its own, which resets its counts mid-frame. The `nakkash` binary
//! runs one loop at a time.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
//! [D97]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D097-big-blocks-are-kept-in-one-store-inside-the-budget-and-the.md
//! [D181]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D181-gpu-memory-is-held-within-a-device-budget.md

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use nakkash_format::Diagnostic;
use nakkash_raster::{Accelerator, memory};

/// A frame that failed: the key failures are ordered by, the lowest
/// reported (a frame's index or number), and why.
pub(crate) type Failure = (usize, Diagnostic);

/// How long a thread waiting to start a frame sleeps when no row of the
/// frames being drawn is left to work, unless one of them ends first.
const WAIT: Duration = Duration::from_millis(5);

/// Calls `work` on every index of `0..n` on the drawing pool, each frame
/// admitted beside the others as the memory budget allows, and returns the
/// answers in index order, or the failure of the lowest key. Once a frame
/// failed, no frame not yet started starts; every frame of a lower index
/// was started before it, so the failure reported is the one a run on one
/// thread would report. Each thread enters the caller's tracing
/// dispatcher, so what a frame logs and times reaches the caller's
/// subscriber from whichever thread draws it.
///
/// With `device`, the accelerator the frames draw with, frames are also
/// admitted within its memory budget (see the module).
///
/// On a thread of the pool already, or without one, this thread takes
/// every frame.
///
/// # Errors
/// The failure of the lowest key `work` returned.
///
/// # Panics
/// When `work` panics: the frame gives up its place, no frame not yet
/// started starts, and once the frames being drawn end, the first panic
/// is resumed on the caller's thread.
pub(crate) fn frames_admitted<T: Send>(
    n: usize,
    device: Option<&dyn Accelerator>,
    work: impl Fn(usize) -> Result<T, Failure> + Sync,
) -> Result<Vec<T>, Failure> {
    let answers: Vec<Mutex<Option<T>>> = (0..n).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let failure: Mutex<Option<Failure>> = Mutex::new(None);
    // The payload of the first frame that panicked, handed back to the
    // caller once every thread has stopped.
    let panicked: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);
    // Frames being drawn, and the signal a thread waiting to start one
    // waits for.
    let drawing = AtomicUsize::new(0);
    let ended = (Mutex::new(()), Condvar::new());
    let costs = Costs::default();
    // What the process held before any frame: blocks kept from before are
    // let go first, so it does not count them.
    memory::settle();
    let base = nakkash_machine::resident().unwrap_or(0);
    // What the accelerator held in use before any frame.
    let device_base = device
        .and_then(Accelerator::held)
        .map_or(0, |held| held.held - held.idle);
    let worker = || {
        let mut waited = false;
        while !stop.load(Ordering::Relaxed) {
            // A frame starts beside others only while what they may hold
            // fits the memory budget; else once they end, so frames go one
            // at a time, each on every thread, with the same pixels (D90).
            let beside = drawing.load(Ordering::Acquire);
            if beside > 0
                && !(room_for(beside, base, costs.most())
                    && device_room(device, beside, device_base, costs.device()))
            {
                if !waited {
                    memory::note_held_back();
                    waited = true;
                }
                // Work the rows of the frames being drawn meanwhile.
                if rayon::yield_now() != Some(rayon::Yield::Executed) {
                    let guard = ended.0.lock().unwrap_or_else(PoisonError::into_inner);
                    let _ = ended.1.wait_timeout(guard, WAIT);
                }
                continue;
            }
            // The frame's place beside the others is taken only if no other
            // thread took one since they were counted: else two threads
            // that both saw `beside` frames would start beside each other,
            // past what the budget let in.
            if drawing
                .compare_exchange(beside, beside + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                continue;
            }
            waited = false;
            let index = next.fetch_add(1, Ordering::Relaxed);
            if index >= n {
                drawing.fetch_sub(1, Ordering::AcqRel);
                ended.1.notify_all();
                break;
            }
            memory::note_frames_at_once(beside as u64 + 1);
            // The frame's counts start on the thread that draws it, and the
            // block store's clock ticks.
            memory::frame_start();
            nakkash_machine::held::start();
            if let Some(device) = device {
                device.frame_start();
            }
            // A panic is caught here so the frame's place is given up and
            // the loop stops: else the threads waiting for it to end would
            // wait forever, and the pool would never hand the panic back.
            let done = panic::catch_unwind(AssertUnwindSafe(|| work(index)));
            if done.is_ok() {
                // Noted before the frame's place is given up, so a frame
                // that starts in its place is admitted on its cost too.
                costs.note_device(device.map_or(0, Accelerator::frame_peak));
                costs.note(frame_cost(
                    memory::frame_peak(),
                    nakkash_machine::held::peak(),
                    memory::frame_kept_peak(),
                ));
            }
            // A frame that failed or panicked stops the loop before it gives
            // up its place, so no thread waiting for that place starts one.
            if !matches!(done, Ok(Ok(_))) {
                stop.store(true, Ordering::Relaxed);
            }
            drawing.fetch_sub(1, Ordering::AcqRel);
            ended.1.notify_all();
            match done {
                Ok(Ok(answer)) => {
                    *answers[index]
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = Some(answer);
                }
                Ok(Err(failed)) => {
                    let mut first = failure.lock().unwrap_or_else(PoisonError::into_inner);
                    if first.as_ref().is_none_or(|(at, _)| failed.0 < *at) {
                        *first = Some(failed);
                    }
                }
                Err(payload) => {
                    // The first panic is the one handed back.
                    (panicked.lock().unwrap_or_else(PoisonError::into_inner))
                        .get_or_insert(payload);
                }
            }
        }
    };
    // The default dispatcher is per thread: a scoped one (a test's, or a
    // library caller's) does not reach the pool's threads by itself.
    let dispatch = tracing::dispatcher::get_default(Clone::clone);
    let in_dispatch = || tracing::dispatcher::with_default(&dispatch, worker);
    // Every thread of the pool takes frames until none is left, then works
    // the rows of frames still being drawn. The frames are not tasks of the
    // pool: while this is the process's one frame loop, a thread waiting
    // for a frame's rows takes only rows, never a frame that would sit on
    // top of the one it is in (see the module's limits for two loops).
    match crate::session::pool() {
        Some(pool) if pool.current_thread_index().is_none() => {
            pool.broadcast(|_| in_dispatch());
        }
        // Already drawing on the pool, or without one: this thread takes
        // every frame.
        _ => in_dispatch(),
    }
    if let Some(payload) = panicked
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
    {
        panic::resume_unwind(payload);
    }
    match failure.into_inner().unwrap_or_else(PoisonError::into_inner) {
        Some(failed) => Err(failed),
        None => Ok(answers
            .into_iter()
            .map(|answer| {
                answer
                    .into_inner()
                    .unwrap_or_else(PoisonError::into_inner)
                    .expect("with no failure, every frame was worked and answered")
            })
            .collect()),
    }
}

/// What a frame cost: what it worked with and what it kept for later
/// uses, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FrameCost {
    /// The more of the most bytes of grids it held at once and the most
    /// bytes of big blocks its thread held at once, drawings it kept left
    /// out of both once kept.
    pub(crate) working: u64,
    /// The most bytes of drawings it kept for later uses at once: its part
    /// of the one share the budget lets every frame keep at once.
    pub(crate) kept: u64,
}

/// What a frame cost: it worked with the more of `grids`, the most bytes
/// of grids it held at once, and `held`, the most bytes of big blocks its
/// thread held at once; and kept at most `kept` bytes of drawings. Grids
/// of a mebibyte or more are big blocks too, so the two are not added;
/// grids are what is counted where the allocator counts nothing (a
/// program on another allocator, or grids too small for a big block).
pub(crate) fn frame_cost(grids: u64, held: u64, kept: u64) -> FrameCost {
    FrameCost {
        working: grids.max(held),
        kept,
    }
}

/// The most any frame of a loop cost so far, once one has ended: the most
/// any worked with, and the most any kept, each its own most.
#[derive(Debug, Default)]
pub(crate) struct Costs {
    /// Whether a frame ended.
    known: AtomicBool,
    /// The most a frame that ended worked with, in bytes.
    working: AtomicU64,
    /// The most a frame that ended kept, in bytes.
    kept: AtomicU64,
    /// The most a frame that ended held in the accelerator's memory at
    /// once, in bytes.
    device: AtomicU64,
}

impl Costs {
    /// Notes a frame that ended, which cost `cost`.
    pub(crate) fn note(&self, cost: FrameCost) {
        self.working.fetch_max(cost.working, Ordering::AcqRel);
        self.kept.fetch_max(cost.kept, Ordering::AcqRel);
        self.known.store(true, Ordering::Release);
    }

    /// Notes what a frame held in the accelerator's memory at once, before
    /// [`Costs::note`] notes that it ended.
    pub(crate) fn note_device(&self, bytes: u64) {
        self.device.fetch_max(bytes, Ordering::AcqRel);
    }

    /// The most a frame that ended held in the accelerator's memory;
    /// `None` before any ended.
    pub(crate) fn device(&self) -> Option<u64> {
        self.known
            .load(Ordering::Acquire)
            .then(|| self.device.load(Ordering::Acquire))
    }

    /// The most a frame that ended cost; `None` before any ended.
    pub(crate) fn most(&self) -> Option<FrameCost> {
        self.known.load(Ordering::Acquire).then(|| FrameCost {
            working: self.working.load(Ordering::Acquire),
            kept: self.kept.load(Ordering::Acquire),
        })
    }
}

/// Whether a frame may start beside `beside` frames being drawn: the
/// budget is not held, and what the process held before the frames,
/// `base`, with a frame's cost for each of them and the new one, fits it.
/// While no frame has ended, `per_frame` is `None`, unknown, and frames
/// start one at a time. The blocks the store keeps are memory the process
/// can give back at once, not memory a frame needs: when a frame could
/// start were they not resident, they are let go down to the room it
/// leaves, and the frame starts if what is resident then leaves it room
/// (kept blocks go before frames wait).
///
/// Drawings kept from one frame to the next spare work and never hold a
/// frame back ([D453]): when it could start were they gone, they go.
///
/// [D453]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D453-a-still-drawing-is-kept-from-one-frame-to-the-next.md
fn room_for(beside: usize, base: u64, per_frame: Option<FrameCost>) -> bool {
    let across = memory::kept_across();
    let admission = |across: u64| Admission {
        budget: memory::stats().effective,
        base: base.saturating_add(across),
        per_frame,
        beside: beside as u64,
        resident: memory::resident().unwrap_or(0),
        kept: memory::kept_blocks(),
        drawings: memory::kept_drawings().saturating_sub(across),
    };
    let starts = |across: u64| {
        !memory::over()
            && admission(across).admits(|keep| {
                memory::give_back(keep);
                memory::resident().unwrap_or(0)
            })
    };
    if starts(across) {
        return true;
    }
    across > 0 && admission(across).admits_without(across) && {
        memory::let_go_across();
        starts(memory::kept_across())
    }
}

/// Whether a frame may start beside `beside` frames being drawn as far as
/// `device`'s memory goes: planned as [`room_for`] plans the process's, its
/// budget, `base` what it held in use before the frames, a frame's cost the
/// most a frame held there (`per_frame`), and what it keeps for reuse let
/// go before the frame waits. Always, without an accelerator or one that
/// does not count its memory.
fn device_room(
    device: Option<&dyn Accelerator>,
    beside: usize,
    base: u64,
    per_frame: Option<u64>,
) -> bool {
    let Some((device, held)) = device.and_then(|d| d.held().map(|held| (d, held))) else {
        return true;
    };
    Admission::on_device(held, base, beside as u64, per_frame).admits(|keep| {
        device.trim(keep);
        device.held().map_or(0, |held| held.held)
    })
}

/// What decides whether a frame may start beside others ([`room_for`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Admission {
    /// The budget in force.
    pub(crate) budget: u64,
    /// What the process held before the frames.
    pub(crate) base: u64,
    /// The most a frame that ended cost; `None` while none has.
    pub(crate) per_frame: Option<FrameCost>,
    /// The frames being drawn.
    pub(crate) beside: u64,
    /// What the process holds resident now, kept blocks included.
    pub(crate) resident: u64,
    /// The blocks the store keeps now, at the bytes they were mapped at.
    pub(crate) kept: u64,
    /// The drawings kept for later uses now, by every frame.
    pub(crate) drawings: u64,
}

impl Admission {
    /// The admission of a frame beside `beside` others in an accelerator's
    /// memory, which holds `held` now and held `base` in use before the
    /// frames; a frame held at most `per_frame` there, `None` while none
    /// has ended. What it keeps for reuse is what it can let go at once,
    /// as the block store's kept blocks are; frames keep no drawings there.
    pub(crate) fn on_device(
        held: nakkash_raster::DeviceHeld,
        base: u64,
        beside: u64,
        per_frame: Option<u64>,
    ) -> Admission {
        Admission {
            budget: held.budget,
            base,
            per_frame: per_frame.map(|working| FrameCost { working, kept: 0 }),
            beside,
            resident: held.held,
            kept: held.idle,
            drawings: 0,
        }
    }

    /// Whether the new frame may start. When it could, were the kept
    /// blocks not resident, `trim` lets them go down to the room the frame
    /// leaves and reads what is resident after; the frame starts if that
    /// leaves it room. The kept blocks are counted at the bytes they were
    /// mapped at, and only their pages that were touched are resident: a
    /// kept block never written to, or given back to the system while kept,
    /// is not. Letting them go and reading again counts only what letting
    /// them go gave back, so a frame never starts on room that was not
    /// resident to begin with.
    pub(crate) fn admits(self, trim: impl FnOnce(u64) -> u64) -> bool {
        self.room_to_keep()
            .is_some_and(|keep| self.fits(trim(keep)))
    }

    /// Whether the new frame could start were `across` bytes of drawings
    /// kept from one frame to the next, counted in `base` and resident,
    /// gone.
    pub(crate) fn admits_without(self, across: u64) -> bool {
        Admission {
            base: self.base.saturating_sub(across),
            resident: self.resident.saturating_sub(across),
            ..self
        }
        .room_to_keep()
        .is_some()
    }

    /// What a frame works with, with a quarter more than measured (frames
    /// differ, and the most measured so far is a floor for the next);
    /// `None` while unknown.
    fn frame(self) -> Option<u64> {
        self.per_frame
            .map(|cost| cost.working.saturating_add(cost.working / 4))
    }

    /// The most drawings `frames` frames may keep at once: what a frame
    /// kept, with a quarter more, for each, but never past half the
    /// budget, the one share every frame keeps in at once (half the room
    /// grids have, which is at most half the budget).
    fn drawings_of(self, frames: u64) -> u64 {
        let kept = self.per_frame.map_or(0, |cost| cost.kept);
        (kept.saturating_add(kept / 4))
            .saturating_mul(frames)
            .min(self.budget / 2)
    }

    /// What the new frame adds to what is resident: what it works with,
    /// and the drawings it keeps, at most what the share has left beside
    /// the drawings kept now; `None` while a frame's cost is unknown.
    fn new_frame(self) -> Option<u64> {
        let left = (self.budget / 2).saturating_sub(self.drawings);
        self.frame()
            .map(|frame| frame.saturating_add(self.drawings_of(1).min(left)))
    }

    /// The bytes the store may go on keeping beside the new frame, when it
    /// could start were the kept blocks not resident: the plan of `base`
    /// and every frame fits the budget, and so does what is resident now,
    /// less the kept blocks, with the new frame beside it. `None` when it
    /// could not, or while a frame's cost is unknown.
    fn room_to_keep(self) -> Option<u64> {
        let new = self.new_frame()?;
        // What is resident now holds the frames being drawn as far as they
        // got, with the drawings they keep, and the kept blocks, which a
        // frame does not need.
        let now = (self.resident.saturating_sub(self.kept)).saturating_add(new);
        (self.planned_fits() && now <= self.budget).then(|| self.budget - now)
    }

    /// Whether the new frame fits beside `resident`, read after the kept
    /// blocks were let go down to [`Self::room_to_keep`].
    fn fits(self, resident: u64) -> bool {
        self.new_frame()
            .is_some_and(|new| self.planned_fits() && resident.saturating_add(new) <= self.budget)
    }

    /// Whether `base`, what a frame works with for each frame drawn and the
    /// new one, and the drawings they may keep at once fit the budget.
    fn planned_fits(self) -> bool {
        let frames = self.beside + 1;
        self.frame().is_some_and(|frame| {
            let planned = (self.base)
                .saturating_add(frame.saturating_mul(frames))
                .saturating_add(self.drawings_of(frames));
            planned <= self.budget
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/admission.rs"]
mod tests;
