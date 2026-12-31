//! Drawings kept from one frame to the next ([D453], step 4 of [D90]).
//!
//! A layer that stands still under a costly effect, such as a card's
//! blurred shadow, draws the same pixels in every frame. What it draws is
//! known before it is drawn, by its identity ([`crate::identity`]) with
//! where and how it is drawn, so a frame asks here first and draws only
//! what no frame near it drew.
//!
//! - **What is kept.** Only what came again: a drawing asked for a second
//!   time within [`NEAR`] frames. The first time leaves its key alone, so a
//!   layer that moves costs a hash and never a copy.
//! - **How it is kept.** As floats, cut to the box it draws in, so a use of
//!   it gives the bits the drawing would, at the cost of that box.
//! - **How much is kept.** At most an eighth of the room the memory budget
//!   leaves ([`memory::room_across`]), and never room a frame needs: when a
//!   frame could start beside the others were these drawings gone, they go
//!   ([`let_go`]), and none is kept again for [`NEAR`] frames.
//!
//! None of it changes a pixel, only how often one is worked out.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
//! [D453]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D453-a-still-drawing-is-kept-from-one-frame-to-the-next.md

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::identity::Id;
use crate::memory;
use crate::pixels::{Pixel, PixelBox, Pixels, box_of, laid};

/// How many frames apart two uses of a drawing may be for it to be kept,
/// and how long one no frame asks for stays: two rounds of the frames a
/// large machine draws at once, as frames drawn side by side come in no
/// set order.
pub(crate) const NEAR: u64 = 64;

/// A drawing, cut to the box outside which it is clear, each pixel as a
/// canvas takes it ([`laid`]): what a layer's content gives once laid, on
/// anything, is the same laid from here.
#[derive(Debug)]
pub(crate) struct Cut {
    /// The size of the grid it was drawn on.
    size: (u16, u16),
    /// Where the box's top left px lies on that grid.
    corner: (usize, usize),
    /// The box's pixels.
    pixels: Pixels,
}

impl Cut {
    /// `pixels`, cut to `within`, the box they draw in ([`drawn_box`]).
    fn new(pixels: &Pixels, within: PixelBox) -> Cut {
        let [x0, y0, x1, y1] = within;
        let stride = usize::from(pixels.width());
        let wide = x1 - x0;
        let data = pixels.data();
        Cut {
            size: (pixels.width(), pixels.height()),
            corner: (x0, y0),
            // Both sides are within a grid's, which 16 bits hold.
            pixels: Pixels::made(wide as u16, (y1 - y0) as u16, |i| {
                laid(data[(y0 + i / wide) * stride + x0 + i % wide])
            }),
        }
    }

    /// The size of the grid it was drawn on.
    pub(crate) fn size(&self) -> (u16, u16) {
        self.size
    }

    /// Where on that grid it draws.
    pub(crate) fn within(&self) -> PixelBox {
        let (x0, y0) = self.corner;
        let (wide, high) = (self.pixels.width(), self.pixels.height());
        [x0, y0, x0 + usize::from(wide), y0 + usize::from(high)]
    }

    /// The pixels of that box, row by row.
    pub(crate) fn data(&self) -> &[Pixel] {
        self.pixels.data()
    }

    /// The whole drawing: the box where it was, clear round it.
    pub(crate) fn whole(&self) -> Pixels {
        let (width, height) = self.size;
        let within @ [x0, y0, x1, _] = self.within();
        let (stride, from) = (usize::from(width), self.data());
        Pixels::boxed(width, height, within, |i| {
            from[(i / stride - y0) * (x1 - x0) + i % stride - x0]
        })
    }

    /// Whether `pixels` give this drawing, bit for bit.
    pub(crate) fn is_of(&self, pixels: &Pixels) -> bool {
        let again = Cut::new(pixels, drawn_box(pixels));
        (self.size, self.corner) == (again.size, again.corner)
            && self.pixels.same_bits(&again.pixels)
    }

    /// The bytes it holds.
    fn bytes(&self) -> u64 {
        self.data().len() as u64 * memory::PIXEL_BYTES
    }
}

