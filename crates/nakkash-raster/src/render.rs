//! Draws a [`Frame`] into an [`Image`] with `vello_cpu`: one render context
//! per call and no state kept between calls, so frames can be drawn on many
//! threads at once.

use nakkash_format::{Diagnostic, Kind, Place, Result};
use std::sync::Arc;
use vello_cpu::kurbo::{Affine, Point, Rect, Shape};

use vello_cpu::peniko::{ImageAlphaType, ImageQuality, ImageSampler};
use vello_cpu::{
    ImageSource, Level, Mask, Pixmap, RasterizerSettings, RenderContext, RenderMode,
    RenderSettings, Resources, TargetInit,
};

use crate::accel::{Accelerator, Amount, Share, Surface, Texels, held_by};
use crate::across::{self, Found};
use crate::blend::BlendMode;
use crate::crossing;
use crate::echo::{EchoOperator, EchoSample};
use crate::effect::{Drawing, Effect, EffectContext, Input, Move, ParamValue, Reach, Space};
use crate::fine;
use crate::glyph;
use crate::homography::Homography;
use crate::identity::{Hasher, Id};
use crate::image::Image;
use crate::list::{
    Blending, Clip, Finish, Frame, GlyphDraw, ImageDraw, Layer, LayerMask, MaskMode, Matte,
    MatteMode, Node, PathDraw, Projection,
};
use crate::par;
use crate::pixels::Pixels;
use crate::projected::{self, Buffer, Density, Extent, Filter, Landing, Plan};
use crate::reads::Reads;
use crate::screen::{self, Laid, Screen};
use crate::shade::{self, Lighting};
use crate::style::{Color, DrawStyle, StrokeStyle, WidthSpace};

/// How the rasteriser computes colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    /// 32-bit float per channel while compositing: no banding from repeated
    /// blending. Pixels effects make stay floats to the end of the frame:
    /// filter layers, compositions, mattes and planes read them, and they
    /// are laid on a float canvas, rounded to 8 bits once. A layer shrunk
    /// by what holds it, whose effects read only a few px where it lands,
    /// is drawn at its own size and laid down ([D76]). For delivered
    /// frames and golden images.
    ///
    /// [D76]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D076-a-composition-is-drawn-at-the-size-it-lands-at.md
    #[default]
    Precise,
    /// 8- and 16-bit integers while compositing: faster, for previews.
    /// Magnified uncollapsed compositions ([D122], [D393]) and shrunk layers
    /// whose effects read only a few px where they land ([D76], [D505]) are
    /// still drawn on a buffer of their own and resampled so previews match
    /// `Precise`.
    ///
    /// [D76]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D076-a-composition-is-drawn-at-the-size-it-lands-at.md
    /// [D122]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md
    /// [D393]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D393-magnified-uncollapsed-compositions-resample-at-fast.md
    /// [D505]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D505-shrunk-fine-reach-layers-draw-whole-at-fast.md
    Fast,
}

/// Which instruction set the rasteriser uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Simd {
    /// The fastest the processor has. Frames are identical on one kind of
    /// processor, and may differ in the last bit between kinds ([D12]).
    ///
    /// [D12]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D012-what-repeatable-means.md
    #[default]
    Native,
    /// Plain scalar code: slower, and the same bits on every processor, so
    /// golden images compare exactly across machines.
    Portable,
}

/// How [`render_with`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderOptions {
    /// How colours are computed.
    pub quality: Quality,
    /// Which instruction set is used.
    pub simd: Simd,
    /// Whether the float canvas is rounded to 8 bits through an ordered
    /// dither (a 4 by 4 Bayer matrix, half a level either way), which
    /// breaks the steps a dim gradient bands into. Off by default: it
    /// changes every frame drawn through the float canvas by up to a level.
    pub dither: bool,
}

impl RenderOptions {
    /// Precise and portable: what golden images are drawn with.
    pub const GOLDEN: RenderOptions = RenderOptions {
        quality: Quality::Precise,
        simd: Simd::Portable,
        dither: false,
    };

    fn level(self) -> Level {
        match self.simd {
            Simd::Native => Level::try_detect().unwrap_or(Level::baseline()),
            Simd::Portable => Level::fallback(),
        }
    }

    fn mode(self) -> RenderMode {
        match self.quality {
            Quality::Precise => RenderMode::OptimizeQuality,
            Quality::Fast => RenderMode::OptimizeSpeed,
        }
    }
}

/// The instruction set [`Simd::Native`] draws with on this processor, by a
/// stable lowercase name: `neon`, `sse2`, `sse4.2`, `avx2`, `avx512`,
/// `simd128` or `fallback`. Frames drawn natively may differ in the last
/// bit between levels ([D12]), so a record of them is kept per level.
///
/// [D12]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D012-what-repeatable-means.md
pub fn simd_level() -> &'static str {
    let native = RenderOptions {
        simd: Simd::Native,
        ..RenderOptions::default()
    };
    match native.level() {
        Level::Fallback(_) => "fallback",
        #[cfg(target_arch = "aarch64")]
        Level::Neon(_) => "neon",
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        Level::Sse2(_) => "sse2",
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        Level::Sse4_2(_) => "sse4.2",
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        Level::Avx2(_) => "avx2",
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        Level::Avx512(_) => "avx512",
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        Level::WasmSimd128(_) => "simd128",
        // The list of levels is open: one added later is named when it is
        // matched here.
        _ => "unknown",
    }
}

/// Draws `frame` into a `width` by `height` image with the default options.
///
/// # Errors
/// See [`render_with`].
pub fn render(frame: &Frame, width: u32, height: u32) -> Result<Image> {
    render_with(frame, width, height, RenderOptions::default())
}

/// Draws `frame` into a `width` by `height` image.
///
/// # Errors
/// An out-of-range diagnostic for a size of zero or above 65408 pixels, an
/// invalid-value diagnostic for linear-light blending, which the rasteriser
/// cannot do yet, one for glyphs a font cannot draw, and a conflict for a
/// projected layer that also has affine motion-blur moves.
pub fn render_with(
    frame: &Frame,
    width: u32,
    height: u32,
    options: RenderOptions,
) -> Result<Image> {
    render_on(frame, width, height, options, None)
}

/// Draws `frame` into a `width` by `height` image, handing the float
/// canvas's work to `accel` where it has kernels for it ([D74]). Without one
/// this is [`render_with`], the reference; with one the frame approximates
/// it, within the tolerances D74 sets.
///
/// When the accelerator reported an error while the frame was drawn
/// ([`Accelerator::faults`]), such as memory it could not give, the frame
/// is drawn again on the CPU, the reference, and the accelerator counts it
/// ([`Accelerator::redrawn`], [D182]): its work may be lost, and a run goes
/// on rather than ending. Frames drawn beside it meanwhile are drawn again
/// too: an error is not told apart by the frame it came from, and work
/// recorded together is lost together.
///
/// # Errors
/// As [`render_with`], or a failure of the accelerator that it reported no
/// error for.
///
/// [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md
/// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
pub fn render_on(
    frame: &Frame,
    width: u32,
    height: u32,
    options: RenderOptions,
    accel: Option<&dyn Accelerator>,
) -> Result<Image> {
    if !subnormals_kept() {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "this thread flushes subnormal floats to zero, as code built with fast math may set it to: frames would differ from the reference",
        )
        .expected("the processor's default float mode (D90)"));
    }
    let Some(on) = accel else {
        return drawn_at(frame, width, height, options, options.level(), None);
    };
    let before = on.faults();
    let drawn = drawn_at(frame, width, height, options, options.level(), accel);
    if on.faults() == before {
        return drawn;
    }
    on.redrawn();
    drawn_at(frame, width, height, options, options.level(), None)
}

/// Whether this thread's floats keep subnormal numbers, as the reference
/// arithmetic does. A processor set to flush them to zero, as a host built
/// with fast math may set it, gives other bits; the check is a multiply
/// whose result is subnormal and one that reads it back, for both widths.
pub(crate) fn subnormals_kept() -> bool {
    use std::hint::black_box;
    let least = black_box(f32::MIN_POSITIVE);
    let half = black_box(least * black_box(0.5));
    let wide = black_box(f64::MIN_POSITIVE);
    let wide_half = black_box(wide * black_box(0.5));
    half != 0.0
        && black_box(half) * black_box(2.0) == least
        && wide_half != 0.0
        && black_box(wide_half) * black_box(2.0) == wide
}

/// Draws `frame` at the instruction set `level`: [`render_on`]'s work, and
/// in tests any level the processor has, forced.
pub(crate) fn drawn_at(
    frame: &Frame,
    width: u32,
    height: u32,
    options: RenderOptions,
    level: Level,
    accel: Option<&dyn Accelerator>,
) -> Result<Image> {
    let (w, h) = (side(width, "width")?, side(height, "height")?);
    if frame.blending == Blending::Linear {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "linear-light blending is not supported yet: the rasteriser blends gamma-encoded values",
        )
        .expected("gamma blending"));
    }
    // A frame with nothing for the accelerator is drawn on the CPU, as
    // without one: its pixels would only be copied there and back.
    let accel = accel.filter(|accel| has_work(*accel, &frame.nodes));
    crate::across::frame_starts();
    let floats = options.quality == Quality::Precise;
    let reads = Arc::new(Reads::of(&frame.nodes, floats));
    let mut painter = Painter::new(w, h, options, level, reads, accel);
    // The background is drawn as the bottom-most shape, not used to clear the
    // target: the rasteriser keeps a cleared target out of blending, and a
    // layer that multiplies must multiply with the background too.
    if let Some(background) = frame.background {
        painter.ctx.set_paint(background.to_vello());
        painter
            .ctx
            .fill_rect(&Rect::new(0.0, 0.0, f64::from(w), f64::from(h)));
    }
    painter.pending = true;
    painter.nodes(&frame.nodes, Affine::IDENTITY)?;
    let rgba = match painter.finish()? {
        Drawn::Bytes(pixmap) => pixmap.take_rgba8(ImageAlphaType::Alpha),
        Drawn::Floats(surface) if options.dither => surface.into_pixels(accel)?.to_rgba8_dithered(),
        Drawn::Floats(Surface::Held(held)) => held_by(accel).download_rgba8(&held)?,
        Drawn::Floats(surface) => surface.into_pixels(None)?.to_rgba8(),
    };
    Image::new(width, height, rgba)
}

/// Whether `nodes` hold work `accel` does better than the CPU: an effect
/// it has a kernel for, or a projected layer, anywhere in them, the layers
/// effects read and mattes included.
fn has_work(accel: &dyn Accelerator, nodes: &[Node]) -> bool {
    nodes.iter().any(|node| {
        let Node::Layer(layer) = node else {
            return false;
        };
        layer.projection.is_some()
            || layer.pinned()
            || layer.effects.iter().any(|effect| {
                accel.runs(effect)
                    || effect
                        .input()
                        .is_some_and(|input| has_work(accel, std::slice::from_ref(&**input)))
                    || effect.echoes().iter().any(|sample| match sample {
                        EchoSample::Node(node) => has_work(accel, std::slice::from_ref(&**node)),
                        EchoSample::Empty | EchoSample::Current => false,
                    })
            })
            || layer
                .matte
                .as_ref()
                .is_some_and(|matte| has_work(accel, std::slice::from_ref(&*matte.source)))
            || has_work(accel, &layer.children)
    })
}

/// What a painter drew: the rasteriser's 8-bit target when nothing it drew
/// made pixels of its own, or else the float canvas ([`Quality::Precise`]).
enum Drawn {
    /// As the rasteriser drew it.
    Bytes(Pixmap),
    /// The float canvas, on the CPU or in the accelerator.
    Floats(Surface),
}

impl Drawn {
    /// Its pixels, as floats, where they are; what the rasteriser drew is
    /// on the CPU.
    fn into_surface(self) -> Surface {
        match self {
            Drawn::Bytes(pixmap) => Surface::Cpu(Pixels::from_pixmap(&pixmap)),
            Drawn::Floats(surface) => surface,
        }
    }

    /// Its pixels, as floats, in `accel`: what the rasteriser drew is
    /// copied there as its bytes.
    fn into_held(self, accel: &dyn Accelerator) -> Result<Surface> {
        match self {
            Drawn::Bytes(pixmap) => accel
                .upload_bytes(bytes_of(&pixmap), pixmap.width(), pixmap.height())
                .map(Surface::Held),
            Drawn::Floats(mut surface) => {
                surface.held_mut(accel)?;
                Ok(surface)
            }
        }
    }

    /// Its pixels, as floats, where the float canvas's work is done: in
    /// `accel` when there is one, so what is laid, mixed and changed after
    /// stays there ([D74]), else on the CPU.
    ///
    /// [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md
    fn into_working(self, accel: Option<&dyn Accelerator>) -> Result<Surface> {
        match accel {
            Some(accel) => self.into_held(accel),
            None => Ok(self.into_surface()),
        }
    }

    /// Its pixels, as floats, on the CPU.
    fn into_pixels(self, accel: Option<&dyn Accelerator>) -> Result<Pixels> {
        self.into_surface().into_pixels(accel)
    }
}

/// A pixmap's premultiplied RGBA bytes, row by row.
fn bytes_of(pixmap: &Pixmap) -> &[u8] {
    pixmap.data_as_u8_slice()
}

/// Whether drawing `layer`'s body (at full opacity, normal blend, and without
/// its finishes) lays pixels made by the rasteriser's own code rather than the
/// vello context.
fn makes_body_pixels(layer: &Layer) -> bool {
    layer.adjust
        || layer.projection.is_some()
        || !layer.masks.is_empty()
        || !layer.motion.is_empty()
        || layer.effects.iter().any(Effect::reads_pixels)
        || layer.pinned()
        || children_make_pixels(layer)
}

/// Whether drawing `layer` lays pixels made by the rasteriser's own code
/// rather than the vello context: it adjusts what is below, is a plane, has
/// masks, motion blur of a drawing made once, or an effect that reads its
/// pixels, or blends by a mode only the float canvas lays, or a layer under
/// it does. On the float canvas such a layer is drawn alone and laid in
/// floats, and so is every layer it sits in.
fn makes_pixels(layer: &Layer) -> bool {
    layer.blend.laid_in_floats() || !layer.finishes.is_empty() || makes_body_pixels(layer)
}

/// The layer's box with every box its effects read anywhere in: an effect
/// that grows the box (`repeat-tile`, `motion-tile`) leaves the grown box
/// to the effects after it, so a warp after a tile reads the tiles past
/// the layer's own box. `None` for a layer without a box.
fn read_box(layer: &Layer) -> Option<Rect> {
    let own = layer.bounds?;
    let (read, _) = layer
        .effects
        .iter()
        .fold((own, own), |(read, bounds), effect| {
            let read = match effect.reach() {
                Reach::Within(_) => read,
                Reach::Bounds | Reach::Grows(_) | Reach::Anywhere => read.union(bounds),
            };
            (read, effect.grown(bounds))
        });
    Some(read)
}

/// The sphere `layer` draws, when it draws one alone ([D160]): what a
/// crossing group resolves px by px by its surface's depth.
///
/// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
pub(crate) fn sphere_of(layer: &Layer) -> Option<&crate::SphereDraw> {
    match (layer.projection.is_none(), layer.children.as_slice()) {
        (true, [Node::Sphere(sphere)]) => Some(sphere),
        _ => None,
    }
}

/// Whether a layer among `layer`'s children makes pixels ([`makes_pixels`]).
fn children_make_pixels(layer: &Layer) -> bool {
    layer.children.iter().any(|child| match child {
        Node::Layer(layer) => makes_pixels(layer),
        // A sphere is drawn per px by the rasteriser's own code.
        Node::Sphere(_) => true,
        Node::Path(_) | Node::Glyphs(_) | Node::Image(_) => false,
    })
}

/// Whether `layer`, or a layer under it, is drawn alone and laid on the
/// float canvas: modes only the float canvas lays
/// ([`BlendMode::laid_in_floats`]) and finishes do so at either quality;
/// at `fast` (`!floats`), a steep blend whose body makes pixels or whose
/// grid reach is unbounded also takes this path so its body runs in floats
/// ([D315]). Every layer it sits in does too, so it lands on a canvas that
/// holds what is below it.
///
/// [D315]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D315-steep-blends-keep-float-precision-at-fast-quality.md
fn laid_in_floats(layer: &Layer, floats: bool) -> bool {
    layer.blend.laid_in_floats()
        || (!floats
            && layer.blend.steep()
            && (makes_body_pixels(layer) || projected::grid_reach(layer).is_none()))
        || !layer.finishes.is_empty()
        || children_laid_in_floats(layer, floats)
}

/// Whether a layer among `layer`'s children is laid in floats
/// ([`laid_in_floats`]).
fn children_laid_in_floats(layer: &Layer, floats: bool) -> bool {
    layer
        .children
        .iter()
        .any(|child| matches!(child, Node::Layer(layer) if laid_in_floats(layer, floats)))
}

/// Whether `layer`'s children are laid on a float canvas of their own:
/// with float colours (`floats`) when they make pixels
/// ([`makes_pixels`]), and when one is laid in floats ([`laid_in_floats`]).
fn children_floated(layer: &Layer, floats: bool) -> bool {
    (floats && children_make_pixels(layer)) || children_laid_in_floats(layer, floats)
}

/// Whether drawing `layer`'s content draws its children on a canvas of
/// their own, as [`Painter::content`] does: it is isolated, and moves its
/// content as pixels (effects that read them, masks that cut, motion blur
/// of a drawing made once); also when its children are laid on a float
/// canvas ([`children_floated`]). A pinned layer draws them on its plane
/// instead.
/// The frame's [`Reads`] counts these uses.
pub(crate) fn draws_children_alone(layer: &Layer, floats: bool) -> bool {
    let (isolated, inner_floats) = match layer.finishes.is_empty() {
        true => (layer.is_isolated(), floats || layer.blend.steep()),
        false => (layer.is_body_isolated(), true),
    };
    if !isolated {
        return false;
    }
    let steps = Steps::of(layer, children_floated(layer, inner_floats), inner_floats);
    if steps.on_pixels.iter().any(Effect::pins) {
        return false;
    }
    let cuts = layer.masks.iter().any(|m| m.mode != MaskMode::None);
    !steps.on_pixels.is_empty() || cuts || !steps.motion.is_empty()
}

/// The longest side of a canvas ([D384]): the rasteriser holds it in 16 bits
/// and rounds it up to whole tiles of 4 px, and its columns to 128 px, which
/// a longer one would take past them.
///
/// [D384]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D384-a-mask-too-large-to-draw-is-an-error-that-names-its-layer.md
const MOST_SIDE: u16 = u16::MAX / 128 * 128;

/// The most px a mask's canvas has, or the frame's where that has more
/// ([D384]). Growing and feathering one
/// holds about 50 bytes a px, so this is some 13 GB.
///
/// [D384]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D384-a-mask-too-large-to-draw-is-an-error-that-names-its-layer.md
const MOST_MASK_PX: i64 = 1 << 28;

