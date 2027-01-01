//! One byte budget for everything a render holds ([D90]): the float grids
//! being worked, the drawings kept for later uses, and the freed big
//! blocks the allocator's block store keeps to hand out again.
//!
//! Every [`Pixels`](crate::Pixels) counts its bytes here from when it is
//! made until it is dropped, at the bytes mapped for it: a grid of at least
//! [`STORED_LEAST`] pixels is asked for at its size class's whole bytes
//! ([`Store::bytes`]). The store is the program's allocator's, wired here
//! by [`set_store`] so this crate depends on no allocator: what it keeps
//! counts as held ([`Store::kept`]), and it keeps a freed block only while
//! the room grids leave in the budget has place for it ([`keep_room`]).
//! The next block of its class, a grid or any other big buffer, then comes
//! from the store instead of the system, which would hand back fresh
//! pages it must zero: on Linux a 4K frame zeroed hundreds of GiB that
//! way. A block from the store holds what its last user left, so every
//! grid is written whole as it is made, in one pass on every thread:
//! nothing here relies on zeroed memory. With poison set
//! ([`set_poison`]), every block handed out and every block kept is filled
//! with a byte first, so a read of what was never written shows.
//!
//! Over the budget the render gets slower, never larger, and never other:
//! the store lets its blocks go and frames wait to start ([`over`]). Kept
//! drawings take at most half the budget, and are let go to be drawn again
//! beyond it. None of it changes a pixel.
//!
//! Memory pressure lowers the budget for a while ([`note_pressure`]): at a
//! warning to three quarters of what is held, at a critical level to
//! nothing kept at all. The budget comes back once the pressure has been
//! normal for [`CALM`]. A probe set by the caller ([`set_probe`]) is read
//! at most every [`PROBE_EVERY`], as grids are made and frames start; it
//! also says what the process holds resident, which is held to the budget
//! as well, since grids are not all a render holds. What it holds beside
//! the grids (its code, the scene, fonts, the rasteriser's own buffers,
//! frames kept to be copied) is taken off the room the grids have, at the
//! most it was seen to be, with the most it rose between two readings
//! kept free besides: kept blocks and kept drawings fill what is left, not
//! the whole budget. What the store keeps is resident and counted as held,
//! so it is never read as memory beside the grids.
//!
//! The counts are kept for the whole process; [`stats`] reads them.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::pixels::Pixel;

/// The bytes of one pixel of a float grid.
pub(crate) const PIXEL_BYTES: u64 = std::mem::size_of::<Pixel>() as u64;

/// The fewest pixels a grid has for the block store to keep it once freed:
/// a mebibyte. The system's allocator reuses smaller blocks itself.
pub const STORED_LEAST: usize = 1 << 16;

/// The budget until the caller sets one: 1 GiB. The engine sets the
/// machine's own before it draws.
pub const DEFAULT_BUDGET: u64 = 1 << 30;

/// How long the pressure must stay normal before the budget comes back.
pub const CALM: Duration = Duration::from_secs(3);

/// How often, at most, the pressure probe is read.
pub const PROBE_EVERY: Duration = Duration::from_millis(100);

/// How hard the machine is pressed for memory, calmest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Pressure {
    /// Memory is to be had.
    #[default]
    Normal,
    /// Memory is getting short: keep less.
    Warning,
    /// The system is about to swap: keep nothing that can be drawn again.
    Critical,
}

/// What the budget saw over the process's renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryStats {
    /// The budget set, in bytes.
    pub budget: u64,
    /// The budget in force now, lowered while memory is pressed.
    pub effective: u64,
    /// The most held at once, grids alive and blocks the store keeps, as
    /// seen each time a grid is made or let go: the store also grows
    /// between those moments, as other buffers are freed into it, so the
    /// most it kept on its own may pass this.
    pub peak: u64,
    /// The most the grids being worked alone held at once, beyond what the
    /// budget let the store and kept drawings have.
    pub peak_working: u64,
    /// How often something was not kept, let go or waited for because the
    /// budget was reached.
    pub hits: u64,
    /// Drawings kept for later uses that were let go, to be drawn again.
    pub evictions: u64,
    /// Grids made of at least [`STORED_LEAST`] pixels, from the store or
    /// the system.
    pub made: u64,
    /// The bytes of kept blocks let go to keep within the budget.
    pub trimmed_bytes: u64,
    /// Times a frame waited to start because the budget was held.
    pub held_back: u64,
    /// Readings of the pressure probe above normal.
    pub pressed: u64,
    /// What is held now: grids alive and blocks the store keeps, in bytes.
    pub held: u64,
    /// The most the process was seen to hold resident beside the grids,
    /// in bytes: what the room for grids leaves out of the budget.
    pub outside: u64,
    /// The most what is resident beside the grids rose by between two
    /// readings, in bytes: kept free as well, since it may rise as far
    /// again before a reading sees it.
    pub rise: u64,
    /// The most frames drawn at once, as the caller notes them
    /// ([`note_frames_at_once`]).
    pub frames_at_once: u64,
}

