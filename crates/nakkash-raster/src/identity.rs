//! What a node of the display list draws, as a 128-bit identity ([D90]).
//!
//! Two nodes with the same identity draw the same pixels at the same
//! transform, on the same grid, with the same options; so a frame draws
//! each identity once and hands out copies, whichever node asked. The
//! identity covers everything a node holds:
//!
//! - every field, numbers by their bits, so `0.0` and `-0.0`, or two NaNs
//!   with other payloads, are different identities (a miss, never a wrong
//!   hit);
//! - pictures by a hash of their pixels, made once per picture; video
//!   frames are pictures;
//! - fonts by a hash of their data, made once per font, and the face's
//!   index, so an identity is the same in every run;
//! - children, effect inputs and matte sources by their own identities;
//! - a layer's own time only when one of its effects reads it, since
//!   nothing else draws it.
//!
//! The marks of shared children ([`Shared`](crate::Shared)) are left out:
//! they say nothing of what is drawn. Nothing is keyed by where a node sits
//! in memory: an address is used only to find, within one frame whose
//! nodes are all borrowed and alive, an identity already worked out.
//!
//! Each type is hashed by destructuring it whole, so a field added to the
//! display list does not compile until its identity covers it.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

use std::collections::HashMap;
use std::hash::Hash;

use siphasher::sip128::{Hasher128, SipHasher13};
use vello_cpu::kurbo::{Affine, BezPath, PathEl, Point, Rect};

use crate::echo::EchoSample;
use crate::effect::Effect;
use crate::homography::Homography;
use crate::list::{
    BevelFinish, Clip, Finish, GlyphDraw, GradientOverlayFinish, ImageDraw, InsetFinish,
    InsetSource, Layer, LayerMask, Matte, Node, OutlineFinish, PathDraw, Projection, ShadowFinish,
};
use crate::style::{Color, DrawStyle, Gradient, GradientShape, Paint, StrokeStyle};

/// A node's identity: equal for nodes that draw the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Id(pub(crate) u128);

/// Hashes the parts of a node into its identity: SipHash 1-3 with 128
/// bits out and a fixed key, so an identity is the same in every run and
/// on every machine.
pub(crate) struct Hasher(SipHasher13);

impl std::hash::Hasher for Hasher {
    fn finish(&self) -> u64 {
        self.0.finish()
    }

    fn write(&mut self, bytes: &[u8]) {
        std::hash::Hasher::write(&mut self.0, bytes);
    }
}

impl Hasher {
    /// A hasher for a part of kind `tag`, so parts of different kinds that
    /// hold the same numbers have different identities.
    pub(crate) fn new(tag: &str) -> Hasher {
        let mut hasher = Hasher(nakkash_hash::keyed());
        hasher.text(tag);
        hasher
    }

    /// The identity of what was written.
    pub(crate) fn id(&self) -> Id {
        Id(self.0.finish128().as_u128())
    }

    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        self.u64(bytes.len() as u64);
        std::hash::Hasher::write(&mut self.0, bytes);
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    pub(crate) fn u8(&mut self, n: u8) {
        std::hash::Hasher::write_u8(&mut self.0, n);
    }

    pub(crate) fn u32(&mut self, n: u32) {
        std::hash::Hasher::write_u32(&mut self.0, n);
    }

    pub(crate) fn u64(&mut self, n: u64) {
        std::hash::Hasher::write_u64(&mut self.0, n);
    }

    pub(crate) fn i16(&mut self, n: i16) {
        std::hash::Hasher::write_i16(&mut self.0, n);
    }

    pub(crate) fn bool(&mut self, b: bool) {
        self.u8(u8::from(b));
    }

    pub(crate) fn f32(&mut self, x: f32) {
        self.u32(x.to_bits());
    }

    pub(crate) fn f64(&mut self, x: f64) {
        self.u64(x.to_bits());
    }

    pub(crate) fn id_of(&mut self, id: Id) {
        std::hash::Hasher::write_u128(&mut self.0, id.0);
    }