/// The size of the canvas `mask`'s outline is drawn on, `wide × high` px,
/// or an error that names its layer where that is more than can be held.
/// `frame` is the size of the frame it cuts.
fn mask_canvas(mask: &LayerMask, [wide, high]: [i32; 2], frame: [u16; 2]) -> Result<(u16, u16)> {
    let most = MOST_MASK_PX.max(i64::from(frame[0]) * i64::from(frame[1]));
    let fits = |side: i32| u16::try_from(side).ok().filter(|side| *side <= MOST_SIDE);
    if let (Some(w), Some(h)) = (fits(wide), fits(high))
        && i64::from(wide) * i64::from(high) <= most
    {
        return Ok((w, h));
    }
    let error = Diagnostic::new(
        Kind::OutOfRange,
        format!(
            "a mask whose soft or moved edge reaches so far that it needs a canvas of {wide}x{high} px"
        ),
    )
    .expected(format!(
        "at most {MOST_SIDE} px a side and {most} px in all: a smaller `feather` or \
         `expand`, or less `scale` on the layer or what holds it"
    ));
    Err(match &mask.layer {
        Some(id) => error.at(Place::of_layer(id)),
        None => error,
    })
}

/// One side of the image, which the rasteriser holds in 16 bits.
fn side(pixels: u32, name: &str) -> Result<u16> {
    match u16::try_from(pixels) {
        Ok(n) if n > 0 && n <= MOST_SIDE => Ok(n),
        _ => Err(Diagnostic::new(
            Kind::OutOfRange,
            format!("an image {name} of {pixels} pixels"),
        )
        .expected(format!("1 to {MOST_SIDE} pixels"))),
    }
}

/// The render context of one frame and what drawing it needs.
///
/// With [`Quality::Fast`] everything is drawn by the vello context, and
/// pixels effects make are laid into it as 8-bit pictures. With
/// [`Quality::Precise`] they are laid on a float canvas instead, the
/// painter's `canvas`: what the context drew is laid on it first, then the
/// context goes on drawing over a clear target. Laying source-over is
/// associative, so a run of paths and normal layers drawn by the context
/// and then laid gives what drawing them on the canvas would; a layer that
/// blends otherwise with what the canvas holds is drawn alone and laid in
/// floats.
struct Painter<'a> {
    ctx: RenderContext,
    resources: Resources,
    width: u16,
    height: u16,
    options: RenderOptions,
    /// The instruction set the rasteriser uses, chosen once per frame.
    level: Level,
    /// The float canvas, once something was laid on it.
    canvas: Option<Surface>,
    /// What the float canvas's work is handed to, if anything ([D74]).
    ///
    /// [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md
    accel: Option<&'a dyn Accelerator>,
    /// Whether the context drew anything since it was last laid on the
    /// canvas.
    pending: bool,
    /// How many layers are open in the context.
    open: usize,
    /// Whether the next render of `self.ctx` uses the float pipeline even
    /// at `Quality::Fast`, for a steep blend or a steep backdrop ([D315]).
    precise_ctx: bool,
    /// Depth of open steep-blended layers in `self.ctx`, whose children
    /// render with the float pipeline ([D315]).
    steep_depth: usize,
    /// The drawings of read layers, shared by the frame's painters.
    reads: Arc<Reads>,
    /// Where its px lie on the frame, which strokes measured on the screen
    /// are drawn by ([D128]).
    ///
    /// [D128]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D128-a-stroke-width-may-be-measured-on-the-screen.md
    screen: Screen,
    /// When this painter is a widened buffer built for an adjusting layer
    /// ([D515], [D516]), the true composition frame inside its grid:
    /// `[left, top, width, height]`. `None` for an unwidened painter.
    frame_window: Option<[u16; 4]>,
}

