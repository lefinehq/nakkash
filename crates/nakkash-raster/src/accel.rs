//! What the painter may hand to an accelerator: the float canvas's work
//! (laying layers by their blend modes, mixing, cutting, moving) and the
//! effects it has kernels for, on pixels it holds in its own memory
//! ([D74]).
//!
//! The CPU code in this crate is the reference, and it stays the only code
//! that draws unless a caller passes an [`Accelerator`] to
//! [`render_on`](crate::render_on). Paths, glyphs and pictures are always
//! drawn by the rasteriser on the CPU; an accelerator only takes what the
//! float canvas does with their pixels. The painter's pixels are a
//! [`Surface`]: on the CPU or in the accelerator, wherever they were last
//! changed. A painter handed an accelerator keeps its float canvas there
//! from the start, and what the rasteriser drew goes there as its bytes, so
//! laying, mixing, cutting and the effects with kernels run there one after
//! another without a copy between them. A step without a kernel brings its
//! pixels back and runs on the CPU, so an effect without one costs a copy
//! each way and nothing else; the frame itself comes back once, at the end,
//! as the bytes it is written in.
//!
//! An accelerator may record the work it is handed and run it later, so a
//! frame whose pixels never come back before its end is one hand-over:
//! nothing but reading pixels back waits for it.
//!
//! [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use nakkash_format::Result;
use vello_cpu::kurbo::{Affine, Rect};

use crate::across::Cut;
use crate::blend::BlendMode;
use crate::effect::{Drawing, Effect, Input, Space};
use crate::homography::Homography;
use crate::list::MatteMode;
use crate::mask::{MaskCoverage, combine_on_cpu};
use crate::par;
use crate::pixels::Pixels;
use crate::projected::{self, Buffer, Landing};
use crate::shade::{self, Lighting};

/// A frame-sized grid of premultiplied RGBA float pixels held in an
/// accelerator's memory. What it holds is the accelerator's own type; the
/// painter only moves it between calls.
pub struct Resident {
    width: u16,
    height: u16,
    held: Box<dyn Any + Send + Sync>,
}

impl Resident {
    /// `width` by `height` pixels the accelerator holds as `held`.
    pub fn new(width: u16, height: u16, held: Box<dyn Any + Send + Sync>) -> Resident {
        Resident {
            width,
            height,
            held,
        }
    }

    /// Its width in pixels.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Its height in pixels.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// What the accelerator holds, if it is a `T`.
    pub fn held<T: 'static>(&self) -> Option<&T> {
        self.held.downcast_ref()
    }

    /// What the accelerator holds, to change, if it is a `T`.
    pub fn held_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.held.downcast_mut()
    }
}