    /// Whether a part is there, then the part.
    pub(crate) fn option<T>(&mut self, part: Option<&T>, each: impl FnOnce(&mut Hasher, &T)) {
        self.bool(part.is_some());
        if let Some(part) = part {
            each(self, part);
        }
    }

    /// How many parts, then each.
    pub(crate) fn all<T>(&mut self, parts: &[T], mut each: impl FnMut(&mut Hasher, &T)) {
        self.u64(parts.len() as u64);
        for part in parts {
            each(self, part);
        }
    }

    /// An enum without fields, by its own `Hash`.
    pub(crate) fn plain(&mut self, value: impl Hash) {
        value.hash(self);
    }

    pub(crate) fn point(&mut self, p: Point) {
        let Point { x, y } = p;
        self.f64(x);
        self.f64(y);
    }

    pub(crate) fn rect(&mut self, r: Rect) {
        let Rect { x0, y0, x1, y1 } = r;
        for v in [x0, y0, x1, y1] {
            self.f64(v);
        }
    }

    pub(crate) fn affine(&mut self, a: Affine) {
        for v in a.as_coeffs() {
            self.f64(v);
        }
    }

    pub(crate) fn path(&mut self, path: &BezPath) {
        self.u64(path.elements().len() as u64);
        for el in path.elements() {
            match *el {
                PathEl::MoveTo(p) => {
                    self.u8(0);
                    self.point(p);
                }
                PathEl::LineTo(p) => {
                    self.u8(1);
                    self.point(p);
                }
                PathEl::QuadTo(a, b) => {
                    self.u8(2);
                    self.point(a);
                    self.point(b);
                }
                PathEl::CurveTo(a, b, c) => {
                    self.u8(3);
                    self.point(a);
                    self.point(b);
                    self.point(c);
                }
                PathEl::ClosePath => self.u8(4),
            }
        }
    }

    pub(crate) fn color(&mut self, color: Color) {
        let Color { r, g, b, a } = color;
        for v in [r, g, b, a] {
            self.f32(v);
        }
    }

    pub(crate) fn homography(&mut self, map: &Homography) {
        for row in map.rows() {
            for v in row {
                self.f64(v);
            }
        }
    }

    fn clip(&mut self, clip: Option<&Clip>) {
        self.option(clip, |h, clip| match clip {
            Clip::Rect(rect) => {
                h.u8(0);
                h.rect(*rect);
            }
            Clip::Path(path, rule) => {
                h.u8(1);
                h.path(path);
                h.plain(rule);
            }
        });
    }

    fn masks(&mut self, masks: &[LayerMask]) {
        self.all(masks, |h, mask| {
            let LayerMask {
                path,
                mode,
                inverted,
                opacity,
                feather,
                expand,
                // Only errors name it.
                layer: _,
            } = mask;
            h.path(path);
            h.plain(mode);
            h.bool(*inverted);
            h.f32(*opacity);
            h.f32(feather[0]);
            h.f32(feather[1]);
            h.f32(*expand);
        });
    }

    /// `effects`, with the identities of the nodes each reads.
    fn effects(&mut self, effects: &[Effect], inputs: &[Inputs]) {
        self.u64(effects.len() as u64);
        for (effect, Inputs { read, echoes }) in effects.iter().zip(inputs) {
            effect.ident(self, *read, echoes);
        }
    }

    /// A layer's own `time`, which draws only through `effects` that read it.
    fn time(&mut self, effects: &[Effect], time: f64) {
        self.option(
            effects.iter().any(Effect::reads_time).then_some(&time),
            |h, t| h.f64(*t),
        );
    }