/// The process's budget and its counts.
struct Ledger {
    budget: AtomicU64,
    effective: AtomicU64,
    /// Bytes of grids alive, kept drawings included.
    live: AtomicU64,
    /// Bytes of grids being let go: still in `live` until the allocator
    /// has kept or unmapped them, and room the store may keep them in.
    leaving: AtomicU64,
    /// Bytes of kept drawings, a part of `live`.
    kept: AtomicU64,
    /// Bytes of drawings kept from one frame to the next, a part of `kept`.
    across: AtomicU64,
    /// How many [`KeepingNothing`] guards are alive: while any is, the
    /// store keeps no block freed.
    keeping_nothing: AtomicU64,
    peak: AtomicU64,
    peak_working: AtomicU64,
    hits: AtomicU64,
    evictions: AtomicU64,
    made: AtomicU64,
    trimmed: AtomicU64,
    held_back: AtomicU64,
    pressed: AtomicU64,
    /// The most resident beside the grids held, at a reading.
    outside: AtomicU64,
    /// The most resident beside every big block mapped, at a reading: code,
    /// the scene, fonts, small allocations.
    apart: AtomicU64,
    /// The most `outside` rose by from one reading that raised it to the
    /// next.
    rise: AtomicU64,
    frames_at_once: AtomicU64,
    /// When the probe was last read and when pressure was last seen, in
    /// milliseconds since the ledger was made.
    probed: AtomicU64,
    last_pressed: AtomicU64,
}

static LEDGER: Ledger = Ledger {
    budget: AtomicU64::new(DEFAULT_BUDGET),
    effective: AtomicU64::new(DEFAULT_BUDGET),
    live: AtomicU64::new(0),
    leaving: AtomicU64::new(0),
    kept: AtomicU64::new(0),
    across: AtomicU64::new(0),
    keeping_nothing: AtomicU64::new(0),
    peak: AtomicU64::new(0),
    peak_working: AtomicU64::new(0),
    hits: AtomicU64::new(0),
    evictions: AtomicU64::new(0),
    made: AtomicU64::new(0),
    trimmed: AtomicU64::new(0),
    held_back: AtomicU64::new(0),
    pressed: AtomicU64::new(0),
    outside: AtomicU64::new(0),
    apart: AtomicU64::new(0),
    rise: AtomicU64::new(0),
    frames_at_once: AtomicU64::new(0),
    probed: AtomicU64::new(0),
    last_pressed: AtomicU64::new(0),
};

/// The allocator's block store, as the program wired it: what the ledger
/// calls in it. Every function must be safe to call from any thread at any
/// time; [`Store::NONE`] stands for a program that wired none.
#[derive(Debug, Clone, Copy)]
pub struct Store {
    /// The bytes the store keeps now, counted as held.
    pub kept: fn() -> u64,
    /// Lets kept blocks go until the store keeps at most this many bytes;
    /// returns the bytes let go.
    pub trim: fn(u64) -> u64,
    /// A frame started: lets go blocks left unused too long.
    pub tick: fn(),
    /// A job ended: lets every kept block go.
    pub settle: fn(),
    /// Sets the byte that fills every block handed out and every block
    /// kept, or none.
    pub poison: fn(Option<u8>),
    /// The bytes the allocator maps for a block of this many bytes: what
    /// a grid asks for, so it is counted at what it holds.
    pub bytes: fn(usize) -> usize,
    /// Counts so many bytes of blocks the calling thread holds as lent to
    /// a drawing kept for later uses (`true`), or taken back from one to
    /// be let go (`false`): the allocator's count of what each thread
    /// holds, which a frame's cost is read from, then leaves them out.
    pub shared: fn(u64, bool),
    /// The bytes of big blocks the allocator has mapped now, in use and
    /// kept: never less than what it has.
    pub mapped: fn() -> u64,
    /// The bytes of kept blocks the allocator itself let go so far, to
    /// keep a fresh one under the ceiling ([`block_ceiling`]).
    pub gave_way: fn() -> u64,
}