/// The box `pixels` draw in: outside it a canvas takes nothing from them.
fn drawn_box(pixels: &Pixels) -> PixelBox {
    box_of(pixels.data(), usize::from(pixels.width()), |p| {
        laid(*p) != [0.0; 4]
    })
}

/// A drawing kept, and the frame that used it last.
struct Kept {
    cut: Arc<Cut>,
    last: u64,
}

impl Kept {
    fn bytes(&self) -> u64 {
        self.cut.bytes()
    }
}

/// What the process keeps between frames.
#[derive(Default)]
struct Store {
    /// The frames started so far.
    now: u64,
    /// The drawings kept, by their keys.
    kept: HashMap<Id, Kept>,
    /// The frame each key was last asked for in, of those near.
    asked: HashMap<Id, u64>,
    /// The frame from which drawings are kept again after they were let go
    /// for a frame's sake.
    from: u64,
}

impl Store {
    /// Lets the drawings `gone` names go.
    fn drop_where(&mut self, gone: impl Fn(&Kept) -> bool) -> u64 {
        let mut bytes = 0;
        self.kept.retain(|_, kept| {
            let goes = gone(kept);
            if goes {
                bytes += kept.bytes();
                memory::keep_across(kept.bytes(), false);
            }
            !goes
        });
        bytes
    }
}

/// The process's store: every key holds all a drawing depends on, so
/// scenes drawn in one process share it safely.
static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);

/// The store, also after a thread panicked holding it: each change to it is
/// whole.
fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the store says of a drawing asked for.
#[derive(Debug)]
pub(crate) enum Found {
    /// It is kept: here it is.
    Kept(Arc<Cut>),
    /// It is not kept, and was asked for lately: worth keeping once drawn
    /// ([`keep`]).
    Again,
    /// Nothing near asked for it.
    New,
}

/// A frame starts: drawings no frame asked for in [`NEAR`] frames go, and
/// all of them when memory pressure left no room for what is kept.
pub(crate) fn frame_starts() {
    let mut store = store();
    store.now += 1;
    let now = store.now;
    store.asked.retain(|_, last| now - *last <= NEAR);
    store.drop_where(|kept| now - kept.last > NEAR);
    if !store.kept.is_empty() && !memory::room_across(0) {
        store.drop_where(|_| true);
        memory::note_eviction();
    }
}

/// Asks for the drawing whose key is `key`.
pub(crate) fn find(key: Id) -> Found {
    let mut store = store();
    let now = store.now;
    if let Some(kept) = store.kept.get_mut(&key) {
        kept.last = now;
        return Found::Kept(Arc::clone(&kept.cut));
    }
    let near = store.asked.insert(key, now).is_some();
    match near && now >= store.from {
        true => Found::Again,
        false => Found::New,
    }
}

/// Keeps `pixels`, the drawing whose key is `key`, if its share of the
/// budget has room for it.
pub(crate) fn keep(key: Id, pixels: &Pixels) {
    let within @ [x0, y0, x1, y1] = drawn_box(pixels);
    let bytes = ((x1 - x0) * (y1 - y0)) as u64 * memory::PIXEL_BYTES;
    // Asked before the copy is made, and again after, as other frames keep
    // theirs meanwhile.
    if store().kept.contains_key(&key) || !memory::room_across(bytes) {
        return;
    }
    let cut = Arc::new(Cut::new(pixels, within));
    let mut store = store();
    if store.kept.contains_key(&key) || !memory::room_across(bytes) {
        return;
    }
    memory::keep_across(bytes, true);
    let kept = Kept {
        cut,
        last: store.now,
    };
    store.kept.insert(key, kept);
}

/// Lets every drawing kept between frames go, so a frame can start beside
/// others in their room; none is kept for [`NEAR`] frames after. Returns
/// the bytes let go.
pub(crate) fn let_go() -> u64 {
    let mut store = store();
    store.from = store.now + NEAR;
    let bytes = store.drop_where(|_| true);
    if bytes > 0 {
        memory::note_eviction();
    }
    bytes
}

/// Forgets everything, at the end of a job.
pub(crate) fn settle() {
    let mut store = store();
    store.drop_where(|_| true);
    store.asked.clear();
    store.from = 0;
}

#[cfg(test)]
#[path = "../tests/unit/across.rs"]
mod tests;