    fn finishes(&mut self, finishes: &[Finish]) {
        self.all(finishes, |h, finish| match finish {
            Finish::Shadow(ShadowFinish {
                color,
                opacity,
                direction,
                distance,
                size,
                spread,
                noise,
                mode,
                knockout,
                range,
            }) => {
                h.u8(0);
                h.color(*color);
                h.f32(*opacity);
                h.f32(*direction);
                h.f32(*distance);
                h.f32(*size);
                h.f32(*spread);
                h.f32(*noise);
                h.plain(mode);
                h.bool(*knockout);
                h.f32(*range);
            }
            Finish::Inset(InsetFinish {
                source,
                color,
                opacity,
                size,
                choke,
                noise,
                mode,
            }) => {
                h.u8(1);
                match source {
                    InsetSource::Moved {
                        direction,
                        distance,
                    } => {
                        h.u8(0);
                        h.f32(*direction);
                        h.f32(*distance);
                    }
                    InsetSource::Edge => h.u8(1),
                    InsetSource::Center => h.u8(2),
                }
                h.color(*color);
                h.f32(*opacity);
                h.f32(*size);
                h.f32(*choke);
                h.f32(*noise);
                h.plain(mode);
            }
            Finish::Outline(OutlineFinish {
                color,
                opacity,
                size,
                position,
                mode,
            }) => {
                h.u8(2);
                h.color(*color);
                h.f32(*opacity);
                h.f32(*size);
                h.plain(position);
                h.plain(mode);
            }
            Finish::BevelEmboss(BevelFinish {
                size,
                depth,
                soften,
                angle,
                altitude,
                highlight_color,
                highlight_opacity,
                highlight_mode,
                shadow_color,
                shadow_opacity,
                shadow_mode,
                style,
                up,
            }) => {
                h.u8(3);
                h.f32(*size);
                h.f32(*depth);
                h.f32(*soften);
                h.f32(*angle);
                h.f32(*altitude);
                h.color(*highlight_color);
                h.f32(*highlight_opacity);
                h.plain(highlight_mode);
                h.color(*shadow_color);
                h.f32(*shadow_opacity);
                h.plain(shadow_mode);
                h.plain(style);
                h.bool(*up);
            }
            Finish::GradientOverlay(GradientOverlayFinish {
                stops,
                opacity,
                angle,
                scale,
                offset,
                mode,
                style,
                reverse,
            }) => {
                h.u8(4);
                h.all(stops, |h, stop| {
                    h.f32(stop.offset);
                    h.color(stop.color);
                });
                h.f32(*opacity);
                h.f32(*angle);
                h.f32(*scale);
                h.f32(offset[0]);
                h.f32(offset[1]);
                h.plain(mode);
                h.plain(style);
                h.bool(*reverse);
            }
        });
    }

    fn paint(&mut self, paint: &Paint) {
        match paint {
            Paint::Solid(color) => {
                self.u8(0);
                self.color(*color);
            }
            Paint::Gradient(gradient) => {
                let Gradient {
                    shape,
                    stops,
                    transform,
                    straight,
                    past,
                } = &**gradient;
                self.u8(if *straight { 2 } else { 1 });
                match *shape {
                    GradientShape::Linear { start, end } => {
                        self.u8(0);
                        self.point(start);
                        self.point(end);
                    }
                    GradientShape::Radial {
                        start,
                        start_radius,
                        end,
                        end_radius,
                    } => {
                        self.u8(1);
                        self.point(start);
                        self.f32(start_radius);
                        self.point(end);
                        self.f32(end_radius);
                    }
                }
                self.all(stops, |h, stop| {
                    let crate::style::Stop { offset, color } = *stop;
                    h.f32(offset);
                    h.color(color);
                });
                self.affine(*transform);
                self.u8(*past as u8);
            }
        }
    }

    fn style(&mut self, style: &DrawStyle) {
        match style {
            DrawStyle::Fill(rule) => {
                self.u8(0);
                self.plain(rule);
            }
            DrawStyle::Stroke(stroke) => {
                self.u8(1);
                let StrokeStyle {
                    width,
                    cap,
                    join,
                    miter_limit,
                    dashes,
                    taper,
                    space,
                } = stroke;
                self.f64(*width);
                self.plain(cap);
                self.plain(join);
                self.f64(*miter_limit);
                self.option(dashes.as_ref(), |h, dashes| {
                    let crate::style::Dashes { offset, pattern } = dashes;
                    h.f64(*offset);
                    h.all(pattern, |h, v| h.f64(*v));
                });
                self.option(taper.as_ref(), |h, taper| {
                    let crate::taper::Taper {
                        start,
                        end,
                        units,
                        wave,
                    } = taper;
                    for crate::taper::TaperEnd {
                        length,
                        width,
                        ease,
                    } in [start, end]
                    {
                        h.f64(*length);
                        h.f64(*width);
                        h.f64(*ease);
                    }
                    h.plain(units);
                    let crate::taper::Wave {
                        amount,
                        wavelength,
                        units,
                        phase,
                    } = wave;
                    h.f64(*amount);
                    h.f64(*wavelength);
                    h.plain(units);
                    h.f64(*phase);
                });
                self.plain(space);
            }
        }
    }
}