impl<'a> Painter<'a> {
    /// A painter for a `width` by `height` target, drawing with `options`
    /// at `level`, sharing the frame's `reads` and handing work to `accel`.
    fn new(
        width: u16,
        height: u16,
        options: RenderOptions,
        level: Level,
        reads: Arc<Reads>,
        accel: Option<&'a dyn Accelerator>,
    ) -> Painter<'a> {
        Painter {
            ctx: RenderContext::new_with(
                width,
                height,
                RenderSettings {
                    level,
                    num_threads: 0,
                },
            ),
            resources: Resources::new(),
            width,
            height,
            options,
            level,
            canvas: None,
            accel: accel.filter(|accel| accel.holds(width, height)),
            pending: false,
            open: 0,
            precise_ctx: false,
            steep_depth: 0,
            reads,
            screen: Screen::frame(width, height),
            frame_window: None,
        }
    }

    /// A painter of this one's size and options, to draw something alone.
    fn alone(&self) -> Painter<'a> {
        Painter {
            screen: self.screen,
            frame_window: self.frame_window,
            ..Painter::new(
                self.width,
                self.height,
                self.options,
                self.level,
                Arc::clone(&self.reads),
                self.accel,
            )
        }
    }

    /// A painter of this one's size, drawing with float colours whatever
    /// this one's quality, to draw something alone that 8-bit integers
    /// would round too coarsely: the moments of a shutter, or a layer a
    /// steep blend lays ([`BlendMode::steep`]).
    fn alone_in_floats(&self) -> Painter<'a> {
        Painter {
            frame_window: self.frame_window,
            ..self.in_floats(self.width, self.height)
        }
    }

    /// A painter of a `width` by `height` grid, drawing with float colours
    /// whatever this one's quality, sharing the frame's reads; its px lie
    /// where this one's do, top left at top left.
    fn in_floats(&self, width: u16, height: u16) -> Painter<'a> {
        Painter {
            screen: self.screen,
            ..Painter::new(
                width,
                height,
                RenderOptions {
                    quality: Quality::Precise,
                    ..self.options
                },
                self.level,
                Arc::clone(&self.reads),
                self.accel,
            )
        }
    }

    /// Whether pixels are laid on a float canvas.
    fn floats(&self) -> bool {
        self.options.quality == Quality::Precise
    }

    /// Renders what the context drew into a cleared pixmap of the target's
    /// size.
    fn rendered(&mut self) -> Pixmap {
        self.ctx.flush();
        let mut pixmap = Pixmap::new(self.width, self.height);
        self.ctx.render_with(
            &mut pixmap,
            &mut self.resources,
            RasterizerSettings {
                render_mode: if self.precise_ctx {
                    RenderMode::OptimizeQuality
                } else {
                    self.options.mode()
                },
                target_init: TargetInit::Clear(Color::TRANSPARENT.to_vello()),
                ..RasterizerSettings::default()
            },
        );
        pixmap
    }

    /// Whether a layer laid by `blend` now meets, on the float canvas, what
    /// is below it. The context holds only what was drawn since the canvas
    /// was last laid on, and that is laid on it source-over: a blend left to
    /// the context would find nothing below and be lost ([D336]). A layer
    /// inside one the context holds open blends with that one's buffer.
    ///
    /// [D336]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D336-a-projected-layer-blends-with-the-float-canvas-at-fast-quality.md
    fn blends_with_canvas(&self, blend: BlendMode) -> bool {
        self.canvas.is_some() && self.open == 0 && blend != BlendMode::Normal
    }

    /// What was drawn: the float canvas with what the context drew since
    /// laid on it, or what the context drew when nothing was laid.
    fn finish(mut self) -> Result<Drawn> {
        match self.canvas.is_some() {
            true => {
                self.canvas_mut()?;
                Ok(Drawn::Floats(
                    self.canvas.take().expect("the canvas was laid on"),
                ))
            }
            false => Ok(Drawn::Bytes(self.rendered())),
        }
    }

    /// The float canvas, with what the context drew since laid on it; a
    /// clear one if nothing was. On a canvas held in the accelerator, what
    /// the context drew is copied there as its bytes.
    fn canvas_mut(&mut self) -> Result<&mut Surface> {
        debug_assert_eq!(self.open, 0, "the canvas is laid on outside layers");
        if self.pending {
            let rendered = Drawn::Bytes(self.rendered());
            self.ctx.reset();
            self.pending = false;
            self.precise_ctx = false;
            match (&mut self.canvas, self.accel) {
                (Some(canvas), Some(accel)) if canvas.is_held() => {
                    let drawn = rendered.into_held(accel)?;
                    canvas.lay(
                        &drawn,
                        BlendMode::Normal,
                        &Amount::constant(1.0),
                        Some(accel),
                    )?;
                }
                (Some(canvas), accel) => {
                    let drawn = rendered.into_surface();
                    canvas.lay(&drawn, BlendMode::Normal, &Amount::constant(1.0), accel)?;
                }
                (None, accel) => self.canvas = Some(rendered.into_working(accel)?),
            }
        }
        if self.canvas.is_none() {
            self.canvas = Some(match self.accel {
                Some(accel) => Surface::Held(accel.transparent(self.width, self.height)?),
                None => Surface::Cpu(Pixels::transparent(self.width, self.height)),
            });
        }
        Ok(self.canvas.as_mut().expect("made above"))
    }

    /// What a layer that draws nothing does by `mode`: nothing, but for a
    /// stencil, which keeps nothing of what is below either.
    fn nothing_laid(&mut self, mode: BlendMode) -> Result<()> {
        if !mode.keeps_below() || mode.lay([1.0; 4], [0.0; 4]) == [1.0; 4] {
            return Ok(());
        }
        let clear = Surface::Cpu(Pixels::transparent(self.width, self.height));
        self.lay_on_canvas(&clear, mode, &Amount::constant(1.0))
    }

    /// Lays `source` on the float canvas by `mode`, scaled by `amount`.
    fn lay_on_canvas(
        &mut self,
        source: &Surface,
        mode: BlendMode,
        amount: &Amount<'_>,
    ) -> Result<()> {
        if mode.steep() || mode.steep_below() {
            self.precise_ctx = true;
        }
        let accel = self.accel;
        self.canvas_mut()?.lay(source, mode, amount, accel)
    }

    /// The mask `matte` makes: its source drawn on its own, in coordinates
    /// `parent` maps to the frame, each pixel read as `matte.mode` says.
    fn mask(&self, matte: &Matte, parent: Affine) -> Result<Mask> {
        let data = self
            .matte_values(matte, parent)?
            .into_iter()
            .map(crate::pixels::level)
            .collect();
        Ok(Mask::from_parts(data, self.width, self.height))
    }

    /// The drawing of `matte`'s source alone, in coordinates `parent` maps
    /// to the frame, where the float canvas's work is done: drawn once a
    /// frame for each identity and transform ([`Reads`]).
    fn matte_drawn(&self, matte: &Matte, parent: Affine) -> Result<Surface> {
        let source = std::slice::from_ref(&*matte.source);
        let size = (self.width, self.height);
        self.reads.drawn(
            source,
            parent,
            size,
            &self.screen,
            self.accel,
            self.floats(),
            || self.drawn_alone_surface(source, parent),
        )
    }

    /// How much of a layer `matte` lets show at each pixel, 0 to 1.
    fn matte_values(&self, matte: &Matte, parent: Affine) -> Result<Vec<f32>> {
        let pixels = self.matte_drawn(matte, parent)?.into_pixels(self.accel)?;
        Ok(matte_read(&pixels, matte.mode))
    }

    /// How much of a layer `matte` lets show at each pixel: read on the
    /// CPU, or, when its source's pixels are in the accelerator, read
    /// there as the layer is laid.
    fn matte_share(&self, matte: &Matte, parent: Affine) -> Result<Matted> {
        Ok(match self.matte_drawn(matte, parent)? {
            Surface::Held(held) => Matted::Held(held, matte.mode),
            drawn => Matted::Values(matte_read(&drawn.into_pixels(None)?, matte.mode)),
        })
    }

    /// How much of a layer its `masks` keep at each pixel, in coordinates
    /// `transform` maps to the frame; `None` when they cut nothing. Worked
    /// out in the accelerator when `held` and it holds the frame, so it
    /// cuts pixels held there without a copy back, else on the CPU.
    fn cut(&self, masks: &[LayerMask], transform: Affine, held: bool) -> Result<Option<Kept>> {
        let Some((start, steps)) = crate::mask::steps(masks, transform) else {
            return Ok(None);
        };
        let (width, height) = (self.width, self.height);
        // Masks that cover the whole grid alike, such as a wipe that ended,
        // are combined as one number, up to the first whose edge crosses it.
        let (start, steps) = crate::mask::past_uniform(start, steps, transform, width, height);
        if steps.is_empty() && start == 1.0 {
            return Ok(None);
        }
        // Whether each outline can be drawn on the frame alone: growing and
        // feathering it read the outline that lies past the frame, not a
        // frame-sized cut of it, unless it stays farther inside the frame
        // than the step reaches (1 px more for its antialiased rim). The
        // accelerator holds frame-sized masks; one drawn wider is worked
        // out on the CPU, which is the accelerator's reference.
        let framed = steps.iter().all(|(mask, step)| {
            let reach = crate::mask::reach(step);
            let margin = f64::from(reach) + 1.0;
            let bounds = transform.transform_rect_bbox(mask.path.bounding_box());
            let inside = bounds.x0 >= margin
                && bounds.y0 >= margin
                && bounds.x1 <= f64::from(width) - margin
                && bounds.y1 <= f64::from(height) - margin;
            reach == 0 || inside
        });
        match self
            .accel
            .filter(|a| held && framed && !steps.is_empty() && a.holds(width, height))
        {
            Some(accel) => {
                let mut kept = None;
                for (mask, step) in steps {
                    let drawn = self.draw_window(mask, transform, 0, 0, width, height);
                    let mask = crate::mask::MaskCoverage {
                        drawn: bytes_of(&drawn),
                        step,
                    };
                    kept = Some(accel.mask(kept, start, &mask, width, height)?);
                }
                Ok(kept.map(Kept::Held))
            }
            // Each outline is drawn, grown and feathered only on the window
            // round its box that can change the frame, so a layer cut by
            // hundreds of small masks costs what their boxes cover, not a
            // frame each ([D227]).
            None => {
                let mut kept = vec![start; usize::from(width) * usize::from(height)];
                for (mask, step) in steps {
                    let reach = crate::mask::reach(&step);
                    let window = crate::mask::outline_window(mask, transform, reach, width, height);
                    match window {
                        Some(at @ [left, top, ww, wh]) => {
                            let (wide, high) = mask_canvas(mask, [ww, wh], [width, height])?;
                            let drawn = self.draw_window(mask, transform, left, top, wide, high);
                            let coverage = crate::mask::MaskCoverage {
                                drawn: bytes_of(&drawn),
                                step,
                            };
                            crate::mask::combine_window_on_cpu(
                                &mut kept,
                                Some((&coverage, at)),
                                &step,
                                width,
                                height,
                            );
                        }
                        None => crate::mask::combine_window_on_cpu(
                            &mut kept, None, &step, width, height,
                        ),
                    }
                }
                Ok(Some(Kept::Values(kept)))
            }
        }
    }

    /// `mask`'s outline, in coordinates `transform` maps to the frame,
    /// filled in white on a canvas of `width × height` px whose corner is
    /// at `(left, top)` in frame px ([D227]).
    ///
    /// [D227]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D227-masks-are-drawn-on-the-window-round-their-box.md
    fn draw_window(
        &self,
        mask: &LayerMask,
        transform: Affine,
        left: i32,
        top: i32,
        width: u16,
        height: u16,
    ) -> Pixmap {
        let mut painter = Painter::new(
            width,
            height,
            self.options,
            self.level,
            Arc::clone(&self.reads),
            self.accel,
        );
        painter.ctx.set_paint(Color::WHITE.to_vello());
        painter.ctx.set_fill_rule(vello_cpu::peniko::Fill::NonZero);
        let window = Affine::translate((-f64::from(left), -f64::from(top))) * transform;
        fine::fill(&mut painter.ctx, &mask.path, window);
        painter.rendered()
    }

    /// How much of each pixel of the grid lies inside `clip`, drawn in
    /// coordinates `transform` takes to the grid.
    fn coverage(&self, clip: &Clip, transform: Affine) -> Vec<f32> {
        let (path, rule) = clip.outline();
        let mut painter = self.alone();
        painter.ctx.set_paint(Color::WHITE.to_vello());
        painter.ctx.set_fill_rule(rule.to_vello());
        fine::fill(&mut painter.ctx, &path, transform);
        par::map(painter.rendered().data(), |_, p| f32::from(p.a) / 255.0)
    }

    /// Draws `nodes` on a canvas of their own and returns its pixels, on
    /// the CPU.
    fn drawn_alone(&self, nodes: &[Node], transform: Affine) -> Result<Pixels> {
        let mut painter = self.alone();
        painter.nodes(nodes, transform)?;
        painter.finish()?.into_pixels(self.accel)
    }

    /// Draws `nodes` on a canvas of their own and returns its pixels where
    /// the float canvas's work is done.
    fn drawn_alone_surface(&self, nodes: &[Node], transform: Affine) -> Result<Surface> {
        let mut painter = self.alone();
        painter.nodes(nodes, transform)?;
        painter.finish()?.into_working(self.accel)
    }

    /// Draws `nodes` on a float canvas of their own whatever this painter's
    /// quality, returning its pixels where the float canvas's work is done.
    fn drawn_alone_surface_in_floats(&self, nodes: &[Node], transform: Affine) -> Result<Surface> {
        let mut painter = self.alone_in_floats();
        painter.nodes(nodes, transform)?;
        painter.finish()?.into_working(self.accel)
    }

    /// Where `effect` runs on a layer whose own coordinates `transform`
    /// takes to the frame: with the drawing of the layer it reads, if any,
    /// laid on those coordinates.
    /// `space`, with `original` attached when `effect` reads pre-effect pixels.
    fn space_with_original(
        &self,
        effect: &Effect,
        transform: Affine,
        layer: &Layer,
        bounds: Option<Rect>,
        original: Option<&Drawing>,
    ) -> Result<Space> {
        let mut space = self.space(effect, transform, layer, bounds)?;
        if effect.reads_original() {
            space.original = original.cloned();
        }
        Ok(space)
    }

    /// Runs `effect` over `pixels` in `transform`, updating `bounds` in place:
    /// an unbounded layer establishes its tight ink bounds before
    /// `repeat-tile`, and any non-empty box grows by what `effect` draws past it.
    #[allow(clippy::too_many_arguments)]
    fn apply_layer_effect(
        &self,
        pixels: &mut Surface,
        effect: &Effect,
        transform: Affine,
        layer: &Layer,
        bounds: &mut Option<Rect>,
        original: Option<&Drawing>,
        in_floats: bool,
    ) -> Result<()> {
        if bounds.is_none() && effect.spec().name == "repeat-tile" {
            *bounds = Some(
                pixels
                    .ink_bounds(transform, self.accel)?
                    .unwrap_or(Rect::ZERO),
            );
        }
        if effect.is_time_displace() {
            let space = self.space(effect, transform, layer, *bounds)?;
            self.apply_time_displace_surface(pixels, effect, transform, &space, in_floats)?;
        } else if effect.is_echo() {
            self.apply_echo_surface(pixels, effect, transform, in_floats)?;
        } else {
            let space = self.space_with_original(effect, transform, layer, *bounds, original)?;
            pixels.effect(effect, &space, self.accel)?;
        }
        *bounds = bounds.map(|b| match b.width() > 0.0 && b.height() > 0.0 {
            true => effect.grown(b),
            false => b,
        });
        Ok(())
    }

    /// Applies an `echo` effect on `pixels` (in coordinates `transform` maps
    /// to this painter's grid), rendering each non-empty time-offset sample
    /// node over its tight screen-space bounding box and streaming into one
    /// accumulator grid.
    fn apply_echo_surface(
        &self,
        pixels: &mut Surface,
        effect: &Effect,
        transform: Affine,
        in_floats: bool,
    ) -> Result<()> {
        let mix = effect.mix();
        if mix == 0.0 {
            return Ok(());
        }
        let [
            ParamValue::Number(count),
            ParamValue::Number(_time),
            ParamValue::Number(intensity),
            ParamValue::Number(decay),
            ParamValue::Choice(op_choice),
        ] = *effect.values()
        else {
            unreachable!("`Effect::new` checks the echo parameters");
        };
        let count = count.round().max(0.0) as usize;
        let op = EchoOperator::from_choice(op_choice);
        let current = std::mem::replace(pixels, Surface::Cpu(Pixels::transparent(0, 0)))
            .into_pixels(self.accel)?;
        let mut acc = crate::echo::EchoAccum::new(&current, intensity, op, count + 1);
        for k in 1..=count {
            if acc.is_done() {
                break;
            }
            let w = crate::echo::weight(intensity, decay, k);
            let sample = effect.echoes().get(k - 1).unwrap_or(&EchoSample::Empty);
            match sample {
                EchoSample::Empty => acc.accumulate_empty(),
                _ if w <= 0.0 => acc.accumulate_empty(),
                EchoSample::Current => acc.accumulate_full(&current, w),
                EchoSample::Node(node) => match self.drawn_sample(node, transform, in_floats)? {
                    Sampled::Nothing => acc.accumulate_empty(),
                    Sampled::Patch(patch, x0, y0) => acc.accumulate_patch(&patch, x0, y0, w),
                    Sampled::Full(full) => acc.accumulate_full(&full, w),
                },
            }
        }
        let mut out = acc.finish();
        if mix < 1.0 {
            let keep = 1.0 - mix;
            par::each_with(out.data_mut(), current.data(), |_, dst, src| {
                for c in 0..4 {
                    dst[c] = src[c] * keep + dst[c] * mix;
                }
            });
        }
        *pixels = Surface::Cpu(out);
        Ok(())
    }

    /// Draws a time-offset sample `node` (in coordinates `transform` maps
    /// to this painter's grid) over its tight box on the grid only.
    fn drawn_sample(&self, node: &Node, transform: Affine, in_floats: bool) -> Result<Sampled> {
        if let Node::Layer(layer) = node
            && let Some(proj) = &layer.projection
            && proj.samples.is_empty()
            && proj.matrix.inverse().is_none()
        {
            return Ok(Sampled::Nothing);
        }
        let grid = Rect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height));
        let slice = std::slice::from_ref(node);
        match projected::nodes_extent(slice) {
            Extent::Nothing => Ok(Sampled::Nothing),
            Extent::Box(drawn) => {
                let landed = transform.transform_rect_bbox(drawn).inflate(2.0, 2.0);
                let cut = landed.intersect(grid).expand();
                if !(cut.width() > 0.0 && cut.height() > 0.0) {
                    return Ok(Sampled::Nothing);
                }
                let x0 = (cut.x0 as u16).min(self.width);
                let y0 = (cut.y0 as u16).min(self.height);
                let pw = (cut.width() as u16).min(self.width - x0);
                let ph = (cut.height() as u16).min(self.height - y0);
                if pw == 0 || ph == 0 {
                    return Ok(Sampled::Nothing);
                }
                let corner = Affine::translate((f64::from(x0), f64::from(y0)));
                let mut sub = match in_floats && !self.floats() {
                    true => self.in_floats(pw, ph),
                    false => Painter::new(
                        pw,
                        ph,
                        self.options,
                        self.level,
                        Arc::clone(&self.reads),
                        self.accel,
                    ),
                };
                sub.screen = self.screen.under(Homography::from(corner));
                sub.nodes(slice, corner.inverse() * transform)?;
                let patch = sub.finish()?.into_pixels(self.accel)?;
                Ok(Sampled::Patch(patch, x0, y0))
            }
            Extent::Everywhere => match in_floats && !self.floats() {
                true => Ok(Sampled::Full(
                    self.drawn_alone_surface_in_floats(slice, transform)?
                        .into_pixels(self.accel)?,
                )),
                false => Ok(Sampled::Full(self.drawn_alone(slice, transform)?)),
            },
        }
    }

    /// Applies a `time-displace` effect on `pixels` (in coordinates
    /// `transform` maps to this painter's grid, its map in `space`): each
    /// pixel is taken from the sample its step names
    /// ([`crate::echo::time_steps`]), each sample some pixel names drawn
    /// once.
    fn apply_time_displace_surface(
        &self,
        pixels: &mut Surface,
        effect: &Effect,
        transform: Affine,
        space: &Space,
        in_floats: bool,
    ) -> Result<()> {
        let mix = effect.mix();
        if mix == 0.0 {
            return Ok(());
        }
        let current = std::mem::replace(pixels, Surface::Cpu(Pixels::transparent(0, 0)))
            .into_pixels(self.accel)?;
        let steps = crate::echo::time_steps(effect.values(), space, &current);
        let samples = effect.echoes();
        let n = (samples.len() / 2) as i32;
        // The pixels each sample is picked for.
        let mut picked: Vec<Vec<usize>> = vec![Vec::new(); samples.len()];
        for (i, &k) in steps.iter().enumerate() {
            if let Some(pixels) = picked.get_mut((k + n) as usize) {
                pixels.push(i);
            }
        }
        let width = usize::from(current.width());
        let mut out = current.clone();
        for (index, sample) in samples.iter().enumerate() {
            if picked[index].is_empty() || index as i32 == n {
                continue;
            }
            let sampled = match sample {
                EchoSample::Current => continue,
                EchoSample::Empty => Sampled::Nothing,
                EchoSample::Node(node) => self.drawn_sample(node, transform, in_floats)?,
            };
            let picks = picked[index].iter().copied();
            let data = out.data_mut();
            match &sampled {
                Sampled::Nothing => picks.for_each(|i| data[i] = [0.0; 4]),
                Sampled::Full(full) => picks.for_each(|i| data[i] = full.data()[i]),
                Sampled::Patch(patch, x0, y0) => {
                    let (x0, y0) = (usize::from(*x0), usize::from(*y0));
                    let (pw, ph) = (usize::from(patch.width()), usize::from(patch.height()));
                    picks.for_each(|i| {
                        let (x, y) = (i % width, i / width);
                        data[i] = match x >= x0 && y >= y0 && x < x0 + pw && y < y0 + ph {
                            true => patch.data()[(y - y0) * pw + (x - x0)],
                            false => [0.0; 4],
                        };
                    });
                }
            }
        }
        if mix < 1.0 {
            let keep = 1.0 - mix;
            par::each_with(out.data_mut(), current.data(), |_, dst, src| {
                for c in 0..4 {
                    dst[c] = src[c] * keep + dst[c] * mix;
                }
            });
        }
        *pixels = Surface::Cpu(out);
        Ok(())
    }

    fn space(
        &self,
        effect: &Effect,
        transform: Affine,
        layer: &Layer,
        bounds: Option<Rect>,
    ) -> Result<Space> {
        let input = effect
            .input()
            .map(|node| {
                let bounds = match &**node {
                    Node::Layer(layer) => layer.bounds,
                    _ => None,
                };
                // Drawn once a frame for each transform it is read at:
                // left in the accelerator for an effect that runs there,
                // brought to the CPU for one that runs on the CPU.
                // For effects that lay a map/matte box over the target
                // (`displacement-map`, `set-matte` [D296]; the lens map of
                // `lens-blur`, `compound-blur` and `time-displace` [D320]),
                // draw onto a shifted canvas covering `transform * map_box`
                // when the map extends outside the frame so off-frame map
                // pixels are not clipped away.
                //
                // [D296]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D296-unclipped-off-frame-input-surfaces-for-displacement-map-and-set-matte.md
                // [D320]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D320-a-map-is-read-whole-where-its-layer-lays-it-past-the-frame.md
                let nodes = std::slice::from_ref(&**node);
                let (draw_transform, size, origin) = match (effect.spec().name, bounds) {
                    (
                        "displacement-map" | "set-matte" | "lens-blur" | "compound-blur"
                        | "time-displace",
                        Some(map_box),
                    ) if map_box.width() > 0.0 && map_box.height() > 0.0 => {
                        let corners = [
                            transform * Point::new(map_box.x0, map_box.y0),
                            transform * Point::new(map_box.x1, map_box.y0),
                            transform * Point::new(map_box.x0, map_box.y1),
                            transform * Point::new(map_box.x1, map_box.y1),
                        ];
                        let finite = corners.iter().all(|p| p.x.is_finite() && p.y.is_finite());
                        if finite {
                            let x0 = corners
                                .iter()
                                .map(|p| p.x)
                                .fold(f64::INFINITY, f64::min)
                                .floor();
                            let y0 = corners
                                .iter()
                                .map(|p| p.y)
                                .fold(f64::INFINITY, f64::min)
                                .floor();
                            let x1 = corners
                                .iter()
                                .map(|p| p.x)
                                .fold(f64::NEG_INFINITY, f64::max)
                                .ceil();
                            let y1 = corners
                                .iter()
                                .map(|p| p.y)
                                .fold(f64::NEG_INFINITY, f64::max)
                                .ceil();
                            let outside = x0 < 0.0
                                || y0 < 0.0
                                || x1 > f64::from(self.width)
                                || y1 > f64::from(self.height);
                            let iw = (x1 - x0).max(1.0);
                            let ih = (y1 - y0).max(1.0);
                            if outside && iw <= 8192.0 && ih <= 8192.0 {
                                (
                                    Affine::translate((-x0, -y0)) * transform,
                                    (iw as u16, ih as u16),
                                    [x0, y0],
                                )
                            } else {
                                (transform, (self.width, self.height), [0.0, 0.0])
                            }
                        } else {
                            (transform, (self.width, self.height), [0.0, 0.0])
                        }
                    }
                    _ => (transform, (self.width, self.height), [0.0, 0.0]),
                };
                let input_floats = self.floats() || effect.steep();
                let make_painter = |w: u16, h: u16| match input_floats && !self.floats() {
                    true => self.in_floats(w, h),
                    false => Painter {
                        screen: self.screen,
                        ..Painter::new(
                            w,
                            h,
                            self.options,
                            self.level,
                            Arc::clone(&self.reads),
                            self.accel,
                        )
                    },
                };
                let drawn_sized =
                    |nodes: &[Node], tx: Affine, (w, h): (u16, u16)| -> Result<Surface> {
                        if (w, h) == (self.width, self.height) {
                            match input_floats && !self.floats() {
                                true => self.drawn_alone_surface_in_floats(nodes, tx),
                                false => self.drawn_alone_surface(nodes, tx),
                            }
                        } else {
                            let mut painter = make_painter(w, h);
                            painter.nodes(nodes, tx)?;
                            painter.finish()?.into_working(self.accel)
                        }
                    };
                let drawn_cpu_sized =
                    |nodes: &[Node], tx: Affine, (w, h): (u16, u16)| -> Result<Surface> {
                        if (w, h) == (self.width, self.height) {
                            match input_floats && !self.floats() {
                                true => self
                                    .drawn_alone_surface_in_floats(nodes, tx)?
                                    .into_pixels(self.accel)
                                    .map(Surface::Cpu),
                                false => self.drawn_alone(nodes, tx).map(Surface::Cpu),
                            }
                        } else {
                            let mut painter = make_painter(w, h);
                            painter.nodes(nodes, tx)?;
                            painter.finish()?.into_pixels(self.accel).map(Surface::Cpu)
                        }
                    };
                let drawn = match self.accel.filter(|accel| accel.runs(effect)) {
                    Some(accel) => {
                        match self.reads.drawn(
                            nodes,
                            draw_transform,
                            size,
                            &self.screen,
                            Some(accel),
                            input_floats,
                            || drawn_sized(nodes, draw_transform, size),
                        )? {
                            Surface::Held(held) => Drawing::Held(Arc::new(held)),
                            drawn => Drawing::Cpu(drawn.into_pixels(None)?),
                        }
                    }
                    None => Drawing::Cpu(
                        self.reads
                            .drawn(
                                nodes,
                                draw_transform,
                                size,
                                &self.screen,
                                self.accel,
                                input_floats,
                                || drawn_cpu_sized(nodes, draw_transform, size),
                            )?
                            .into_pixels(self.accel)?,
                    ),
                };
                Ok(Input {
                    drawn,
                    bounds,
                    origin,
                    on: layer.frame.filter(|_| layer.adjust),
                })
            })
            .transpose()?;
        // `twirl`'s radius is a percentage of the layer's own longer side, not
        // the box grown by earlier effects such as `transform` or blurs (D511).
        let bounds = match effect.spec().name {
            "twirl" => layer.bounds,
            _ => bounds,
        };
        Ok(Space {
            transform,
            bounds,
            frame: layer.frame,
            input,
            time: layer.time,
            sound: effect.sound().cloned(),
            outline: effect.outline().cloned(),
            totals: effect.totals().to_vec(),
            original: None,
        })
    }

    /// Lays `pixels`, the size of the frame, over what is drawn so far: on
    /// the float canvas, or as a picture the context draws.
    fn draw_pixels(&mut self, pixels: Surface) -> Result<()> {
        if self.floats() {
            // Laid on nothing, it is the canvas: what a canvas takes of it,
            // which is what a drawing kept between frames holds already.
            let nothing = self.canvas.is_none() && !self.pending && self.accel.is_none();
            return match pixels {
                Surface::Cpu(pixels) if nothing => {
                    self.canvas = Some(Surface::Cpu(pixels.laid_on_nothing()));
                    Ok(())
                }
                Surface::Kept(_) if nothing => {
                    self.canvas = Some(pixels);
                    Ok(())
                }
                _ => self.lay_on_canvas(&pixels, BlendMode::Normal, &Amount::constant(1.0)),
            };
        }
        let pixels = pixels.into_pixels(self.accel)?;
        self.pending = true;
        let paint = vello_cpu::Image {
            image: ImageSource::Pixmap(Arc::new(pixels.to_pixmap())),
            // Pixel for pixel: the grid lines up with the frame's.
            sampler: ImageSampler::new().with_quality(ImageQuality::Low),
        };
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.reset_paint_transform();
        self.ctx.set_paint(paint);
        self.ctx.fill_rect(&Rect::new(
            0.0,
            0.0,
            f64::from(self.width),
            f64::from(self.height),
        ));
        Ok(())
    }

    /// Draws `nodes` back to front, in coordinates `transform` maps to the
    /// frame. A filter layer among them applies its effects to what the
    /// nodes before it drew.
    fn nodes(&mut self, nodes: &[Node], transform: Affine) -> Result<()> {
        let filter = nodes
            .iter()
            .rposition(|node| matches!(node, Node::Layer(layer) if layer.adjust));
        if let Some(at) = filter {
            let Node::Layer(filter) = &nodes[at] else {
                unreachable!("the position of a filter layer");
            };
            self.filter(&nodes[..at], filter, transform)?;
            return self.nodes(&nodes[at + 1..], transform);
        }
        nodes.iter().try_for_each(|node| match node {
            Node::Layer(layer) => self.layer(layer, transform),
            Node::Path(path) => {
                self.pending = true;
                self.path(path, transform);
                Ok(())
            }
            Node::Glyphs(glyphs) => {
                self.pending = true;
                self.glyphs(glyphs, transform)
            }
            Node::Image(image) => {
                self.pending = true;
                self.image(image, transform);
                Ok(())
            }
            Node::Sphere(sphere) => {
                let drawn = sphere.draw(transform, self.width, self.height);
                self.draw_pixels(Surface::Cpu(drawn))
            }
        })
    }

    /// Draws `below`, then `filter`'s effects on it: what they give is
    /// mixed in by the filter's opacity, its matte, and the alpha of what
    /// its children draw, its region; without children, everywhere. In a
    /// blend mode other than normal it is laid onto `below` in that mode
    /// by the same share rather than replacing it ([D115]).
    ///
    /// [D115]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D115-an-adjusting-layer-blends-its-result-in-its-blend-mode.md
    ///
    /// A projected filter's region is drawn on its plane, masks included,
    /// and laid onto the canvas; its effects run on the canvas, measured by
    /// the affine map that matches its projection where the canvas sees
    /// the middle of it.
    /// Applies `filter` on an already-drawn `below` surface covering this
    /// painter's grid, without widening `below`.
    fn apply_filter_on_drawn(
        &mut self,
        drawn: Surface,
        filter: &Layer,
        parent: Affine,
        in_floats: bool,
    ) -> Result<Surface> {
        let (drawn, changed, transform, region, cut) = match &filter.projection {
            None => {
                let transform = parent * filter.transform;
                if flattens(transform) {
                    // It covers nothing, so it applies nowhere.
                    return Ok(drawn);
                }
                let original = filter
                    .effects
                    .iter()
                    .any(Effect::reads_original)
                    .then(|| Drawing::Cpu(Pixels::transparent(self.width, self.height)));
                let mut changed = drawn.duplicate(self.accel)?;
                let mut bounds = filter.bounds;
                for effect in &filter.effects {
                    if effect.is_time_displace() {
                        let space = self.space(effect, transform, filter, bounds)?;
                        self.apply_time_displace_surface(
                            &mut changed,
                            effect,
                            transform,
                            &space,
                            in_floats,
                        )?;
                    } else if effect.is_echo() {
                        self.apply_echo_surface(&mut changed, effect, transform, in_floats)?;
                    } else {
                        let space = self.space_with_original(
                            effect,
                            transform,
                            filter,
                            bounds,
                            original.as_ref(),
                        )?;
                        changed.effect(effect, &space, self.accel)?;
                    }
                    bounds = bounds.map(|b| effect.grown(b));
                }
                // Where it draws, by its alpha; a filter layer drawing
                // nothing applies everywhere.
                let region = match filter.children.is_empty() {
                    true => None,
                    false => Some(self.drawn_alone_surface(&filter.children, transform)?),
                };
                let cut = self.cut(&filter.masks, transform, drawn.is_held())?;
                (drawn, changed, transform, region, cut)
            }
            Some(projection) => {
                let maps = [Homography::from(parent) * projection.matrix];
                let extent = match (filter.children.is_empty(), filter.bounds) {
                    (false, _) => projected::nodes_extent(&filter.children),
                    (true, Some(bounds)) => Extent::Box(bounds),
                    (true, None) => Extent::Everywhere,
                };
                let reach = projected::mask_reach(&filter.masks);
                let Some(plan) = Plan::new(extent, Some(reach), &maps, self.width, self.height)
                else {
                    // None of it is seen, so it applies nowhere.
                    return Ok(drawn);
                };
                let region = self.laid(&plan, &maps, |sub| {
                    let mut pixels = match filter.children.is_empty() {
                        true => {
                            let mut whole = sub.alone();
                            whole.ctx.set_transform(plan.local);
                            whole.ctx.set_paint(Color::WHITE.to_vello());
                            whole.ctx.fill_rect(&filter.bounds.unwrap_or(plan.region));
                            Pixels::from_pixmap(&whole.rendered())
                        }
                        false => sub.drawn_alone(&filter.children, plan.local)?,
                    };
                    if let Some(Kept::Values(cut)) = sub.cut(&filter.masks, plan.local, false)? {
                        par::each_with(pixels.data_mut(), &cut, |_, pixel, &kept| {
                            *pixel = pixel.map(|c| c * kept);
                        });
                    }
                    sub.draw_pixels(Surface::Cpu(pixels))
                })?;
                let transform = maps[0]
                    .tangent(plan.seen)
                    .unwrap_or(parent * filter.transform);
                // A filter draws nothing of its own, so its original is empty:
                // what lies below it is only what its effects start from.
                let original = filter
                    .effects
                    .iter()
                    .any(Effect::reads_original)
                    .then(|| Drawing::Cpu(Pixels::transparent(self.width, self.height)));
                let mut changed = drawn.duplicate(self.accel)?;
                let mut bounds = filter.bounds;
                for effect in &filter.effects {
                    if effect.is_time_displace() {
                        let space = self.space(effect, transform, filter, bounds)?;
                        self.apply_time_displace_surface(
                            &mut changed,
                            effect,
                            transform,
                            &space,
                            in_floats,
                        )?;
                    } else if effect.is_echo() {
                        self.apply_echo_surface(&mut changed, effect, transform, in_floats)?;
                    } else {
                        let space = self.space_with_original(
                            effect,
                            transform,
                            filter,
                            bounds,
                            original.as_ref(),
                        )?;
                        changed.effect(effect, &space, self.accel)?;
                    }
                    bounds = bounds.map(|b| effect.grown(b));
                }
                (drawn, changed, transform, Some(region), None)
            }
        };
        let _ = transform;
        self.mix_filter(drawn, changed, filter, parent, region, cut)
    }

    /// Mixes a filter's `changed` output into `drawn` by its opacity, region,
    /// masks, matte, and blend mode.
    fn mix_filter(
        &self,
        drawn: Surface,
        changed: Surface,
        filter: &Layer,
        parent: Affine,
        region: Option<Surface>,
        cut: Option<Kept>,
    ) -> Result<Surface> {
        let matte = filter
            .matte
            .as_ref()
            .map(|matte| self.matte_share(matte, parent))
            .transpose()?;
        // The region's alpha, read on the CPU when its pixels are there.
        let region_alpha = match &region {
            Some(Surface::Cpu(pixels)) => {
                Some(pixels.data().iter().map(|p| p[3]).collect::<Vec<f32>>())
            }
            Some(Surface::Kept(cut)) => Some(cut.whole().data().iter().map(|p| p[3]).collect()),
            Some(Surface::Held(_)) | None => None,
        };
        let region_share = match (&region, &region_alpha) {
            (Some(Surface::Held(held)), _) => Some(Share::Alpha(held)),
            (_, Some(alpha)) => Some(Share::Values(alpha.as_slice())),
            _ => None,
        };
        let amount = [
            cut.as_ref().map(Kept::share),
            matte.as_ref().map(Matted::share),
            region_share,
        ]
        .into_iter()
        .flatten()
        .fold(Amount::constant(filter.opacity), Amount::and);
        let mut mixed = drawn;
        match filter.blend {
            BlendMode::Normal => mixed.mix(&changed, &amount, self.accel)?,
            mode => mixed.lay(&changed, mode, &amount, self.accel)?,
        }
        drop(amount);
        Ok(mixed)
    }

    fn filter(&mut self, below: &[Node], filter: &Layer, parent: Affine) -> Result<()> {
        let steep = !self.floats()
            && (filter.blend.steep() || filter.effects.iter().any(Effect::steep))
            && filter.opacity > 0.0
            && !filter.effects.is_empty();
        let in_floats = self.floats() || steep;
        let draw_below = |painter: &Painter<'a>, nodes: &[Node], tx: Affine| match steep {
            true => painter.drawn_alone_surface_in_floats(nodes, tx),
            false => painter.drawn_alone_surface(nodes, tx),
        };
        if filter.opacity <= 0.0 || filter.effects.is_empty() {
            let drawn = draw_below(self, below, parent)?;
            return self.draw_pixels(drawn);
        }
        // Inside a widened adjusting-layer buffer, isolate any adjusting layer
        // whose effects depend on the grid's origin or dimensions (such as
        // `edges: repeat` blurs, `cartoon`, `grain`, or stacked spatial
        // distortions) onto the true composition frame window ([D516]).
        if let Some([fx, fy, fw, fh]) = self.frame_window
            && !filter_widening_safe(filter)
        {
            let mut drawn_wide = draw_below(self, below, parent)?;
            let mut frame = match in_floats {
                true => self.in_floats(fw, fh),
                false => Painter::new(
                    fw,
                    fh,
                    self.options,
                    self.level,
                    Arc::clone(&self.reads),
                    self.accel,
                ),
            };
            frame.screen = self.screen.under(Homography::from(Affine::translate((
                f64::from(fx),
                f64::from(fy),
            ))));
            let drawn_frame = frame.crop_surface_ref(&drawn_wide, fx, fy)?;
            let unshift = Affine::translate((-f64::from(fx), -f64::from(fy)));
            let mixed_frame =
                frame.apply_filter_on_drawn(drawn_frame, filter, unshift * parent, in_floats)?;
            self.replace_subrect(&mut drawn_wide, mixed_frame, [fx, fy, fw, fh])?;
            return self.draw_pixels(drawn_wide);
        }
        if filter.projection.is_none() {
            let transform = parent * filter.transform;
            if flattens(transform) {
                // It covers nothing, so it applies nowhere.
                let drawn = draw_below(self, below, parent)?;
                return self.draw_pixels(drawn);
            }
            if let Some([left, top, wide, high]) =
                self.filter_widened_grid(below, filter, transform, parent)
            {
                let shift = Affine::translate((f64::from(left), f64::from(top)));
                let mut sub = match in_floats {
                    true => self.in_floats(wide, high),
                    false => Painter::new(
                        wide,
                        high,
                        self.options,
                        self.level,
                        Arc::clone(&self.reads),
                        self.accel,
                    ),
                };
                if let Some(to_here) = Homography::from(shift).inverse() {
                    sub.screen = self.screen.under(to_here);
                }
                sub.frame_window = match self.frame_window {
                    Some([fx, fy, fw, fh]) => Some([fx + left, fy + top, fw, fh]),
                    None => Some([left, top, self.width, self.height]),
                };
                let drawn_wide = sub.drawn_alone_surface(below, shift * parent)?;
                let mut changed_wide = drawn_wide.duplicate(sub.accel)?;
                let sub_transform = shift * transform;
                let mut bounds = filter.bounds;
                for effect in &filter.effects {
                    let space =
                        sub.space_with_original(effect, sub_transform, filter, bounds, None)?;
                    changed_wide.effect(effect, &space, sub.accel)?;
                    bounds = bounds.map(|b| effect.grown(b));
                }
                let drawn = self.crop_surface(drawn_wide, left, top)?;
                let changed = self.crop_surface(changed_wide, left, top)?;
                // Where it draws, by its alpha; a filter layer drawing
                // nothing applies everywhere.
                let region = match filter.children.is_empty() {
                    true => None,
                    false => Some(self.drawn_alone_surface(&filter.children, transform)?),
                };
                let cut = self.cut(&filter.masks, transform, drawn.is_held())?;
                let mixed = self.mix_filter(drawn, changed, filter, parent, region, cut)?;
                return self.draw_pixels(mixed);
            }
        }
        let drawn = draw_below(self, below, parent)?;
        let mixed = self.apply_filter_on_drawn(drawn, filter, parent, in_floats)?;
        self.draw_pixels(mixed)
    }

    /// Draws a layer: its children, in a buffer of their own when it is
    /// isolated, then its effects on that buffer, then lays it on what is
    /// below with its opacity, blend mode, clip and matte. A projected
    /// layer's buffer is in its own coordinates and laid through its
    /// projection.
    fn layer(&mut self, layer: &Layer, parent: Affine) -> Result<()> {
        if !layer.finishes.is_empty() {
            if layer.opacity <= 0.0 {
                return self.nothing_laid(layer.blend);
            }
            return self.finished(layer, parent);
        }
        self.layer_body(layer, parent, false)
    }

    /// Draws `layer`, or, with `as_body`, its body alone at full opacity,
    /// normal blend, and without its finishes, borrowing the original nodes
    /// so [`crate::identity::Identities`] never sees a freed clone address.
    fn layer_body(&mut self, layer: &Layer, parent: Affine, as_body: bool) -> Result<()> {
        let base_opacity = if as_body { 1.0 } else { layer.opacity };
        let blend = if as_body {
            BlendMode::Normal
        } else {
            layer.blend
        };
        let isolated = if as_body {
            layer.is_body_isolated()
        } else {
            layer.is_isolated()
        };
        let floated = if as_body {
            children_laid_in_floats(layer, self.floats())
        } else {
            laid_in_floats(layer, self.floats())
        };
        let makes_px = if as_body {
            makes_body_pixels(layer)
        } else {
            makes_pixels(layer)
        };
        let body_floats = self.floats() || self.steep_depth > 0 || blend.steep();
        // A layer that holds one drawn on its own px ([D122], [D393]) or one
        // shrunk with fine-reach effects drawn whole ([D76], [D505]) is laid
        // in floats when the context would otherwise hold it open.
        //
        // [D393]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D393-magnified-uncollapsed-compositions-resample-at-fast.md
        // [D505]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D505-shrunk-fine-reach-layers-draw-whole-at-fast.md
        let child_tx = parent * layer.transform * projected::leading_move(layer);
        let holds_own = self.open == 0
            && isolated
            && (projected::holds_own_px(&layer.children, child_tx)
                || projected::holds_whole_scale(&layer.children, child_tx));
        let steps = Steps::of(
            layer,
            children_floated(layer, body_floats) || holds_own,
            body_floats,
        );
        // A transparent layer draws nothing, effects included.
        let opacity = base_opacity * steps.moved.opacity;
        if opacity <= 0.0 {
            return self.nothing_laid(blend);
        }
        if layer.crossing {
            return self.crossing(layer, parent);
        }
        if let Some(projection) = &layer.projection {
            let density = Density::AtLeast(0.0);
            return self.projected(
                layer, projection, &steps, opacity, blend, parent, density, as_body,
            );
        }
        // A layer rasterised as pixels, where it lands magnified, is drawn on
        // its own px at either quality ([D122], [D393]).
        let own = (self.open == 0)
            .then(|| projected::own_px(layer, parent))
            .flatten();
        if let Some(flat) = self.whole_box(layer, parent) {
            let density = own.map_or(Density::AtLeast(0.0), Density::Exactly);
            if !flat.samples.is_empty() {
                // The projection lays the drawing at each move, so the
                // drawing itself has none left.
                let once = self.reads.held(Layer {
                    motion: Vec::new(),
                    ..layer.clone()
                });
                let steps = Steps::of(
                    &once,
                    children_floated(&once, body_floats) || holds_own,
                    body_floats,
                );
                return self.projected(
                    &once, &flat, &steps, opacity, blend, parent, density, as_body,
                );
            }
            return self.projected(
                layer, &flat, &steps, opacity, blend, parent, density, as_body,
            );
        }
        if let Some(scale) = own {
            let flat = Projection::new(Homography::from(layer.transform));
            let density = Density::Exactly(scale);
            return self.projected(
                layer, &flat, &steps, opacity, blend, parent, density, as_body,
            );
        }
        let transform = parent * layer.transform;
        if !isolated {
            return self.nodes(&layer.children, transform);
        }
        if flattens(transform) {
            return self.nothing_laid(blend);
        }
        // A shrunk layer whose effects read a few px is drawn at its own size
        // at either quality, as a plane laid down through its transform
        // ([D76], [D505]), when it is laid on the float canvas itself rather
        // than inside a layer the context holds open.
        //
        // [D505]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D505-shrunk-fine-reach-layers-draw-whole-at-fast.md
        if let Some(own) = projected::whole_scale(layer, parent).filter(|_| self.open == 0) {
            let flat = Projection::new(Homography::from(layer.transform));
            let density = Density::AtLeast(own);
            return self.projected(
                layer, &flat, &steps, opacity, blend, parent, density, as_body,
            );
        }
        // An effect that reads round each pixel, run on the canvas's grid,
        // finds that grid cut where the canvas ends: what it gives near the
        // edge would hang on how far the canvas goes. Such a layer is drawn
        // on a grid of the canvas's own px, widened past the edges by what
        // its effects read, and moves among them bring in, and laid back
        // px for px.
        if let Some(grid) = self.widened_grid(layer, transform, parent, makes_px) {
            return self.widened(
                layer, &steps, opacity, blend, parent, transform, grid, as_body,
            );
        }
        // On the float canvas, a layer that makes pixels is laid in floats,
        // and so is one that blends otherwise than source-over with what
        // the canvas holds; one inside a layer open in the context blends
        // with that layer's buffer, which the context holds. A layer that
        // blends by a mode only the canvas lays, or holds one, is laid in
        // floats at either quality: every layer it sits in is too, so it
        // is never inside a layer open in the context.
        let blends_with_canvas = self.blends_with_canvas(blend);
        debug_assert!(
            !floated || self.open == 0,
            "a layer laid in floats sits in no layer open in the context"
        );
        if (self.floats() && makes_px) || blends_with_canvas || floated || holds_own {
            return self.floated(layer, &steps, opacity, blend, parent);
        }
        self.pending = true;
        // The matte is drawn in the coordinates the layer's parent gives, as
        // the layer's siblings are; the rasteriser applies masks untransformed.
        let mask = layer
            .matte
            .as_ref()
            .map(|matte| self.mask(matte, parent))
            .transpose()?;
        self.ctx.set_transform(transform);
        let clip = layer.shown_clip().as_ref().map(Clip::outline);
        let clip = clip.as_ref().map(|(path, rule)| {
            self.ctx.set_fill_rule(rule.to_vello());
            fine::lines(path, transform)
        });
        if blend.steep() || blend.steep_below() {
            self.precise_ctx = true;
        }
        self.ctx.push_layer(
            clip.as_deref(),
            Some(blend.to_vello()),
            Some(opacity),
            mask,
            None,
        );
        self.open += 1;
        let is_steep = blend.steep();
        if is_steep {
            self.steep_depth += 1;
        }
        let drawn = self.content(layer, &steps, transform, parent);
        // Pop even after a failure, so the context's layers stay balanced.
        if is_steep {
            self.steep_depth -= 1;
        }
        self.ctx.pop_layer();
        self.open -= 1;
        drawn
    }

    /// Draws a layer that carries finishes ([D99], [D171]): renders its body
    /// at full opacity onto a landing float buffer (widened to capture any
    /// off-canvas shadow source within finish reach), renders each finish in
    /// list order over the target canvas scaled by the layer's opacity, and
    /// lays the cropped body on top with the layer's own blend mode and
    /// opacity.
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    /// [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md
    fn finished(&mut self, layer: &Layer, parent: Affine) -> Result<()> {
        let opacity = layer.opacity.clamp(0.0, 1.0);
        let [left, top, wide, high] = self.finish_grid(layer, &layer.finishes, parent);
        let mut sub = self.in_floats(wide, high);
        if left > 0 || top > 0 {
            let shift = Affine::translate((-f64::from(left), -f64::from(top)));
            sub.screen = self.screen.under(Homography::from(shift));
        }
        let body_parent = Affine::translate((f64::from(left), f64::from(top))) * parent;
        sub.layer_body(layer, body_parent, true)?;
        let landed = sub.finish()?.into_pixels(self.accel)?;
        // Inset shades and outlines change the body itself, so the shadows
        // under it are cast from the body as it shows ([D226]).
        let landed = crate::finish::style_body(landed, &layer.finishes, body_parent);

        let out_crop = [left, top, self.width, self.height];
        let amount = Amount::constant(opacity);
        let has_over = layer
            .finishes
            .iter()
            .any(|f| matches!(f, Finish::BevelEmboss(_) | Finish::GradientOverlay(_)));
        for finish in &layer.finishes {
            if let Finish::Shadow(shadow) = finish
                && (shadow.opacity > 0.0 || shadow.mode.keeps_below())
            {
                let shadow_pixels = crate::finish::render_shadow(&landed, shadow, parent, out_crop);
                self.lay_on_canvas(&Surface::Cpu(shadow_pixels), shadow.mode, &amount)?;
            }
        }
        if has_over {
            let mut body_pixels = crate::finish::crop_pixels(landed.clone(), out_crop);
            let mut outer_bevels = Vec::new();
            for finish in &layer.finishes {
                match finish {
                    Finish::Shadow(_) | Finish::Inset(_) | Finish::Outline(_) => {}
                    Finish::GradientOverlay(grad) => {
                        crate::finish::apply_gradient_overlay(
                            &mut body_pixels,
                            &landed,
                            grad,
                            out_crop,
                        );
                    }
                    Finish::BevelEmboss(bevel) => {
                        if let Some(outer) = crate::finish::apply_bevel_emboss(
                            &mut body_pixels,
                            &landed,
                            bevel,
                            parent,
                            out_crop,
                        ) {
                            outer_bevels.push(outer);
                        }
                    }
                }
            }
            for outer in outer_bevels {
                self.lay_on_canvas(&Surface::Cpu(outer), BlendMode::Normal, &amount)?;
            }
            self.lay_on_canvas(&Surface::Cpu(body_pixels), layer.blend, &amount)
        } else {
            let body_pixels = crate::finish::crop_pixels(landed, out_crop);
            self.lay_on_canvas(&Surface::Cpu(body_pixels), layer.blend, &amount)
        }
    }

    /// Widened landing grid `[left, top, wide, high]` for a finished layer,
    /// adding padding only where finishes pull off-canvas pixels into the
    /// visible frame.
    fn finish_grid(&self, body: &Layer, finishes: &[Finish], parent: Affine) -> [u16; 4] {
        const MAX_FINISH_PAD: f64 = 1024.0;
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        let canvas = Rect::new(0.0, 0.0, w, h);
        let mut needed = canvas;
        for finish in finishes {
            match finish {
                Finish::Shadow(shadow) => {
                    if shadow.opacity <= 0.0 && !shadow.mode.keeps_below() {
                        continue;
                    }
                    let (offset, _, _, [rx, ry]) =
                        crate::finish::shadow_offset_and_reach(shadow, parent);
                    let rx = f64::from(rx);
                    let ry = f64::from(ry);
                    let source = Rect::new(
                        -offset.x - rx,
                        -offset.y - ry,
                        w - offset.x + rx,
                        h - offset.y + ry,
                    );
                    needed = needed.union(source);
                }
                Finish::Inset(_) | Finish::Outline(_) => {
                    let [sx, sy] = [
                        parent.as_coeffs()[0].hypot(parent.as_coeffs()[1]),
                        parent.as_coeffs()[2].hypot(parent.as_coeffs()[3]),
                    ];
                    let reach = f64::from(crate::finish::body_reach(finish));
                    needed = needed.union(canvas.inflate(reach * sx, reach * sy));
                }
                Finish::BevelEmboss(bevel) => {
                    if bevel.size <= 0.0 || bevel.depth <= 0.0 {
                        continue;
                    }
                    let [rx, ry] = crate::finish::bevel_reach(bevel, parent);
                    let source = Rect::new(
                        -f64::from(rx),
                        -f64::from(ry),
                        w + f64::from(rx),
                        h + f64::from(ry),
                    );
                    needed = needed.union(source);
                }
                Finish::GradientOverlay(_) => {}
            }
        }
        if needed == canvas {
            return [0, 0, self.width, self.height];
        }
        let grid = match projected::landed_extent(body, parent) {
            Extent::Nothing => return [0, 0, self.width, self.height],
            Extent::Everywhere => needed,
            Extent::Box(drawn) => needed.intersect(drawn.inflate(2.0, 2.0)).union(canvas),
        };
        if !grid.x0.is_finite()
            || !grid.y0.is_finite()
            || !grid.x1.is_finite()
            || !grid.y1.is_finite()
        {
            return [0, 0, self.width, self.height];
        }
        let out = |v: f64| {
            if v > 0.0 {
                (v.ceil() + 2.0).min(MAX_FINISH_PAD)
            } else {
                0.0
            }
        };
        let mut l = out(-grid.x0);
        let mut t = out(-grid.y0);
        let mut r = out(grid.x1 - w);
        let mut bt = out(grid.y1 - h);
        let max_x = f64::from(MOST_SIDE) - w;
        if l + r > max_x {
            let scale = max_x / (l + r);
            l = (l * scale).floor();
            r = (r * scale).floor();
        }
        let max_y = f64::from(MOST_SIDE) - h;
        if t + bt > max_y {
            let scale = max_y / (t + bt);
            t = (t * scale).floor();
            bt = (bt * scale).floor();
        }
        [l as u16, t as u16, (w + l + r) as u16, (h + t + bt) as u16]
    }

    /// The plane a flat layer is drawn on when its effects read anywhere in
    /// its box and the box leaves the canvas, or one an effect grows it to
    /// before another reads it does ([`read_box`]): its own transform, as a
    /// projection, so it draws on a buffer of its whole box as a projected
    /// layer does. On the canvas's grid, the part of the box off the canvas
    /// would never be drawn, and an effect that reads it (a polar
    /// conversion, a wrap, a lens) would read nothing there. `None` for any
    /// other layer.
    ///
    /// A layer with motion-blur moves takes them as samples of the
    /// projection, which lays the whole drawing at each ([D410]). They
    /// bring in what its effects drew past the canvas too, so the box its
    /// last effect leaves counts among those read. One with a corner pin
    /// keeps its moves: its pin lays it at each moment by itself.
    ///
    /// [D410]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D410-a-moved-drawing-whose-effects-read-its-whole-box-is-drawn-whole.md
    fn whole_box(&self, layer: &Layer, parent: Affine) -> Option<Projection> {
        if projected::grid_reach(layer).is_some() {
            return None;
        }
        let moves = !layer.motion.is_empty();
        if moves && layer.effects.iter().any(Effect::pins) {
            return None;
        }
        let read = read_box(layer)?;
        let read = match moves {
            true => layer
                .effects
                .iter()
                .fold(layer.bounds?, |b, effect| effect.grown(b))
                .union(read),
            false => read,
        };
        let landed = (parent * layer.transform).transform_rect_bbox(read);
        let canvas = self.frame_rect();
        if landed.union(canvas) == canvas {
            return None;
        }
        Some(Projection {
            samples: layer
                .motion
                .iter()
                .map(|step| Homography::from(*step * layer.transform))
                .collect(),
            ..Projection::new(Homography::from(layer.transform))
        })
    }

    /// The grid a flat layer whose effects on its pixels read a few px
    /// round each pixel, or move them, is drawn on when what they read
    /// passes the canvas's edges: `[left, top, width, height]`, the whole
    /// px added before the canvas each way and the grid's size. What the
    /// grid must hold is found from the canvas back through the effects:
    /// each that reads round a pixel widens it by how far, each move takes
    /// it to where its px come from. It is cut to where the layer draws at
    /// any step, beyond which all is clear. A drawing moved for motion
    /// blur ([`Layer::motion`], in the coordinates `parent` takes to the
    /// canvas) must hold, after its effects, all its moves bring onto the
    /// canvas: a fast layer half off the canvas brings in what lies past
    /// its edge. An effect that reads its whole box reads, on a layer
    /// without one, the canvas the layer sits on ([`Layer::frame`]), so the
    /// grid holds it all where its composition lands past this canvas's
    /// edges. `None` when the canvas's own grid holds all they read, when
    /// some effect reads the whole box a layer has ([`Painter::whole_box`]
    /// draws those), or when the canvas it sits on lands longer than
    /// [`projected::MAX_SIDE`].
    fn widened_grid(
        &self,
        layer: &Layer,
        transform: Affine,
        parent: Affine,
        makes_px: bool,
    ) -> Option<[u16; 4]> {
        if !makes_px {
            return None;
        }
        let effects = &layer.effects;
        let (start, masks) = match effects.iter().rposition(Effect::pins) {
            Some(_) if !layer.motion.is_empty() => return None,
            Some(last) => (last + 1, 0.0),
            None => {
                let moves = match effects.iter().any(|e| e.reads_original() || e.is_echo()) {
                    true => 0,
                    false => effects
                        .iter()
                        .take_while(|e| e.movement().is_some())
                        .count(),
                };
                (moves, projected::mask_reach(&layer.masks))
            }
        };
        let invertible = |a: Affine| {
            let det = a.determinant();
            det.is_finite() && det.abs() > 1e-12
        };
        if !invertible(transform) {
            return None;
        }
        let [a, b, c, d, ..] = transform.as_coeffs();
        let stretch = (a * a + b * b + c * c + d * d).sqrt();
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        let canvas = Rect::new(0.0, 0.0, w, h);
        // What the effects from step `k` on read of the px at step `k`,
        // for each step on the grid, the canvas after the last.
        let mut needs = vec![canvas; effects.len() + 1];
        for step in &layer.motion {
            let to_canvas = parent * *step * parent.inverse();
            if !invertible(to_canvas) {
                return None;
            }
            let read = to_canvas.inverse().transform_rect_bbox(canvas);
            needs[effects.len()] = needs[effects.len()].union(read);
        }
        let mut whole = false;
        for k in (start..effects.len()).rev() {
            let after = needs[k + 1];
            let effect = &effects[k];
            needs[k] = if let Some(movement) = effect.movement() {
                let moved = transform * movement.transform * transform.inverse();
                if !invertible(moved) {
                    return None;
                }
                after.union(moved.inverse().transform_rect_bbox(after))
            } else {
                match effect.reach() {
                    Reach::Within(by) if !effect.pins() => {
                        let by = f64::from(by) * stretch;
                        after.inflate(by, by)
                    }
                    _ if effect.pins() || layer.bounds.is_some() => return None,
                    // The box of a layer without one is the canvas it sits
                    // on, which leaves this one with its composition.
                    _ => {
                        whole = true;
                        after.union(transform.transform_rect_bbox(layer.frame?))
                    }
                }
            };
        }
        let by = masks * stretch;
        let content = needs[start].inflate(by, by);
        needs[..=start].fill(content);
        let finite = |r: &Rect| [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite());
        if !needs.iter().all(finite) || needs[0] == canvas {
            return None;
        }
        // A canvas laid far larger than this one is no grid to draw on.
        if whole && needs[0].width().max(needs[0].height()) > projected::MAX_SIDE {
            return None;
        }
        // At each step, the px the grid must hold: where the layer draws
        // then, within what the effects read of it from the first step on,
        // as one grid holds every step. What an effect that spills makes
        // ([`Effect::spills`]: it reads past the grid's edge as clear) is
        // held only where the effects after it read it: a far-reaching
        // shadow or glow so widens the grid round what it reads, not by its
        // whole reach on every side. An effect that does not spill, such
        // as a blur repeating its edges, sees where the grid ends, so what
        // it makes is held as far as anything is read.
        let mut grid: Option<Rect> = None;
        for (k, need) in needs.iter().enumerate() {
            let cut = k <= start || effects[k - 1].spills().is_some();
            let need = if cut { *need } else { needs[0] };
            let held = match projected::extent_of(layer, &effects[..k]) {
                Extent::Nothing => continue,
                Extent::Everywhere => need,
                Extent::Box(b) => {
                    need.intersect(transform.transform_rect_bbox(b).inflate(2.0, 2.0))
                }
            };
            if held.width() >= 0.0 && held.height() >= 0.0 {
                grid = Some(grid.map_or(held, |g| g.union(held)));
            }
        }
        let grid = grid?;
        let out = |v: f64| if v > 0.0 { v.ceil() + 2.0 } else { 0.0 };
        let (l, t) = (out(-grid.x0), out(-grid.y0));
        let (r, bt) = (out(grid.x1 - w), out(grid.y1 - h));
        if l + t + r + bt == 0.0 {
            return None;
        }
        let wide = w + l + r;
        let high = h + t + bt;
        let most = f64::from(MOST_SIDE);
        if !(wide <= most && high <= most) {
            return None;
        }
        Some([l as u16, t as u16, wide as u16, high as u16])
    }

    /// The composition frame rectangle inside this painter's grid:
    /// [`Self::frame_window`] inside a widened adjusting-layer buffer, else
    /// the full grid.
    fn frame_rect(&self) -> Rect {
        match self.frame_window {
            Some([fx, fy, fw, fh]) => Rect::new(
                f64::from(fx),
                f64::from(fy),
                f64::from(fx) + f64::from(fw),
                f64::from(fy) + f64::from(fh),
            ),
            None => Rect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height)),
        }
    }

    /// The widened grid `[left, top, width, height]` on which a flat adjusting
    /// layer draws `below` and runs its effects when they read pixels past the
    /// canvas edge as transparent ([`Effect::reads_past_edges`]) and `below`
    /// extends outside the canvas ([D515]). Chains with edge-clamping,
    /// wrapping, growing, moving, pinning, echo, time-displace, or
    /// original-reading effects return `None` and stay on the canvas grid.
    ///
    /// [D515]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D515-adjusting-layer-widens-below-for-off-frame-reads.md
    fn filter_widened_grid(
        &self,
        below: &[Node],
        filter: &Layer,
        transform: Affine,
        parent: Affine,
    ) -> Option<[u16; 4]> {
        if filter.effects.iter().any(|e| {
            e.reads_original()
                || e.is_echo()
                || e.is_time_displace()
                || e.pins()
                || e.movement().is_some()
        }) {
            return None;
        }
        let det = transform.determinant();
        if !det.is_finite() || det.abs() <= 1e-12 {
            return None;
        }
        let [a, b, c, d, ..] = transform.as_coeffs();
        let stretch = (a * a + b * b + c * c + d * d).sqrt();
        if !stretch.is_finite() {
            return None;
        }
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        let canvas = Rect::new(0.0, 0.0, w, h);
        let active = match filter.children.is_empty() {
            true => canvas,
            false => match projected::nodes_extent(&filter.children) {
                Extent::Nothing => return None,
                Extent::Everywhere => canvas,
                Extent::Box(b) => {
                    let r = canvas.intersect(transform.transform_rect_bbox(b).inflate(2.0, 2.0));
                    if r.width() <= 0.0 || r.height() <= 0.0 {
                        return None;
                    }
                    r
                }
            },
        };
        let has_layer_box = filter.bounds.or(filter.frame).is_some();
        let mut need = active;
        for effect in filter.effects.iter().rev() {
            if let Some(by) = effect.reads_past_edges() {
                let by = f64::from(by) * stretch;
                need = need.inflate(by, by);
            } else if effect.is_pointwise_grid_invariant(has_layer_box) {
                // Pointwise grid-invariant effect; leaves the read region unchanged.
            } else {
                return None;
            }
        }
        if ![need.x0, need.y0, need.x1, need.y1]
            .iter()
            .all(|v| v.is_finite())
            || need == active
        {
            return None;
        }
        let below_box = match projected::nodes_extent(below) {
            Extent::Nothing => return None,
            Extent::Everywhere => need,
            Extent::Box(b) => parent.transform_rect_bbox(b).inflate(2.0, 2.0),
        };
        let grid = need.intersect(below_box).union(canvas);
        if ![grid.x0, grid.y0, grid.x1, grid.y1]
            .iter()
            .all(|v| v.is_finite())
        {
            return None;
        }
        let out = |v: f64| if v > 0.0 { v.ceil() + 2.0 } else { 0.0 };
        let (l, t) = (out(-grid.x0), out(-grid.y0));
        let (r, bt) = (out(grid.x1 - w), out(grid.y1 - h));
        if l + t + r + bt == 0.0 {
            return None;
        }
        let wide = w + l + r;
        let high = h + t + bt;
        let most = projected::MAX_SIDE;
        if !(wide <= most && high <= most) {
            return None;
        }
        Some([l as u16, t as u16, wide as u16, high as u16])
    }

    /// Crops a widened surface whose canvas origin sits at `(left, top)` back
    /// to `(self.width, self.height)` on CPU or in the accelerator.
    fn crop_surface(&self, surface: Surface, left: u16, top: u16) -> Result<Surface> {
        let (width, height) = match &surface {
            Surface::Cpu(pixels) => (pixels.width(), pixels.height()),
            Surface::Held(held) => (held.width(), held.height()),
            Surface::Kept(cut) => cut.size(),
        };
        if left == 0 && top == 0 && width == self.width && height == self.height {
            return Ok(surface);
        }
        match surface {
            Surface::Cpu(pixels) => Ok(Surface::Cpu(crate::finish::crop_pixels(
                pixels,
                [left, top, self.width, self.height],
            ))),
            Surface::Kept(cut) => Ok(Surface::Cpu(crate::finish::crop_pixels(
                cut.whole(),
                [left, top, self.width, self.height],
            ))),
            Surface::Held(held) => self.crop_held(&held, left, top),
        }
    }

    /// Crops a borrowed widened surface whose origin sits at `(left, top)`
    /// back to `(self.width, self.height)` without duplicating the full CPU
    /// buffer.
    fn crop_surface_ref(&self, surface: &Surface, left: u16, top: u16) -> Result<Surface> {
        match surface {
            Surface::Cpu(pixels) => {
                let src_w = usize::from(pixels.width());
                let dst_w = usize::from(self.width);
                let dst_h = usize::from(self.height);
                let mut out = Pixels::transparent(self.width, self.height);
                let src = pixels.data();
                let dst = out.data_mut();
                let x0 = usize::from(left);
                let y0 = usize::from(top);
                for row in 0..dst_h {
                    let s = (y0 + row) * src_w + x0;
                    let d = row * dst_w;
                    dst[d..d + dst_w].copy_from_slice(&src[s..s + dst_w]);
                }
                Ok(Surface::Cpu(out))
            }
            Surface::Kept(cut) => Ok(Surface::Cpu(crate::finish::crop_pixels(
                cut.whole(),
                [left, top, self.width, self.height],
            ))),
            Surface::Held(held) => self.crop_held(held, left, top),
        }
    }

    /// Crops a held resident surface from `(left, top)` to `(self.width, self.height)`.
    fn crop_held(&self, held: &crate::accel::Resident, left: u16, top: u16) -> Result<Surface> {
        let landing = Landing {
            to_buffer: Homography::from(Affine::translate((f64::from(left), f64::from(top)))),
            landed: [0, 0, usize::from(self.width), usize::from(self.height)],
            filter: Filter::Footprint,
        };
        held_by(self.accel)
            .project(Texels::Held(held), &[landing], 1.0, self.width, self.height)
            .map(Surface::Held)
    }

    /// Writes `patch` of size `(fw, fh)` into `base` at `[fx, fy]`, leaving
    /// pixels outside `[fx..fx + fw, fy..fy + fh]` unchanged ([D516]).
    fn replace_subrect(
        &self,
        base: &mut Surface,
        patch: Surface,
        [fx, fy, fw, fh]: [u16; 4],
    ) -> Result<()> {
        if fx == 0 && fy == 0 && fw == self.width && fh == self.height {
            *base = patch;
            return Ok(());
        }
        if let Surface::Kept(cut) = base {
            *base = Surface::Cpu(cut.whole());
        }
        let patch = match patch {
            Surface::Kept(cut) => Surface::Cpu(cut.whole()),
            other => other,
        };
        match (base, patch) {
            (Surface::Cpu(dst_pixels), Surface::Cpu(src_pixels)) => {
                let wide_w = usize::from(dst_pixels.width());
                let patch_w = usize::from(fw);
                let patch_h = usize::from(fh);
                let x0 = usize::from(fx);
                let y0 = usize::from(fy);
                let src = src_pixels.data();
                let dst = dst_pixels.data_mut();
                for row in 0..patch_h {
                    let s = row * patch_w;
                    let d = (y0 + row) * wide_w + x0;
                    dst[d..d + patch_w].copy_from_slice(&src[s..s + patch_w]);
                }
                Ok(())
            }
            (base, patch) => {
                let accel = held_by(self.accel);
                let texels = match &patch {
                    Surface::Cpu(p) => Texels::Floats(p),
                    Surface::Held(h) => Texels::Held(h),
                    Surface::Kept(_) => unreachable!("materialised above"),
                };
                let landing = Landing {
                    to_buffer: Homography::from(Affine::translate((
                        -f64::from(fx),
                        -f64::from(fy),
                    ))),
                    landed: [
                        usize::from(fx),
                        usize::from(fy),
                        usize::from(fx) + usize::from(fw),
                        usize::from(fy) + usize::from(fh),
                    ],
                    filter: Filter::Footprint,
                };
                let placed = Surface::Held(accel.project(
                    texels,
                    &[landing],
                    1.0,
                    self.width,
                    self.height,
                )?);
                let wide_w = usize::from(self.width);
                let wide_h = usize::from(self.height);
                let x0 = usize::from(fx);
                let y0 = usize::from(fy);
                let x1 = x0 + usize::from(fw);
                let y1 = y0 + usize::from(fh);
                let mut mask = vec![0.0f32; wide_w * wide_h];
                for y in y0..y1 {
                    mask[y * wide_w + x0..y * wide_w + x1].fill(1.0);
                }
                let amount = Amount::constant(1.0).and(Share::Values(&mask));
                base.mix(&placed, &amount, self.accel)
            }
        }
    }

    /// Draws a flat layer on the widened grid `[left, top, width, height]`
    /// ([`Painter::widened_grid`]), its own coordinates taken there by
    /// `transform` moved by whole px, and lays it back onto the canvas px
    /// for px, blended as a projected layer is.
    #[allow(clippy::too_many_arguments)]
    fn widened(
        &mut self,
        layer: &Layer,
        steps: &Steps<'_>,
        opacity: f32,
        blend: BlendMode,
        parent: Affine,
        transform: Affine,
        [left, top, wide, high]: [u16; 4],
        as_body: bool,
    ) -> Result<()> {
        let shift = Affine::translate((f64::from(left), f64::from(top)));
        let local = shift * transform;
        let landing = Landing {
            to_buffer: Homography::from(shift),
            landed: [0, 0, usize::from(self.width), usize::from(self.height)],
            filter: Filter::Footprint,
        };
        let clip = layer.shown_clip();
        // Motion-blur moves are given in the parent's coordinates, which
        // the shift takes onto the grid.
        let laid = self.laid_by(
            wide,
            high,
            &[landing],
            1.0,
            None,
            self.floats() || blend.steep(),
            |sub| sub.on_plane_in(layer, steps, clip.as_ref(), local, shift * parent, as_body),
        )?;
        self.lay_drawn(layer, laid, opacity, blend, parent)
    }

    /// Draws an isolated flat layer on the float canvas: its content and
    /// effects alone, then laid in floats with its opacity, clip, matte
    /// and blend mode, as the context would lay its buffer.
    fn floated(
        &mut self,
        layer: &Layer,
        steps: &Steps<'_>,
        opacity: f32,
        blend: BlendMode,
        parent: Affine,
    ) -> Result<()> {
        let transform = parent * layer.transform;
        // A steep blend would multiply the 8-bit rounding of a layer drawn
        // `fast` past a level, so such a layer is drawn in floats (D274).
        let mut alone = match blend.steep() {
            true => self.alone_in_floats(),
            false => self.alone(),
        };
        alone.content(layer, steps, transform, parent)?;
        let drawn = alone.finish()?.into_working(self.accel)?;
        let clip = layer
            .shown_clip()
            .map(|clip| self.coverage(&clip, transform));
        let matte = layer
            .matte
            .as_ref()
            .map(|matte| self.matte_share(matte, parent))
            .transpose()?;
        let amount = [
            clip.as_deref().map(Share::Values),
            matte.as_ref().map(Matted::share),
        ]
        .into_iter()
        .flatten()
        .fold(Amount::constant(opacity), Amount::and);
        self.lay_on_canvas(&drawn, blend, &amount)
    }

    /// Draws a projected layer ([D58]): its clipped content, masks and
    /// effects on a buffer of its own in its own coordinates, laid onto the
    /// canvas through each of its maps, then blended with `opacity`, its
    /// blend mode and its matte, as a flat layer is.
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    #[allow(clippy::too_many_arguments)]
    fn projected(
        &mut self,
        layer: &Layer,
        projection: &Projection,
        steps: &Steps<'_>,
        opacity: f32,
        blend: BlendMode,
        parent: Affine,
        density: Density,
        as_body: bool,
    ) -> Result<()> {
        if !layer.motion.is_empty() {
            return Err(Diagnostic::new(
                Kind::Conflict,
                "a projected layer also has affine motion-blur moves",
            )
            .expected("motion blur of a projected layer as `Projection::samples`"));
        }
        let in_floats = self.floats() || blend.steep();
        if let Some(solid) = &projection.solid {
            return match self.solid(layer, projection, solid, steps, parent, as_body, in_floats)? {
                Some((laid, _)) => self.lay_drawn(layer, laid, opacity, blend, parent),
                None => self.nothing_laid(blend),
            };
        }
        if let Some(roll) = &projection.roll {
            let how = (density, as_body, in_floats);
            return match self.rolled(layer, projection, roll, steps, parent, how)? {
                Some(laid) => self.lay_drawn(layer, laid, opacity, blend, parent),
                None => self.nothing_laid(blend),
            };
        }
        let to_canvas = Homography::from(parent);
        let maps: Vec<Homography> = match projection.samples.is_empty() {
            true => vec![to_canvas * projection.matrix],
            false => projection.samples.iter().map(|s| to_canvas * *s).collect(),
        };
        let Some(plan) = Plan::for_layer(layer, &maps, self.width, self.height, density) else {
            return self.nothing_laid(blend);
        };
        let clip = layer.shown_clip();
        let lighting = projection.lighting.as_deref();
        let canvas = self.screen.px_of(parent);
        let laid = self.laid_lit(&plan, &maps, lighting, in_floats, |sub| {
            sub.screen.canvas = canvas;
            sub.on_plane(layer, steps, clip.as_ref(), plan.local, as_body)
        })?;
        self.lay_drawn(layer, laid, opacity, blend, parent)
    }

    /// What a solid draws on this painter's grid ([D161]), and how it casts
    /// for the depth of its faces: its layer's content, masks and effects
    /// drawn once on a buffer in its own coordinates, as a plane's are,
    /// planned for every depth of the slab the canvas sees; that buffer
    /// gives its caps and the colours of its walls and bevel
    /// ([`crate::solid::Caster::draw`]). `None` when none of it shows.
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    #[allow(clippy::too_many_arguments)]
    fn solid(
        &self,
        layer: &Layer,
        projection: &Projection,
        solid: &crate::SolidDraw,
        steps: &Steps<'_>,
        parent: Affine,
        as_body: bool,
        in_floats: bool,
    ) -> Result<Option<(Surface, crate::solid::Caster)>> {
        let to_canvas = Homography::from(parent);
        let maps = crate::solid::slices(to_canvas * projection.matrix, to_canvas * solid.back);
        // Its walls may stand out from what it draws, their corners more.
        let wide = solid.bevel_out.max(0.0) * crate::solid::MITER;
        let density = Density::AtLeast(0.0);
        let Some(plan) =
            Plan::for_layer_inflated(layer, wide, &maps, self.width, self.height, density)
        else {
            return Ok(None);
        };
        let Some(to_view) = Some(solid.from_parent * parent.inverse()).filter(Affine::is_finite)
        else {
            return Ok(None);
        };
        let per_unit = plan.local.determinant().abs().sqrt().max(1e-9);
        let Some(caster) = crate::solid::Caster::new(
            solid.clone(),
            &layer.children,
            crate::solid::CHORD / per_unit,
            to_view,
        ) else {
            return Ok(None);
        };
        let mut sub = match in_floats {
            true => self.in_floats(plan.width, plan.height),
            false => Painter::new(
                plan.width,
                plan.height,
                self.options,
                self.level,
                Arc::clone(&self.reads),
                self.accel,
            ),
        };
        if let Some(to_here) = plan
            .landing(&maps, 0)
            .and_then(|landing| landing.to_buffer.inverse())
        {
            sub.screen = self.screen.under(to_here);
        }
        sub.screen.canvas = self.screen.px_of(parent);
        let clip = layer.shown_clip();
        sub.on_plane(layer, steps, clip.as_ref(), plan.local, as_body)?;
        let cap = match sub.finish()? {
            Drawn::Bytes(pixmap) => Pixels::from_pixmap(&pixmap),
            Drawn::Floats(surface) => surface.into_pixels(self.accel)?,
        };
        let caster = caster.opened(&cap);
        let lighting = projection.lighting.as_deref();
        let drawn = caster.draw(&cap, &plan, &maps, lighting, self.width, self.height);
        Ok(Some((Surface::Cpu(drawn), caster)))
    }

    /// What a rolled layer draws on this painter's grid ([D462]): its
    /// content, masks and effects drawn once on a buffer in its own
    /// coordinates, as dense as `density` says and as it is seen, or as its
    /// own px where it is seen larger, then cast
    /// ([`crate::RollDraw::draw`]). `None` when none of it shows.
    ///
    /// [D462]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md
    fn rolled(
        &self,
        layer: &Layer,
        projection: &Projection,
        roll: &crate::RollDraw,
        steps: &Steps<'_>,
        parent: Affine,
        (density, as_body, in_floats): (Density, bool, bool),
    ) -> Result<Option<Surface>> {
        let Some(to_view) = Some(roll.from_parent * parent.inverse()).filter(Affine::is_finite)
        else {
            return Ok(None);
        };
        let Some(seen) = roll.density(self.width, self.height) else {
            return Ok(None);
        };
        let density = match density {
            // It is a picture that is rolled, of its own px at the most.
            Density::AtLeast(least) => Density::Exactly(seen.max(least).min(1.0)),
            exactly @ Density::Exactly(_) => exactly,
        };
        // All of what is rolled, wherever the canvas sees it.
        let whole = Homography::from(Affine::translate(-roll.bounds.origin().to_vec2()));
        let extent = projected::Extent::Box(roll.bounds);
        let maps = [whole];
        let Some(plan) = Plan::at(extent, None, &maps, self.width, self.height, density) else {
            return Ok(None);
        };
        let mut sub = match in_floats {
            true => self.in_floats(plan.width, plan.height),
            false => Painter::new(
                plan.width,
                plan.height,
                self.options,
                self.level,
                Arc::clone(&self.reads),
                self.accel,
            ),
        };
        let clip = layer.shown_clip();
        sub.on_plane(layer, steps, clip.as_ref(), plan.local, as_body)?;
        let drawing = match sub.finish()? {
            Drawn::Bytes(pixmap) => Pixels::from_pixmap(&pixmap),
            Drawn::Floats(surface) => surface.into_pixels(self.accel)?,
        };
        let lighting = projection.lighting.as_deref();
        let size = (self.width, self.height);
        let drawn = roll.draw(&drawing, plan.local, to_view, lighting, size);
        Ok(Some(Surface::Cpu(drawn)))
    }

    /// Draws a group of planes that cross ([D131]): each of its children,
    /// a projected layer, laid alone onto the canvas's grid as a projected
    /// layer is, then all composited px by px, the farthest first
    /// ([`crossing::composite`]), and laid on what is below.
    ///
    /// [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
    fn crossing(&mut self, group: &Layer, parent: Affine) -> Result<()> {
        let to_canvas = Homography::from(parent);
        let mut planes = Vec::with_capacity(group.children.len());
        for child in &group.children {
            let Node::Layer(layer) = child else {
                continue;
            };
            if let Some(sphere) = sphere_of(layer) {
                // A sphere is drawn alone onto the canvas's grid, effects,
                // opacity and matte included, and is as near as its surface.
                let Some(back) =
                    Some((parent * layer.transform).inverse()).filter(|back| back.is_finite())
                else {
                    continue;
                };
                let drawn = self.drawn_alone_surface(std::slice::from_ref(child), parent)?;
                planes.push(crossing::Plane {
                    pixels: drawn.into_pixels(self.accel)?,
                    opacity: 1.0,
                    nearness: crossing::Nearness::Sphere(Box::new(sphere.clone()), back),
                });
                continue;
            }
            let Some(projection) = &layer.projection else {
                continue;
            };
            let steps = Steps::of(layer, children_floated(layer, self.floats()), self.floats());
            let opacity = layer.opacity * steps.moved.opacity;
            if opacity <= 0.0 {
                continue;
            }
            if let Some(solid) = &projection.solid {
                // A solid is drawn alone onto the canvas's grid and is as
                // near as the face its ray meets (D161).
                if let Some((laid, caster)) = self.solid(
                    layer,
                    projection,
                    solid,
                    &steps,
                    parent,
                    false,
                    self.floats(),
                )? {
                    planes.push(crossing::Plane {
                        pixels: self.matted_member(layer, laid.into_pixels(self.accel)?, parent)?,
                        opacity,
                        nearness: crossing::Nearness::Solid(Box::new(caster)),
                    });
                }
                continue;
            }
            let matrix = to_canvas * projection.matrix;
            // A plane seen edge-on covers no px to resolve.
            let Some(back) = matrix.inverse() else {
                continue;
            };
            if let Some(roll) = &projection.roll {
                // As near as the plane it is rolled from.
                let how = (Density::AtLeast(0.0), false, self.floats());
                if let Some(laid) = self.rolled(layer, projection, roll, &steps, parent, how)? {
                    planes.push(crossing::Plane {
                        pixels: self.matted_member(layer, laid.into_pixels(self.accel)?, parent)?,
                        opacity,
                        nearness: crossing::Nearness::Flat(back.rows()[2]),
                    });
                }
                continue;
            }
            let maps: Vec<Homography> = match projection.samples.is_empty() {
                true => vec![matrix],
                false => projection.samples.iter().map(|s| to_canvas * *s).collect(),
            };
            let density = Density::AtLeast(0.0);
            let Some(plan) = Plan::for_layer(layer, &maps, self.width, self.height, density) else {
                continue;
            };
            let clip = layer.shown_clip();
            let lighting = projection.lighting.as_deref();
            let canvas = self.screen.px_of(parent);
            let laid = self.laid_lit(&plan, &maps, lighting, self.floats(), |sub| {
                sub.screen.canvas = canvas;
                sub.on_plane(layer, &steps, clip.as_ref(), plan.local, false)
            })?;
            planes.push(crossing::Plane {
                pixels: self.matted_member(layer, laid.into_pixels(self.accel)?, parent)?,
                opacity,
                nearness: crossing::Nearness::Flat(back.rows()[2]),
            });
        }
        if planes.is_empty() {
            return Ok(());
        }
        let resolved = crossing::composite(&planes, self.width, self.height);
        drop(planes);
        self.draw_pixels(Surface::Cpu(resolved))
    }

    /// `pixels`, a crossing group's member `layer` laid onto the canvas's
    /// grid, cut by its matte, if it has one: the matte is read on the same
    /// grid, in coordinates `parent` maps to the frame, as a flat layer's is
    /// when it is laid ([`Painter::lay_drawn`]), so the member hides what
    /// is behind it only where its matte lets it show.
    fn matted_member(&self, layer: &Layer, mut pixels: Pixels, parent: Affine) -> Result<Pixels> {
        let Some(matte) = &layer.matte else {
            return Ok(pixels);
        };
        let shares = self.matte_values(matte, parent)?;
        for (pixel, share) in pixels.data_mut().iter_mut().zip(shares) {
            *pixel = pixel.map(|c| c * share);
        }
        Ok(pixels)
    }

    /// Lays `laid`, a layer's pixels on the canvas's grid, with `opacity`,
    /// its blend mode and its matte, as a flat layer is.
    fn lay_drawn(
        &mut self,
        layer: &Layer,
        laid: Surface,
        opacity: f32,
        blend: BlendMode,
        parent: Affine,
    ) -> Result<()> {
        if self.floats()
            || blend.laid_in_floats()
            || blend.steep()
            || self.blends_with_canvas(blend)
        {
            let matte = layer
                .matte
                .as_ref()
                .map(|matte| self.matte_share(matte, parent))
                .transpose()?;
            let amount = matte
                .as_ref()
                .map(Matted::share)
                .into_iter()
                .fold(Amount::constant(opacity), Amount::and);
            return self.lay_on_canvas(&laid, blend, &amount);
        }
        let mask = layer
            .matte
            .as_ref()
            .map(|matte| self.mask(matte, parent))
            .transpose()?;
        if blend.steep_below() {
            self.precise_ctx = true;
        }
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx
            .push_layer(None, Some(blend.to_vello()), Some(opacity), mask, None);
        let drawn = self.draw_pixels(laid);
        self.ctx.pop_layer();
        drawn
    }

    /// Draws `layer`'s content with `steps` on this painter, the buffer of
    /// a plane, in coordinates `local` maps to its px, cut to `clip`.
    fn on_plane(
        &mut self,
        layer: &Layer,
        steps: &Steps<'_>,
        clip: Option<&Clip>,
        local: Affine,
        as_body: bool,
    ) -> Result<()> {
        self.on_plane_in(layer, steps, clip, local, Affine::IDENTITY, as_body)
    }

    /// [`Painter::on_plane`], with `parent` taking the coordinates the
    /// layer's motion-blur moves are given in to this buffer's px.
    fn on_plane_in(
        &mut self,
        layer: &Layer,
        steps: &Steps<'_>,
        clip: Option<&Clip>,
        local: Affine,
        parent: Affine,
        as_body: bool,
    ) -> Result<()> {
        // The buffer holds the layer alone, so only a clip needs a layer
        // of its own in it: what effects paint over the content composes
        // with the buffer's own px either way.
        let Some((path, rule)) = clip.map(Clip::outline) else {
            return self.content(layer, steps, local, parent);
        };
        let child_tx = local * steps.moved.transform;
        let holds_own = self.open == 0
            && (projected::holds_own_px(&layer.children, child_tx)
                || projected::holds_whole_scale(&layer.children, child_tx));
        let makes_px = if as_body {
            makes_body_pixels(layer)
        } else {
            makes_pixels(layer)
        };
        let floated = if as_body {
            children_laid_in_floats(layer, self.floats())
        } else {
            laid_in_floats(layer, self.floats())
        };
        if (self.floats() && makes_px) || floated || holds_own {
            // Its content is laid on the buffer's float canvas, cut to the
            // clip there.
            let mut alone = self.alone();
            alone.content(layer, steps, local, parent)?;
            let drawn = alone.finish()?.into_working(self.accel)?;
            let clip = self.coverage(&Clip::Path(path, rule), local);
            let amount = Amount::constant(1.0).and(Share::Values(&clip));
            return self.lay_on_canvas(&drawn, BlendMode::Normal, &amount);
        }
        self.pending = true;
        self.ctx.set_transform(local);
        self.ctx.set_fill_rule(rule.to_vello());
        let path = fine::lines(&path, local);
        self.ctx.push_layer(Some(&path), None, None, None, None);
        self.open += 1;
        let drawn = self.content(layer, steps, local, parent);
        self.ctx.pop_layer();
        self.open -= 1;
        drawn
    }

    /// Draws a layer's content whose effect `steps.on_pixels[at]` pins it
    /// onto four corners ([D89]), in coordinates `transform` maps to this
    /// painter's grid. Its content, masks and the effects before the pin
    /// are drawn on a plane of their own, at the most the pin magnifies
    /// them, and laid onto the grid through `transform` and the pin's map,
    /// as a projected layer is. The effects after the pin then run on what
    /// was laid, with the box the pin grew. With motion blur, the pin is
    /// laid through each moment's map, paired with the layer's move then
    /// when nothing follows it; when effects follow it, what they drew is
    /// laid through each moment's map relative to the frame's.
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    fn pinned(
        &self,
        layer: &Layer,
        steps: &Steps<'_>,
        at: usize,
        transform: Affine,
        parent: Affine,
    ) -> Result<Option<Surface>> {
        let pin = &steps.on_pixels[at];
        let after = &steps.on_pixels[at + 1..];
        let before_effects = &layer.effects[..steps.drawing.len() + at];
        let before = Steps {
            drawing: steps.drawing,
            on_pixels: &steps.on_pixels[..at],
            moved: steps.moved,
            motion: &[],
            grows: crate::list::grow(before_effects),
        };
        // The box it pins: its own, the layer's, or what the layer draws.
        let from = pin.pin_box(layer.bounds).or_else(|| {
            match projected::extent_of(layer, before_effects) {
                Extent::Box(b) => Some(b),
                Extent::Nothing | Extent::Everywhere => None,
            }
        });
        let Some(from) = from else {
            return Ok(None);
        };
        let frame = pin.pin_map(from);
        let moments = pin.pin_moments(from);
        let moves = steps.motion;
        if !moves.is_empty() && !moments.is_empty() && moves.len() != moments.len() {
            return Err(Diagnostic::new(
                Kind::Conflict,
                format!(
                    "a corner pin with {} moments on a layer with {} moves",
                    moments.len(),
                    moves.len()
                ),
            )
            .expected("as many moments of the pin as motion-blur moves of its layer"));
        }
        let to_grid = Homography::from(transform);
        let count = moves.len().max(moments.len());
        // The layer's own coordinates to the grid at moment `k`.
        let at_moment = |k: usize| -> Option<Homography> {
            let pin_k = match moments.is_empty() {
                true => frame,
                false => moments[k],
            }?;
            let move_k = moves.get(k).map_or(Homography::IDENTITY, |m| {
                Homography::from(parent * *m * parent.inverse())
            });
            Some(move_k * to_grid * pin_k)
        };
        let blurred = count > 0;
        let maps: Vec<Homography> = match blurred && after.is_empty() {
            true => (0..count).filter_map(at_moment).collect(),
            false => frame.map(|map| to_grid * map).into_iter().collect(),
        };
        let clip = layer.clip_after(before_effects);
        let after_steep = after.iter().any(Effect::steep);
        let any_steep = layer.effects.iter().any(Effect::steep);
        let mut pixels =
            match Plan::pinned_layer(layer, before_effects, &maps, self.width, self.height) {
                Some(plan) => {
                    self.laid_lit(&plan, &maps, None, self.floats() || after_steep, |sub| {
                        sub.on_plane(
                            layer,
                            &before,
                            clip.as_ref(),
                            plan.local,
                            !layer.finishes.is_empty(),
                        )
                    })?
                }
                None => match (self.accel, self.floats()) {
                    (Some(accel), true) => {
                        Surface::Held(accel.transparent(self.width, self.height)?)
                    }
                    _ => Surface::Cpu(Pixels::transparent(self.width, self.height)),
                },
            };
        // Each effect after it sees the box it and those before it grew.
        let original = match after.iter().any(Effect::reads_original) {
            true => {
                let mut orig = match any_steep && !self.floats() {
                    true => self.drawn_alone_surface_in_floats(&layer.children, transform)?,
                    false => self.drawn_alone_surface(&layer.children, transform)?,
                };
                match (
                    self.cut(&layer.masks, transform, orig.is_held())?,
                    self.accel,
                ) {
                    (Some(Kept::Held(kept)), Some(accel)) => orig.cut_by(&kept, accel)?,
                    (Some(Kept::Values(kept)), _) => orig.cut(&kept, self.accel)?,
                    _ => {}
                }
                if let (Some(clip), true) = (&layer.clip, steps.grows) {
                    let clipped = self.coverage(clip, transform);
                    orig.cut(&clipped, self.accel)?;
                }
                Some(orig.to_drawing(self.accel)?)
            }
            false => None,
        };
        let mut bounds = layer.bounds.map(|b| {
            layer.effects[..=steps.drawing.len() + at]
                .iter()
                .fold(b, |b, e| e.grown(b))
        });
        let after_floats = self.floats() || after_steep;
        for effect in after {
            self.apply_layer_effect(
                &mut pixels,
                effect,
                transform,
                layer,
                &mut bounds,
                original.as_ref(),
                after_floats,
            )?;
        }
        if blurred && !after.is_empty() {
            let back = frame.and_then(|map| (to_grid * map).inverse());
            let on_grid: Vec<Homography> = (0..count)
                .filter_map(|k| Some(at_moment(k)? * back?))
                .collect();
            pixels = pixels.warped(&on_grid, self.accel)?;
        }
        Ok(Some(pixels))
    }

    /// What `draw` paints on a painter of `plan`'s buffer, laid onto this
    /// painter's grid through each of `maps` and averaged: in the
    /// accelerator when the float canvas's work is done there.
    fn laid(
        &self,
        plan: &Plan,
        maps: &[Homography],
        draw: impl FnOnce(&mut Painter<'a>) -> Result<()>,
    ) -> Result<Surface> {
        self.laid_lit(plan, maps, None, self.floats(), draw)
    }

    /// As [`Painter::laid`], with the buffer shaded by `lighting` once
    /// `draw` has painted it ([D159]): the plane's px lit where they lie in
    /// space, before they are laid.
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    fn laid_lit(
        &self,
        plan: &Plan,
        maps: &[Homography],
        lighting: Option<&Lighting>,
        in_floats: bool,
        draw: impl FnOnce(&mut Painter<'a>) -> Result<()>,
    ) -> Result<Surface> {
        let landings = plan.landings(maps);
        let share = 1.0 / maps.len() as f32;
        let lit = lighting.map(|lighting| (lighting, plan.local));
        self.laid_by(
            plan.width,
            plan.height,
            &landings,
            share,
            lit,
            in_floats,
            draw,
        )
    }

    /// What `draw` paints on a painter of a `bw` by `bh` buffer, laid onto
    /// this painter's grid through each of `landings`, each adding `share`;
    /// shaded first by the lighting `lit` holds, whose second is the map
    /// from the layer's own coordinates to the buffer's px.
    #[allow(clippy::too_many_arguments)]
    fn laid_by(
        &self,
        bw: u16,
        bh: u16,
        landings: &[Landing],
        share: f32,
        lit: Option<(&Lighting, Affine)>,
        in_floats: bool,
        draw: impl FnOnce(&mut Painter<'a>) -> Result<()>,
    ) -> Result<Surface> {
        let mut sub = match in_floats {
            true => self.in_floats(bw, bh),
            false => Painter::new(
                bw,
                bh,
                self.options,
                self.level,
                Arc::clone(&self.reads),
                self.accel,
            ),
        };
        // The buffer lies on the frame where the middle of the shutter
        // lays it: what it draws is drawn once for every landing.
        if let Some(to_here) = landings
            .get(landings.len() / 2)
            .and_then(|landing| landing.to_buffer.inverse())
        {
            sub.screen = self.screen.under(to_here);
        }
        draw(&mut sub)?;
        let (width, height) = (self.width, self.height);
        let landings = landings.to_vec();
        let drawn = sub.finish()?;
        let (drawn, levels) = match lit {
            Some((lighting, local)) => self.lit(drawn, lighting, local)?,
            None => (drawn, false),
        };
        if let (Some(accel), true) = (self.accel, self.floats()) {
            let whole;
            let texels = match &drawn {
                Drawn::Bytes(pixmap) => Texels::Bytes {
                    rgba: bytes_of(pixmap),
                    width: pixmap.width(),
                    height: pixmap.height(),
                },
                Drawn::Floats(Surface::Held(held)) if levels => Texels::Levels(held),
                Drawn::Floats(Surface::Held(held)) => Texels::Held(held),
                Drawn::Floats(Surface::Cpu(pixels)) => Texels::Floats(pixels),
                // Drawn on the CPU, as a buffer the accelerator cannot hold
                // is.
                Drawn::Floats(Surface::Kept(cut)) => {
                    whole = cut.whole();
                    Texels::Floats(&whole)
                }
            };
            return accel
                .project(texels, &landings, share, width, height)
                .map(Surface::Held);
        }
        Ok(Surface::Cpu(match drawn {
            Drawn::Bytes(pixmap) => projected::lay(
                Buffer::Bytes(bytes_of(&pixmap), pixmap.width(), pixmap.height()),
                &landings,
                share,
                width,
                height,
            ),
            Drawn::Floats(pixels) => {
                let pixels = pixels.into_pixels(self.accel)?;
                projected::lay(Buffer::Floats(&pixels), &landings, share, width, height)
            }
        }))
    }

    /// `drawn`, a plane's buffer, shaded by `lighting` ([D159]): as
    /// floats; what the rasteriser drew in 8 bits goes back to 8 bits,
    /// rounded as its effects' pixels are, so the buffer is laid as it
    /// would have been. With an accelerator that can hold the buffer, on
    /// a float canvas, it is shaded there and stays there to be laid
    /// ([D162]); otherwise on the CPU. The second is whether it is held
    /// in the accelerator as whole 8-bit levels, to be laid as bytes.
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    /// [D162]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D162-lights-shade-a-plane-on-the-gpu-where-its-buffer-is.md
    fn lit(&self, drawn: Drawn, lighting: &Lighting, local: Affine) -> Result<(Drawn, bool)> {
        if let (Some(accel), true) = (self.accel, self.floats()) {
            let (mut held, bytes) = match drawn {
                Drawn::Bytes(pixmap) if accel.holds(pixmap.width(), pixmap.height()) => (
                    accel.upload_bytes(bytes_of(&pixmap), pixmap.width(), pixmap.height())?,
                    true,
                ),
                Drawn::Floats(Surface::Held(held)) => (held, false),
                Drawn::Floats(Surface::Cpu(pixels))
                    if accel.holds(pixels.width(), pixels.height()) =>
                {
                    (accel.upload(&pixels)?, false)
                }
                drawn => return Ok((self.lit_on_cpu(drawn, lighting, local)?, false)),
            };
            accel.shade(&mut held, lighting, local, bytes)?;
            return Ok((Drawn::Floats(Surface::Held(held)), bytes));
        }
        Ok((self.lit_on_cpu(drawn, lighting, local)?, false))
    }

    /// `drawn` shaded by `lighting` on the CPU, as [`Painter::lit`] says.
    fn lit_on_cpu(&self, drawn: Drawn, lighting: &Lighting, local: Affine) -> Result<Drawn> {
        Ok(match drawn {
            Drawn::Bytes(pixmap) => {
                let mut pixels = Pixels::from_pixmap(&pixmap);
                shade::shade_pixels(&mut pixels, lighting, local);
                Drawn::Bytes(pixels.to_pixmap())
            }
            Drawn::Floats(surface) => {
                let mut pixels = surface.into_pixels(self.accel)?;
                shade::shade_pixels(&mut pixels, lighting, local);
                Drawn::Floats(Surface::Cpu(pixels))
            }
        })
    }

    /// Draws a layer's content inside the buffer it was given, in
    /// coordinates `transform` maps to this painter's grid: its children,
    /// then its effects. Moves before the first effect that reads pixels
    /// apply as the children are drawn; from that effect on, the children
    /// are drawn on a canvas of their own and every effect runs in order
    /// on its pixels. `parent` places its motion-blur moves.
    fn content(
        &mut self,
        layer: &Layer,
        steps: &Steps<'_>,
        transform: Affine,
        parent: Affine,
    ) -> Result<()> {
        if let Some(at) = steps.on_pixels.iter().position(Effect::pins) {
            return self.kept_across(layer, steps, transform, parent, |painter| {
                painter.pinned(layer, steps, at, transform, parent)
            });
        }
        let moved = steps.moved.transform;
        let cuts = layer.masks.iter().any(|m| m.mode != MaskMode::None);
        // The moments of a shutter are summed with float colours, on a
        // canvas of their own when the context's are 8 bits.
        let summed = layer.shutter && !self.floats();
        if steps.on_pixels.is_empty() && !cuts && steps.motion.is_empty() {
            self.pending = true;
            let drawn = match summed {
                true => self.summed(&layer.children, transform * moved),
                false => self.nodes(&layer.children, transform * moved),
            };
            let mut effects = EffectContext {
                ctx: &mut self.ctx,
                width: self.width,
                height: self.height,
                bounds: layer.bounds.map(|b| transform * b.to_path(0.1)),
            };
            for effect in steps.drawing {
                effect.paint_over(&mut effects);
            }
            return drawn;
        }
        self.kept_across(layer, steps, transform, parent, |painter| {
            painter
                .worked(layer, steps, transform, parent, summed)
                .map(Some)
        })
    }

    /// Lays what `draw` draws of `layer`'s content on its pixels, or the
    /// same drawing kept from a frame near this one ([`crate::across`]):
    /// a layer that stands still under costly effects is worked out once.
    /// `draw` gives `None` where nothing shows. Drawings in the accelerator
    /// are not kept.
    fn kept_across(
        &mut self,
        layer: &Layer,
        steps: &Steps<'_>,
        transform: Affine,
        parent: Affine,
        draw: impl Fn(&Self) -> Result<Option<Surface>>,
    ) -> Result<()> {
        let key = match self.accel {
            Some(_) => None,
            None => Some(self.content_key(layer, steps, transform, parent)),
        };
        let found = key.map(|key| (key, across::find(key)));
        let drawn = match found {
            Some((key, Found::Kept(kept))) => {
                // Verify mode: a kept drawing used is drawn again and
                // compared.
                if crate::identity::verify_hit() {
                    let again = draw(self)?
                        .map(|surface| surface.into_pixels(self.accel))
                        .transpose()?;
                    if !again.is_some_and(|again| kept.is_of(&again)) {
                        return Err(Diagnostic::new(
                            Kind::Invalid,
                            format!(
                                "a drawing kept from another frame by its identity {:032x} differs from drawing it again",
                                key.0
                            ),
                        )
                        .expected("content of one identity that draws the same (D453)"));
                    }
                }
                crate::identity::note_reused();
                Some(Surface::Kept(kept))
            }
            Some((key, Found::Again)) => {
                let mut drawn = draw(self)?;
                if let Some(surface) = &mut drawn {
                    across::keep(key, surface.pixels_mut(self.accel)?);
                }
                drawn
            }
            Some((_, Found::New)) | None => draw(self)?,
        };
        match drawn {
            Some(pixels) => self.draw_pixels(pixels),
            None => Ok(()),
        }
    }

    /// The key of `layer`'s content worked on as pixels by `steps`: the
    /// identity of what it holds and everything else its pixels hang on,
    /// which is where it lands, the grid, where the grid lies on the frame,
    /// how its effects are split, and how it is drawn.
    fn content_key(
        &self,
        layer: &Layer,
        steps: &Steps<'_>,
        transform: Affine,
        parent: Affine,
    ) -> Id {
        let Steps {
            drawing,
            on_pixels,
            // Worked out of `drawing`.
            moved: _,
            motion,
            grows,
        } = steps;
        let mut h = Hasher::new("across");
        h.id_of(self.reads.content(layer));
        h.u64(drawing.len() as u64);
        h.u64(on_pixels.len() as u64);
        h.bool(*grows);
        h.affine(transform);
        // Only the moves of motion blur are in the parent's coordinates.
        h.option((!motion.is_empty()).then_some(&parent), |h, parent| {
            h.affine(*parent);
        });
        h.u32(u32::from(self.width));
        h.u32(u32::from(self.height));
        for bits in self.screen.bits() {
            h.u64(bits);
        }
        h.bool(self.floats());
        h.plain(std::mem::discriminant(&self.level));
        h.id()
    }

    /// `layer`'s content, cut by its masks and worked on by its effects as
    /// pixels: [`Painter::content`]'s work when any of it needs pixels.
    /// With `summed`, its moments are summed with float colours.
    fn worked(
        &self,
        layer: &Layer,
        steps: &Steps<'_>,
        transform: Affine,
        parent: Affine,
        summed: bool,
    ) -> Result<Surface> {
        let at = transform * steps.moved.transform;
        // Children that draw the same, in this layer or another, are drawn
        // once at each transform ([`Reads`]). What they drew goes to the
        // accelerator as drawn when the first effect runs there, or when no
        // effect or motion blur needs it on the CPU before it is laid.
        let held = self.accel.filter(|accel| match steps.on_pixels.first() {
            Some(effect) => accel.runs(effect),
            None => steps.motion.is_empty(),
        });
        let content_floats = self.floats() || summed || steps.on_pixels.iter().any(Effect::steep);
        let size = (self.width, self.height);
        let mut pixels = self.reads.drawn(
            &layer.children,
            at,
            size,
            &self.screen,
            self.accel,
            content_floats,
            || {
                let mut painter = match content_floats && !self.floats() {
                    true => self.alone_in_floats(),
                    false => self.alone(),
                };
                painter.nodes(&layer.children, at)?;
                match held {
                    Some(accel) => painter.finish()?.into_held(accel),
                    None => Ok(painter.finish()?.into_surface()),
                }
            },
        )?;
        // An effect that draws beyond the box grows the clip the layer
        // shows within, and a drawing moved for motion blur shows within
        // none, so the content is cut to its own clip first.
        // Moves drawn with the content take its clip with it.
        let clipped = match (layer.clip_after(steps.drawing), steps.grows) {
            (Some(clip), true) => Some(self.coverage(&clip, transform)),
            _ => None,
        };
        match (self.cut(&layer.masks, at, pixels.is_held())?, self.accel) {
            (Some(Kept::Held(kept)), Some(accel)) => pixels.cut_by(&kept, accel)?,
            (Some(Kept::Values(kept)), _) => pixels.cut(&kept, self.accel)?,
            _ => {}
        }
        if let Some(clipped) = &clipped {
            pixels.cut(clipped, self.accel)?;
        }
        let original = steps
            .on_pixels
            .iter()
            .any(Effect::reads_original)
            .then(|| pixels.to_drawing(self.accel))
            .transpose()?;
        // Each effect sees the box the ones before it grew.
        let mut bounds = layer.bounds;
        for effect in steps.on_pixels {
            self.apply_layer_effect(
                &mut pixels,
                effect,
                transform,
                layer,
                &mut bounds,
                original.as_ref(),
                content_floats,
            )?;
        }
        if !steps.motion.is_empty() {
            let drawn = pixels.into_pixels(self.accel)?;
            pixels = Surface::Cpu(moved_average(&drawn, steps.motion, parent));
        }
        Ok(pixels)
    }

    /// Draws `moments`, the children of a shutter ([`Layer::shutter`]), in
    /// coordinates `transform` maps to the grid, when the context's colours
    /// are 8 bits: they are summed with float colours on a canvas of their
    /// own, cut to the whole px where they draw, and the sum is laid px for
    /// px as a picture, rounded to 8 bits once. The context would round
    /// each moment as it adds it.
    fn summed(&mut self, moments: &[Node], transform: Affine) -> Result<()> {
        let grid = Rect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height));
        let reach = match projected::nodes_extent(moments) {
            Extent::Nothing => return Ok(()),
            // A px more each way for the antialiased rim.
            Extent::Box(drawn) => transform.transform_rect_bbox(drawn).inflate(1.0, 1.0),
            Extent::Everywhere => grid,
        };
        let cut = reach.intersect(grid).expand();
        if !(cut.width() > 0.0 && cut.height() > 0.0) {
            return Ok(());
        }
        // Within the grid, so each side fits the grid's 16 bits.
        let (wide, high) = (cut.width() as u16, cut.height() as u16);
        let corner = Affine::translate((cut.x0, cut.y0));
        let mut sum = self.in_floats(wide, high);
        sum.screen = self.screen.under(Homography::from(corner));
        sum.nodes(moments, corner.inverse() * transform)?;
        let pixmap = match sum.finish()? {
            Drawn::Bytes(pixmap) => pixmap,
            Drawn::Floats(surface) => surface.into_pixels(self.accel)?.to_pixmap(),
        };
        self.ctx.set_transform(corner);
        self.ctx.reset_paint_transform();
        self.ctx.set_paint(vello_cpu::Image {
            image: ImageSource::Pixmap(Arc::new(pixmap)),
            // Pixel for pixel: its grid lines up with the frame's.
            sampler: ImageSampler::new().with_quality(ImageQuality::Low),
        });
        self.ctx
            .fill_rect(&Rect::new(0.0, 0.0, f64::from(wide), f64::from(high)));
        Ok(())
    }

    /// The px this painter draws: what lies outside them is never seen.
    fn window(&self) -> Rect {
        Rect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height))
    }

    /// What this painter shows of an outline drawn under `transform` (D194).
    fn view(&self, transform: Affine) -> crate::taper::View {
        crate::taper::View {
            transform,
            window: self.window(),
        }
    }

    /// Strokes `path` with `stroke`, culling parts outside `view` ([D504]) and
    /// flattening curves finely ([D443]).
    ///
    /// [D504]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D504-strokes-and-dashes-cull-to-their-view.md
    /// [D443]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D443-curves-are-broken-into-lines-a-256th-of-a-px-close.md
    fn stroke_path_in(
        &mut self,
        path: &kurbo::BezPath,
        stroke: &StrokeStyle,
        transform: Affine,
        view: crate::taper::View,
    ) {
        match crate::taper::cull_stroke(path, stroke, view) {
            crate::taper::SeenStroke::Empty => {}
            crate::taper::SeenStroke::Original => {
                fine::stroke(&mut self.ctx, path, &stroke.to_vello(), transform);
            }
            crate::taper::SeenStroke::Culled { path, dashed } => {
                let style = if dashed {
                    stroke.to_vello_undashed()
                } else {
                    stroke.to_vello()
                };
                fine::stroke(&mut self.ctx, &path, &style, transform);
            }
        }
    }

    /// The screen `stroke`'s lengths are measured on, none for the layer it
    /// is drawn on.
    fn measured(&self, stroke: &StrokeStyle) -> Option<Screen> {
        match stroke.space {
            WidthSpace::Layer => None,
            WidthSpace::Screen => Some(self.screen),
            WidthSpace::Canvas => self.screen.canvas.map(|wide| self.screen.by_canvas(wide)),
        }
    }
    fn path(&mut self, draw: &PathDraw, transform: Affine) {
        // A dash pattern finer than a px is seen as the share of the solid
        // stroke it covers (D188).
        if let DrawStyle::Stroke(stroke) = &draw.style
            && let Some((solid, cover)) = stroke.seen_solid(match self.measured(stroke) {
                None => crate::taper::stretch(transform),
                Some(_) if stroke.space == WidthSpace::Screen => 1.0,
                Some(_) => self.screen.canvas.unwrap_or(1.0),
            })
        {
            if cover > 0.0 {
                let seen = PathDraw {
                    path: draw.path.clone(),
                    paint: draw.paint.with_opacity(cover as f32),
                    style: DrawStyle::Stroke(solid),
                };
                self.path(&seen, transform);
            }
            return;
        }
        if let DrawStyle::Stroke(stroke) = &draw.style
            && let Some(screen) = self.measured(stroke)
        {
            return self.screen_stroke(draw, stroke, transform, &screen);
        }
        self.ctx.set_transform(transform);
        self.set_paint(&draw.paint);
        match &draw.style {
            DrawStyle::Fill(rule) => {
                self.ctx.set_fill_rule(rule.to_vello());
                fine::fill(&mut self.ctx, &draw.path, transform);
            }
            DrawStyle::Stroke(stroke) => match &stroke.taper {
                None => {
                    self.stroke_path_in(&draw.path, stroke, transform, self.view(transform));
                }
                // A tapered stroke is the fill of its outline (D124),
                // sampled to the tolerance strokes are flattened to here.
                Some(taper) => {
                    let tolerance = crate::taper::tolerance(transform);
                    let outline = crate::taper::outline_in(
                        &draw.path,
                        stroke,
                        taper,
                        tolerance,
                        self.view(transform),
                    );
                    self.ctx
                        .set_fill_rule(crate::style::FillRule::NonZero.to_vello());
                    self.ctx.fill_path(&outline);
                }
            },
        }
        self.ctx.reset_paint_transform();
    }

    /// Draws a stroke measured on the screen ([D128]): built in px of the
    /// frame and laid back onto this painter's grid ([`screen::lay`]).
    ///
    /// [D128]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D128-a-stroke-width-may-be-measured-on-the-screen.md
    fn screen_stroke(
        &mut self,
        draw: &PathDraw,
        stroke: &StrokeStyle,
        transform: Affine,
        screen: &Screen,
    ) {
        let Some(laid) = screen::lay(&draw.path, stroke, transform, screen, self.window()) else {
            return;
        };
        match laid {
            Laid::Stroke {
                path,
                transform,
                leaf,
            } => {
                self.set_paint_at(&draw.paint, leaf);
                self.stroke_path_in(
                    &path,
                    stroke,
                    transform,
                    crate::taper::View {
                        transform,
                        window: self.window(),
                    },
                );
            }
            Laid::Fill {
                outline,
                transform,
                leaf,
            } => {
                self.ctx.set_transform(transform);
                self.set_paint_at(&draw.paint, leaf);
                self.ctx
                    .set_fill_rule(crate::style::FillRule::NonZero.to_vello());
                self.ctx.fill_path(&outline);
            }
        }
        self.ctx.reset_paint_transform();
    }

    /// Paints what is drawn next with `paint`, placed in the coordinates
    /// of the leaf drawn; the caller resets the paint transform after.
    fn set_paint(&mut self, paint: &crate::style::Paint) {
        let (paint, placed) = paint.to_vello();
        self.ctx.set_paint_transform(placed);
        self.ctx.set_paint(paint);
    }

    /// Paints what is drawn next with `paint`, placed in the coordinates
    /// of the leaf, which `leaf` maps to those drawn in.
    fn set_paint_at(&mut self, paint: &crate::style::Paint, leaf: Affine) {
        let (paint, placed) = paint.to_vello();
        self.ctx.set_paint_transform(leaf * placed);
        self.ctx.set_paint(paint);
    }

    /// Fills the draw's rectangle with its picture, whose pixels the paint
    /// transform stretches over it, sampled from the copy that suits the
    /// size it lands at.
    fn image(&mut self, draw: &ImageDraw, transform: Affine) {
        let rect = draw.rect;
        let stretch = |width: u32, height: u32| {
            Affine::translate((rect.x0, rect.y0))
                * Affine::scale_non_uniform(
                    rect.width() / f64::from(width),
                    rect.height() / f64::from(height),
                )
        };
        let placed = transform * stretch(draw.picture.width(), draw.picture.height());
        let target = (u32::from(self.ctx.width()), u32::from(self.ctx.height()));
        if let Some(grid) = draw.picture.on_grid(placed, target) {
            // Drawn small without a turn: its pixels are the target's.
            let (x, y) = (grid.x as f64, grid.y as f64);
            self.ctx.set_transform(Affine::IDENTITY);
            self.ctx.set_paint_transform(Affine::translate((x, y)));
            self.ctx.set_paint(grid.paint);
            self.ctx.fill_rect(&Rect::new(
                x,
                y,
                x + f64::from(grid.width),
                y + f64::from(grid.height),
            ));
            self.ctx.reset_paint_transform();
            return;
        }
        // How far one picture pixel reaches on the target, along whichever
        // of its sides is drawn longer.
        let [a, b, c, d, _, _] = placed.as_coeffs();
        let (paint, width, height) = draw.picture.paint(a.hypot(b).max(c.hypot(d)));
        self.ctx.set_transform(transform);
        self.ctx.set_paint_transform(stretch(width, height));
        self.ctx.set_paint(paint);
        self.ctx.fill_rect(&rect);
        // Later paints are placed by their geometry alone.
        self.ctx.reset_paint_transform();
    }

    fn glyphs(&mut self, draw: &GlyphDraw, transform: Affine) -> Result<()> {
        let outlines = glyph::outlines(draw);
        if let (Some(outlines), DrawStyle::Stroke(stroke)) = (&outlines, &draw.style)
            && self.measured(stroke).is_some()
        {
            for outline in outlines {
                let line = PathDraw {
                    path: outline.clone(),
                    paint: draw.paint.clone(),
                    style: draw.style.clone(),
                };
                self.path(&line, transform);
            }
            return Ok(());
        }
        self.ctx.set_transform(transform);
        self.set_paint(&draw.paint);
        if let Some(outlines) = outlines {
            let view = self.view(transform);
            for outline in &outlines {
                match &draw.style {
                    DrawStyle::Fill(rule) => {
                        self.ctx.set_fill_rule(rule.to_vello());
                        fine::fill(&mut self.ctx, outline, transform);
                    }
                    // Stroked as it is shaped, not shaped as it is stroked
                    // (D326).
                    DrawStyle::Stroke(stroke) => {
                        self.stroke_path_in(outline, stroke, transform, view);
                    }
                }
            }
            self.ctx.reset_paint_transform();
            return Ok(());
        }
        // Pictures and layers of colour, which only the rasteriser's own
        // runs draw.
        match &draw.style {
            DrawStyle::Fill(rule) => self.ctx.set_fill_rule(rule.to_vello()),
            DrawStyle::Stroke(stroke) => self.ctx.set_stroke(stroke.to_vello()),
        }
        let mut run = self
            .ctx
            .glyph_run(&mut self.resources, &draw.font)
            .font_size(draw.size)
            .hint(false)
            .normalized_coords(&draw.coords);
        if let Some(glyph_transform) = draw.glyph_transform {
            run = run.glyph_transform(glyph_transform);
        }
        let glyphs = draw.glyphs.iter().map(|g| vello_cpu::Glyph {
            id: g.id,
            x: g.x,
            y: g.y,
        });
        let drawn = match &draw.style {
            DrawStyle::Fill(_) => run.fill_glyphs(glyphs),
            DrawStyle::Stroke(_) => run.stroke_glyphs(glyphs),
        };
        self.ctx.reset_paint_transform();
        drawn.map_err(|error| {
            Diagnostic::new(Kind::Invalid, format!("glyphs could not be drawn: {error}"))
                .expected("glyph ids the font holds")
        })
    }
}