impl Store {
    /// No store: nothing kept, every block as large as asked.
    pub const NONE: Store = Store {
        kept: || 0,
        trim: |_| 0,
        tick: || {},
        settle: || {},
        poison: |_| {},
        bytes: |size| size,
        shared: |_, _| {},
        mapped: || 0,
        gave_way: || 0,
    };
}

/// The store the program wired; none until [`set_store`].
static STORE: OnceLock<Store> = OnceLock::new();

/// The store the program wired, or [`Store::NONE`].
fn store() -> &'static Store {
    STORE.get().unwrap_or(&Store::NONE)
}

/// The probe the caller set.
static PROBE: OnceLock<fn() -> Reading> = OnceLock::new();

/// The reading of what is resident alone the caller set, quick enough to
/// read at every decision.
static RESIDENT_PROBE: OnceLock<fn() -> Option<u64>> = OnceLock::new();

/// What the process held resident at the probe's last reading, in bytes;
/// 0 when unknown.
static RESIDENT: AtomicU64 = AtomicU64::new(0);

/// A reading of the machine: its memory pressure, and what the process
/// holds resident, when the system says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reading {
    /// How hard the machine is pressed for memory.
    pub pressure: Pressure,
    /// The bytes the process holds resident: everything it holds, not only
    /// the grids the budget counts.
    pub resident: Option<u64>,
}