/// The identity of `frame` drawn on a `width` by `height` canvas with
/// `options` ([D90]): two frames with the same identity draw the same
/// image, bit for bit, so a render draws one and copies it for the other.
/// It covers the background, the blending, every node, the size and the
/// options.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
pub fn frame_identity(
    frame: &crate::list::Frame,
    width: u32,
    height: u32,
    options: crate::render::RenderOptions,
) -> u128 {
    let crate::list::Frame {
        background,
        blending,
        nodes,
    } = frame;
    let crate::render::RenderOptions {
        quality,
        simd,
        dither,
    } = options;
    let nodes = Identities::default().list(nodes);
    let mut h = Hasher::new("frame");
    h.option(background.as_ref(), |h, c| h.color(*c));
    h.plain(blending);
    h.id_of(nodes);
    h.u32(width);
    h.u32(height);
    h.u8(match quality {
        crate::render::Quality::Precise => 0,
        crate::render::Quality::Fast => 1,
    });
    h.u8(match simd {
        crate::render::Simd::Native => 0,
        crate::render::Simd::Portable => 1,
    });
    // A dithered frame differs from a plain one in its bytes.
    h.u8(u8::from(dither));
    h.id().0
}

/// The identity of `node` alone ([D90]): two nodes with the same identity
/// draw the same pixels at the same transform, on the same grid, with the
/// same options. Motion blur reads it to tell a layer whose moments all
/// draw alike, which it then draws once.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
pub fn node_identity(node: &Node) -> u128 {
    Identities::default().node(node).0
}

/// The identity of a font's bytes ([D90]), so a glyph run's identity does
/// not depend on which load of the font it holds. Made once per font: the
/// memo is keyed by the blob's id, which `Blob::new` takes from a
/// process-wide counter and never reuses.
///
/// `Blob::from_raw_parts` can attach any id to any bytes, though, so an
/// entry also holds a `Weak` of the `Arc` that owns the bytes it was made
/// from, and a hit counts only when that is the very `Arc` of this font;
/// otherwise the hash is made again and replaces the entry (a miss, never
/// another font's hash). The `Weak` keeps its allocation reserved, so the
/// `Arc`'s address cannot be taken by another font while the entry lives;
/// no address of the bytes themselves is compared. Entries are read under
/// a shared lock; a new font takes the write lock and drops the entries
/// whose fonts are gone, so the memo holds only live fonts.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
fn font_id(font: &vello_cpu::peniko::FontData) -> Id {
    use std::sync::{Arc, LazyLock, PoisonError, RwLock, Weak};
    /// What owns the bytes an identity was made from.
    type Owner = Weak<dyn AsRef<[u8]> + Send + Sync>;
    static FONTS: LazyLock<RwLock<HashMap<u64, (Owner, Id)>>> =
        LazyLock::new(|| RwLock::new(HashMap::new()));
    let key = font.data.id();
    let owner: Owner = Arc::downgrade(&font.data.clone().into_raw_parts().0);
    if let Some((made_from, id)) = FONTS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        && Weak::ptr_eq(made_from, &owner)
    {
        return *id;
    }
    // Hashed outside the lock: a large font does not hold up the others.
    let mut h = Hasher::new("font");
    h.bytes(font.data.data());
    let id = h.id();
    let mut fonts = FONTS.write().unwrap_or_else(PoisonError::into_inner);
    fonts.retain(|_, (owner, _)| owner.strong_count() > 0);
    fonts.insert(key, (owner, id));
    id
}