/// How much of a layer `pixels`, a matte's source, lets show at each
/// pixel, 0 to 1, read as `mode` says.
fn matte_read(pixels: &Pixels, mode: MatteMode) -> Vec<f32> {
    par::map(pixels.data(), |_, &[r, g, b, a]| {
        // Premultiplied, so transparent pixels read as black; Rec.
        // 709 weights, as the CSS masking module uses.
        let luma = || (r * 0.2126 + g * 0.7152 + b * 0.0722).clamp(0.0, 1.0);
        let a = a.clamp(0.0, 1.0);
        match mode {
            MatteMode::Alpha => a,
            MatteMode::AlphaInverted => 1.0 - a,
            MatteMode::Luma => luma(),
            MatteMode::LumaInverted => 1.0 - luma(),
        }
    })
}

/// What a layer's masks keep of it at each pixel: worked out on the CPU,
/// one value a pixel, or in the accelerator, in every channel of a pixel.
enum Kept {
    Values(Vec<f32>),
    Held(crate::accel::Resident),
}

impl Kept {
    /// What it scales an amount by.
    fn share(&self) -> Share<'_> {
        match self {
            Kept::Values(values) => Share::Values(values),
            Kept::Held(held) => Share::Alpha(held),
        }
    }
}

/// A matte, read: its values on the CPU, or its source's pixels in the
/// accelerator with the mode to read them by.
enum Matted {
    /// Read on the CPU.
    Values(Vec<f32>),
    /// To be read in the accelerator.
    Held(crate::accel::Resident, MatteMode),
}