/// When the ledger's clock started.
fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Milliseconds since the ledger's clock started.
fn now_ms() -> u64 {
    u64::try_from(epoch().elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Wires the allocator's block store to the budget: what it keeps counts
/// as held from now on, frames tick it ([`frame_start`]), the budget trims
/// it, and [`settle`] and [`set_poison`] reach it. The first store set
/// stays. The program registers [`keep_room`] as the store's keep
/// function beside it, so the store keeps only what the budget has room
/// for.
pub fn set_store(wired: Store) {
    let _ = STORE.set(wired);
}

/// The bytes the block store may keep now: the room grids have in the
/// budget, less the grids alive (as [`over`]'s rule for what is held), or
/// nothing while the process holds more than the budget resident or a
/// [`KeepingNothing`] guard is alive. A grid being let go is not counted
/// against it, so it may be kept in its own room.
///
/// The allocator calls it from inside itself, on every free of a big
/// block, so it reads the ledger's atomics and nothing else: never the
/// probe, which may allocate.
pub fn keep_room() -> u64 {
    let working = LEDGER
        .live
        .load(Relaxed)
        .saturating_sub(LEDGER.leaving.load(Relaxed));
    let none =
        resident_over(LEDGER.effective.load(Relaxed)) || LEDGER.keeping_nothing.load(Relaxed) > 0;
    keep_room_of(room(), working, none)
}

/// The most bytes of big blocks the allocator may have mapped at once, in
/// use and kept: the budget in force, less the most the process was seen to
/// hold resident beside them. Kept blocks go before a fresh block would pass
/// it. The allocator calls it from inside itself, as [`keep_room`].
pub fn block_ceiling() -> u64 {
    LEDGER
        .effective
        .load(Relaxed)
        .saturating_sub(LEDGER.apart.load(Relaxed))
}

/// The bytes of the blocks the store keeps now: memory the process holds
/// resident that it can give back at once ([`over`] and the budget's room
/// trim it), not memory a frame needs.
pub fn kept_blocks() -> u64 {
    (store().kept)()
}

/// Lets kept blocks go until the store keeps at most `to` bytes, largest
/// first: room made for a frame about to start, before anything it needs
/// is mapped, as kept blocks go before frames wait.
pub fn give_back(to: u64) {
    let let_go = (store().trim)(to);
    LEDGER.trimmed.fetch_add(let_go, Relaxed);
}

/// While alive, the block store keeps no block freed: every one goes back
/// to the system, as with no store. For a program or a test that compares
/// a run with the store keeping blocks to one without; a frame's cost is
/// counted without kept blocks either way (the allocator counts what each
/// thread holds, not what the store keeps).
#[derive(Debug)]
#[must_use = "the store keeps nothing only while the guard is alive"]
pub struct KeepingNothing(());

/// The store keeps no block freed until the guard is dropped.
pub fn keep_nothing() -> KeepingNothing {
    LEDGER.keeping_nothing.fetch_add(1, Relaxed);
    KeepingNothing(())
}

impl Drop for KeepingNothing {
    fn drop(&mut self) {
        LEDGER.keeping_nothing.fetch_sub(1, Relaxed);
    }
}

/// The room the store may keep blocks in: `room` less the grids `working`,
/// or nothing when it may keep `none`.
fn keep_room_of(room: u64, working: u64, none: bool) -> u64 {
    match none {
        true => 0,
        false => room.saturating_sub(working),
    }
}

/// Lets every block the store keeps go, at the end of a job (a render, a
/// fidelity sample), so a process that lives on holds nothing between
/// jobs. Drawings kept from one frame to the next go with them.
pub fn settle() {
    crate::across::settle();
    (store().settle)();
}

/// Sets the byte the block store fills every block it hands out from
/// `alloc` and every block it keeps with, or none: a drawing that reads a
/// pixel or byte it did not write then changes its bits. For tests, and
/// `NAKKASH_CLOBBER`, which the engine reads.
pub fn set_poison(byte: Option<u8>) {
    (store().poison)(byte);
}

/// Sets the budget, in bytes, for every render after this; it takes effect
/// at once, and the store lets go of what no longer fits.
pub fn set_budget(bytes: u64) {
    LEDGER.budget.store(bytes, Relaxed);
    LEDGER.effective.store(bytes, Relaxed);
    trim_to(room());
}

/// Starts the peaks [`stats`] reports over from what is held now: for a
/// measurement of one stretch of work. What is resident beside the grids
/// is learnt again from the next reading, and the most frames at once
/// counted again.
pub fn reset_peaks() {
    LEDGER.outside.store(0, Relaxed);
    LEDGER.apart.store(0, Relaxed);
    LEDGER.rise.store(0, Relaxed);
    LEDGER.frames_at_once.store(0, Relaxed);
    let live = LEDGER.live.load(Relaxed);
    LEDGER.peak.store(live + (store().kept)(), Relaxed);
    LEDGER
        .peak_working
        .store(live.saturating_sub(LEDGER.kept.load(Relaxed)), Relaxed);
}

/// The budget set, in bytes.
pub fn budget() -> u64 {
    LEDGER.budget.load(Relaxed)
}

/// Sets the probe read for memory pressure and what the process holds
/// resident, at most every [`PROBE_EVERY`]; the first one set stays. What
/// is resident is held to the budget too: above it, the render keeps
/// nothing more and starts no frame beside another, so grids are not the
/// only memory the budget bounds.
pub fn set_probe(probe: fn() -> Reading) {
    let _ = PROBE.set(probe);
}

/// Sets a reading of what the process holds resident alone, read at every
/// decision of the budget (a grid made or let go, a frame about to start)
/// rather than every [`PROBE_EVERY`]: what the process holds beside its
/// grids changes between two readings of the whole probe (a frame's 8-bit
/// image, frames kept to be copied), and the room grids have follows it at
/// once. The first one set stays.
pub fn set_resident_probe(probe: fn() -> Option<u64>) {
    let _ = RESIDENT_PROBE.set(probe);
}

/// Reads what is resident, and the whole probe if it was not read in the
/// last [`PROBE_EVERY`].
fn probe() {
    if let Some(resident) = RESIDENT_PROBE.get() {
        let before = (store().mapped)();
        let bytes = resident().unwrap_or(0);
        let apart = apart_of(bytes, before, (store().mapped)());
        LEDGER.apart.fetch_max(apart, Relaxed);
        note_resident(bytes);
    }
    let Some(probe) = PROBE.get() else {
        return;
    };
    let now = now_ms();
    let last = LEDGER.probed.load(Relaxed);
    let every = u64::try_from(PROBE_EVERY.as_millis()).unwrap_or(100);
    if now.saturating_sub(last) < every
        || LEDGER
            .probed
            .compare_exchange(last, now, Relaxed, Relaxed)
            .is_err()
    {
        return;
    }
    let reading = probe();
    if RESIDENT_PROBE.get().is_none() {
        note_resident(reading.resident.unwrap_or(0));
    }
    note_pressure(reading.pressure);
}

/// What is resident beside the big blocks, of `resident` bytes read between
/// two counts of what is mapped: the larger count is taken off, so a block
/// mapped or given back while the system was asked is never read as memory
/// beside them, which would stand for the rest of the process.
fn apart_of(resident: u64, before: u64, after: u64) -> u64 {
    resident.saturating_sub(before.max(after))
}

/// Takes in what the process holds resident, `bytes`, 0 when unknown, as
/// the probe reads it: what it holds beyond the grids and the blocks kept
/// is the most seen so far, and the store lets go of what no longer fits
/// beside it.
pub fn note_resident(bytes: u64) {
    RESIDENT.store(bytes, Relaxed);
    if bytes == 0 {
        return;
    }
    // Grids are counted as held before their pages are resident and until
    // after they are kept or given back, and kept blocks until after they
    // are handed out or unmapped, so what is resident beyond them is never
    // read as more than it is.
    let outside = bytes.saturating_sub(held());
    let before = LEDGER.outside.fetch_max(outside, Relaxed);
    if before < outside {
        // How far it rose since the last reading that raised it: it can
        // rise as far again before a reading sees it. The first reading
        // is where it starts from, not a rise.
        if before > 0 {
            LEDGER.rise.fetch_max(outside - before, Relaxed);
        }
        trim_to(room());
    }
}

/// The room grids have: the budget in force, less the most the process
/// was seen to hold resident beside them and the most that rose between
/// two readings, which it may rise by again before the next.
fn room() -> u64 {
    LEDGER
        .effective
        .load(Relaxed)
        .saturating_sub(LEDGER.outside.load(Relaxed))
        .saturating_sub(LEDGER.rise.load(Relaxed))
}

/// Whether what the process holds resident, at the last reading, is over
/// `bytes`.
fn resident_over(bytes: u64) -> bool {
    RESIDENT.load(Relaxed) > bytes
}

/// Takes in a reading of memory pressure: above normal, the budget in
/// force falls (to three quarters of what is held at a warning, to
/// nothing at a critical level) and the store lets go of what no longer
/// fits; normal for [`CALM`], it comes back.
pub fn note_pressure(pressure: Pressure) {
    let now = now_ms();
    let budget = LEDGER.budget.load(Relaxed);
    match pressure {
        Pressure::Normal => {
            let calm = u64::try_from(CALM.as_millis()).unwrap_or(3000);
            let since = now.saturating_sub(LEDGER.last_pressed.load(Relaxed));
            if since >= calm {
                LEDGER.effective.store(budget, Relaxed);
            }
        }
        Pressure::Warning | Pressure::Critical => {
            LEDGER.pressed.fetch_add(1, Relaxed);
            LEDGER.last_pressed.store(now.max(1), Relaxed);
            let lowered = match pressure {
                Pressure::Critical => 0,
                _ => (held() / 4 * 3).min(budget),
            };
            LEDGER.effective.fetch_min(lowered, Relaxed);
            trim_to(room());
        }
    }
}

/// What is held: grids alive and blocks the store keeps.
fn held() -> u64 {
    LEDGER.live.load(Relaxed) + (store().kept)()
}

fn note_peak() {
    let live = LEDGER.live.load(Relaxed);
    let total = live + (store().kept)();
    LEDGER.peak.fetch_max(total, Relaxed);
    let working = live.saturating_sub(LEDGER.kept.load(Relaxed));
    LEDGER.peak_working.fetch_max(working, Relaxed);
}

/// Lets kept blocks go until what is held fits in `bytes`, or the store
/// keeps none.
fn trim_to(bytes: u64) {
    let room = bytes.saturating_sub(LEDGER.live.load(Relaxed));
    let let_go = (store().trim)(room);
    LEDGER.trimmed.fetch_add(let_go, Relaxed);
}

/// The bytes of `capacity` pixels.
fn bytes_of(capacity: usize) -> u64 {
    capacity as u64 * PIXEL_BYTES
}

/// How many pixels a grid of `len` is made to hold: its size class's whole
/// bytes, which the allocator maps for it anyway, so it is counted at what
/// it holds; `len` where there are no classes.
fn fitted(len: usize) -> usize {
    let pixel = std::mem::size_of::<Pixel>();
    len.checked_mul(pixel)
        .map_or(len, |bytes| (store().bytes)(bytes) / pixel)
        .max(len)
}

/// Whether what is held is over the room grids have in the budget in
/// force, or what is resident over the budget itself. The store lets its
/// blocks go first, so this is true only when grids being worked and kept
/// drawings hold that room; a caller then lets kept drawings go, or waits.
pub fn over() -> bool {
    probe();
    let effective = LEDGER.effective.load(Relaxed);
    if held() <= room() && !resident_over(effective) {
        return false;
    }
    match resident_over(effective) {
        // Over by memory the budget does not count: kept blocks go first.
        true => trim_to(0),
        false => trim_to(room()),
    }
    held() > room() || resident_over(effective)
}

/// What the process held resident at the last reading, in bytes; `None`
/// when unknown.
pub fn resident() -> Option<u64> {
    probe();
    Some(RESIDENT.load(Relaxed)).filter(|&bytes| bytes > 0)
}

/// Notes that a frame waited to start because the budget was held.
pub fn note_held_back() {
    LEDGER.held_back.fetch_add(1, Relaxed);
    LEDGER.hits.fetch_add(1, Relaxed);
}

/// Notes that `frames` frames are being drawn at once.
pub fn note_frames_at_once(frames: u64) {
    LEDGER.frames_at_once.fetch_max(frames, Relaxed);
}

/// What the budget saw so far.
pub fn stats() -> MemoryStats {
    MemoryStats {
        budget: LEDGER.budget.load(Relaxed),
        effective: LEDGER.effective.load(Relaxed),
        peak: LEDGER.peak.load(Relaxed),
        peak_working: LEDGER.peak_working.load(Relaxed),
        hits: LEDGER.hits.load(Relaxed),
        evictions: LEDGER.evictions.load(Relaxed),
        made: LEDGER.made.load(Relaxed),
        trimmed_bytes: LEDGER.trimmed.load(Relaxed) + (store().gave_way)(),
        held_back: LEDGER.held_back.load(Relaxed),
        pressed: LEDGER.pressed.load(Relaxed),
        held: held(),
        outside: LEDGER.outside.load(Relaxed),
        rise: LEDGER.rise.load(Relaxed),
        frames_at_once: LEDGER.frames_at_once.load(Relaxed),
    }
}

/// A grid of `len` pixels, each the one `make` gives for its index,
/// counted as alive: made in one pass on every thread, so a block the
/// store hands out, dirty or poisoned, is written whole before anything
/// reads it. Past [`STORED_LEAST`] pixels it is asked for at its size
/// class's whole bytes, and kept blocks are let go if it takes what is
/// held past the room grids have.
pub(crate) fn grid(len: usize, make: impl Fn(usize) -> Pixel + Sync) -> Vec<Pixel> {
    counted(len, Vec::with_capacity, |grid| {
        crate::par::fill(grid, len, make)
    })
}

/// A grid of `len` transparent pixels, counted and asked for as [`grid`]
/// asks for one, from the allocator as zeroed memory: a fresh mapping is
/// the system's zero pages, never written, so pixels nothing draws on are
/// never faulted in; a block from the store is set to zero by the
/// allocator.
pub(crate) fn cleared(len: usize) -> Vec<Pixel> {
    let zeroed = |capacity| {
        let mut grid = vec![[0.0; 4]; capacity];
        grid.truncate(len);
        grid
    };
    counted(len, zeroed, |_| {})
}

/// A grid of a pixel for each of `from`, the one `make` gives for its
/// index and its pair, counted and made as [`grid`] makes one: for copies.
pub(crate) fn grid_from(
    from: &[Pixel],
    make: impl Fn(usize, &Pixel) -> Pixel + Sync,
) -> Vec<Pixel> {
    counted(from.len(), Vec::with_capacity, |grid| {
        crate::par::fill_from(grid, from, make)
    })
}

/// A grid of `len` pixels counted as alive: its block of `capacity`
/// pixels, as [`grid`] says, taken by `take`, and handed to `fill` to be
/// written whole, unless `take` wrote it.
fn counted(
    len: usize,
    take: impl FnOnce(usize) -> Vec<Pixel>,
    fill: impl FnOnce(&mut Vec<Pixel>),
) -> Vec<Pixel> {
    let big = len >= STORED_LEAST;
    if big {
        probe();
        LEDGER.made.fetch_add(1, Relaxed);
    }
    let capacity = fitted(len);
    // Counted as alive before its block is taken, so a block the store
    // hands out, resident already, is never held uncounted.
    count_made(bytes_of(capacity));
    let mut grid = take(capacity);
    // The allocator may give more than asked for: counted too, as it is
    // when the grid is let go.
    count_made(bytes_of(grid.capacity() - capacity));
    // Kept blocks go first, so the store never sits beside new grids past
    // the room grids have (degradation's first step). Let go after the
    // grid's block is taken, so a block of its class is handed out rather
    // than unmapped.
    if big && held() > room() {
        trim_to(room());
    }
    fill(&mut grid);
    note_peak();
    grid
}

thread_local! {
    /// The bytes of grids this thread made and has not let go since its
    /// frame started, and their most: a frame is drawn by its thread, which
    /// makes its grids even when other threads work its rows.
    static FRAME: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };

    /// The bytes of drawings this thread's frame keeps for later uses in
    /// the process's memory, and their most, since its frame started.
    static FRAME_KEPT: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

/// Starts counting the grids of a frame this thread draws, and ticks the
/// block store's clock, which lets go blocks no frame asked for in too
/// long.
pub fn frame_start() {
    FRAME.with(|frame| frame.set((0, 0)));
    FRAME_KEPT.with(|frame| frame.set((0, 0)));
    (store().tick)();
}

/// The most bytes of grids the frame this thread draws held at once,
/// since [`frame_start`], drawings it kept for later uses left out once
/// kept: what one frame works with, for deciding how many frames fit the
/// budget side by side.
pub fn frame_peak() -> u64 {
    FRAME.with(|frame| frame.get().1)
}

/// The most bytes of drawings the frame this thread draws kept for later
/// uses at once, in the process's memory, since [`frame_start`]: the share
/// it takes of what the budget lets every frame keep at once.
pub fn frame_kept_peak() -> u64 {
    FRAME_KEPT.with(|frame| frame.get().1)
}

/// Counts a grid made elsewhere, of `capacity` pixels, as alive.
pub(crate) fn made(capacity: usize) {
    count_made(bytes_of(capacity));
    note_peak();
}

/// Counts `bytes` of a grid as alive, without noting the peak, for a
/// caller that notes it once the grid is counted where it belongs.
fn count_made(bytes: u64) {
    LEDGER.live.fetch_add(bytes, Relaxed);
    FRAME.with(|frame| {
        let (live, peak) = frame.get();
        let live = live + bytes;
        frame.set((live, peak.max(live)));
    });
}

/// Takes back a grid no longer alive and frees it: the block store keeps
/// its block if the room grids leave has place for it ([`keep_room`]),
/// else the allocator gives it back to the system.
pub(crate) fn release(grid: Vec<Pixel>) {
    let bytes = bytes_of(grid.capacity());
    FRAME.with(|frame| {
        let (live, peak) = frame.get();
        frame.set((live.saturating_sub(bytes), peak));
    });
    // Counted as alive until the allocator has kept or unmapped it, so it
    // is never held uncounted, and as leaving, so the store may keep it in
    // the room it leaves.
    LEDGER.leaving.fetch_add(bytes, Relaxed);
    if grid.capacity() >= STORED_LEAST {
        probe();
        // Noted as the budget reached when the store has no room for it.
        let room = keep_room().saturating_sub((store().kept)());
        LEDGER.hits.fetch_add(u64::from(room < bytes), Relaxed);
    }
    drop(grid);
    LEDGER.live.fetch_sub(bytes, Relaxed);
    LEDGER.leaving.fetch_sub(bytes, Relaxed);
    note_peak();
}

/// Whether `bytes` more of drawings kept for later uses fit their share of
/// the room grids have: half of it. Kept drawings are what a frame would
/// otherwise draw again, at the cost of more working grids than they hold,
/// so they are bounded by their own share rather than let go whenever the
/// working grids pass the budget; memory pressure lowers the budget, and
/// so their share.
pub(crate) fn room_to_keep(bytes: u64) -> bool {
    probe();
    LEDGER.kept.load(Relaxed) + bytes <= room() / 2
}

/// Where a kept drawing's pixels are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum At {
    /// In the process's memory, in a grid.
    Host,
    /// In an accelerator's memory.
    Accelerator,
}

/// Counts `bytes` of drawings as kept for later uses, or no longer.
///
/// A drawing kept in the process's memory is the frame's working memory
/// while it is drawn, then a share the budget bounds on its own (half the
/// room grids have, for every frame at once): so it leaves the grids this
/// thread's frame counts as alive, and the allocator's count of the blocks
/// the thread holds, and the most the frame kept is counted apart
/// ([`frame_kept_peak`]). Taken back to be let go, it is counted again
/// without raising the frame's most, as it was counted there when made.
pub(crate) fn keep(bytes: u64, at: At, kept: bool) {
    match kept {
        true => LEDGER.kept.fetch_add(bytes, Relaxed),
        false => LEDGER.kept.fetch_sub(bytes, Relaxed),
    };
    if at == At::Host {
        let mapped = (store().bytes)(usize::try_from(bytes).unwrap_or(usize::MAX)) as u64;
        FRAME.with(|frame| {
            let (live, peak) = frame.get();
            let live = match kept {
                true => live.saturating_sub(mapped),
                false => live.saturating_add(mapped),
            };
            frame.set((live, peak));
        });
        FRAME_KEPT.with(|frame| {
            let (now, peak) = frame.get();
            let now = match kept {
                true => now.saturating_add(mapped),
                false => now.saturating_sub(mapped),
            };
            frame.set((now, peak.max(now)));
        });
        (store().shared)(mapped, kept);
    }
}

/// Whether `bytes` more of drawings kept from one frame to the next fit
/// their share of the room grids have, an eighth of it, beside every
/// other drawing kept ([`room_to_keep`]).
pub(crate) fn room_across(bytes: u64) -> bool {
    room_to_keep(bytes) && LEDGER.across.load(Relaxed) + bytes <= room() / 8
}

/// Counts `bytes` of drawings as kept from one frame to the next, or no
/// longer: they leave what this thread's frame holds, as [`keep`] says,
/// and are no part of what the frame kept ([`frame_kept_peak`]), since one
/// drawing serves every frame and goes when a frame needs its room
/// ([`let_go_across`]).
pub(crate) fn keep_across(bytes: u64, kept: bool) {
    let mapped = (store().bytes)(usize::try_from(bytes).unwrap_or(usize::MAX)) as u64;
    for count in [&LEDGER.kept, &LEDGER.across] {
        match kept {
            true => count.fetch_add(bytes, Relaxed),
            false => count.fetch_sub(bytes, Relaxed),
        };
    }
    FRAME.with(|frame| {
        let (live, peak) = frame.get();
        let live = match kept {
            true => live.saturating_sub(mapped),
            false => live.saturating_add(mapped),
        };
        frame.set((live, peak));
    });
    (store().shared)(mapped, kept);
}

/// The bytes of drawings kept from one frame to the next now.
pub fn kept_across() -> u64 {
    LEDGER.across.load(Relaxed)
}

/// Lets the drawings kept from one frame to the next go, for a frame that
/// needs their room to start; returns their bytes. Frames then draw them
/// again, with the same pixels.
pub fn let_go_across() -> u64 {
    crate::across::let_go()
}

/// The bytes of drawings kept for later uses now, by every frame.
pub fn kept_drawings() -> u64 {
    LEDGER.kept.load(Relaxed)
}

/// Notes a drawing that was not kept, or was let go, for the budget.
pub(crate) fn note_eviction() {
    LEDGER.evictions.fetch_add(1, Relaxed);
    LEDGER.hits.fetch_add(1, Relaxed);
}

#[cfg(test)]
#[path = "../tests/unit/memory.rs"]
mod tests;