/// Uses of a drawing served from one kept by identity, over the process.
static REUSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Notes a use served from a kept drawing.
pub(crate) fn note_reused() {
    REUSED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// How many uses of drawings were served from ones kept by identity, over
/// the process: drawings not made again.
pub fn reused() -> u64 {
    REUSED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether this use of a kept drawing is checked by drawing it again
/// ([D90]'s verify mode): with `NAKKASH_VERIFY_HITS=N`, one use in `N` of
/// a drawing or frame kept by identity is drawn again and compared bit for
/// bit, and a difference is an error naming the identity, since it means
/// an identity left out something that is drawn. Off by default.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
pub fn verify_hit() -> bool {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering};
    static EVERY: OnceLock<u64> = OnceLock::new();
    static HITS: AtomicU64 = AtomicU64::new(0);
    let every = *EVERY.get_or_init(|| {
        std::env::var("NAKKASH_VERIFY_HITS")
            .ok()
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(0)
    });
    every > 0 && HITS.fetch_add(1, Ordering::Relaxed).is_multiple_of(every)
}

/// The identities of the nodes one effect reads.
struct Inputs {
    /// The layer it reads, if any.
    read: Option<Id>,
    /// Its time-offset samples; `None` for one that is not a node.
    echoes: Vec<Option<Id>>,
}

/// The identities of one frame's nodes, worked out once each.
///
/// Within the frame every node is borrowed and alive, so a node's address
/// finds its identity without hashing it again; the map is dropped with
/// the frame and never outlives the nodes it was made from.
#[derive(Debug, Default)]
pub(crate) struct Identities {
    nodes: HashMap<usize, Id>,
}

impl Identities {
    /// The identity of the list `nodes`, drawn together back to front.
    pub(crate) fn list(&mut self, nodes: &[Node]) -> Id {
        let ids: Vec<Id> = nodes.iter().map(|node| self.node(node)).collect();
        let mut h = Hasher::new("list");
        h.all(&ids, |h, id| h.id_of(*id));
        h.id()
    }

    /// The identity of `node`, worked out bottom-up and kept for the frame.
    pub(crate) fn node(&mut self, node: &Node) -> Id {
        let address = std::ptr::from_ref(node) as usize;
        if let Some(&id) = self.nodes.get(&address) {
            return id;
        }
        let id = self.made(node);
        self.nodes.insert(address, id);
        id
    }

    fn made(&mut self, node: &Node) -> Id {
        match node {
            Node::Layer(layer) => self.layer(layer),
            Node::Path(path) => {
                let PathDraw { path, paint, style } = path;
                let mut h = Hasher::new("path");
                h.path(path);
                h.paint(paint);
                h.style(style);
                h.id()
            }
            Node::Glyphs(glyphs) => {
                let GlyphDraw {
                    font,
                    size,
                    glyphs,
                    glyph_transform,
                    coords,
                    paint,
                    style,
                } = glyphs;
                let mut h = Hasher::new("glyphs");
                h.id_of(font_id(font));
                h.u32(font.index);
                h.f32(*size);
                h.all(glyphs, |h, glyph| {
                    let crate::list::Glyph { id, x, y } = *glyph;
                    h.u32(id);
                    h.f32(x);
                    h.f32(y);
                });
                h.option(glyph_transform.as_ref(), |h, t| h.affine(*t));
                h.all(coords, |h, c| h.i16(*c));
                h.paint(paint);
                h.style(style);
                h.id()
            }
            Node::Image(image) => {
                let ImageDraw { picture, rect } = image;
                let mut h = Hasher::new("image");
                h.id_of(picture.content_id());
                h.rect(*rect);
                h.id()
            }
            Node::Sphere(sphere) => {
                let mut h = Hasher::new("sphere");
                crate::sphere::ident(&mut h, sphere);
                h.id()
            }
        }
    }

    /// The identities of the nodes `effects` read, one entry an effect.
    fn inputs(&mut self, effects: &[Effect]) -> Vec<Inputs> {
        effects
            .iter()
            .map(|effect| Inputs {
                read: effect.input().map(|input| self.node(input)),
                echoes: effect
                    .echoes()
                    .iter()
                    .map(|sample| match sample {
                        EchoSample::Node(node) => Some(self.node(node)),
                        EchoSample::Empty | EchoSample::Current => None,
                    })
                    .collect(),
            })
            .collect()
    }

    /// The identity of what `layer` holds, before it is laid: two layers
    /// with the same one draw the same content, masks and effects at the
    /// same transform on the same grid, however opaque they are and
    /// whatever they blend with ([D453]).
    ///
    /// [D453]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D453-a-still-drawing-is-kept-from-one-frame-to-the-next.md
    pub(crate) fn content(&mut self, layer: &Layer) -> Id {
        let Layer {
            // Where it is drawn is its caller's to say.
            transform: _,
            // How it is laid, once drawn.
            opacity: _,
            blend: _,
            matte: _,
            isolate: _,
            shared: _,
            clip,
            masks,
            effects,
            finishes,
            children,
            adjust,
            bounds,
            frame,
            time,
            motion,
            shutter,
            projection,
            rasterized,
            crossing,
        } = layer;
        let children = self.list(children);
        let inputs = self.inputs(effects);
        let mut h = Hasher::new("content");
        h.id_of(children);
        h.clip(clip.as_ref());
        h.masks(masks);
        h.effects(effects, &inputs);
        // Its body's grid hangs on whether it has any, not on which.
        h.bool(finishes.is_empty());
        h.bool(*adjust);
        h.option(bounds.as_ref(), |h, b| h.rect(*b));
        h.option(frame.as_ref(), |h, b| h.rect(*b));
        h.time(effects, *time);
        h.all(motion, |h, m| h.affine(*m));
        h.bool(*shutter);
        // Drawn on its plane, whose map its caller's transform holds.
        h.bool(projection.is_some());
        h.bool(*rasterized);
        h.bool(*crossing);
        h.id()
    }

    fn layer(&mut self, layer: &Layer) -> Id {
        let Layer {
            transform,
            opacity,
            blend,
            clip,
            masks,
            effects,
            finishes,
            children,
            isolate,
            matte,
            adjust,
            bounds,
            frame,
            time,
            motion,
            shutter,
            projection,
            // A mark of sharing, not of content.
            shared: _,
            rasterized,
            crossing,
        } = layer;
        // The parts that are nodes first, each to its own identity.
        let children = self.list(children);
        let inputs = self.inputs(effects);
        let matte = matte
            .as_ref()
            .map(|Matte { source, mode }| (self.node(source), *mode));
        let mut h = Hasher::new("layer");
        h.affine(*transform);
        h.f32(*opacity);
        h.plain(blend);
        h.clip(clip.as_ref());
        h.masks(masks);
        h.effects(effects, &inputs);
        h.finishes(finishes);
        h.id_of(children);
        h.bool(*isolate);
        h.option(matte.as_ref(), |h, (source, mode)| {
            h.id_of(*source);
            h.plain(mode);
        });
        h.bool(*adjust);
        h.option(bounds.as_ref(), |h, b| h.rect(*b));
        h.option(frame.as_ref(), |h, b| h.rect(*b));
        h.time(effects, *time);
        h.all(motion, |h, m| h.affine(*m));
        h.bool(*shutter);
        h.bool(*rasterized);
        h.bool(*crossing);
        h.option(projection.as_ref(), |h, projection| {
            let Projection {
                matrix,
                samples,
                lighting,
                solid,
                roll,
            } = projection;
            h.homography(matrix);
            h.all(samples, |h, s| h.homography(s));
            h.option(lighting.as_deref(), crate::shade::ident);
            h.option(solid.as_deref(), crate::solid::ident);
            h.option(roll.as_deref(), crate::roll::ident);
        });
        h.id()
    }
}

#[cfg(test)]
#[path = "../tests/unit/identity.rs"]
mod tests;