impl Matted {
    /// The matte as a share of an amount.
    fn share(&self) -> Share<'_> {
        match self {
            Matted::Values(values) => Share::Values(values),
            Matted::Held(held, mode) => Share::Matte(held, *mode),
        }
    }
}

/// How a layer's effects split between drawing its content and running on
/// its pixels after.
struct Steps<'a> {
    /// The effects applied as the content is drawn: moves, and changes
    /// painted over it.
    drawing: &'a [Effect],
    /// The effects run in order on the content's pixels.
    on_pixels: &'a [Effect],
    /// What the moves among `drawing` do together.
    moved: Move,
    /// The layer's motion-blur moves of a drawing made once, in its
    /// parent's coordinates; none for a drawing laid once.
    motion: &'a [Affine],
    /// Whether an effect among them draws beyond the layer's box, or the
    /// drawing is moved for motion blur, so its content is cut to its clip
    /// before they run.
    grows: bool,
}

impl Steps<'_> {
    /// How `layer`'s effects split. Masks cut the content before any
    /// effect but moves, on its pixels, and a drawing moved for motion
    /// blur is made on pixels too, so with either only the moves before
    /// the first effect that reads pixels apply as it is drawn.
    /// With `floated_children`, its children make pixels on the float
    /// canvas ([`makes_pixels`]), which the context cannot paint over, so
    /// its effects run on its pixels too. On an 8-bit context (not
    /// `floats`), an effect whose paint is not exact in 8 bits runs on its
    /// pixels as well ([`Effect::paints_exactly_in_8_bits`]).
    fn of(layer: &Layer, floated_children: bool, floats: bool) -> Steps<'_> {
        // A corner pin lays what came before it as a plane, which is made
        // of pixels, as an effect that reads them is.
        let reads = layer
            .effects
            .iter()
            .position(|e| {
                e.reads_pixels() || e.pins() || (!floats && !e.paints_exactly_in_8_bits())
            })
            .unwrap_or(layer.effects.len());
        let on_canvas = !layer.masks.is_empty() || !layer.motion.is_empty() || floated_children;
        let (drawing, on_pixels) = match reads < layer.effects.len() || on_canvas {
            true => {
                let moves = match layer
                    .effects
                    .iter()
                    .any(|e| e.reads_original() || e.is_echo())
                {
                    true => 0,
                    false => layer.effects[..reads]
                        .iter()
                        .take_while(|e| e.movement().is_some())
                        .count(),
                };
                layer.effects.split_at(moves)
            }
            false => (layer.effects.as_slice(), &[][..]),
        };
        // Moving effects apply as the content is drawn, in the order they
        // stand: each moves what the ones before it moved.
        let moved = drawing.iter().filter_map(Effect::movement).fold(
            Move {
                transform: Affine::IDENTITY,
                opacity: 1.0,
            },
            |done, next| Move {
                transform: next.transform * done.transform,
                opacity: done.opacity * next.opacity,
            },
        );
        Steps {
            drawing,
            on_pixels,
            moved,
            motion: &layer.motion,
            grows: layer.cut_to_clip_first(),
        }
    }
}