impl fmt::Debug for Resident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resident")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// One factor of how much of a source is laid or mixed at each pixel.
#[derive(Debug, Clone, Copy)]
pub enum Share<'a> {
    /// One value per pixel, row by row, worked out on the CPU: a clip's or
    /// masks' coverage, or a matte read there.
    Values(&'a [f32]),
    /// The alpha of pixels held in the accelerator: where a filter layer's
    /// children draw.
    Alpha(&'a Resident),
    /// A matte read from pixels held in the accelerator, by its mode, as
    /// the painter reads one on the CPU.
    Matte(&'a Resident, MatteMode),
}

/// How much of a source is laid or mixed at each pixel: `opacity` times
/// each share in turn, the product kept within 0 to 1.
#[derive(Debug, Clone, Default)]
pub struct Amount<'a> {
    /// The constant factor.
    pub opacity: f32,
    /// The factors that change from pixel to pixel, multiplied in order.
    pub shares: Vec<Share<'a>>,
}

impl<'a> Amount<'a> {
    /// `opacity` everywhere.
    pub fn constant(opacity: f32) -> Amount<'a> {
        Amount {
            opacity,
            shares: Vec::new(),
        }
    }

    /// This amount, also multiplied by `share`.
    pub fn and(mut self, share: Share<'a>) -> Amount<'a> {
        self.shares.push(share);
        self
    }

    /// This amount, also multiplied by `values` when there are any.
    pub fn and_values(self, values: Option<&'a [f32]>) -> Amount<'a> {
        match values {
            Some(values) => self.and(Share::Values(values)),
            None => self,
        }
    }

    /// Whether every share is worked out on the CPU, so the amount can be
    /// read there pixel by pixel.
    fn on_cpu(&self) -> bool {
        self.shares.iter().all(|s| matches!(s, Share::Values(_)))
    }

    /// The amount at pixel `i`, when every share is on the CPU: the
    /// product in the order the shares stand, which is the order the
    /// painter has always multiplied them in.
    fn at(&self, i: usize) -> f32 {
        self.shares
            .iter()
            .fold(self.opacity, |k, share| match share {
                Share::Values(values) => k * values[i],
                Share::Alpha(_) | Share::Matte(..) => unreachable!("an amount read on the CPU"),
            })
    }
}

/// A projected layer's buffer, as it was drawn, for
/// [`Accelerator::project`] to lay.
#[derive(Debug, Clone, Copy)]
pub enum Texels<'a> {
    /// As the rasteriser drew it: premultiplied RGBA at 8 bits a channel,
    /// row by row, `width` by `height` px.
    Bytes {
        /// The bytes.
        rgba: &'a [u8],
        /// Its width in px.
        width: u16,
        /// Its height in px.
        height: u16,
    },
    /// Float pixels on the CPU.
    Floats(&'a Pixels),
    /// Float pixels held in the accelerator.
    Held(&'a Resident),
    /// Float pixels held in the accelerator that are whole 8-bit levels,
    /// premultiplied: a buffer the rasteriser drew in 8 bits, shaded and
    /// rounded back ([`Accelerator::shade`]). Laid as its bytes would be,
    /// its halved copies' means rounded to 8 bits.
    Levels(&'a Resident),
}

/// What an accelerator did over a render, for the caller to report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    /// Effects run by a kernel of the accelerator, by name, with how many
    /// times each ran.
    pub accelerated: Vec<(String, u64)>,
    /// Effects run on the CPU because the accelerator has no kernel for
    /// them, by name, with how many times each ran there.
    pub fell_back: Vec<(String, u64)>,
    /// Painter operations other than effects that ran in the accelerator:
    /// lays, mixes, cuts and moves.
    pub operations: u64,
    /// Pixel grids copied into the accelerator, and their bytes.
    pub uploads: (u64, u64),
    /// Pixel grids copied back to the CPU, and their bytes.
    pub downloads: (u64, u64),
    /// Times the work recorded so far was handed to the accelerator to
    /// run: once a frame when nothing comes back to the CPU before its end.
    pub submissions: u64,
    /// The most bytes of grids and buffers it held in its memory at once,
    /// in use or kept for reuse.
    pub peak_bytes: u64,
    /// Errors it reported, such as memory it could not give ([D182]).
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    pub faults: u64,
    /// The first of them, in its words.
    pub first_fault: Option<String>,
    /// Frames drawn again on the CPU because it reported an error while
    /// they were drawn ([D182]).
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    pub redrawn: u64,
}

/// What an accelerator holds in its own memory, in bytes, against the
/// budget frames are admitted within there ([D181]).
///
/// [D181]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D181-gpu-memory-is-held-within-a-device-budget.md
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceHeld {
    /// Grids and buffers held now, in use or kept for reuse.
    pub held: u64,
    /// Of them, those kept for reuse, which it can let go at once
    /// ([`Accelerator::trim`]).
    pub idle: u64,
    /// The most it held at once.
    pub peak: u64,
    /// The most frames drawn at once may have it hold.
    pub budget: u64,
}

/// Something that does the float canvas's work in its own memory, such as
/// a GPU ([D74]). Every method may fail, for example when the device is
/// lost; the render then fails with that diagnostic.
///
/// [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md
pub trait Accelerator: Send + Sync {
    /// What it holds in its own memory now, when it counts it: frames are
    /// then drawn beside each other only while what they held there fits
    /// its budget ([D181]). By default, `None`: not counted.
    ///
    /// [D181]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D181-gpu-memory-is-held-within-a-device-budget.md
    fn held(&self) -> Option<DeviceHeld> {
        None
    }

    /// Lets what it keeps for reuse go, down to `keep` bytes. By default,
    /// nothing.
    fn trim(&self, keep: u64) {
        let _ = keep;
    }

    /// Starts counting, on this thread, what a frame holds in its memory.
    /// By default, nothing.
    fn frame_start(&self) {}

    /// The most bytes this thread held in its memory at once since
    /// [`Accelerator::frame_start`]. By default, 0.
    fn frame_peak(&self) -> u64 {
        0
    }

    /// How many errors it reported so far, such as memory it could not
    /// give. A frame during which the count moved may hold lost work: the
    /// engine draws it again on the CPU ([D182]). By default, 0.
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    fn faults(&self) -> u64 {
        0
    }

    /// Counts a frame drawn again on the CPU after an error ([D182]). By
    /// default, nothing.
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    fn redrawn(&self) {}

    /// Whether it can hold a `width` by `height` grid. A painter of a grid
    /// it cannot hold draws on the CPU.
    fn holds(&self, width: u16, height: u16) -> bool;

    /// `pixels`, copied into its memory.
    ///
    /// # Errors
    /// When the copy fails.
    fn upload(&self, pixels: &Pixels) -> Result<Resident>;

    /// What the rasteriser drew, premultiplied RGBA at 8 bits a channel
    /// row by row, copied into its memory as floats from 0 to 1.
    ///
    /// # Errors
    /// When the copy fails.
    fn upload_bytes(&self, rgba: &[u8], width: u16, height: u16) -> Result<Resident>;

    /// `width` by `height` transparent pixels in its memory.
    ///
    /// # Errors
    /// When it cannot hold them.
    fn transparent(&self, width: u16, height: u16) -> Result<Resident>;

    /// A copy of `pixels`, in its memory.
    ///
    /// # Errors
    /// When it cannot hold them.
    fn duplicate(&self, pixels: &Resident) -> Result<Resident>;

    /// `pixels`, copied back to the CPU.
    ///
    /// # Errors
    /// When the copy fails.
    fn download(&self, pixels: &Resident) -> Result<Pixels>;

    /// `pixels`, copied back to the CPU as a frame is written: straight
    /// RGBA at 8 bits a channel, row by row, each channel rounded as the
    /// CPU rounds a frame's. By default, [`Accelerator::download`] and the
    /// CPU's rounding.
    ///
    /// # Errors
    /// When the copy fails.
    fn download_rgba8(&self, pixels: &Resident) -> Result<Vec<u8>> {
        Ok(self.download(pixels)?.to_rgba8())
    }

    /// Lays `source` on `canvas` by `mode`, each source pixel first scaled
    /// by `amount`, as [`Pixels::lay`] does.
    ///
    /// # Errors
    /// When the work fails.
    fn lay(
        &self,
        canvas: &mut Resident,
        source: &Resident,
        mode: BlendMode,
        amount: &Amount<'_>,
    ) -> Result<()>;

    /// Moves each pixel of `pixels` towards `other`'s by `amount`, as
    /// [`Pixels::mix`] does.
    ///
    /// # Errors
    /// When the work fails.
    fn mix(&self, pixels: &mut Resident, other: &Resident, amount: &Amount<'_>) -> Result<()>;

    /// Multiplies every channel of each pixel by `kept`, one value a
    /// pixel: what masks and clips leave of a layer.
    ///
    /// # Errors
    /// When the work fails.
    fn cut(&self, pixels: &mut Resident, kept: &[f32]) -> Result<()>;

    /// Multiplies every channel of each pixel of `pixels` by the alpha of
    /// `kept`'s: masks' coverage the accelerator worked out
    /// ([`Accelerator::mask`]). By default, the coverage copied back and
    /// [`Accelerator::cut`].
    ///
    /// # Errors
    /// When the work fails.
    fn cut_by(&self, pixels: &mut Resident, kept: &Resident) -> Result<()> {
        let kept: Vec<f32> = self.download(kept)?.data().iter().map(|p| p[3]).collect();
        self.cut(pixels, &kept)
    }

    /// A layer's masks' coverage, `width` by `height`, after one more mask
    /// the rasteriser drew: `kept`, the coverage so far, or `start`
    /// everywhere when it is the first, combined with `mask` as
    /// [`combine_on_cpu`] does. Every channel of a pixel holds its
    /// coverage. By default, on the CPU, copied in.
    ///
    /// # Errors
    /// When the work fails.
    fn mask(
        &self,
        kept: Option<Resident>,
        start: f32,
        mask: &MaskCoverage<'_>,
        width: u16,
        height: u16,
    ) -> Result<Resident> {
        let mut values = match kept {
            Some(kept) => self.download(&kept)?.data().iter().map(|p| p[3]).collect(),
            None => vec![start; usize::from(width) * usize::from(height)],
        };
        combine_on_cpu(&mut values, mask, width, height);
        let mut pixels = Pixels::transparent(width, height);
        par::each_with(pixels.data_mut(), &values, |_, p, &k| *p = [k; 4]);
        self.upload(&pixels)
    }

    /// `pixels` moved by `transform`, in pixels of the grid, as
    /// [`Pixels::transformed`] gives.
    ///
    /// # Errors
    /// When the work fails.
    fn transformed(&self, pixels: &Resident, transform: Affine) -> Result<Resident>;

    /// A `width` by `height` grid of what a projected layer's `buffer`
    /// lays on it ([D58]): each px of the grid seen through each of
    /// `landings` onto the buffer, sampled by its footprint from the
    /// buffer's halved copies, adding `share` of it. By default, on the
    /// CPU, copied in.
    ///
    /// # Errors
    /// When the work fails.
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    fn project(
        &self,
        buffer: Texels<'_>,
        landings: &[Landing],
        share: f32,
        width: u16,
        height: u16,
    ) -> Result<Resident> {
        project_on_cpu(self, buffer, landings, share, width, height)
    }

    /// Shades `pixels`, a plane's buffer whose px `local` maps the layer's
    /// own coordinates to, by `lighting` ([D159]), as the CPU shades one
    /// ([D162]); with `bytes`, each channel then rounded to 8 bits and
    /// widened back, as a buffer the rasteriser drew in 8 bits is after
    /// it is shaded. By default, on the CPU, copied each way.
    ///
    /// # Errors
    /// When the work fails.
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    /// [D162]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D162-lights-shade-a-plane-on-the-gpu-where-its-buffer-is.md
    fn shade(
        &self,
        pixels: &mut Resident,
        lighting: &Lighting,
        local: Affine,
        bytes: bool,
    ) -> Result<()> {
        shade_on_cpu(self, pixels, lighting, local, bytes)
    }

    /// Whether it has a kernel for `effect` with its values. An effect
    /// without one runs on the CPU.
    fn runs(&self, effect: &Effect) -> bool;

    /// Runs `effect` on `pixels` in `space`, as [`Effect::apply`] does;
    /// only called when [`Accelerator::runs`] says it can.
    ///
    /// # Errors
    /// When the work fails.
    fn effect(&self, pixels: &mut Resident, effect: &Effect, space: &Space) -> Result<()>;

    /// Notes that `effect` ran on the CPU for want of a kernel.
    fn fell_back(&self, effect: &Effect);

    /// What it did so far.
    fn tally(&self) -> Tally;
}

impl fmt::Debug for dyn Accelerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Accelerator")
    }
}

/// What [`Accelerator::shade`] does, worked out on the CPU and copied each
/// way: the reference, and what an accelerator does for a lighting its
/// kernel does not have ([`ShadePlan::says`](shade::ShadePlan::says)).
///
/// # Errors
/// When a copy fails.
pub fn shade_on_cpu(
    accel: &(impl Accelerator + ?Sized),
    pixels: &mut Resident,
    lighting: &Lighting,
    local: Affine,
    bytes: bool,
) -> Result<()> {
    let mut on_cpu = accel.download(pixels)?;
    match bytes {
        true => shade::shade_levels(&mut on_cpu, lighting, local),
        false => shade::shade_pixels(&mut on_cpu, lighting, local),
    }
    *pixels = accel.upload(&on_cpu)?;
    Ok(())
}

/// What [`Accelerator::project`] gives, worked out on the CPU and copied
/// into `accel`: the reference, and what an accelerator does for a buffer
/// it cannot hold.
///
/// # Errors
/// When a copy fails.
pub fn project_on_cpu(
    accel: &(impl Accelerator + ?Sized),
    buffer: Texels<'_>,
    landings: &[Landing],
    share: f32,
    width: u16,
    height: u16,
) -> Result<Resident> {
    let downloaded;
    let downloaded_bytes;
    let buffer = match buffer {
        Texels::Bytes {
            rgba,
            width,
            height,
        } => Buffer::Bytes(rgba, width, height),
        Texels::Floats(pixels) => Buffer::Floats(pixels),
        Texels::Held(held) => {
            downloaded = accel.download(held)?;
            Buffer::Floats(&downloaded)
        }
        Texels::Levels(held) => {
            downloaded_bytes = accel.download(held)?.to_pixmap();
            Buffer::Bytes(
                downloaded_bytes.data_as_u8_slice(),
                downloaded_bytes.width(),
                downloaded_bytes.height(),
            )
        }
    };
    accel.upload(&projected::lay(buffer, landings, share, width, height))
}

/// A layer's or a canvas's pixels while the painter works on them: on the
/// CPU, or held in an accelerator.
#[derive(Debug)]
pub(crate) enum Surface {
    /// On the CPU.
    Cpu(Pixels),
    /// A drawing kept from one frame to the next, on the CPU, cut to the
    /// box it draws in; made whole once it is changed.
    Kept(Arc<Cut>),
    /// In the accelerator.
    Held(Resident),
}

impl Surface {
    /// The size of the grid.
    fn size(&self) -> (u16, u16) {
        match self {
            Surface::Cpu(pixels) => (pixels.width(), pixels.height()),
            Surface::Held(held) => (held.width(), held.height()),
            Surface::Kept(cut) => cut.size(),
        }
    }

    /// The bytes its pixels take, on the CPU or in the accelerator.
    pub(crate) fn bytes(&self) -> u64 {
        let (width, height) = self.size();
        u64::from(width) * u64::from(height) * crate::memory::PIXEL_BYTES
    }

    /// Where its pixels are: in the process's memory or the accelerator's.
    pub(crate) fn at(&self) -> crate::memory::At {
        match self {
            Surface::Cpu(_) | Surface::Kept(_) => crate::memory::At::Host,
            Surface::Held(_) => crate::memory::At::Accelerator,
        }
    }

    /// Whether the pixels are in the accelerator.
    pub(crate) fn is_held(&self) -> bool {
        matches!(self, Surface::Held(_))
    }

    /// The pixels on the CPU, brought back from `accel` if they are there.
    pub(crate) fn into_pixels(self, accel: Option<&dyn Accelerator>) -> Result<Pixels> {
        match self {
            Surface::Cpu(pixels) => Ok(pixels),
            Surface::Held(held) => held_by(accel).download(&held),
            Surface::Kept(cut) => Ok(cut.whole()),
        }
    }

    /// The pixels on the CPU, to read or change in place, brought back
    /// from `accel` first if they are there.
    pub(crate) fn pixels_mut(&mut self, accel: Option<&dyn Accelerator>) -> Result<&mut Pixels> {
        match self {
            Surface::Cpu(_) => {}
            Surface::Held(held) => *self = Surface::Cpu(held_by(accel).download(held)?),
            Surface::Kept(cut) => *self = Surface::Cpu(cut.whole()),
        }
        match self {
            Surface::Cpu(pixels) => Ok(pixels),
            Surface::Held(_) | Surface::Kept(_) => unreachable!("brought back above"),
        }
    }

    /// The pixels in `accel`, copied there first if they are on the CPU.
    pub(crate) fn held_mut(&mut self, accel: &dyn Accelerator) -> Result<&mut Resident> {
        match self {
            Surface::Held(_) => {}
            Surface::Cpu(pixels) => *self = Surface::Held(accel.upload(pixels)?),
            Surface::Kept(cut) => *self = Surface::Held(accel.upload(&cut.whole())?),
        }
        match self {
            Surface::Held(held) => Ok(held),
            Surface::Cpu(_) | Surface::Kept(_) => unreachable!("copied above"),
        }
    }

    /// A copy, where these pixels are.
    pub(crate) fn duplicate(&self, accel: Option<&dyn Accelerator>) -> Result<Surface> {
        match self {
            Surface::Cpu(pixels) => Ok(Surface::Cpu(pixels.clone())),
            Surface::Held(held) => Ok(Surface::Held(held_by(accel).duplicate(held)?)),
            Surface::Kept(cut) => Ok(Surface::Kept(Arc::clone(cut))),
        }
    }

    /// The tight bounding box of pixels with positive alpha, mapped into the
    /// coordinates `transform` maps to the grid, or `None` when every pixel
    /// is transparent or `transform` is singular.
    pub(crate) fn ink_bounds(
        &mut self,
        transform: Affine,
        accel: Option<&dyn Accelerator>,
    ) -> Result<Option<Rect>> {
        let back = transform.inverse();
        if !back.as_coeffs().iter().all(|c| c.is_finite()) {
            return Ok(None);
        }
        let Some(grid) = self.pixels_mut(accel)?.ink_bounds() else {
            return Ok(None);
        };
        Ok(Some(back.transform_rect_bbox(grid)))
    }

    /// A shared drawing snapshot of these pixels, where they are.
    pub(crate) fn to_drawing(&self, accel: Option<&dyn Accelerator>) -> Result<Drawing> {
        match self.duplicate(accel)? {
            Surface::Cpu(pixels) => Ok(Drawing::Cpu(pixels)),
            Surface::Held(held) => Ok(Drawing::Held(Arc::new(held))),
            Surface::Kept(cut) => Ok(Drawing::Cpu(cut.whole())),
        }
    }

    /// Lays `source` on these pixels by `mode`, scaled by `amount`: in the
    /// accelerator when either is there or `amount` reads pixels that are,
    /// and on the CPU otherwise.
    pub(crate) fn lay(
        &mut self,
        source: &Surface,
        mode: BlendMode,
        amount: &Amount<'_>,
        accel: Option<&dyn Accelerator>,
    ) -> Result<()> {
        match (
            accel,
            self.is_held() || source.is_held() || !amount.on_cpu(),
        ) {
            (Some(accel), true) => {
                let uploaded;
                let source = match source {
                    Surface::Held(held) => held,
                    Surface::Cpu(pixels) => {
                        uploaded = accel.upload(pixels)?;
                        &uploaded
                    }
                    Surface::Kept(cut) => {
                        uploaded = accel.upload(&cut.whole())?;
                        &uploaded
                    }
                };
                accel.lay(self.held_mut(accel)?, source, mode, amount)
            }
            _ => {
                let below = self.pixels_mut(accel)?;
                match source {
                    Surface::Cpu(pixels) => below.lay(pixels, mode, |i| amount.at(i)),
                    Surface::Kept(cut) => below.lay_cut(cut, mode, |i| amount.at(i)),
                    Surface::Held(_) => unreachable!("held pixels come with an accelerator"),
                }
                Ok(())
            }
        }
    }

    /// Moves each pixel towards `other`'s by `amount`, where they are.
    pub(crate) fn mix(
        &mut self,
        other: &Surface,
        amount: &Amount<'_>,
        accel: Option<&dyn Accelerator>,
    ) -> Result<()> {
        match (accel, self.is_held() || other.is_held() || !amount.on_cpu()) {
            (Some(accel), true) => {
                let uploaded;
                let other = match other {
                    Surface::Held(held) => held,
                    Surface::Cpu(pixels) => {
                        uploaded = accel.upload(pixels)?;
                        &uploaded
                    }
                    Surface::Kept(cut) => {
                        uploaded = accel.upload(&cut.whole())?;
                        &uploaded
                    }
                };
                accel.mix(self.held_mut(accel)?, other, amount)
            }
            _ => {
                let whole;
                let other = match other {
                    Surface::Cpu(pixels) => pixels,
                    Surface::Kept(cut) => {
                        whole = cut.whole();
                        &whole
                    }
                    Surface::Held(_) => unreachable!("held pixels come with an accelerator"),
                };
                self.pixels_mut(accel)?.mix(other, |i| amount.at(i));
                Ok(())
            }
        }
    }

    /// Multiplies each pixel by the alpha of `kept`, masks' coverage the
    /// accelerator holds.
    pub(crate) fn cut_by(&mut self, kept: &Resident, accel: &dyn Accelerator) -> Result<()> {
        match self {
            Surface::Held(held) => accel.cut_by(held, kept),
            Surface::Cpu(_) | Surface::Kept(_) => {
                let kept: Vec<f32> = accel.download(kept)?.data().iter().map(|p| p[3]).collect();
                self.cut(&kept, Some(accel))
            }
        }
    }

    /// Multiplies each pixel by `kept`, where the pixels are.
    pub(crate) fn cut(&mut self, kept: &[f32], accel: Option<&dyn Accelerator>) -> Result<()> {
        match (self, accel) {
            (Surface::Held(held), Some(accel)) => accel.cut(held, kept),
            (surface, accel) => {
                par::each_with(
                    surface.pixels_mut(accel)?.data_mut(),
                    kept,
                    |_, pixel, &kept| {
                        *pixel = pixel.map(|c| c * kept);
                    },
                );
                Ok(())
            }
        }
    }

    /// These pixels laid on their own grid through each of `maps`, from
    /// px of the grid to px of the grid, each adding an equal share:
    /// sampled by footprint from their halved copies, in the accelerator
    /// when they are held there ([`Accelerator::project`]), else on the
    /// CPU. No maps lay nothing.
    pub(crate) fn warped(
        &self,
        maps: &[Homography],
        accel: Option<&dyn Accelerator>,
    ) -> Result<Surface> {
        let share = 1.0 / maps.len().max(1) as f32;
        match self {
            Surface::Held(held) => {
                let accel = held_by(accel);
                let (width, height) = (held.width(), held.height());
                let landings = projected::warp_landings(None, maps, width, height);
                accel
                    .project(Texels::Held(held), &landings, share, width, height)
                    .map(Surface::Held)
            }
            Surface::Cpu(pixels) => Ok(Surface::Cpu(projected::warp(pixels, maps, share))),
            Surface::Kept(cut) => {
                let whole = cut.whole();
                Ok(Surface::Cpu(projected::warp(&whole, maps, share)))
            }
        }
    }

    /// Runs `effect` on these pixels in `space`: with the accelerator's
    /// kernel when it has one, moving the pixels there, or else on the
    /// CPU, bringing them back. A corner pin lays them through its map on
    /// their grid where they are ([`Surface::warped`]).
    pub(crate) fn effect(
        &mut self,
        effect: &Effect,
        space: &Space,
        accel: Option<&dyn Accelerator>,
    ) -> Result<()> {
        if effect.pins() {
            let (width, height) = self.size();
            let maps: Vec<Homography> = effect
                .pin_on_grid(space, width, height)
                .into_iter()
                .collect();
            *self = self.warped(&maps, accel)?;
            return Ok(());
        }
        let Some(accel) = accel else {
            effect.apply(self.pixels_mut(None)?, space);
            return Ok(());
        };
        if accel.runs(effect) {
            return accel.effect(self.held_mut(accel)?, effect, space);
        }
        accel.fell_back(effect);
        // What it reads (input or pre-effect original) comes back to the CPU with it.
        let brought;
        let bring_input = match &space.input {
            Some(Input {
                drawn: Drawing::Held(held),
                bounds,
                origin,
                on,
            }) => Some(Input {
                drawn: Drawing::Cpu(accel.download(held)?),
                bounds: *bounds,
                origin: *origin,
                on: *on,
            }),
            _ => None,
        };
        let bring_original = match &space.original {
            Some(Drawing::Held(held)) => Some(Drawing::Cpu(accel.download(held)?)),
            _ => None,
        };
        let space = match (bring_input, bring_original) {
            (None, None) => space,
            (input, original) => {
                brought = Space {
                    input: input.or_else(|| space.input.clone()),
                    original: original.or_else(|| space.original.clone()),
                    ..space.clone()
                };
                &brought
            }
        };
        effect.apply(self.pixels_mut(Some(accel))?, space);
        Ok(())
    }
}

/// The accelerator that holds pixels the painter has in one.
pub(crate) fn held_by(accel: Option<&dyn Accelerator>) -> &dyn Accelerator {
    accel.expect("held pixels come with the accelerator that holds them")
}

#[cfg(test)]
#[path = "../tests/unit/accel.rs"]
mod tests;