/// Whether an adjusting layer is safe to run directly inside a widened
/// adjusting-layer buffer without altering pixels inside the composition frame
/// ([D516]): every effect in its stack must either read past edges as
/// transparent or be pointwise and grid-invariant.
fn filter_widening_safe(filter: &Layer) -> bool {
    if filter.projection.is_some() {
        return false;
    }
    let has_layer_box = filter.bounds.or(filter.frame).is_some();
    filter.effects.iter().all(|e| {
        !e.reads_original()
            && !e.is_echo()
            && !e.is_time_displace()
            && !e.pins()
            && e.movement().is_none()
            && (e.reads_past_edges().is_some() || e.is_pointwise_grid_invariant(has_layer_box))
    })
}

/// Whether `transform` lays a plane onto a line or a point, as a scale of 0
/// or a turn edge-on does: a layer drawn through it covers no px, and has no
/// way back from the grid to its own coordinates, which its effects measure
/// in. Such a layer draws nothing, effects included ([D333]).
///
/// [D333]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D333-a-layer-flattened-to-a-line-draws-nothing.md
fn flattens(transform: Affine) -> bool {
    let area = transform.determinant().abs();
    area.is_nan() || area < f64::EPSILON
}

/// `pixels` laid at each of `moves`, given in the coordinates `parent`
/// takes to the frame, and averaged: motion blur of a drawing made once.
/// Only the pixels where a move can bring something are worked out.
fn moved_average(pixels: &Pixels, moves: &[Affine], parent: Affine) -> Pixels {
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let mut sum = Pixels::transparent(pixels.width(), pixels.height());
    let Some(drawn) = drawn_box(pixels) else {
        return sum;
    };
    let share = 1.0 / moves.len() as f32;
    for &step in moves {
        let to_frame = parent * step * parent.inverse();
        let back = to_frame.inverse();
        // Where the drawn box lands, a pixel wider for the bilinear reach.
        let landed = to_frame.transform_rect_bbox(drawn).inflate(1.0, 1.0);
        let xs =
            (landed.x0.floor().max(0.0) as usize)..(landed.x1.ceil().min(width as f64) as usize);
        let ys =
            (landed.y0.floor().max(0.0) as usize)..(landed.y1.ceil().min(height as f64) as usize);
        if ys.is_empty() || xs.is_empty() {
            continue;
        }
        let rows = &mut sum.data_mut()[ys.start * width..ys.end * width];
        par::rows(
            rows,
            width,
            || (),
            |row, data, ()| {
                let y = ys.start + row;
                for x in xs.clone() {
                    let from = back * Point::new(x as f64 + 0.5, y as f64 + 0.5);
                    let pixel = pixels.sample(from.x, from.y);
                    let total = &mut data[x];
                    for c in 0..4 {
                        total[c] += pixel[c] * share;
                    }
                }
            },
        );
    }
    sum
}

/// The box of the pixels of `pixels` that are not clear, in pixels of the
/// grid, or `None` when every one is.
pub(crate) fn drawn_box(pixels: &Pixels) -> Option<Rect> {
    let width = usize::from(pixels.width());
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, pixel) in pixels.data().iter().enumerate() {
        if pixel[3] > 0.0 {
            let (x, y) = (i % width, i / width);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    (x0 < x1).then(|| Rect::new(x0 as f64, y0 as f64, x1 as f64, y1 as f64))
}

#[cfg(test)]
#[path = "../tests/unit/render.rs"]
mod tests;

/// A time-offset sample drawn on a painter's grid.
enum Sampled {
    /// It draws nothing on the grid.
    Nothing,
    /// Its pixels over a box of the grid, from its corner `x`, `y`.
    Patch(Pixels, u16, u16),
    /// Its pixels over the whole grid.
    Full(Pixels),
}
