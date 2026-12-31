//! Effects as a registry ([D34]): each is a row of [`EFFECTS`] with a name,
//! typed parameters and what it does to a layer, as an [`Apply`]: move the
//! layer's content as it is drawn, or change the pixels it drew. Adding an
//! effect is adding a row and its function; the renderer never names an
//! effect.
//!
//! A layer whose effects all move it, or can paint their change over its
//! content without reading it, is drawn as it is. Any other is drawn on a
//! canvas of its own, and its effects run in order over the pixels.
//!
//! An [`Effect`] in a display list is built with [`Effect::new`], which checks
//! its parameters against the row, so drawing it cannot fail.
//!
//! [D34]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D034-a-layer-tree-renderer-on-vello-cpu.md

use std::fmt;
use std::sync::Arc;

use nakkash_format::{Diagnostic, Kind, Result};
use vello_cpu::RenderContext;
use vello_cpu::kurbo::{Affine, BezPath, Point, Rect, Vec2};
use vello_cpu::peniko::{BlendMode, Compose, Mix};

use crate::accel::Resident;
use crate::homography::Homography;
use crate::list::Node;
use crate::pixels::Pixels;
use crate::style::Color;
use crate::total::Total;
use crate::{
    blur, channel, colour, composite, contour, cycle, directional, distort, echo, emboss, extract,
    extrude, generate, grade, grain, key, lens, light, light_sweep, mosaic, noise, particles,
    prism, radial, roughen, sheet, simplex, slip, starfield, stroke, stylize, vector,
};

/// The type of one effect parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamType {
    /// A number.
    Number,
    /// A colour.
    Color,
    /// A point, in px of the layer's own coordinates.
    Point,
    /// One name out of the parameter's `choices`.
    Choice,
    /// A curve of levels, see [`Curve`].
    Curve,
}

/// A value of an effect parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamValue {
    /// A number.
    Number(f32),
    /// A colour.
    Color(Color),
    /// A point, in px of the layer's own coordinates.
    Point([f32; 2]),
    /// The index of a name in the parameter's `choices`.
    Choice(u8),
    /// A curve of levels.
    Curve(Curve),
}

/// A curve of levels: up to [`Curve::MAX`] points from input to output,
/// each 0 to 1, in rising input, joined by a natural cubic spline and flat
/// beyond the first and last. No points is the straight line, which
/// changes nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    len: u8,
    points: [[f32; 2]; Curve::MAX],
}

impl Curve {
    /// The most points a curve holds.
    pub const MAX: usize = 16;

    /// The straight line.
    pub const IDENTITY: Curve = Curve {
        len: 0,
        points: [[0.0; 2]; Curve::MAX],
    };

    /// The curve through `points`.
    ///
    /// # Errors
    /// [`Kind::OutOfRange`] for more than [`Curve::MAX`] points, a level
    /// outside 0 to 1 or an input not above the one before.
    pub fn new(points: &[[f32; 2]]) -> Result<Curve> {
        if points.len() > Curve::MAX {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("a curve of {} points", points.len()),
            )
            .expected(format!("at most {} points", Curve::MAX)));
        }
        if let Some(i) = points
            .iter()
            .position(|p| p.iter().any(|c| !(0.0..=1.0).contains(c)))
        {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("curve point {i} at {:?}", points[i]),
            )
            .expected("levels from 0 to 1"));
        }
        if let Some(i) = points.windows(2).position(|w| w[1][0] <= w[0][0]) {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("curve point {} not right of the one before", i + 1),
            )
            .expected("points in rising input"));
        }
        let mut curve = Curve::IDENTITY;
        curve.points[..points.len()].copy_from_slice(points);
        curve.len = points.len() as u8;
        Ok(curve)
    }

    /// Its points.
    pub fn points(&self) -> &[[f32; 2]] {
        &self.points[..usize::from(self.len)]
    }
}

impl ParamValue {
    /// The type of the value.
    pub fn param_type(&self) -> ParamType {
        match self {
            ParamValue::Number(_) => ParamType::Number,
            ParamValue::Color(_) => ParamType::Color,
            ParamValue::Point(_) => ParamType::Point,
            ParamValue::Choice(_) => ParamType::Choice,
            ParamValue::Curve(_) => ParamType::Curve,
        }
    }
}

/// One parameter of an effect: its name, its default and the values it accepts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamSpec {
    /// The name display lists use.
    pub name: &'static str,
    /// Its value when a display list leaves it out; also gives its type.
    pub default: ParamValue,
    /// The allowed numbers, inclusive, for a number parameter.
    pub range: Option<(f32, f32)>,
    /// The names a choice parameter picks from.
    pub choices: &'static [&'static str],
    /// What it does.
    pub doc: &'static str,
}

/// One row of the registry.
pub struct EffectSpec {
    /// The name display lists use.
    pub name: &'static str,
    /// Its parameters, in order.
    pub params: &'static [ParamSpec],
    /// What it does.
    pub doc: &'static str,
    /// What it does to the layer, given the parameter values in the order of
    /// `params`.
    pub apply: Apply,
    /// How far what it draws reaches from what the layer drew, given the
    /// parameter values. A moving row's move places the content itself,
    /// so its reach is the move's and this says nothing more.
    pub reach: fn(&[ParamValue]) -> Reach,
}

/// How a spilling effect propagates pixels through intermediate passes inside
/// its single working buffer ([D500]).
///
/// [D500]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D500-projected-buffers-bound-spilling-effects-step-by-step.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SpillPasses {
    /// Reads the input straight into the output without intermediate blur passes.
    Single,
    /// Translates the input by `offset` (layer units) and runs `passes`
    /// separable box passes of half-width `step` (layer units) in place.
    ShiftedBlur {
        offset: Vec2,
        step: f64,
        passes: usize,
    },
    /// Cannot narrow intermediate passes safely; keep the full upstream reach.
    Whole,
}

/// How far an effect's drawing reaches from what its layer drew, in px of
/// the layer's own coordinates: the room a projected layer's buffer keeps
/// around its content ([D58]). Each row errs on the large side, since too
/// little room cuts what the effect draws and too much only costs pixels.
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// No farther than this from what the layer drew, and reading no
    /// farther than this from each pixel it changes: 0 for an effect that
    /// changes pixels only where they are.
    Within(f32),
    /// Anywhere in the layer's box ([`Layer::bounds`](crate::Layer::bounds)),
    /// reading anywhere in it; anywhere at all for a layer without one.
    Bounds,
    /// Anywhere in the layer's box grown as the [`Growth`] says, reading
    /// anywhere in its box: the box it leaves to the effects after it, and
    /// the one its layer's clip grows to. For a layer without a box,
    /// anywhere at all.
    Grows(Growth),
    /// Anywhere on the layer's plane, reading anywhere on it.
    Anywhere,
}

/// How an effect grows its layer's box ([`Reach::Grows`]).
#[derive(Debug, Clone, Copy)]
pub enum Growth {
    /// By these px on its left, top, right and bottom.
    By([f32; 4]),
    /// To the box this works out from the box before and the effect's
    /// parameter values, for an effect whose growth follows the box's
    /// size, such as a lens whose field spans it.
    To(fn(Rect, &[ParamValue]) -> Rect),
}

impl PartialEq for Growth {
    fn eq(&self, other: &Growth) -> bool {
        match (self, other) {
            (Growth::By(a), Growth::By(b)) => a == b,
            (Growth::To(a), Growth::To(b)) => std::ptr::fn_addr_eq(*a, *b),
            _ => false,
        }
    }
}

/// What an effect does to the layer it is on.
#[derive(Debug, Clone, Copy)]
pub enum Apply {
    /// Moves the layer's content: a transform in the layer's own
    /// coordinates and an opacity. Before any effect that reads pixels, it
    /// applies as the content is drawn; after one, it moves the pixels.
    Move(fn(&[ParamValue]) -> Move),
    /// Lays the layer's content onto four corners through a projective
    /// map in its own coordinates, given the box its corners rest on: a
    /// corner pin ([D89]). `None` when the corners make no quad, so it
    /// draws nothing. Its content, masks and the effects before it are
    /// drawn as a plane at the size they land at and laid through the map
    /// ([D58]); on pixels already drawn, as on an adjusting layer, it lays
    /// them through the map on their grid.
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    Pin(fn(&[ParamValue], Rect) -> Option<Homography>),
    /// Changes the pixels the layer drew.
    Pixels {
        /// The same change painted over the content without reading it,
        /// for a layer drawn as it is; `None` when the change needs the
        /// pixels.
        over: Option<fn(&mut EffectContext<'_>, &[ParamValue])>,
        /// The change, in place.
        pixels: fn(&mut Pixels, &[ParamValue], &Space),
    },
    /// Changes the pixels the layer drew, reading also what the layer held
    /// before any of its effects ran (`original`).
    WithOriginal(fn(&mut Pixels, &Pixels, &[ParamValue], &Space)),
    /// Combines the layer's pixels with time-offset echo samples supplied by
    /// the renderer ([`Effect::with_echoes`]).
    Echo,
    /// Draws each pixel from one of the time-offset samples supplied by the
    /// renderer ([`Effect::with_echoes`]), the one a map's luminance there
    /// picks (`echo::time_steps`).
    TimeDisplace,
}

/// Where an effect's pixels are: lengths and points of its parameters are
/// in the layer's own coordinates, which `transform` takes to pixels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Space {
    /// From the layer's own coordinates to pixels of the grid.
    pub transform: Affine,
    /// The layer's box in its own coordinates, when it has one: what its
    /// rect, image, video or composition fills.
    pub bounds: Option<Rect>,
    /// The canvas the layer sits on, in its own coordinates
    /// ([`Layer::frame`](crate::Layer::frame)): the box an effect meets
    /// where `bounds` is `None`. `None`: the grid it runs on.
    pub frame: Option<Rect>,
    /// The drawing of the layer the effect reads, if it reads one.
    pub input: Option<Input>,
    /// The layer's own time, in seconds.
    pub time: f64,
    /// The sound the effect reads, if it reads one: the window it asked
    /// for.
    pub sound: Option<std::sync::Arc<crate::sound::Heard>>,
    /// The outline the effect follows, if it follows one: one of the
    /// layer's masks, in the layer's own coordinates.
    pub outline: Option<std::sync::Arc<BezPath>>,
    /// The running totals of the parameters that have one, each by the
    /// parameter's index ([`Effect::with_total`]).
    pub totals: Vec<(usize, std::sync::Arc<Total>)>,
    /// The layer's own pixels before any of its effects ran, for an effect
    /// that reads them ([`Effect::reads_original`]): nothing drawn on a layer
    /// that adjusts what is below it.
    pub original: Option<Drawing>,
}

impl Space {
    /// The layer's box: its own, or the canvas it sits on. `None` for a
    /// layer with neither, whose box is the grid the effect runs on.
    pub(crate) fn layer_box(&self) -> Option<Rect> {
        self.bounds.or(self.frame)
    }

    /// Grid-to-layer coordinate inversion measured from the layer's origin ([D395]).
    ///
    /// [D395]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D395-invert-layer-transforms-from-the-layer-origin.md
    pub fn to_layer(&self) -> crate::ToLayer {
        crate::ToLayer::of(self.transform)
    }

    /// The running total of parameter `param`, if it has one.
    pub fn total(&self, param: usize) -> Option<&Total> {
        self.totals
            .iter()
            .find(|(i, _)| *i == param)
            .map(|(_, total)| &**total)
    }
}

/// The drawing of a layer an effect reads, in that layer's own
/// coordinates laid on the reading layer's: its point `p` is at
/// `transform * p` of the grid, as the reading layer's own point `p` is.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// What it drew: on the CPU, or in the accelerator the effect runs in.
    pub drawn: Drawing,
    /// Its box in its own coordinates, when it has one.
    pub bounds: Option<Rect>,
    /// Where pixel `(0, 0)` of `drawn` lies on the frame's grid (`[0.0, 0.0]`
    /// when drawn onto the frame's grid; shifted when a map layer's box extends
    /// past the frame so none of the map is clipped).
    pub origin: [f64; 2],
    /// The box a `displacement-map` lays it on, when that is not the reading
    /// layer's own: the canvas, under a layer that adjusts, seen from that
    /// layer ([D424]).
    ///
    /// [D424]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D424-a-map-lies-on-the-canvas-an-adjusting-layer-adjusts.md
    pub on: Option<Rect>,
}

impl Input {
    /// A drawing on the CPU, with its box.
    pub fn new(pixels: Pixels, bounds: Option<Rect>) -> Input {
        Input {
            drawn: Drawing::Cpu(pixels),
            bounds,
            origin: [0.0, 0.0],
            on: None,
        }
    }

    /// What it drew, on the CPU.
    ///
    /// # Panics
    /// When it is held in an accelerator: an effect runs on the CPU only
    /// with what it reads on the CPU, and the painter brings a drawing it
    /// left in the accelerator back before it runs one there.
    pub fn pixels(&self) -> &Pixels {
        match &self.drawn {
            Drawing::Cpu(pixels) => pixels,
            Drawing::Held(_) => panic!("an effect on the CPU reads its input on the CPU"),
        }
    }
}

/// What the layer an effect reads drew, where it was drawn.
#[derive(Debug, Clone)]
pub enum Drawing {
    /// On the CPU.
    Cpu(Pixels),
    /// In the accelerator the effect runs in, for its kernel to read there:
    /// a frame-sized grid, as [`Pixels`] would be.
    Held(Arc<Resident>),
}

impl PartialEq for Drawing {
    /// Drawings on the CPU by their pixels; held ones only when they are
    /// the same grid, as what an accelerator holds cannot be compared.
    fn eq(&self, other: &Drawing) -> bool {
        match (self, other) {
            (Drawing::Cpu(a), Drawing::Cpu(b)) => a == b,
            (Drawing::Held(a), Drawing::Held(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// How a moving effect moves the layer's content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    /// From the content's coordinates to the layer's.
    pub transform: Affine,
    /// What the content's opacity is multiplied by, 0 to 1.
    pub opacity: f32,
}

impl fmt::Debug for EffectSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EffectSpec")
            .field("name", &self.name)
            .finish()
    }
}

impl PartialEq for EffectSpec {
    fn eq(&self, other: &EffectSpec) -> bool {
        self.name == other.name
    }
}

/// Every effect the renderer can draw.
pub const EFFECTS: &[EffectSpec] = &[
    EffectSpec {
        name: "fill",
        params: &[
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour the content takes",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the colour replaces the content's own, 0 to 1",
            },
            ParamSpec {
                name: "layer-opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how opaque the result stays, 0 to 1: every channel of the filled pixel, \
                      alpha too, is multiplied by it",
            },
            ParamSpec {
                name: "inverted",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the colour fills where the content is not, inside the layer's box, \
                      with the content's transparency as its alpha",
            },
            ParamSpec {
                name: "masks",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "all"],
                doc: "whether the colour fills the union of all masks on the layer instead of the \
                      layer's own alpha",
            },
        ],
        doc: "recolours the content with one colour, keeping its alpha; inverted, fills the \
              rest of the layer's box and clears the content",
        reach: stays,
        apply: Apply::Pixels {
            over: Some(fill),
            pixels: fill_pixels,
        },
    },
    EffectSpec {
        name: "solid-composite",
        params: &[
            ParamSpec {
                name: "source-opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how opaque the layer is over the solid, 0 to 1",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the solid's colour",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how opaque the solid is, 0 to 1",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: composite::SOLID_COMPOSITE_MODES,
                doc: "how the layer is laid over the solid",
            },
        ],
        doc: "lays the layer over a solid that fills its box",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: composite::solid_composite,
        },
    },
    EffectSpec {
        name: "composite-original",
        params: &[
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the pre-effect original shows in the composite, 0 to 1",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: composite::COMPOSITE_MODES,
                doc: "how the layer's pre-effect original combines with the pixels before this effect",
            },
            ParamSpec {
                name: "rgb-only",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether to keep the incoming alpha channel (`on`) rather than compositing alpha too (`off`)",
            },
        ],
        doc: "composites the layer's pre-effect original pixels back with the result of the effects before it",
        reach: stays,
        apply: Apply::WithOriginal(composite::composite_original),
    },
    EffectSpec {
        name: "transform",
        params: &[
            ParamSpec {
                name: "position",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where `anchor` goes, in px of the layer's own coordinates",
            },
            ParamSpec {
                name: "anchor",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point of the content that moves to `position`, and that it scales \
                      and turns about",
            },
            ParamSpec {
                name: "scale",
                default: ParamValue::Point([1.0, 1.0]),
                range: None,
                choices: &[],
                doc: "size factor on each axis",
            },
            ParamSpec {
                name: "rotate",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "rotation in degrees, clockwise",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "what the content's opacity is multiplied by, 0 to 1",
            },
            ParamSpec {
                name: "skew",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "a shear in degrees across `skew-axis`, after the turn",
            },
            ParamSpec {
                name: "skew-axis",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "the direction `skew` shears across, in degrees counter-clockwise",
            },
        ],
        doc: "moves, scales, turns, shears and fades the content inside the layer",
        reach: moved_box,
        apply: Apply::Move(transform),
    },
    EffectSpec {
        name: "tint",
        params: &[
            ParamSpec {
                name: "black",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour black maps to",
            },
            ParamSpec {
                name: "white",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour white maps to",
            },
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(1.0),
                range: Some((-3.0, 1.0)),
                choices: &[],
                doc: "how much of the tint replaces the colours; below 0 they move away from it",
            },
        ],
        doc: "maps each colour's luma from black to white",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::tint,
        },
    },
    EffectSpec {
        name: "tritone",
        params: &[
            ParamSpec {
                name: "shadows",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour black maps to",
            },
            ParamSpec {
                name: "midtones",
                default: ParamValue::Color(Color::rgba(0.498_039, 0.392_157, 0.274_51, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour mid grey maps to",
            },
            ParamSpec {
                name: "highlights",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour white maps to",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original colour stays",
            },
        ],
        doc: "maps each colour's luma from shadows through midtones to highlights",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::tritone,
        },
    },
    EffectSpec {
        name: "posterize",
        params: &[ParamSpec {
            name: "level",
            default: ParamValue::Number(7.0),
            range: Some((2.0, 255.0)),
            choices: &[],
            doc: "how many levels each colour channel keeps",
        }],
        doc: "cuts each colour channel into bands of equal width, each one level",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::posterize,
        },
    },
    EffectSpec {
        name: "add-noise",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how wide noise spreads a level in all, half up and half down, 0 to 1",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "which pattern of draws the noise takes at each moment",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether each channel draws its own noise or all share one",
            },
            ParamSpec {
                name: "clipping",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether levels moved past black or white are held there or wrap",
            },
        ],
        doc: "moves each pixel's colour by a random amount, drawn afresh at every moment",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: noise::noise,
        },
    },
    EffectSpec {
        name: "hue-saturation",
        params: &[
            ParamSpec {
                name: "hue",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "degrees hues turn",
            },
            ParamSpec {
                name: "saturation",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "share towards no or full saturation",
            },
            ParamSpec {
                name: "lightness",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "share towards black or white",
            },
            ParamSpec {
                name: "colorize-hue",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "the hue colourising gives, in degrees",
            },
            ParamSpec {
                name: "colorize-saturation",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the saturation colourising gives",
            },
            ParamSpec {
                name: "colorize-lightness",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "share towards black or white when colourising",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["adjust", "colorize"],
                doc: "adjust or colourise",
            },
        ],
        doc: "turns hues and changes saturation and lightness",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::hue_saturation,
        },
    },
    EffectSpec {
        name: "color-cycle",
        params: &[
            ParamSpec {
                name: "red",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the cycle's red at each phase",
            },
            ParamSpec {
                name: "green",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the cycle's green at each phase",
            },
            ParamSpec {
                name: "blue",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the cycle's blue at each phase",
            },
            ParamSpec {
                name: "alpha",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the cycle's alpha at each phase",
            },
            ParamSpec {
                name: "shift",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far round the cycle the phase is moved, in degrees",
            },
            ParamSpec {
                name: "repetitions",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 64.0)),
                choices: &[],
                doc: "how many times the cycle runs over the phase",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original stays, 0 to 1",
            },
            ParamSpec {
                name: "phase-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "intensity",
                    "red",
                    "green",
                    "blue",
                    "hue",
                    "lightness",
                    "saturation",
                    "value",
                    "alpha",
                    "zero",
                ],
                doc: "which level of a pixel is its phase",
            },
            ParamSpec {
                name: "add-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "intensity",
                    "red",
                    "green",
                    "blue",
                    "hue",
                    "lightness",
                    "saturation",
                    "value",
                    "alpha",
                    "zero",
                ],
                doc: "which level of the added layer is added to the phase",
            },
            ParamSpec {
                name: "add-mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["wrap", "clamp", "average", "screen"],
                doc: "how the added level joins the phase",
            },
            ParamSpec {
                name: "modify",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "all",
                    "red",
                    "green",
                    "blue",
                    "red-green",
                    "green-blue",
                    "red-blue",
                    "hue",
                    "lightness",
                    "saturation",
                    "hue-lightness",
                    "lightness-saturation",
                    "hue-saturation",
                    "none",
                ],
                doc: "which channels the cycle's colour replaces",
            },
            ParamSpec {
                name: "interpolate",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the cycle runs smoothly between its points",
            },
            ParamSpec {
                name: "modify-alpha",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the cycle's alpha multiplies the pixel's",
            },
        ],
        doc: "sends a phase read off each pixel round a cycle of colours",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: cycle::color_cycle,
        },
    },
    EffectSpec {
        name: "exposure",
        params: &[
            ParamSpec {
                name: "exposure",
                default: ParamValue::Number(0.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "stops of light",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Number(0.0),
                range: Some((-2.0, 2.0)),
                choices: &[],
                doc: "light added after the exposure",
            },
            ParamSpec {
                name: "gamma",
                default: ParamValue::Number(1.0),
                range: Some((0.1, 10.0)),
                choices: &[],
                doc: "a power of 1/gamma on the result",
            },
            ParamSpec {
                name: "space",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["linear", "gamma"],
                doc: "whether it works on light or on the values",
            },
        ],
        doc: "changes exposure in stops",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::exposure,
        },
    },
    EffectSpec {
        name: "grade",
        params: &[
            ParamSpec {
                name: "exposure",
                default: ParamValue::Number(0.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "stops of light, bending into white above 0",
            },
            ParamSpec {
                name: "temperature",
                default: ParamValue::Number(0.0),
                range: Some((-3.0, 3.0)),
                choices: &[],
                doc: "stops red gains and blue loses, a grey's luminance kept",
            },
            ParamSpec {
                name: "magenta",
                default: ParamValue::Number(0.0),
                range: Some((-3.0, 3.0)),
                choices: &[],
                doc: "towards magenta above 0, towards green below",
            },
            ParamSpec {
                name: "contrast",
                default: ParamValue::Number(0.0),
                range: Some((-2.0, 2.0)),
                choices: &[],
                doc: "the depth of a curve about mid grey that keeps black and white",
            },
            ParamSpec {
                name: "highlights",
                default: ParamValue::Number(0.0),
                range: Some((-1.5, 1.5)),
                choices: &[],
                doc: "how far the bright colours rise or fall, white kept",
            },
            ParamSpec {
                name: "shadows",
                default: ParamValue::Number(0.0),
                range: Some((-1.5, 1.5)),
                choices: &[],
                doc: "how far the dark levels rise or fall, black kept",
            },
            ParamSpec {
                name: "whites",
                default: ParamValue::Number(0.0),
                range: Some((-1.5, 1.5)),
                choices: &[],
                doc: "stops the white point moves by",
            },
            ParamSpec {
                name: "blacks",
                default: ParamValue::Number(0.0),
                range: Some((-1.5, 1.5)),
                choices: &[],
                doc: "how far black rises or falls",
            },
            ParamSpec {
                name: "saturation",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 3.0)),
                choices: &[],
                doc: "how far colours are from grey, 0 to grey",
            },
            ParamSpec {
                name: "vibrance",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "saturation that spares the colours that have it",
            },
        ],
        doc: "corrects white balance, tones and saturation in one step",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: grade::grade,
        },
    },
    EffectSpec {
        name: "brightness-contrast",
        params: &[
            ParamSpec {
                name: "brightness",
                default: ParamValue::Number(0.0),
                range: Some((-1.5, 1.5)),
                choices: &[],
                doc: "how far the levels rise or fall",
            },
            ParamSpec {
                name: "contrast",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "how far the levels move from mid grey or towards it",
            },
            ParamSpec {
                name: "legacy",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether it bends the levels by curves or moves them along a line",
            },
        ],
        doc: "brightens or darkens the levels and moves them from or towards mid grey",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::brightness_contrast,
        },
    },
    EffectSpec {
        name: "photo-filter",
        params: &[
            ParamSpec {
                name: "density",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how strongly the filter tints the layer",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(236.0 / 255.0, 138.0 / 255.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the filter's optical colour",
            },
            ParamSpec {
                name: "preserve-luminosity",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether each pixel keeps its original luminosity",
            },
        ],
        doc: "applies an optical colour filter, optionally preserving luminosity",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::photo_filter,
        },
    },
    EffectSpec {
        name: "light-sweep",
        params: &[
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 5.0)),
                choices: &[],
                doc: "strength of the swept light beam",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "a point on the beam's centre line, in layer px",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(-30.0),
                range: None,
                choices: &[],
                doc: "angle of the beam in degrees clockwise from vertical",
            },
            ParamSpec {
                name: "width",
                default: ParamValue::Number(50.0),
                range: Some((0.0, 4000.0)),
                choices: &[],
                doc: "width of the light beam in layer px",
            },
            ParamSpec {
                name: "edge-intensity",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 5.0)),
                choices: &[],
                doc: "extra brightness added along the layer's alpha edges",
            },
            ParamSpec {
                name: "edge-thickness",
                default: ParamValue::Number(4.0),
                range: Some((0.0, 20.0)),
                choices: &[],
                doc: "thickness of the highlighted edge band in layer px",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 250.0 / 255.0, 240.0 / 255.0, 1.0)),
                range: None,
                choices: &[],
                doc: "colour of the swept light",
            },
            ParamSpec {
                name: "shape",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["sharp", "smooth", "linear"],
                doc: "falloff profile across the beam's width",
            },
            ParamSpec {
                name: "reception",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["add", "composite", "cutout"],
                doc: "how the beam combines with the layer's pixels",
            },
        ],
        doc: "sweeps a directional beam of light across the layer and highlights its alpha edges",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: light_sweep::light_sweep,
        },
    },
    EffectSpec {
        name: "levels",
        params: &[
            ParamSpec {
                name: "input-black",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "the level that becomes output-black",
            },
            ParamSpec {
                name: "input-white",
                default: ParamValue::Number(1.0),
                range: None,
                choices: &[],
                doc: "the level that becomes output-white",
            },
            ParamSpec {
                name: "gamma",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 5.0)),
                choices: &[],
                doc: "the power between",
            },
            ParamSpec {
                name: "output-black",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "the darkest level out",
            },
            ParamSpec {
                name: "output-white",
                default: ParamValue::Number(1.0),
                range: None,
                choices: &[],
                doc: "the brightest level out",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["rgb", "red", "green", "blue", "alpha"],
                doc: "the channel it works on",
            },
        ],
        doc: "maps levels between two ranges through a gamma",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::levels,
        },
    },
    EffectSpec {
        name: "invert",
        params: &[
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original stays",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["rgb", "red", "green", "blue", "alpha"],
                doc: "the channel it inverts",
            },
        ],
        doc: "turns each level into its opposite",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::invert,
        },
    },
    EffectSpec {
        name: "particles",
        params: &[
            ParamSpec {
                name: "rate",
                default: ParamValue::Number(40.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "how many particles are born a second",
            },
            ParamSpec {
                name: "longevity",
                default: ParamValue::Number(2.0),
                range: Some((0.0, 3_000.0)),
                choices: &[],
                doc: "how long each lives, in seconds",
            },
            ParamSpec {
                name: "position",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the producer's centre, in px of the layer",
            },
            ParamSpec {
                name: "radius-x",
                default: ParamValue::Number(3.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "how far across from `position` particles are born, in px",
            },
            ParamSpec {
                name: "radius-y",
                default: ParamValue::Number(3.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "how far up or down from `position` particles are born, in px",
            },
            ParamSpec {
                name: "velocity",
                default: ParamValue::Number(100.0),
                range: None,
                choices: &[],
                doc: "how fast particles leave, in px a second",
            },
            ParamSpec {
                name: "gravity",
                default: ParamValue::Number(100.0),
                range: None,
                choices: &[],
                doc: "how fast they fall faster, in px a second each second; less than 0 rises",
            },
            ParamSpec {
                name: "resistance",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how much of their speed they lose, a share each second",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "where `direction` particles fly, in degrees clockwise from up",
            },
            ParamSpec {
                name: "extra",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how far speeds and directions vary",
            },
            ParamSpec {
                name: "birth-size",
                default: ParamValue::Number(4.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "how wide a particle is at birth, in px",
            },
            ParamSpec {
                name: "death-size",
                default: ParamValue::Number(10.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "how wide it is at death, in px",
            },
            ParamSpec {
                name: "size-variation",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far sizes vary, as a share",
            },
            ParamSpec {
                name: "max-opacity",
                default: ParamValue::Number(0.75),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the most a particle shows",
            },
            ParamSpec {
                name: "birth-color",
                default: ParamValue::Color(Color::rgba(0.98, 0.98, 0.125, 1.0)),
                range: None,
                choices: &[],
                doc: "its colour at birth",
            },
            ParamSpec {
                name: "death-color",
                default: ParamValue::Color(Color::rgba(0.784, 0.063, 0.063, 1.0)),
                range: None,
                choices: &[],
                doc: "its colour at death",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "which particles they are",
            },
            ParamSpec {
                name: "streak",
                default: ParamValue::Number(particles::STREAK),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "how far back in time a `line` particle reaches along its path, in seconds",
            },
            ParamSpec {
                name: "inherit-velocity",
                default: ParamValue::Number(0.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "share of the producer's velocity inherited by newly born particles",
            },
            ParamSpec {
                name: "animation",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "explosive",
                    "direction",
                    "twirl",
                    "twirly",
                    "vortex",
                    "fire",
                    "jet-sideways",
                ],
                doc: "how particles leave: every way, towards `direction`, spiralling (`twirl`, \
                      `twirly`), rising (`fire`, and `vortex`, which `extra` swirls), or perpendicular \
                      (`jet-sideways`)",
            },
            ParamSpec {
                name: "shape",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "faded",
                    "disc",
                    "bubble",
                    "line",
                    "star",
                    "motion-polygon",
                    "tri-polygon",
                    "quad-polygon",
                    "cube",
                    "lens-convex",
                    "lens-concave",
                ],
                doc: "what a particle looks like: soft/solid/ring/lens dot, streak, star, or \
                      tumbling polygon",
            },
            ParamSpec {
                name: "opacity-map",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "fade-out",
                    "constant",
                    "fade-out-sharp",
                    "fade-in",
                    "fade-in-out",
                ],
                doc: "how a particle's opacity runs over its life",
            },
            ParamSpec {
                name: "transfer",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["over", "screen", "add"],
                doc: "how particles lay on each other",
            },
        ],
        doc: "draws particles a producer sends out over time",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: particles::particles,
        },
    },
    EffectSpec {
        name: "starfield",
        params: &[
            ParamSpec {
                name: "scatter",
                default: ParamValue::Number(100.0),
                range: Some((-10_000.0, 10_000.0)),
                choices: &[],
                doc: "how far each star strays from its grid point, in % of a cell",
            },
            ParamSpec {
                name: "speed",
                default: ParamValue::Number(1.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "how many passes of the depths the field flies a second; below 0 it flies away",
            },
            ParamSpec {
                name: "phase",
                default: ParamValue::Number(0.0),
                range: Some((-1_000_000.0, 1_000_000.0)),
                choices: &[],
                doc: "how far through a pass the field is, in degrees: 360 is one pass",
            },
            ParamSpec {
                name: "spacing",
                default: ParamValue::Number(4.0),
                range: Some((0.01, 1_000.0)),
                choices: &[],
                doc: "how far apart the grid's stars are",
            },
            ParamSpec {
                name: "size",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "how large the stars are, in %",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the layer's own drawing is mixed back in, 0 to 1",
            },
        ],
        doc: "draws stars on a grid over the layer flying towards the viewer, each the colour of the layer under it, in place of the layer",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: starfield::starfield,
        },
    },
    EffectSpec {
        name: "audio-spectrum",
        params: &[
            ParamSpec {
                name: "start",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the line starts, or the circle's centre, in px of the layer",
            },
            ParamSpec {
                name: "end",
                default: ParamValue::Point([200.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the line ends, or a point of the circle, in px of the layer",
            },
            ParamSpec {
                name: "height",
                default: ParamValue::Number(480.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how far the loudest it draws reaches from the line, in px",
            },
            ParamSpec {
                name: "duration",
                default: ParamValue::Number(90.0),
                range: Some((1.0, 30_000.0)),
                choices: &[],
                doc: "how much sound it reads about the layer's time, in ms",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Number(0.0),
                range: Some((-30_000.0, 30_000.0)),
                choices: &[],
                doc: "how far after the layer's time the window is centred, in ms",
            },
            ParamSpec {
                name: "thickness",
                default: ParamValue::Number(3.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how thick a line, bar or dot is, in px",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of a line's thickness fades out at its edges, 0 to 1",
            },
            ParamSpec {
                name: "inside-color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "the colour at the line",
            },
            ParamSpec {
                name: "outside-color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "the colour at the far ends",
            },
            ParamSpec {
                name: "from",
                default: ParamValue::Number(20.0),
                range: Some((1.0, 48_000.0)),
                choices: &[],
                doc: "the lowest frequency, in Hz",
            },
            ParamSpec {
                name: "to",
                default: ParamValue::Number(2_000.0),
                range: Some((1.0, 48_000.0)),
                choices: &[],
                doc: "the highest frequency, in Hz",
            },
            ParamSpec {
                name: "bands",
                default: ParamValue::Number(64.0),
                range: Some((1.0, 4_096.0)),
                choices: &[],
                doc: "how many frequencies it shows",
            },
            ParamSpec {
                name: "hue",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the hue turns from the first band to the last, in degrees",
            },
            ParamSpec {
                name: "display",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["digital", "lines", "dots"],
                doc: "how a band shows",
            },
            ParamSpec {
                name: "side",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "a", "b"],
                doc: "which side of the line bands rise on",
            },
            ParamSpec {
                name: "path",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["line", "circle"],
                doc: "where bands stand",
            },
            ParamSpec {
                name: "average",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether each band is averaged over short windows",
            },
            ParamSpec {
                name: "symmetry",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the hue turn runs to the middle band and back",
            },
            ParamSpec {
                name: "composite",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the layer's own drawing stays under the bands",
            },
            ParamSpec {
                name: "blend-overlapping",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether overlapping bands screen-blend their colours instead of painting over",
            },
        ],
        doc: "draws the spectrum of another layer's sound at the layer's time",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: crate::sound::spectrum,
        },
    },
    EffectSpec {
        name: "audio-waveform",
        params: &[
            ParamSpec {
                name: "start",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the line starts, or the circle's centre, in px of the layer",
            },
            ParamSpec {
                name: "end",
                default: ParamValue::Point([200.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the line ends, or a point of the circle, in px of the layer",
            },
            ParamSpec {
                name: "height",
                default: ParamValue::Number(480.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how far the loudest it draws reaches from the line, in px",
            },
            ParamSpec {
                name: "duration",
                default: ParamValue::Number(90.0),
                range: Some((1.0, 30_000.0)),
                choices: &[],
                doc: "how much sound it reads about the layer's time, in ms",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Number(0.0),
                range: Some((-30_000.0, 30_000.0)),
                choices: &[],
                doc: "how far after the layer's time the window is centred, in ms",
            },
            ParamSpec {
                name: "thickness",
                default: ParamValue::Number(3.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how thick a line, bar or dot is, in px",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of a line's thickness fades out at its edges, 0 to 1",
            },
            ParamSpec {
                name: "inside-color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "the colour at the line",
            },
            ParamSpec {
                name: "outside-color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "the colour at the far ends",
            },
            ParamSpec {
                name: "samples",
                default: ParamValue::Number(32.0),
                range: Some((2.0, 4_096.0)),
                choices: &[],
                doc: "how many points of the wave it draws",
            },
            ParamSpec {
                name: "display",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["digital", "lines", "dots"],
                doc: "how the wave shows",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["mono", "left", "right"],
                doc: "which channel the wave follows",
            },
            ParamSpec {
                name: "path",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["line", "circle"],
                doc: "where the wave runs",
            },
            ParamSpec {
                name: "composite",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the layer's own drawing stays under the wave",
            },
        ],
        doc: "draws the wave of another layer's sound at the layer's time",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: crate::sound::waveform,
        },
    },
    EffectSpec {
        name: "displacement-map",
        params: &[
            ParamSpec {
                name: "horizontal",
                default: ParamValue::Number(5.0),
                range: Some((-32_000.0, 32_000.0)),
                choices: &[],
                doc: "the farthest a pixel moves across, in px",
            },
            ParamSpec {
                name: "vertical",
                default: ParamValue::Number(5.0),
                range: Some((-32_000.0, 32_000.0)),
                choices: &[],
                doc: "the farthest a pixel moves up or down, in px",
            },
            ParamSpec {
                name: "horizontal-rest",
                default: ParamValue::Number(0.5),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "the level that moves pixels nowhere across",
            },
            ParamSpec {
                name: "vertical-rest",
                default: ParamValue::Number(0.5),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "the level that moves pixels nowhere up or down",
            },
            ParamSpec {
                name: "zoom",
                default: ParamValue::Number(0.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "how much nearer to `center` a pixel is read where the level is 1",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point `zoom` draws nearer to, in px",
            },
            ParamSpec {
                name: "horizontal-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "half",
                    "off",
                ],
                doc: "which level of the map moves pixels across",
            },
            ParamSpec {
                name: "vertical-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "green",
                    "red",
                    "blue",
                    "alpha",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "half",
                    "off",
                ],
                doc: "which level of the map moves pixels up or down",
            },
            ParamSpec {
                name: "behaviour",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["center", "stretch", "tile"],
                doc: "how the map lies on the layer",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["clear", "wrap", "repeat"],
                doc: "what a pixel moved past the box reads: nothing, its other side or its edge",
            },
            ParamSpec {
                name: "zoom-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["luminance", "red", "green", "blue", "alpha"],
                doc: "which level of the map `zoom` goes by",
            },
        ],
        doc: "moves each pixel by the levels of another layer",
        reach: displacement_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::displacement_map,
        },
    },
    EffectSpec {
        name: "set-matte",
        params: &[
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "alpha",
                    "red",
                    "green",
                    "blue",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "off",
                ],
                doc: "which level of the matte becomes the layer's alpha",
            },
            ParamSpec {
                name: "inverted",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the matte is turned into its opposite",
            },
            ParamSpec {
                name: "behaviour",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["stretch", "center"],
                doc: "how the matte's box lies on the layer's",
            },
            ParamSpec {
                name: "composite",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the matte multiplies the layer's alpha or replaces it in its box",
            },
            ParamSpec {
                name: "premultiply",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the matte's colour is read laid over black",
            },
            ParamSpec {
                name: "keeps",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["color", "light"],
                doc: "what stays of the layer where its alpha is replaced",
            },
        ],
        doc: "takes the layer's alpha from a level of another layer, the matte",
        reach: matte_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: channel::set_matte,
        },
    },
    EffectSpec {
        name: "shift-channels",
        params: &[
            ParamSpec {
                name: "alpha-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "alpha",
                    "red",
                    "green",
                    "blue",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "off",
                ],
                doc: "which level becomes the alpha",
            },
            ParamSpec {
                name: "red-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "red",
                    "alpha",
                    "green",
                    "blue",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "off",
                ],
                doc: "which level becomes the red",
            },
            ParamSpec {
                name: "green-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "green",
                    "alpha",
                    "red",
                    "blue",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "off",
                ],
                doc: "which level becomes the green",
            },
            ParamSpec {
                name: "blue-from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "blue",
                    "alpha",
                    "red",
                    "green",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "off",
                ],
                doc: "which level becomes the blue",
            },
        ],
        doc: "rebuilds each channel from a level of the layer's straight colour",
        reach: shift_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: channel::shift_channels,
        },
    },
    EffectSpec {
        name: "motion-tile",
        params: &[
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where a tile is centred, in px of the layer",
            },
            ParamSpec {
                name: "tile-width",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "a tile's width, as a share of the layer's box",
            },
            ParamSpec {
                name: "tile-height",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "a tile's height, as a share of the layer's box",
            },
            ParamSpec {
                name: "output-width",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 300.0)),
                choices: &[],
                doc: "how wide the tiles reach, as a share of the box, about its middle",
            },
            ParamSpec {
                name: "output-height",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 300.0)),
                choices: &[],
                doc: "how high the tiles reach, as a share of the box, about its middle",
            },
            ParamSpec {
                name: "phase",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far every other column or row shifts, in degrees; a turn is a tile",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["repeat", "mirror", "hold"],
                doc: "whether every other tile flips, or one tile's edge is drawn out",
            },
            ParamSpec {
                name: "shift",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["vertical", "horizontal"],
                doc: "whether the phase shifts columns up and down, or rows across",
            },
        ],
        doc: "repeats the layer in tiles around a point",
        reach: motion_tile_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::motion_tile,
        },
    },
    EffectSpec {
        name: "wrap",
        params: &[
            ParamSpec {
                name: "to",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the middle of the layer's box moves to, in px of the layer",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the layer stays as it was",
            },
        ],
        doc: "moves the layer's content within its box, wrapping around",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::wrap,
        },
    },
    EffectSpec {
        name: "turbulent-displace",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(50.0),
                range: Some((-10_000.0, 10_000.0)),
                choices: &[],
                doc: "how far pixels move, in percent of `size`",
            },
            ParamSpec {
                name: "size",
                default: ParamValue::Number(100.0),
                range: Some((2.0, 1_000.0)),
                choices: &[],
                doc: "how wide the noise's cells are, in px",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the noise is centred, in px of the layer",
            },
            ParamSpec {
                name: "complexity",
                default: ParamValue::Number(1.0),
                range: Some((1.0, 10.0)),
                choices: &[],
                doc: "how many octaves the noise sums",
            },
            ParamSpec {
                name: "evolution",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the noise has evolved, in degrees; a turn is a cell",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "which noise it is",
            },
            ParamSpec {
                name: "displacement",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "turbulent",
                    "turbulent-smoother",
                    "bulge",
                    "bulge-smoother",
                    "twist",
                    "twist-smoother",
                    "horizontal",
                    "vertical",
                    "cross",
                ],
                doc: "how rough the movement is",
            },
            ParamSpec {
                name: "pinning",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["all", "left-right", "top-bottom", "none"],
                doc: "which edges of the layer's box stay put",
            },
            ParamSpec {
                name: "resize",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether displaced pixels may extend past the layer's original box",
            },
        ],
        doc: "moves each pixel by a smooth noise",
        reach: turbulent_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::turbulent_displace,
        },
    },
    EffectSpec {
        name: "light-burst",
        params: &[
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "brightness of the light rays in percent; 0 leaves the layer unchanged",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the source point the light rays radiate from, in px of the layer",
            },
            ParamSpec {
                name: "ray-length",
                default: ParamValue::Number(50.0),
                range: Some((-1000.0, 1000.0)),
                choices: &[],
                doc: "length of the light rays radiating from `center`",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "tint colour applied to the rays when `colorize` is `on`",
            },
            ParamSpec {
                name: "burst",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["fade", "straight", "center"],
                doc: "weighting profile along each light ray",
            },
            ParamSpec {
                name: "halo",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "adds a soft inner halo around `center`",
            },
            ParamSpec {
                name: "colorize",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "tints the light rays by `color`",
            },
        ],
        doc: "turns the layer into light rays streaming outward from `center`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: radial::light_burst,
        },
    },
    EffectSpec {
        name: "broadcast-colors",
        params: &[
            ParamSpec {
                name: "max-amplitude",
                default: ParamValue::Number(110.0),
                range: Some((0.0, 120.0)),
                choices: &[],
                doc: "maximum composite broadcast signal amplitude in IRE (0 to 120)",
            },
            ParamSpec {
                name: "locale",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["ntsc", "pal"],
                doc: "broadcast standard defining pedestal and signal scaling",
            },
            ParamSpec {
                name: "action",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "reduce-luminance",
                    "reduce-saturation",
                    "key-out-unsafe",
                    "key-out-safe",
                ],
                doc: "how pixels exceeding `max-amplitude` IRE are brought within broadcast limits",
            },
        ],
        doc: "constrains pixel colours to stay within NTSC or PAL composite broadcast signal limits",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::broadcast_colors,
        },
    },
    EffectSpec {
        name: "median",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "half-width of the square neighbourhood in px of the layer; 0 leaves pixels unchanged",
            },
            ParamSpec {
                name: "alpha",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the median filter also replaces the alpha channel",
            },
        ],
        doc: "replaces each pixel's colour with the median of its square `radius` neighbourhood",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::median,
        },
    },
    EffectSpec {
        name: "scale-wipe",
        params: &[
            ParamSpec {
                name: "stretch",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1000.0)),
                choices: &[],
                doc: "how strongly pixels past the wipe line stretch along `direction`; 0 leaves pixels unchanged",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "a point on the wipe line, in px of the layer",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "direction of the stretch in degrees clockwise from up",
            },
        ],
        doc: "stretches pixels on the `direction` side of `center` along `direction`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::scale_wipe,
        },
    },
    EffectSpec {
        name: "twirl",
        params: &[
            ParamSpec {
                name: "angle",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "twirl rotation at the centre, in degrees; 0 leaves pixels unchanged",
            },
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(20.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "twirl extent as a percentage of the layer's longer side",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the centre of the twirl, in px of the layer",
            },
        ],
        doc: "rotates pixels around `center` by `angle` degrees falling off smoothly to `radius`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::twirl,
        },
    },
    EffectSpec {
        name: "pixel-scatter",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1000.0)),
                choices: &[],
                doc: "maximum pixel scatter distance in px of the layer; 0 leaves pixels unchanged",
            },
            ParamSpec {
                name: "dimensions",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "horizontal", "vertical"],
                doc: "which axes pixels scatter along",
            },
            ParamSpec {
                name: "randomize",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the scatter pattern changes each frame from the layer's time",
            },
        ],
        doc: "randomly displaces pixels within `amount` px along `dimensions` axes",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::scatter,
        },
    },
    EffectSpec {
        name: "ripple",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "extent of the ripple as a percentage of the layer's half-diagonal; 0 draws unchanged",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the centre of the ripples, in px of the layer",
            },
            ParamSpec {
                name: "wave-speed",
                default: ParamValue::Number(1.0),
                range: None,
                choices: &[],
                doc: "how many wave cycles travel outward each second",
            },
            ParamSpec {
                name: "wave-width",
                default: ParamValue::Number(20.0),
                range: Some((0.1, 100.0)),
                choices: &[],
                doc: "relative wavelength of the ripples",
            },
            ParamSpec {
                name: "wave-height",
                default: ParamValue::Number(20.0),
                range: Some((0.0, 400.0)),
                choices: &[],
                doc: "peak-to-trough wave displacement amplitude, in px",
            },
            ParamSpec {
                name: "phase",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "starting wave phase, in degrees",
            },
            ParamSpec {
                name: "conversion",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["asymmetric", "symmetric"],
                doc: "whether the wave displaces asymmetrically across axes or radially from `center`",
            },
        ],
        doc: "displaces pixels with concentric animated waves radiating from `center`",
        reach: ripple_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::ripple,
        },
    },
    EffectSpec {
        name: "wave-warp",
        params: &[
            ParamSpec {
                name: "height",
                default: ParamValue::Number(10.0),
                range: Some((-10_000.0, 10_000.0)),
                choices: &[],
                doc: "how far pixels move from peak to trough, in px of the layer",
            },
            ParamSpec {
                name: "width",
                default: ParamValue::Number(50.0),
                range: Some((1.0, 100_000.0)),
                choices: &[],
                doc: "the wavelength from crest to crest, in px of the layer",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(90.0),
                range: None,
                choices: &[],
                doc: "the direction the waves travel, in degrees clockwise from straight up",
            },
            ParamSpec {
                name: "speed",
                default: ParamValue::Number(1.0),
                range: None,
                choices: &[],
                doc: "how many wavelengths the waves move each second",
            },
            ParamSpec {
                name: "phase",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "where along its wave the layer starts, in degrees",
            },
            ParamSpec {
                name: "shape",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "sine",
                    "square",
                    "triangle",
                    "sawtooth",
                    "circle",
                    "semicircle",
                    "unpinned",
                    "noise",
                    "smooth-noise",
                ],
                doc: "the shape of each wave cycle",
            },
            ParamSpec {
                name: "pinning",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "none",
                    "all",
                    "left",
                    "right",
                    "top",
                    "bottom",
                    "left-right",
                    "top-bottom",
                ],
                doc: "which edges of the layer's box stay put",
            },
        ],
        doc: "bends the layer along a periodic wave",
        reach: wave_warp_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::wave_warp,
        },
    },
    EffectSpec {
        name: "mirror",
        params: &[
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "a point of the line it reflects across, in px of the layer",
            },
            ParamSpec {
                name: "angle",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "which way the reflected side faces, in degrees clockwise",
            },
        ],
        doc: "reflects one side of a line through the layer onto the other",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::mirror,
        },
    },
    EffectSpec {
        name: "spherize",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "the sphere's radius, in px of the layer",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the sphere's centre, in px of the layer",
            },
        ],
        doc: "wraps a disc of the layer onto a sphere seen from the front",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::spherize,
        },
    },
    EffectSpec {
        name: "page-turn",
        params: &[
            ParamSpec {
                name: "position",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "a point of the fold line, in px of the layer",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "which way the page turns, in degrees clockwise from up",
            },
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(50.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "the radius of the curl, in px of the layer",
            },
            ParamSpec {
                name: "controls",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "classic",
                    "top-left",
                    "top-right",
                    "bottom-left",
                    "bottom-right",
                ],
                doc: "whether the fold follows `direction` (`classic`) or pulls from one corner of \
                      the layer's box towards `position`",
            },
        ],
        doc: "turns the layer as a page rolled up off a line, and draws its front",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::page_turn,
        },
    },
    EffectSpec {
        name: "lens",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "the lens' radius, in px of the layer",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the lens' centre, in px of the layer",
            },
            ParamSpec {
                name: "convergence",
                default: ParamValue::Number(1.0),
                range: Some((-2.0, 1.0)),
                choices: &[],
                doc: "how strongly it swells the middle (above 0) or squeezes it (below)",
            },
        ],
        doc: "draws a disc of the layer as seen through a round lens, and nothing around it",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::round_lens,
        },
    },
    EffectSpec {
        name: "polar-coordinates",
        params: &[
            ParamSpec {
                name: "interpolation",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far each pixel goes towards where the conversion takes it",
            },
            ParamSpec {
                name: "conversion",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["rect-to-polar", "polar-to-rect"],
                doc: "rows into rings about the middle, or rings into rows",
            },
        ],
        doc: "turns the layer between rows and columns and rings about its middle",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::polar_coordinates,
        },
    },
    EffectSpec {
        name: "lens-distortion",
        params: &[
            ParamSpec {
                name: "field-of-view",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 180.0)),
                choices: &[],
                doc: "how wide the lens sees across the span `field` names, in degrees; 0 \
                      bends nothing",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the lens's axis meets the layer, in px of the layer's own \
                      coordinates",
            },
            ParamSpec {
                name: "distortion",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["add", "remove"],
                doc: "`add` draws the layer as the lens sees it, drawn in towards the \
                      axis; `remove` undoes the lens, stretching the layer out from it",
            },
            ParamSpec {
                name: "field",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["horizontal", "vertical", "diagonal"],
                doc: "the span of the layer's box the field of view covers: its width, \
                      its height or its diagonal",
            },
            ParamSpec {
                name: "grow",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "2x", "4x"],
                doc: "whether the layer's box grows to hold what the lens draws beyond \
                      it, up to twice or four times its width and height",
            },
        ],
        doc: "bends the layer about a point as a wide lens would, or undoes the bend",
        reach: lens_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::lens_distortion,
        },
    },
    EffectSpec {
        name: "bezier-warp",
        params: &[
            ParamSpec {
                name: "top-left",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the top-left corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "top-handle-left",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the top side's handle nearer its left end moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "top-handle-right",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the top side's handle nearer its right end moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "top-right",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the top-right corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "right-handle-top",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the right side's handle nearer its top moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "right-handle-bottom",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the right side's handle nearer its bottom moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "bottom-right",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the bottom-right corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "bottom-handle-right",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the bottom side's handle nearer its right end moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "bottom-handle-left",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the bottom side's handle nearer its left end moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "bottom-left",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the bottom-left corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "left-handle-bottom",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the left side's handle nearer its bottom moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "left-handle-top",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the left side's handle nearer its top moves from where it rests, in px of the layer",
            },
        ],
        doc: "lays the layer's box on a patch whose four sides are cubic curves",
        reach: warp_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::bezier_warp,
        },
    },
    EffectSpec {
        name: "corner-pin",
        params: &[
            ParamSpec {
                name: "top-left",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the top-left corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "top-right",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the top-right corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "bottom-right",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the bottom-right corner moves from where it rests, in px of the layer",
            },
            ParamSpec {
                name: "bottom-left",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far the bottom-left corner moves from where it rests, in px of the layer",
            },
        ],
        doc: "lays the layer's box onto four corners through the perspective that takes it there",
        reach: pin_reach,
        apply: Apply::Pin(pin_map),
    },
    EffectSpec {
        name: "swivel-tilt",
        params: &[
            ParamSpec {
                name: "swivel",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the box turns about its upright middle line, in degrees, its right side coming nearer",
            },
            ParamSpec {
                name: "tilt",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the box then turns about its level middle line, in degrees, its top side coming nearer",
            },
        ],
        doc: "turns the layer's box in depth about its middle and lays it where the default camera sees it",
        reach: swivel_tilt_reach,
        apply: Apply::Pin(swivel_tilt_map),
    },
    EffectSpec {
        name: "slant",
        params: &[
            ParamSpec {
                name: "lean",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far a row moves right for each px it stands above the floor, in px; a row below it moves left",
            },
            ParamSpec {
                name: "floor",
                default: ParamValue::Number(1.0),
                range: None,
                choices: &[],
                doc: "where the line that stays put lies, as a share of the box's height from its top",
            },
        ],
        doc: "leans the layer's box sideways over the floor line it stands on",
        reach: slant_reach,
        apply: Apply::Pin(slant_map),
    },
    EffectSpec {
        name: "extrude",
        params: &[
            ParamSpec {
                name: "depth",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how deep the layer's outline is pushed back into a solid, in px of the layer",
            },
            ParamSpec {
                name: "rotate-x",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "turn about the horizontal axis, in degrees",
            },
            ParamSpec {
                name: "rotate-y",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "turn about the upright axis, in degrees",
            },
            ParamSpec {
                name: "rotate-z",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "turn about the depth axis, in degrees",
            },
            ParamSpec {
                name: "camera-offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "camera offset from the box's middle, in px of the layer",
            },
            ParamSpec {
                name: "distance",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "camera distance from the layer's plane, in px of the layer; 0 matches zoom",
            },
            ParamSpec {
                name: "zoom",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000_000.0)),
                choices: &[],
                doc: "camera focal length, in px of the layer; 0 uses the default camera for the box's width",
            },
            ParamSpec {
                name: "side",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "colour used by faces whose mode is color or tinted",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "opacity multiplier for faces whose mode applies opacity, 0 to 1",
            },
            ParamSpec {
                name: "ambient",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "ambient illumination on every face",
            },
            ParamSpec {
                name: "diffuse",
                default: ParamValue::Number(0.75),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "diffuse reflection coefficient",
            },
            ParamSpec {
                name: "specular",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "specular highlight intensity",
            },
            ParamSpec {
                name: "shininess",
                default: ParamValue::Number(10.0),
                range: Some((0.0, 1000.0)),
                choices: &[],
                doc: "specular highlight exponent",
            },
            ParamSpec {
                name: "light-intensity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "strength of the effect's light source",
            },
            ParamSpec {
                name: "light-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "colour of the effect's light source",
            },
            ParamSpec {
                name: "light-offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "light offset from the box's middle, in px of the layer",
            },
            ParamSpec {
                name: "light-depth",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "light distance in front of the layer's plane, in px of the layer; 0 matches the camera distance",
            },
            ParamSpec {
                name: "front",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "layer",
                    "color",
                    "tinted",
                    "color-opacity",
                    "layer-opacity",
                    "tinted-opacity",
                ],
                doc: "what colours the front face",
            },
            ParamSpec {
                name: "side-mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "layer",
                    "color",
                    "tinted",
                    "color-opacity",
                    "layer-opacity",
                    "tinted-opacity",
                ],
                doc: "what colours the side walls",
            },
            ParamSpec {
                name: "back",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "layer",
                    "color",
                    "tinted",
                    "color-opacity",
                    "layer-opacity",
                    "tinted-opacity",
                ],
                doc: "what colours the back face",
            },
            ParamSpec {
                name: "order",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "xyz", "xzy", "yxz", "yzx", "zxy", "zyx", "pos-xyz", "pos-xzy", "pos-yxz",
                    "pos-yzx", "pos-zxy", "pos-zyx",
                ],
                doc: "the order in which the three rotation axes and the camera offset apply",
            },
            ParamSpec {
                name: "light-type",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["none", "point", "distant"],
                doc: "the kind of light source shading the solid alongside `ambient`",
            },
        ],
        doc: "pushes the layer's alpha outline back in depth into a lit 3D solid viewed through its camera",
        reach: extrude::extrude_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: extrude::extrude,
        },
    },
    EffectSpec {
        name: "repeat-tile",
        params: &[
            ParamSpec {
                name: "right",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "how far the tiles reach right of the layer's box, in px of the layer",
            },
            ParamSpec {
                name: "left",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "how far the tiles reach left of the box",
            },
            ParamSpec {
                name: "down",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "how far the tiles reach below the box",
            },
            ParamSpec {
                name: "up",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "how far the tiles reach above the box",
            },
            ParamSpec {
                name: "tiling",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["repeat", "unfold", "brick", "none"],
                doc: "how the tiles lie: alike, every other one flipped, every other row \
                      shifted by half a tile, or none, the box grown empty",
            },
        ],
        doc: "repeats the layer's box around it",
        reach: repeat_tile_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::repeat_tile,
        },
    },
    EffectSpec {
        name: "ramp",
        params: &[
            ParamSpec {
                name: "start",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the ramp starts",
            },
            ParamSpec {
                name: "start-color",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour at `start`",
            },
            ParamSpec {
                name: "end",
                default: ParamValue::Point([0.0, 100.0]),
                range: None,
                choices: &[],
                doc: "where the ramp ends",
            },
            ParamSpec {
                name: "end-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour at `end`",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the layer's own colour stays",
            },
            ParamSpec {
                name: "scatter",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 512.0)),
                choices: &[],
                doc: "how far the ramp dithers each pixel's place along the gradient",
            },
            ParamSpec {
                name: "shape",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["linear", "radial"],
                doc: "along a line or around `start`",
            },
        ],
        doc: "fills the layer with a gradient between two colours",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::ramp,
        },
    },
    EffectSpec {
        name: "four-color",
        params: &[
            ParamSpec {
                name: "point-1",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where `color-1` is",
            },
            ParamSpec {
                name: "color-1",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the first colour",
            },
            ParamSpec {
                name: "point-2",
                default: ParamValue::Point([100.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where `color-2` is",
            },
            ParamSpec {
                name: "color-2",
                default: ParamValue::Color(Color::rgba(0.0, 1.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the second colour",
            },
            ParamSpec {
                name: "point-3",
                default: ParamValue::Point([0.0, 100.0]),
                range: None,
                choices: &[],
                doc: "where `color-3` is",
            },
            ParamSpec {
                name: "color-3",
                default: ParamValue::Color(Color::rgba(1.0, 0.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the third colour",
            },
            ParamSpec {
                name: "point-4",
                default: ParamValue::Point([100.0, 100.0]),
                range: None,
                choices: &[],
                doc: "where `color-4` is",
            },
            ParamSpec {
                name: "color-4",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the fourth colour",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(100.0),
                range: Some((1.0, 10_000.0)),
                choices: &[],
                doc: "how far the colours mix",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the gradient shows",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: generate::GENERATOR_MODES,
                doc: "alone, over the layer, or blended with it",
            },
        ],
        doc: "fills the layer with four colours at four points, blended",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::four_color,
        },
    },
    EffectSpec {
        name: "beam",
        params: &[
            ParamSpec {
                name: "start",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the line starts, in px of the layer's own coordinates",
            },
            ParamSpec {
                name: "end",
                default: ParamValue::Point([100.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the line ends, in px of the layer's own coordinates",
            },
            ParamSpec {
                name: "length",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how long the beam is, as a share of the line",
            },
            ParamSpec {
                name: "time",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far the beam has travelled: its front is `time × (1 + length)` of \
                      the way along the line",
            },
            ParamSpec {
                name: "start-thickness",
                default: ParamValue::Number(8.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how thick the beam is at `start`, in px",
            },
            ParamSpec {
                name: "end-thickness",
                default: ParamValue::Number(8.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how thick the beam is at `end`, in px",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the half thickness fades out at the edges, 0 to 1",
            },
            ParamSpec {
                name: "inside-color",
                default: ParamValue::Color(Color::rgba(1.0, 0.75, 0.98, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour along the beam's middle",
            },
            ParamSpec {
                name: "outside-color",
                default: ParamValue::Color(Color::rgba(1.0, 0.1, 0.1, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour at the beam's edges",
            },
            ParamSpec {
                name: "composite",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the layer's own drawing stays under the beam",
            },
            ParamSpec {
                name: "perspective",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether beam motion and thickness follow 3D perspective foreshortening",
            },
        ],
        doc: "draws a beam travelling along a line, in place of the layer",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::beam,
        },
    },
    EffectSpec {
        name: "contour-strokes",
        params: &[
            ParamSpec {
                name: "threshold",
                default: ParamValue::Number(0.498039),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the level the contours follow, 0 to 1",
            },
            ParamSpec {
                name: "pre-blur",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 50.0)),
                choices: &[],
                doc: "how much the level is blurred before it is traced, as a blurriness",
            },
            ParamSpec {
                name: "tolerance",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 5.0)),
                choices: &[],
                doc: "how far, in px, a traced contour may stray when simplified",
            },
            ParamSpec {
                name: "contour",
                default: ParamValue::Number(1.0),
                range: Some((1.0, 1000.0)),
                choices: &[],
                doc: "which contour `render` `selected` strokes, counting from 1",
            },
            ParamSpec {
                name: "segments",
                default: ParamValue::Number(32.0),
                range: Some((1.0, 250.0)),
                choices: &[],
                doc: "how many strokes each contour takes",
            },
            ParamSpec {
                name: "length",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of its share of the contour each stroke covers, 0 to 1",
            },
            ParamSpec {
                name: "rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far round each contour the strokes start, in degrees of a turn",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(1.0),
                range: Some((1.0, 1000.0)),
                choices: &[],
                doc: "what the random phases are drawn from",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the strokes' colour",
            },
            ParamSpec {
                name: "width",
                default: ParamValue::Number(2.0),
                range: Some((0.5, 100.0)),
                choices: &[],
                doc: "how wide the strokes are, in px",
            },
            ParamSpec {
                name: "hardness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how sharp the strokes' edges are, 0 soft to 1 hard",
            },
            ParamSpec {
                name: "start-opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how opaque each stroke is where it starts",
            },
            ParamSpec {
                name: "mid-opacity",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "how much more opaque each stroke is at `mid-position` than the straight line from its start to its end",
            },
            ParamSpec {
                name: "mid-position",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "where along each stroke `mid-opacity` applies, 0 to 1",
            },
            ParamSpec {
                name: "end-opacity",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how opaque each stroke is where it ends",
            },
            ParamSpec {
                name: "source",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["contours", "outline"],
                doc: "what the strokes follow: the contours of the layer's drawing, or the outline of the layer's mask `along` names",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "intensity",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "hue",
                    "lightness",
                    "saturation",
                    "value",
                ],
                doc: "the level the contours follow",
            },
            ParamSpec {
                name: "render",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["all", "selected"],
                doc: "whether every contour is stroked or only the `contour`-th",
            },
            ParamSpec {
                name: "shorter",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["same", "fewer"],
                doc: "whether shorter contours take as many strokes as the longest, or fewer in proportion",
            },
            ParamSpec {
                name: "random-phase",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether each contour's strokes start a random share further round",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "over", "under", "stencil"],
                doc: "how the strokes and the layer combine: the strokes alone, over or under it, or the layer only where they are",
            },
        ],
        doc: "draws strokes along the contours of the layer's drawing, or along a mask",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: contour::contour_strokes,
        },
    },
    EffectSpec {
        name: "path-stroke",
        params: &[
            ParamSpec {
                name: "size",
                default: ParamValue::Number(2.0),
                range: Some((0.0, 200.0)),
                choices: &[],
                doc: "brush radius along the path, in px of the layer",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "colour of the painted stroke",
            },
            ParamSpec {
                name: "hardness",
                default: ParamValue::Number(0.75),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "edge crispness of each brush dab, 0 soft to 1 hard",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "opacity of the whole stroke, 0 to 1",
            },
            ParamSpec {
                name: "start",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "where along the path the stroke begins, 0 to 1",
            },
            ParamSpec {
                name: "end",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "where along the path the stroke ends, 0 to 1",
            },
            ParamSpec {
                name: "spacing",
                default: ParamValue::Number(0.15),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "gap between successive brush dabs as a share of the brush diameter, 0 for a continuous stroke",
            },
            ParamSpec {
                name: "masks",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["selected", "all"],
                doc: "whether to stroke the mask `along` names or every mask on the layer",
            },
            ParamSpec {
                name: "sequential",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether `start` and `end` span all stroked paths end-to-end (`on`) or each independently (`off`)",
            },
            ParamSpec {
                name: "paint",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on-original", "on-transparent", "reveal"],
                doc: "how the stroke paints onto the layer: over original (`on-original`), alone (`on-transparent`), or revealing original (`reveal`)",
            },
        ],
        doc: "paints brush dabs along the layer's masks",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: stroke::path_stroke,
        },
    },
    EffectSpec {
        name: "grid",
        params: &[
            ParamSpec {
                name: "anchor",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where a corner of the cells is",
            },
            ParamSpec {
                name: "corner",
                default: ParamValue::Point([32.0, 24.0]),
                range: None,
                choices: &[],
                doc: "the opposite corner of the first cell",
            },
            ParamSpec {
                name: "width",
                default: ParamValue::Number(32.0),
                range: Some((1.0, 4_000.0)),
                choices: &[],
                doc: "a cell's width",
            },
            ParamSpec {
                name: "height",
                default: ParamValue::Number(24.0),
                range: Some((1.0, 4_000.0)),
                choices: &[],
                doc: "a cell's height",
            },
            ParamSpec {
                name: "border",
                default: ParamValue::Number(5.0),
                range: Some((0.0, 2_000.0)),
                choices: &[],
                doc: "how wide the lines are",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the lines' colour",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the grid shows",
            },
            ParamSpec {
                name: "size",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["corner", "width", "width-height"],
                doc: "what sets a cell's size",
            },
            ParamSpec {
                name: "draw",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["lines", "cells"],
                doc: "the lines or the cells",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: generate::GENERATOR_MODES,
                doc: "alone, over the layer, or blended with it",
            },
        ],
        doc: "draws a grid of lines",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::grid,
        },
    },
    EffectSpec {
        name: "block-dissolve",
        params: &[
            ParamSpec {
                name: "completion",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the share of the blocks hidden",
            },
            ParamSpec {
                name: "block-width",
                default: ParamValue::Number(1.0),
                range: Some((1.0, 32_000.0)),
                choices: &[],
                doc: "how wide each block is, in px",
            },
            ParamSpec {
                name: "block-height",
                default: ParamValue::Number(1.0),
                range: Some((1.0, 32_000.0)),
                choices: &[],
                doc: "how tall each block is, in px",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["hard"],
                doc: "how a block's edges are drawn",
            },
        ],
        doc: "hides the layer block by block",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::block_dissolve,
        },
    },
    EffectSpec {
        name: "venetian-blinds",
        params: &[
            ParamSpec {
                name: "completion",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of each stripe is hidden",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "which way the stripes run, in degrees",
            },
            ParamSpec {
                name: "width",
                default: ParamValue::Number(20.0),
                range: Some((1.0, 32_000.0)),
                choices: &[],
                doc: "how wide each stripe is",
            },
            ParamSpec {
                name: "feather",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how soft a stripe's edge is",
            },
        ],
        doc: "hides the layer in stripes",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::venetian_blinds,
        },
    },
    EffectSpec {
        name: "linear-wipe",
        params: &[
            ParamSpec {
                name: "completion",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far the edge has crossed the layer's box",
            },
            ParamSpec {
                name: "angle",
                default: ParamValue::Number(90.0),
                range: None,
                choices: &[],
                doc: "which way the edge travels, in degrees clockwise from up",
            },
            ParamSpec {
                name: "feather",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how wide the edge's fade is, in px",
            },
        ],
        doc: "hides the layer behind a straight edge that crosses its box",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::linear_wipe,
        },
    },
    EffectSpec {
        name: "iris-wipe",
        params: &[
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the middle of the hole, in px of the layer's own coordinates",
            },
            ParamSpec {
                name: "points",
                default: ParamValue::Number(6.0),
                range: Some((3.0, 32.0)),
                choices: &[],
                doc: "how many corners the outline has",
            },
            ParamSpec {
                name: "outer-radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how far its corners are from `center`, in px",
            },
            ParamSpec {
                name: "inner-radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how far every other corner is from `center` with `inner` on",
            },
            ParamSpec {
                name: "rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the outline is turned clockwise, in degrees",
            },
            ParamSpec {
                name: "feather",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how wide the edge's fade is, inwards, in px",
            },
            ParamSpec {
                name: "inner",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether every other corner sits at `inner-radius`",
            },
        ],
        doc: "cuts a hole in the layer, a polygon or star",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::iris_wipe,
        },
    },
    EffectSpec {
        name: "radial-wipe",
        params: &[
            ParamSpec {
                name: "completion",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far the wedge has opened, 0 to 1 of a full turn",
            },
            ParamSpec {
                name: "start-angle",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "where the wedge opens from, in degrees clockwise from up",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point the wedge turns about, in px of the layer's own coordinates",
            },
            ParamSpec {
                name: "feather",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how wide the edges' fade is, in px",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["clockwise", "anticlockwise", "both"],
                doc: "which way the wedge opens",
            },
        ],
        doc: "hides the layer in a wedge that opens about a point",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::radial_wipe,
        },
    },
    EffectSpec {
        name: "fractal-noise",
        params: &[
            ParamSpec {
                name: "contrast",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how far levels spread from mid grey",
            },
            ParamSpec {
                name: "brightness",
                default: ParamValue::Number(0.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "what is added to every level",
            },
            ParamSpec {
                name: "rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the noise turns",
            },
            ParamSpec {
                name: "scale",
                default: ParamValue::Number(1.0),
                range: Some((0.01, 100.0)),
                choices: &[],
                doc: "the noise's size",
            },
            ParamSpec {
                name: "scale-width",
                default: ParamValue::Number(1.0),
                range: Some((0.01, 100.0)),
                choices: &[],
                doc: "the noise's width, times `scale`",
            },
            ParamSpec {
                name: "scale-height",
                default: ParamValue::Number(1.0),
                range: Some((0.01, 100.0)),
                choices: &[],
                doc: "the noise's height, times `scale`",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the noise is centred",
            },
            ParamSpec {
                name: "complexity",
                default: ParamValue::Number(6.0),
                range: Some((1.0, 20.0)),
                choices: &[],
                doc: "how many octaves it sums",
            },
            ParamSpec {
                name: "sub-influence",
                default: ParamValue::Number(0.7),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "each octave's weight against the one before",
            },
            ParamSpec {
                name: "sub-scaling",
                default: ParamValue::Number(0.56),
                range: Some((0.1, 100.0)),
                choices: &[],
                doc: "each octave's size against the one before",
            },
            ParamSpec {
                name: "sub-rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far each octave turns",
            },
            ParamSpec {
                name: "sub-offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "how far each octave moves",
            },
            ParamSpec {
                name: "evolution",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the noise has evolved",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "which noise it is",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the noise shows",
            },
            ParamSpec {
                name: "fractal",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "basic",
                    "turbulent-smooth",
                    "turbulent-basic",
                    "turbulent-sharp",
                    "smeary",
                    "swirly",
                    "rocky",
                    "dynamic",
                    "dynamic-progressive",
                    "dynamic-twist",
                    "max",
                    "cloudy",
                    "terrain",
                    "subscale",
                    "small-bumps",
                    "strings",
                    "threads",
                ],
                doc: "how octaves sum",
            },
            ParamSpec {
                name: "noise",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["spline", "soft-linear", "linear", "block"],
                doc: "how values between lattice points blend",
            },
            ParamSpec {
                name: "overflow",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["clip", "soft-clamp", "wrap-back"],
                doc: "how levels outside 0 to 1 come back",
            },
            ParamSpec {
                name: "polarity",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["normal", "inverted"],
                doc: "whether the levels are inverted",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: generate::NOISE_MODES,
                doc: "over the layer, alone, or blended with it",
            },
            ParamSpec {
                name: "center-subscale",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether sub-octaves scale about the layer's centre instead of the noise offset",
            },
        ],
        doc: "fills the layer with grey noise in octaves",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::fractal_noise,
        },
    },
    EffectSpec {
        name: "sphere-map",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(200.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "radius of the projected sphere in px",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "centre of the projected sphere in px of the layer",
            },
            ParamSpec {
                name: "rotation-x",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "sphere X rotation in degrees",
            },
            ParamSpec {
                name: "rotation-y",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "sphere Y rotation in degrees",
            },
            ParamSpec {
                name: "rotation-z",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "sphere Z rotation in degrees",
            },
            ParamSpec {
                name: "light-intensity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "directional light intensity multiplier",
            },
            ParamSpec {
                name: "light-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "colour of the directional sphere light",
            },
            ParamSpec {
                name: "light-height",
                default: ParamValue::Number(45.0),
                range: Some((-90.0, 90.0)),
                choices: &[],
                doc: "elevation angle of the light above the horizon, in degrees",
            },
            ParamSpec {
                name: "light-direction",
                default: ParamValue::Number(-45.0),
                range: None,
                choices: &[],
                doc: "azimuth angle of the light in degrees",
            },
            ParamSpec {
                name: "ambient",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "ambient shading share",
            },
            ParamSpec {
                name: "diffuse",
                default: ParamValue::Number(0.8),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "diffuse shading share",
            },
            ParamSpec {
                name: "specular",
                default: ParamValue::Number(0.4),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "specular highlight strength",
            },
            ParamSpec {
                name: "roughness",
                default: ParamValue::Number(0.05),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "surface roughness controlling specular spread, 0 to 1",
            },
            ParamSpec {
                name: "metal",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how strongly specular reflections tint towards the surface colour, 0 to 1",
            },
            ParamSpec {
                name: "render",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["full", "outside", "inside"],
                doc: "which hemisphere of the sphere to render",
            },
        ],
        doc: "wraps the layer equirectangularly onto a lit, rotatable 3D sphere",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::sphere_map,
        },
    },
    EffectSpec {
        name: "pixel-polly",
        params: &[
            ParamSpec {
                name: "force",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "outward explosion force applied to shards",
            },
            ParamSpec {
                name: "gravity",
                default: ParamValue::Number(1.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "vertical acceleration pulling shards downwards",
            },
            ParamSpec {
                name: "spinning",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "angular velocity of tumbling shards, in degrees per second",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "origin of the outward explosion force, in px of the layer",
            },
            ParamSpec {
                name: "direction-randomness",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "random angular scatter added to shard launch directions, 0 to 1",
            },
            ParamSpec {
                name: "speed-randomness",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "random speed spread applied to shards, 0 to 1",
            },
            ParamSpec {
                name: "grid-spacing",
                default: ParamValue::Number(20.0),
                range: Some((4.0, 200.0)),
                choices: &[],
                doc: "size of each grid cell before shattering, in px",
            },
            ParamSpec {
                name: "start-time",
                default: ParamValue::Number(0.0),
                range: Some((-600.0, 600.0)),
                choices: &[],
                doc: "layer time in seconds when the shatter begins",
            },
            ParamSpec {
                name: "object",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "textured-polygons",
                    "textured-squares",
                    "polygons",
                    "squares",
                ],
                doc: "whether shards are triangles or squares and whether they carry texture",
            },
        ],
        doc: "shatters the layer into flying polygonal or square grid shards over time",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::pixel_polly,
        },
    },
    EffectSpec {
        name: "particle-world",
        params: &[
            ParamSpec {
                name: "rate",
                default: ParamValue::Number(50.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "how many particles are born a second",
            },
            ParamSpec {
                name: "longevity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 3_000.0)),
                choices: &[],
                doc: "how long each particle lives, in seconds",
            },
            ParamSpec {
                name: "position-x",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "horizontal emitter centre in world units",
            },
            ParamSpec {
                name: "position-y",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "vertical emitter centre in world units",
            },
            ParamSpec {
                name: "position-z",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "depth of the emitter centre in world units",
            },
            ParamSpec {
                name: "radius-x",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "horizontal half-axis of the 3D emitter ellipsoid",
            },
            ParamSpec {
                name: "radius-y",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "vertical half-axis of the 3D emitter ellipsoid",
            },
            ParamSpec {
                name: "radius-z",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "depth half-axis of the 3D emitter ellipsoid",
            },
            ParamSpec {
                name: "velocity",
                default: ParamValue::Number(1.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "initial particle speed in world units per second",
            },
            ParamSpec {
                name: "gravity",
                default: ParamValue::Number(0.5),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "acceleration magnitude along the gravity vector",
            },
            ParamSpec {
                name: "gravity-x",
                default: ParamValue::Number(0.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "horizontal component of the gravity direction vector",
            },
            ParamSpec {
                name: "gravity-y",
                default: ParamValue::Number(1.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "vertical component of the gravity direction vector",
            },
            ParamSpec {
                name: "gravity-z",
                default: ParamValue::Number(0.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "depth component of the gravity direction vector",
            },
            ParamSpec {
                name: "resistance",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "velocity damping factor per second",
            },
            ParamSpec {
                name: "extra",
                default: ParamValue::Number(1.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "secondary physics parameter",
            },
            ParamSpec {
                name: "extra-angle",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "secondary physics angle in degrees",
            },
            ParamSpec {
                name: "axis-x",
                default: ParamValue::Number(0.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "horizontal component of the directional emission axis",
            },
            ParamSpec {
                name: "axis-y",
                default: ParamValue::Number(1.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "vertical component of the directional emission axis",
            },
            ParamSpec {
                name: "axis-z",
                default: ParamValue::Number(0.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "depth component of the directional emission axis",
            },
            ParamSpec {
                name: "birth-size",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "particle diameter at birth, in world units",
            },
            ParamSpec {
                name: "death-size",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "particle diameter at death, in world units",
            },
            ParamSpec {
                name: "size-variation",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "random per-particle size variation, 0 to 1",
            },
            ParamSpec {
                name: "max-opacity",
                default: ParamValue::Number(0.75),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "peak particle opacity, 0 to 1",
            },
            ParamSpec {
                name: "birth-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "particle colour at birth",
            },
            ParamSpec {
                name: "death-color",
                default: ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "particle colour at death",
            },
            ParamSpec {
                name: "custom-birth-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "custom colour map stop at birth",
            },
            ParamSpec {
                name: "custom-25-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "custom colour map stop at 25 % life",
            },
            ParamSpec {
                name: "custom-50-color",
                default: ParamValue::Color(Color::rgba(1.0, 0.5, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "custom colour map stop at 50 % life",
            },
            ParamSpec {
                name: "custom-75-color",
                default: ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "custom colour map stop at 75 % life",
            },
            ParamSpec {
                name: "custom-death-color",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "custom colour map stop at death",
            },
            ParamSpec {
                name: "rotation-speed",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "particle tumbling rotation speed, in degrees per second",
            },
            ParamSpec {
                name: "initial-rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "initial random rotation spread at birth, in degrees",
            },
            ParamSpec {
                name: "camera-distance",
                default: ParamValue::Number(1.0),
                range: Some((0.05, 100.0)),
                choices: &[],
                doc: "distance from the virtual camera to the world origin",
            },
            ParamSpec {
                name: "camera-rotation-x",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "virtual camera pitch angle in degrees",
            },
            ParamSpec {
                name: "camera-rotation-y",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "virtual camera yaw angle in degrees",
            },
            ParamSpec {
                name: "camera-rotation-z",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "virtual camera roll angle in degrees",
            },
            ParamSpec {
                name: "camera-fov",
                default: ParamValue::Number(45.0),
                range: Some((5.0, 170.0)),
                choices: &[],
                doc: "virtual camera horizontal field of view, in degrees",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000_000.0)),
                choices: &[],
                doc: "random seed controlling particle trajectories and sizes",
            },
            ParamSpec {
                name: "animation",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "explosive",
                    "direction-axis",
                    "twirl",
                    "twirly",
                    "vortex",
                    "fire",
                    "jet-sideways",
                    "cone-axis",
                    "viscous",
                    "fractal-explosive",
                    "fractal-omni",
                ],
                doc: "3D motion pattern governing emitted particles",
            },
            ParamSpec {
                name: "shape",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "line",
                    "star",
                    "cube",
                    "sphere",
                    "faded-sphere",
                    "bubble",
                    "lens",
                    "tri-polygon",
                    "quad-polygon",
                    "textured-quad",
                ],
                doc: "geometric or textured form of each particle",
            },
            ParamSpec {
                name: "color-map",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["birth-to-death", "custom", "origin-constant"],
                doc: "how each particle's colour evolves across its lifetime",
            },
            ParamSpec {
                name: "opacity-map",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "fade-in-out",
                    "constant",
                    "fade-out-sharp",
                    "fade-out",
                    "fade-in",
                ],
                doc: "how each particle's opacity evolves across its lifetime",
            },
            ParamSpec {
                name: "transfer",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["over", "screen", "add"],
                doc: "how overlapping particles blend together",
            },
        ],
        doc: "emits 3D particles from an ellipsoidal producer and projects them through a virtual camera",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: particles::particle_world,
        },
    },
    EffectSpec {
        name: "shape-warp",
        params: &[
            ParamSpec {
                name: "bend",
                default: ParamValue::Number(0.5),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "warp bend strength, -1 to 1",
            },
            ParamSpec {
                name: "h-distort",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "horizontal perspective distortion, -1 to 1",
            },
            ParamSpec {
                name: "v-distort",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "vertical perspective distortion, -1 to 1",
            },
            ParamSpec {
                name: "warp-style",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "arc",
                    "arc-lower",
                    "arc-upper",
                    "arch",
                    "bulge",
                    "shell-lower",
                    "shell-upper",
                    "flag",
                    "wave",
                    "fish",
                    "rise",
                    "fisheye",
                    "inflate",
                    "squeeze",
                    "twist",
                ],
                doc: "the parametric warp envelope applied across the layer",
            },
            ParamSpec {
                name: "warp-axis",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["horizontal", "vertical"],
                doc: "which axis the warp envelope runs along",
            },
        ],
        doc: "deforms a layer with parametric arc, arch, bulge, flag, wave, fisheye, or twist envelopes",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::shape_warp,
        },
    },
    EffectSpec {
        name: "card-wipe",
        params: &[
            ParamSpec {
                name: "completion",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "overall card flip transition progress, 0 to 1",
            },
            ParamSpec {
                name: "width",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "share of the transition duration over which each card flips, 0 to 1",
            },
            ParamSpec {
                name: "rows",
                default: ParamValue::Number(10.0),
                range: Some((0.0, 200.0)),
                choices: &[],
                doc: "number of horizontal card rows",
            },
            ParamSpec {
                name: "columns",
                default: ParamValue::Number(10.0),
                range: Some((0.0, 200.0)),
                choices: &[],
                doc: "number of vertical card columns",
            },
            ParamSpec {
                name: "card-scale",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "scale factor applied to each card about its centre",
            },
            ParamSpec {
                name: "randomness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "timing randomness across cards, 0 to 1",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "random seed for per-card timing and flip choices",
            },
            ParamSpec {
                name: "camera-distance",
                default: ParamValue::Number(2.0),
                range: Some((0.05, 100.0)),
                choices: &[],
                doc: "virtual camera distance to the card plane; 2 matches the unscaled layer",
            },
            ParamSpec {
                name: "camera-rotation-x",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "virtual camera pitch angle around the card plane, in degrees",
            },
            ParamSpec {
                name: "camera-rotation-y",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "virtual camera yaw angle around the card plane, in degrees",
            },
            ParamSpec {
                name: "camera-rotation-z",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "virtual camera roll angle around the card plane, in degrees",
            },
            ParamSpec {
                name: "flip-axis",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["x", "y", "random"],
                doc: "axis about which each card flips",
            },
            ParamSpec {
                name: "flip-direction",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["positive", "negative", "random"],
                doc: "direction of card rotation",
            },
            ParamSpec {
                name: "order",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "left-to-right",
                    "right-to-left",
                    "top-to-bottom",
                    "bottom-to-top",
                    "top-left-to-bottom-right",
                    "top-right-to-bottom-left",
                    "bottom-left-to-top-right",
                    "bottom-right-to-top-left",
                    "gradient",
                ],
                doc: "order in which cards begin flipping across the grid",
            },
        ],
        doc: "splits the layer into a grid of cards that flip away in sequence",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::card_wipe,
        },
    },
    EffectSpec {
        name: "glass",
        params: &[
            ParamSpec {
                name: "height",
                default: ParamValue::Number(20.0),
                range: Some((-1000.0, 1000.0)),
                choices: &[],
                doc: "bump surface height multiplier",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(20.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "Gaussian smoothing radius on the bump height map, in px",
            },
            ParamSpec {
                name: "displacement",
                default: ParamValue::Number(100.0),
                range: Some((-1000.0, 1000.0)),
                choices: &[],
                doc: "refractive displacement strength along surface normals",
            },
            ParamSpec {
                name: "light-intensity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "directional light intensity multiplier",
            },
            ParamSpec {
                name: "light-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "colour of the directional glass light",
            },
            ParamSpec {
                name: "light-height",
                default: ParamValue::Number(45.0),
                range: Some((-90.0, 90.0)),
                choices: &[],
                doc: "elevation angle of the light above the surface, in degrees",
            },
            ParamSpec {
                name: "light-direction",
                default: ParamValue::Number(-45.0),
                range: None,
                choices: &[],
                doc: "azimuth angle of the light in degrees",
            },
            ParamSpec {
                name: "ambient",
                default: ParamValue::Number(0.2),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "ambient shading share",
            },
            ParamSpec {
                name: "diffuse",
                default: ParamValue::Number(0.8),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "diffuse shading share",
            },
            ParamSpec {
                name: "specular",
                default: ParamValue::Number(0.4),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "specular highlight strength",
            },
            ParamSpec {
                name: "roughness",
                default: ParamValue::Number(0.05),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "surface roughness controlling specular spread, 0 to 1",
            },
            ParamSpec {
                name: "metal",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how strongly specular reflections tint towards the surface colour, 0 to 1",
            },
            ParamSpec {
                name: "property",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["alpha", "red", "green", "blue", "luminance", "lightness"],
                doc: "which channel supplies the glass bump height map",
            },
        ],
        doc: "refracts and shades a layer through a smoothed height-map glass surface",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::glass,
        },
    },
    EffectSpec {
        name: "image-wipe",
        params: &[
            ParamSpec {
                name: "completion",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the layer has been wiped away, 0 to 1",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "width of the soft transition band along the wipe edge, 0 to 1",
            },
            ParamSpec {
                name: "blur",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "Gaussian blur applied to the wipe gradient map before thresholding, in px",
            },
            ParamSpec {
                name: "auto-softness",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether edge softness tapers automatically near 0 and 1 completion",
            },
            ParamSpec {
                name: "property",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "luminance",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "lightness",
                    "hue",
                    "saturation",
                ],
                doc: "which image channel drives the wipe gradient",
            },
            ParamSpec {
                name: "polarity",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["normal", "inverted"],
                doc: "whether the wipe gradient is inverted",
            },
        ],
        doc: "wipes away pixels progressively according to a blurred channel gradient map",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::image_wipe,
        },
    },
    EffectSpec {
        name: "color-threshold",
        params: &[
            ParamSpec {
                name: "level",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "cutoff level below which pixels become black or transparent, 0 to 1",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original image to keep, 0 to 1",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["luminance", "rgb", "saturation", "alpha"],
                doc: "which channel or metric is thresholded against `level`",
            },
            ParamSpec {
                name: "polarity",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["normal", "inverted"],
                doc: "whether the threshold comparison is inverted",
            },
        ],
        doc: "binarizes luminance, RGB, saturation, or alpha against `level`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::color_threshold,
        },
    },
    EffectSpec {
        name: "stereo-3d",
        params: &[
            ParamSpec {
                name: "convergence",
                default: ParamValue::Number(0.0),
                range: Some((-10000.0, 10000.0)),
                choices: &[],
                doc: "horizontal shift per eye between left and right views, in pixels or as a fraction of layer width",
            },
            ParamSpec {
                name: "vertical",
                default: ParamValue::Number(0.0),
                range: Some((-10000.0, 10000.0)),
                choices: &[],
                doc: "vertical shift between left and right views, in pixels or as a fraction of layer height",
            },
            ParamSpec {
                name: "balance",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "crosstalk reduction balance in balanced anaglyph views, 0 to 1",
            },
            ParamSpec {
                name: "view",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "stereo-pair",
                    "over-under",
                    "interlace",
                    "difference",
                    "red-green",
                    "red-blue",
                    "balanced-red-green",
                    "balanced-red-blue",
                    "balanced-colored-red-blue",
                ],
                doc: "how left and right views combine into the output image",
            },
            ParamSpec {
                name: "swap",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the left and right views are swapped",
            },
            ParamSpec {
                name: "units",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["percent", "pixels"],
                doc: "whether `convergence` and `vertical` are measured in pixels or as a fraction of layer dimensions",
            },
        ],
        doc: "combines shifted left and right stereoscopic views as anaglyph, difference, interlaced, or split views",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::stereo_3d,
        },
    },
    EffectSpec {
        name: "hex-tile",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 5000.0)),
                choices: &[],
                doc: "the circumradius of each hexagonal tile, in px",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the centre of the hexagonal lattice, in px of the layer",
            },
            ParamSpec {
                name: "rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the hexagonal lattice rotates, in degrees",
            },
            ParamSpec {
                name: "smearing",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "edge feathering across tile seams, 0 to 1",
            },
            ParamSpec {
                name: "render",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["tile", "fold-aligned", "fold-seamlessly"],
                doc: "whether hexagonal tiles repeat directly or mirror across tile boundaries",
            },
            ParamSpec {
                name: "lock-center",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the centre hexagon stays unrotated",
            },
        ],
        doc: "tiles or folds the layer across a regular hexagonal lattice about `center`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::hex_tile,
        },
    },
    EffectSpec {
        name: "bender",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(0.0),
                range: Some((-1000.0, 1000.0)),
                choices: &[],
                doc: "how far the layer bends sideways perpendicular to the spine: 10 px of the layer a unit at the most bent row",
            },
            ParamSpec {
                name: "top",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the top endpoint of the bending spine, in px of the layer",
            },
            ParamSpec {
                name: "base",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the anchored base endpoint of the bending spine, in px of the layer",
            },
            ParamSpec {
                name: "curve",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["bend", "marilyn", "sharp", "boxer"],
                doc: "the bending profile along the spine from `base` to `top`",
            },
            ParamSpec {
                name: "proportional",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether bend deflection scales with the distance between `base` and `top` over 100 px",
            },
        ],
        doc: "bends a layer sideways perpendicular to the spine between `base` and `top`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::bender,
        },
    },
    EffectSpec {
        name: "lens-flare",
        params: &[
            ParamSpec {
                name: "brightness",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 30.0)),
                choices: &[],
                doc: "flare intensity multiplier (1 is 100%)",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the light source position in px of the layer",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original image to keep, 0 to 1",
            },
            ParamSpec {
                name: "optic",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["zoom-50-300", "prime-35", "prime-105"],
                doc: "the optical lens profile controlling halo tint, diffraction spikes, and ghost rings",
            },
        ],
        doc: "renders an optical lens flare burst and coaxial ghost rings around `center`",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::lens_flare,
        },
    },
    EffectSpec {
        name: "matte-choker",
        params: &[
            ParamSpec {
                name: "softness-1",
                default: ParamValue::Number(3.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "first pass geometric alpha softness, in px",
            },
            ParamSpec {
                name: "choke-1",
                default: ParamValue::Number(0.0),
                range: Some((-127.0, 127.0)),
                choices: &[],
                doc: "first pass matte choke (-127 expands, +127 shrinks)",
            },
            ParamSpec {
                name: "gray-softness-1",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "first pass grey-level transition softness, 0 to 1",
            },
            ParamSpec {
                name: "softness-2",
                default: ParamValue::Number(3.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "second pass geometric alpha softness, in px",
            },
            ParamSpec {
                name: "choke-2",
                default: ParamValue::Number(0.0),
                range: Some((-127.0, 127.0)),
                choices: &[],
                doc: "second pass matte choke (-127 expands, +127 shrinks)",
            },
            ParamSpec {
                name: "gray-softness-2",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "second pass grey-level transition softness, 0 to 1",
            },
            ParamSpec {
                name: "iterations",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 5.0)),
                choices: &[],
                doc: "number of choke pass pairs to apply",
            },
        ],
        doc: "softens and chokes or expands a layer's alpha matte in two iterative passes",
        reach: matte_choker_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::matte_choker,
        },
    },
    EffectSpec {
        name: "cell-pattern",
        params: &[
            ParamSpec {
                name: "evolution",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "the phase of the cellular pattern, in degrees",
            },
            ParamSpec {
                name: "contrast",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how far levels spread from mid grey, 1 as they are",
            },
            ParamSpec {
                name: "disperse",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.5)),
                choices: &[],
                doc: "how far cell centres scatter from a regular grid, 0 to 1.5",
            },
            ParamSpec {
                name: "size",
                default: ParamValue::Number(60.0),
                range: Some((0.0, 2000.0)),
                choices: &[],
                doc: "the spacing between neighbouring cells, in px",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the cell lattice is anchored, in px of the layer",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "picks another cellular layout",
            },
            ParamSpec {
                name: "pattern",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "bubbles",
                    "crystals",
                    "plates",
                    "static-plates",
                    "crystallize",
                    "separator",
                    "pillow",
                    "tubular",
                ],
                doc: "which cellular distance field or Voronoi plate shading to generate",
            },
            ParamSpec {
                name: "polarity",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["normal", "inverted"],
                doc: "whether the generated levels are inverted before contrast",
            },
            ParamSpec {
                name: "overflow",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["clip", "soft-clamp", "wrap-back"],
                doc: "how levels outside 0 to 1 come back",
            },
        ],
        doc: "generates procedural 2D cellular Voronoi noise in cells of `size` px",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: generate::cell_pattern,
        },
    },
    EffectSpec {
        name: "toner",
        params: &[
            ParamSpec {
                name: "shadows",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour black maps to",
            },
            ParamSpec {
                name: "darktones",
                default: ParamValue::Color(Color::rgba(0.250_98, 0.196_078, 0.039_216, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour dark grey (25% luma) maps to in `pentone`",
            },
            ParamSpec {
                name: "midtones",
                default: ParamValue::Color(Color::rgba(0.501_961, 0.392_157, 0.274_51, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour mid grey maps to",
            },
            ParamSpec {
                name: "brights",
                default: ParamValue::Color(Color::rgba(0.752_941, 0.666_667, 0.470_588, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour bright grey (75% luma) maps to in `pentone`",
            },
            ParamSpec {
                name: "highlights",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour white maps to",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original colour stays, 0 to 1",
            },
            ParamSpec {
                name: "tones",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["tritone", "duotone", "pentone", "solid"],
                doc: "how many tonal stops luminance maps across",
            },
        ],
        doc: "maps luminance across 2, 3, or 5 tonal colour stops (or a solid tone), blended with the original",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::toner,
        },
    },
    EffectSpec {
        name: "tiler",
        params: &[
            ParamSpec {
                name: "scale",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "the tile scale relative to the layer size; 0.5 tiles two across",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the centre about which the layer scales and tiles, in px of the layer",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the original image to keep, 0 to 1",
            },
        ],
        doc: "scales the layer about `center` by `scale` and tiles it seamlessly across its bounds",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: distort::tiler,
        },
    },
    EffectSpec {
        name: "channel-blur",
        params: &[
            ParamSpec {
                name: "red",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far the red channel blurs, in px",
            },
            ParamSpec {
                name: "green",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far the green channel blurs, in px",
            },
            ParamSpec {
                name: "blue",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far the blue channel blurs, in px",
            },
            ParamSpec {
                name: "alpha",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far the alpha channel blurs, in px",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat"],
                doc: "what lies beyond the edges",
            },
            ParamSpec {
                name: "dimensions",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "horizontal", "vertical"],
                doc: "which way each channel blurs",
            },
        ],
        doc: "blurs each colour and alpha channel independently with a Gaussian",
        reach: channel_blur_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::channel_blur,
        },
    },
    EffectSpec {
        name: "gaussian-blur",
        params: &[
            ParamSpec {
                name: "blurriness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far it blurs, in px",
            },
            ParamSpec {
                name: "dimensions",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "horizontal", "vertical"],
                doc: "which way it blurs",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat", "mirror"],
                doc: "what lies beyond the edges",
            },
            ParamSpec {
                name: "space",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["gamma", "linear"],
                doc: "what is averaged: the values as they are, or light",
            },
        ],
        doc: "blurs with a Gaussian",
        reach: gaussian_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::gaussian_blur,
        },
    },
    EffectSpec {
        name: "box-blur",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "the radius of each box, in px",
            },
            ParamSpec {
                name: "iterations",
                default: ParamValue::Number(3.0),
                range: Some((1.0, 50.0)),
                choices: &[],
                doc: "how many boxes it runs",
            },
            ParamSpec {
                name: "dimensions",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "horizontal", "vertical"],
                doc: "which way it blurs",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat"],
                doc: "what lies beyond the edges",
            },
        ],
        doc: "blurs with boxes run one after another",
        reach: box_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::box_blur,
        },
    },
    EffectSpec {
        name: "directional-blur",
        params: &[
            ParamSpec {
                name: "length",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how long each pixel's stretch is in all, half each way, in px",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "which way it streaks, in degrees clockwise from up",
            },
        ],
        doc: "streaks the layer both ways along one direction",
        reach: directional_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: directional::directional_blur,
        },
    },
    EffectSpec {
        name: "radial-blur",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(0.0),
                range: Some((-3_600.0, 3_600.0)),
                choices: &[],
                doc: "how long the streaks are: a percentage of each pixel's distance from \
                      `center` for a zoom, degrees round it for a spin",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point the streaks run out from or round, in px of the layer's own \
                      coordinates",
            },
            ParamSpec {
                name: "type",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["zoom", "spin"],
                doc: "rays out from `center`, or rings round it",
            },
            ParamSpec {
                name: "stretch",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["behind", "across"],
                doc: "each pixel's mean taken from itself back towards `center` or clockwise, \
                      or half either side",
            },
            ParamSpec {
                name: "fade",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["none", "linear"],
                doc: "the pixels of a streak weighing alike, or from all at the pixel to none \
                      at its end",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat"],
                doc: "whether what lies beyond the frame is nothing or its edge pixels repeated",
            },
        ],
        doc: "streaks the layer along rays out from a point, or rings round it",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: radial::radial_blur,
        },
    },
    EffectSpec {
        name: "simplex-noise",
        params: &[
            ParamSpec {
                name: "scale-x",
                default: ParamValue::Number(960.0),
                range: Some((0.01, 1_000_000.0)),
                choices: &[],
                doc: "how wide a cell of the noise is, in px",
            },
            ParamSpec {
                name: "scale-y",
                default: ParamValue::Number(960.0),
                range: Some((0.01, 1_000_000.0)),
                choices: &[],
                doc: "how high a cell of the noise is, in px",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point the noise is counted from, in px",
            },
            ParamSpec {
                name: "rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the noise is turned, in degrees",
            },
            ParamSpec {
                name: "depth",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far through the noise, in cells",
            },
            ParamSpec {
                name: "detail",
                default: ParamValue::Number(2.0),
                range: Some((0.0, 20.0)),
                choices: &[],
                doc: "how many layers there are, each half the size of the one before",
            },
            ParamSpec {
                name: "contrast",
                default: ParamValue::Number(1.0),
                range: None,
                choices: &[],
                doc: "how far the layers go from mid grey",
            },
            ParamSpec {
                name: "brightness",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "what is added to the noise",
            },
            ParamSpec {
                name: "low",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour where the noise is 0",
            },
            ParamSpec {
                name: "high",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour where the noise is 1",
            },
            ParamSpec {
                name: "layers",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["plain", "folded"],
                doc: "whether each layer is as it is or how far it is from its middle",
            },
            ParamSpec {
                name: "polarity",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["normal", "inverted"],
                doc: "whether the noise is turned over",
            },
        ],
        doc: "fills the layer with gradient noise in layers",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: simplex::simplex_noise,
        },
    },
    EffectSpec {
        name: "sheet",
        params: &[
            ParamSpec {
                name: "relief",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how far towards the camera white of the map pushes the sheet, in px",
            },
            ParamSpec {
                name: "lift",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how far towards the camera all of the sheet lies, in px",
            },
            ParamSpec {
                name: "twist",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the right end is turned from the left one, in degrees",
            },
            ParamSpec {
                name: "scale",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how many times as large as the layer the sheet is",
            },
            ParamSpec {
                name: "distance",
                default: ParamValue::Number(2_000.0),
                range: Some((1.0, 1_000_000.0)),
                choices: &[],
                doc: "how far the camera is from the sheet, in px",
            },
            ParamSpec {
                name: "zoom",
                default: ParamValue::Number(2_000.0),
                range: Some((1.0, 1_000_000.0)),
                choices: &[],
                doc: "how long the camera's lens is, in px",
            },
            ParamSpec {
                name: "columns",
                default: ParamValue::Number(100.0),
                range: Some((1.0, 400.0)),
                choices: &[],
                doc: "how many cells the sheet has across",
            },
            ParamSpec {
                name: "rows",
                default: ParamValue::Number(100.0),
                range: Some((1.0, 400.0)),
                choices: &[],
                doc: "how many cells the sheet has down",
            },
            ParamSpec {
                name: "light-elevation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far above the camera the light comes from, in degrees",
            },
            ParamSpec {
                name: "light-azimuth",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far to the right the light comes from, in degrees",
            },
            ParamSpec {
                name: "ambient",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "how much light falls on every place alike",
            },
            ParamSpec {
                name: "diffuse",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "how bright the light makes what faces it",
            },
            ParamSpec {
                name: "specular",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "how bright the shine is",
            },
            ParamSpec {
                name: "shininess",
                default: ParamValue::Number(50.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "how small the shine is",
            },
            ParamSpec {
                name: "light-color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour of the light",
            },
            ParamSpec {
                name: "lighting",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the sheet is lit",
            },
        ],
        doc: "lays the layer on a sheet in space, pushed out by a map, twisted and lit",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: sheet::sheet,
        },
    },
    EffectSpec {
        name: "row-slip",
        params: &[
            ParamSpec {
                name: "across",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how far every row slides to the right, in px",
            },
            ParamSpec {
                name: "drop",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how far the layer rolls down, in px",
            },
            ParamSpec {
                name: "skew",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how much further to the right the lowest row slides than the topmost, in px",
            },
            ParamSpec {
                name: "amplitude",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how far a wave slides the rows, to either side, in px",
            },
            ParamSpec {
                name: "waves",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how many waves there are from the top to the bottom",
            },
            ParamSpec {
                name: "phase",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 100_000.0)),
                choices: &[],
                doc: "how far down the waves have run, in waves",
            },
        ],
        doc: "slides the layer's rows sideways, each by whole px, and brings in at one side \
              what leaves at the other",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: slip::row_slip,
        },
    },
    EffectSpec {
        name: "prism",
        params: &[
            ParamSpec {
                name: "distance",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how far the light is thrown: a percentage of each pixel's distance from \
                      `center`",
            },
            ParamSpec {
                name: "strength",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of each colour is thrown, 0 to 1",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point the light is thrown away from, in px of the layer's own \
                      coordinates",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how soft the colours are, not the alpha: the standard deviation of a \
                      Gaussian, in px",
            },
        ],
        doc: "throws the layer's colours out along rays from a point, each as far as a prism \
              does",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: prism::prism,
        },
    },
    EffectSpec {
        name: "radial-fast-blur",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(50.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how strongly pixels carry outward along each ray from `center`",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "the point the rays run out from, in px of the layer's own coordinates",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["standard", "brightest", "darkest"],
                doc: "exponential average (`standard`), decayed maximum (`brightest`), or \
                      decayed darkest absorption (`darkest`)",
            },
        ],
        doc: "streaks the layer outward along rays from a point with exponential decay",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: radial::radial_fast_blur,
        },
    },
    EffectSpec {
        name: "vector-blur",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(0.0),
                range: Some((-4_000.0, 4_000.0)),
                choices: &[],
                doc: "how long the streaks are, in px",
            },
            ParamSpec {
                name: "angle",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far every streak turns from the slope, in degrees clockwise",
            },
            ParamSpec {
                name: "ridge-smoothness",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how much the slope is softened, as a blurriness",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(15.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how much the map's level is softened, as a blurriness",
            },
            ParamSpec {
                name: "type",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "natural",
                    "constant-length",
                    "perpendicular",
                    "direction-center",
                    "direction-fading",
                ],
                doc: "how each streak follows the slope",
            },
            ParamSpec {
                name: "map-level",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "lightness",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "luminance",
                    "hue",
                    "saturation",
                ],
                doc: "which level of the map the slope is taken of",
            },
        ],
        doc: "smears the layer along the slope of a map's level",
        reach: vector_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: vector::vector_blur,
        },
    },
    EffectSpec {
        name: "lens-blur",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(5.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how far each pixel spreads, in px",
            },
            ParamSpec {
                name: "roundness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far the iris's sides bow out towards a circle",
            },
            ParamSpec {
                name: "aspect",
                default: ParamValue::Number(1.0),
                range: Some((0.01, 100.0)),
                choices: &[],
                doc: "how many times wider than high the iris is",
            },
            ParamSpec {
                name: "rotation",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the iris turns, in degrees clockwise",
            },
            ParamSpec {
                name: "focal-distance",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the level of the map that stays sharp",
            },
            ParamSpec {
                name: "iris",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "hexagon", "triangle", "square", "pentagon", "heptagon", "octagon", "nonagon",
                    "decagon",
                ],
                doc: "the iris's shape",
            },
            ParamSpec {
                name: "map-level",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["luminance", "red", "green", "blue", "alpha"],
                doc: "which level of the map sets each pixel's radius",
            },
            ParamSpec {
                name: "placement",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["center", "stretch"],
                doc: "how the map's box lies on the layer's",
            },
            ParamSpec {
                name: "inverted",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the map's level is taken from 1",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat"],
                doc: "what lies beyond the edges",
            },
        ],
        doc: "spreads each pixel over the shape of a lens's iris",
        reach: lens_blur_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: lens::lens_blur,
        },
    },
    EffectSpec {
        name: "compound-blur",
        params: &[
            ParamSpec {
                name: "blurriness",
                default: ParamValue::Number(20.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "the most a pixel spreads, in px each way",
            },
            ParamSpec {
                name: "placement",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["stretch", "center"],
                doc: "how the map's box lies on the layer's",
            },
            ParamSpec {
                name: "inverted",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the map's luminance is taken from 1",
            },
        ],
        doc: "averages each pixel over a square by a map's luminance",
        reach: compound_blur_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: lens::compound_blur,
        },
    },
    EffectSpec {
        name: "drop-shadow",
        params: &[
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the shadow's colour",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the shadow's opacity",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(135.0),
                range: None,
                choices: &[],
                doc: "where the shadow falls, in degrees clockwise from up",
            },
            ParamSpec {
                name: "distance",
                default: ParamValue::Number(5.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how far the shadow falls, in px",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far the shadow blurs, in px",
            },
            ParamSpec {
                name: "layer",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["shown", "hidden"],
                doc: "whether the layer is drawn over its shadow",
            },
            ParamSpec {
                name: "snap",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "px"],
                doc: "whether a shadow without softness moves by whole px of the layer, cut towards 0 on each axis",
            },
        ],
        doc: "draws the layer's shape as a soft shadow behind it",
        reach: shadow_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::drop_shadow,
        },
    },
    EffectSpec {
        name: "grain",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(0.08),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the grain's standard deviation, in levels from 0 to 1, before it softens",
            },
            ParamSpec {
                name: "size",
                default: ParamValue::Number(1.0),
                range: Some((0.1, 100.0)),
                choices: &[],
                doc: "the side of a grain cell, in px",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "how far the grain blurs, in cells",
            },
            ParamSpec {
                name: "chroma",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much each colour channel has a grain of its own, 0 to 1",
            },
            ParamSpec {
                name: "shadows",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 2.0)),
                choices: &[],
                doc: "the share of the grain that shows at black",
            },
            ParamSpec {
                name: "highlights",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 2.0)),
                choices: &[],
                doc: "the share of the grain that shows at white",
            },
            ParamSpec {
                name: "rate",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how many times a second the grain changes; 0 holds it still",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "which grain it is",
            },
        ],
        doc: "moves each pixel's colour by a seeded film grain on cells of the layer",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: grain::grain,
        },
    },
    EffectSpec {
        name: "inner-shadow",
        params: &[
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the shadow's colour",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(0.75),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the shadow's opacity",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(135.0),
                range: None,
                choices: &[],
                doc: "where the outline that casts the shadow moves, in degrees clockwise from up",
            },
            ParamSpec {
                name: "distance",
                default: ParamValue::Number(5.0),
                range: Some((0.0, 4_000.0)),
                choices: &[],
                doc: "how far the outline that casts the shadow moves, in px",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how far the shadow blurs, in px",
            },
            ParamSpec {
                name: "mode",
                default: ParamValue::Choice(0),
                range: None,
                choices: blur::INNER_SHADOW_MODES,
                doc: "how the shadow's colour lays on the layer's",
            },
        ],
        doc: "shades the layer inside its outline where its moved outline uncovers it",
        reach: shadow_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::inner_shadow,
        },
    },
    EffectSpec {
        name: "bevel",
        params: &[
            ParamSpec {
                name: "thickness",
                default: ParamValue::Number(2.0),
                range: Some((0.0, 200.0)),
                choices: &[],
                doc: "how far in from the layer's outline its surface rises, in px",
            },
            ParamSpec {
                name: "angle",
                default: ParamValue::Number(-60.0),
                range: None,
                choices: &[],
                doc: "where the light comes from, in degrees clockwise from straight up",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the light's colour",
            },
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(0.4),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far a slope facing the light goes towards its colour, and one \
                      facing away towards black, 0 to 1",
            },
        ],
        doc: "lights the layer as if its alpha rose from its outline",
        reach: bevel_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: light::bevel,
        },
    },
    EffectSpec {
        name: "blob",
        params: &[
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(20.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "how far the blob layer's level is softened: a Gaussian of 0.21 px per unit, as a shadow's",
            },
            ParamSpec {
                name: "cut-away",
                default: ParamValue::Number(25.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "the softened level, in percent, below which the layer is cut away",
            },
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 1000.0)),
                choices: &[],
                doc: "how strong the light's highlight is, in percent",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the light's colour",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(-45.0),
                range: None,
                choices: &[],
                doc: "where the light comes from, in degrees clockwise from straight up",
            },
            ParamSpec {
                name: "height",
                default: ParamValue::Number(65.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "how high the light stands, in degrees above the layer's plane: 90 is straight in front of it",
            },
            ParamSpec {
                name: "ambient",
                default: ParamValue::Number(75.0),
                range: Some((0.0, 200.0)),
                choices: &[],
                doc: "how much of the layer's colour shows unlit, in percent",
            },
            ParamSpec {
                name: "diffuse",
                default: ParamValue::Number(25.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how much light the surface gives back as squarely as it faces the light, in percent",
            },
            ParamSpec {
                name: "specular",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how bright the highlight is, in percent",
            },
            ParamSpec {
                name: "roughness",
                default: ParamValue::Number(0.025),
                range: Some((0.001, 0.5)),
                choices: &[],
                doc: "how wide the highlight spreads: the slope spread of the surface's facets",
            },
            ParamSpec {
                name: "metal",
                default: ParamValue::Number(100.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "how far the highlight takes the layer's colour rather than the light's, in percent",
            },
            ParamSpec {
                name: "level",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["alpha", "red", "green", "blue", "luminance", "lightness"],
                doc: "which level of the blob layer is softened into the blob",
            },
        ],
        doc: "cuts the layer to a softened level of another layer and lights it as a raised surface",
        reach: blob_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: light::blob,
        },
    },
    EffectSpec {
        name: "glow",
        params: &[
            ParamSpec {
                name: "threshold",
                default: ParamValue::Number(0.6),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the level below which a colour channel, or the alpha when based on alpha, \
                      gives no light",
            },
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(10.0),
                range: Some((0.0, 1_000.0)),
                choices: &[],
                doc: "how far the glow spreads, in px: a Gaussian of 0.4 of it",
            },
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 255.0)),
                choices: &[],
                doc: "what the glow's light is multiplied by",
            },
            ParamSpec {
                name: "color-a",
                default: ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the ramp's colour A",
            },
            ParamSpec {
                name: "color-b",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the ramp's colour B",
            },
            ParamSpec {
                name: "loops",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 127.0)),
                choices: &[],
                doc: "how many loops the light's levels run through",
            },
            ParamSpec {
                name: "phase",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "where the ramp begins, in degrees of a loop",
            },
            ParamSpec {
                name: "midpoint",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "where in a loop A and B mix half and half",
            },
            ParamSpec {
                name: "dimensions",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "horizontal", "vertical"],
                doc: "which way it blurs",
            },
            ParamSpec {
                name: "composite",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["with-original", "glow-only", "behind-original"],
                doc: "whether the glow is laid over the layer, drawn alone, or drawn behind \
                      the layer laid over it",
            },
            ParamSpec {
                name: "operation",
                default: ParamValue::Choice(0),
                range: None,
                choices: blur::GLOW_OPERATIONS,
                doc: "how the glow and the layer combine",
            },
            ParamSpec {
                name: "colors",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["original", "a-and-b"],
                doc: "whether the light keeps the layer's colours or takes those of a ramp \
                      between `color-a` and `color-b`",
            },
            ParamSpec {
                name: "looping",
                default: ParamValue::Choice(0),
                range: None,
                choices: blur::GLOW_LOOPING,
                doc: "the shape of each of the ramp's loops",
            },
            ParamSpec {
                name: "based-on",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["color-channels", "alpha"],
                doc: "whether the light comes from the colour channels past the threshold or \
                      from the pixels whose alpha is past it",
            },
        ],
        doc: "adds the blurred light of the bright colours",
        reach: glow_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::glow,
        },
    },
    EffectSpec {
        name: "sharpen",
        params: &[ParamSpec {
            name: "amount",
            default: ParamValue::Number(0.0),
            range: Some((0.0, 4_000.0)),
            choices: &[],
            doc: "in percent of the difference from the neighbours' mean",
        }],
        doc: "sharpens edges",
        reach: one_px,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::sharpen,
        },
    },
    EffectSpec {
        name: "simple-choker",
        params: &[ParamSpec {
            name: "choke",
            default: ParamValue::Number(0.0),
            range: Some((-100.0, 100.0)),
            choices: &[],
            doc: "how wide across the disc is, in px: the alpha's edge moves in by half of it; below 0 it moves out",
        }],
        doc: "chokes or spreads the alpha by a disc",
        reach: choker_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::simple_choker,
        },
    },
    EffectSpec {
        name: "minimax",
        params: &[
            ParamSpec {
                name: "radius",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 32_000.0)),
                choices: &[],
                doc: "how far each pixel looks along each active axis, in px",
            },
            ParamSpec {
                name: "operation",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "maximum",
                    "minimum",
                    "minimum-then-maximum",
                    "maximum-then-minimum",
                ],
                doc: "whether each pixel takes the largest value, the least, least then largest, or largest then least",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["color", "alpha-and-color", "red", "green", "blue", "alpha"],
                doc: "which straight channel or channels the window acts on",
            },
            ParamSpec {
                name: "dimensions",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["both", "horizontal", "vertical"],
                doc: "which axes the box window runs along: both, rows only, or columns only",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat"],
                doc: "what lies beyond the frame's edges: transparent black or the edge pixels repeated",
            },
            ParamSpec {
                name: "window",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["box", "disc"],
                doc: "whether each pixel looks over a box or the disc in it",
            },
        ],
        doc: "replaces each pixel's active channels with the minimum or maximum over a separable box window",
        reach: minimax_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::minimax,
        },
    },
    EffectSpec {
        name: "roughen-edges",
        params: &[
            ParamSpec {
                name: "border",
                default: ParamValue::Number(8.0),
                range: Some((0.0, 500.0)),
                choices: &[],
                doc: "how far the roughening reaches inward from the alpha edge, in px",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(0.6, 0.2, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour applied along the edge in colour edge modes",
            },
            ParamSpec {
                name: "sharpness",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 10.0)),
                choices: &[],
                doc: "how crisp the roughened edge transition is",
            },
            ParamSpec {
                name: "influence",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how strongly the fractal noise distorts the edge, 0 to 1",
            },
            ParamSpec {
                name: "scale",
                default: ParamValue::Number(1.0),
                range: Some((0.01, 100.0)),
                choices: &[],
                doc: "the noise's size; at 1 a cell is 24 px",
            },
            ParamSpec {
                name: "stretch",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "how far the noise stretches horizontally above 0 or vertically below 0",
            },
            ParamSpec {
                name: "offset",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "where the noise is centred, in px of the layer",
            },
            ParamSpec {
                name: "complexity",
                default: ParamValue::Number(2.0),
                range: Some((1.0, 10.0)),
                choices: &[],
                doc: "how many octaves the fractal noise sums",
            },
            ParamSpec {
                name: "evolution",
                default: ParamValue::Number(0.0),
                range: None,
                choices: &[],
                doc: "how far the noise has evolved, in degrees; a turn is a cell",
            },
            ParamSpec {
                name: "seed",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 100_000.0)),
                choices: &[],
                doc: "which noise it is",
            },
            ParamSpec {
                name: "edge",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "roughen",
                    "roughen-color",
                    "cut",
                    "spiky",
                    "rusty",
                    "rusty-color",
                    "photocopy",
                    "photocopy-color",
                ],
                doc: "the style of roughening and optional edge colouring along the alpha boundary",
            },
        ],
        doc: "roughens the layer's alpha edges with fractal noise",
        reach: roughen_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: roughen::roughen_edges,
        },
    },
    EffectSpec {
        name: "find-edges",
        params: &[
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the layer as it was shows through the lines, 0 to 1",
            },
            ParamSpec {
                name: "lines",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["dark-on-light", "light-on-dark"],
                doc: "whether the edges are dark lines on white or light lines on black",
            },
        ],
        doc: "draws where the colours change as lines",
        reach: one_pixel,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::find_edges,
        },
    },
    EffectSpec {
        name: "emboss",
        params: &[
            ParamSpec {
                name: "relief",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1000.0)),
                choices: &[],
                doc: "how far each side of a pixel is sampled along the direction, in px",
            },
            ParamSpec {
                name: "direction",
                default: ParamValue::Number(45.0),
                range: None,
                choices: &[],
                doc: "which way the relief faces, in degrees clockwise from up",
            },
            ParamSpec {
                name: "contrast",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 327.67)),
                choices: &[],
                doc: "how strongly colour differences push away from mid-grey; 1 is neutral scale",
            },
            ParamSpec {
                name: "blend",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of the layer as it was shows through the emboss, 0 to 1",
            },
        ],
        doc: "shades each channel around mid-grey by its directional difference across relief px",
        reach: emboss_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: emboss::emboss,
        },
    },
    EffectSpec {
        name: "mosaic",
        params: &[
            ParamSpec {
                name: "columns",
                default: ParamValue::Number(10.0),
                range: Some((1.0, 4000.0)),
                choices: &[],
                doc: "how many blocks across the layer's box, a whole number",
            },
            ParamSpec {
                name: "rows",
                default: ParamValue::Number(10.0),
                range: Some((1.0, 4000.0)),
                choices: &[],
                doc: "how many blocks down the layer's box, a whole number",
            },
            ParamSpec {
                name: "block",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "the side of each block in px, from the box's top left corner, the last ones \
                      cut by its edges; 0 counts them by `columns` and `rows`",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["mean", "center"],
                doc: "each block's colour: the mean of its pixels, or the pixel under its centre",
            },
        ],
        doc: "cuts the layer's box into blocks, each filled with one colour",
        reach: in_box,
        apply: Apply::Pixels {
            over: None,
            pixels: mosaic::mosaic,
        },
    },
    EffectSpec {
        name: "extract",
        params: &[
            ParamSpec {
                name: "black",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 255.0)),
                choices: &[],
                doc: "the lowest 8-bit level kept, 0 to 255: a level rounding to it is kept",
            },
            ParamSpec {
                name: "white",
                default: ParamValue::Number(255.0),
                range: Some((0.0, 255.0)),
                choices: &[],
                doc: "the highest 8-bit level kept, 0 to 255: a level rounding to it is kept",
            },
            ParamSpec {
                name: "black-softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 255.0)),
                choices: &[],
                doc: "how many 8-bit levels below the range the alpha takes to fall to nothing",
            },
            ParamSpec {
                name: "white-softness",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 255.0)),
                choices: &[],
                doc: "how many 8-bit levels above the range the alpha takes to fall to nothing",
            },
            ParamSpec {
                name: "channel",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["luminance", "red", "green", "blue", "alpha"],
                doc: "the level read off each pixel's straight colour",
            },
            ParamSpec {
                name: "keep",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["inside", "outside"],
                doc: "which levels stay: those inside the range, or, inverted, those outside it",
            },
        ],
        doc: "keeps the layer where a level of its colour lies in a range",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: extract::extract,
        },
    },
    EffectSpec {
        name: "color-key",
        params: &[
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 1.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the key colour",
            },
            ParamSpec {
                name: "tolerance",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "the distance from the key colour, 0 to 1, within which a colour is keyed entirely",
            },
            ParamSpec {
                name: "softness",
                default: ParamValue::Number(0.1),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how far past `tolerance`, 0 to 1, a colour fades back in",
            },
            ParamSpec {
                name: "match",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["rgb", "hue", "chroma"],
                doc: "how a colour's distance from the key colour is measured",
            },
            ParamSpec {
                name: "operation",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["key-out", "keep"],
                doc: "whether the colours near the key colour go, or are all that stays",
            },
        ],
        doc: "makes the colours near a key colour transparent, or all others",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: key::color_key,
        },
    },
    EffectSpec {
        name: "black-white",
        params: &[
            ParamSpec {
                name: "reds",
                default: ParamValue::Number(0.4),
                range: Some((-2.0, 3.0)),
                choices: &[],
                doc: "the grey reds turn into, as a share of their level",
            },
            ParamSpec {
                name: "yellows",
                default: ParamValue::Number(0.6),
                range: Some((-2.0, 3.0)),
                choices: &[],
                doc: "the grey yellows turn into, as a share of their level",
            },
            ParamSpec {
                name: "greens",
                default: ParamValue::Number(0.4),
                range: Some((-2.0, 3.0)),
                choices: &[],
                doc: "the grey greens turn into, as a share of their level",
            },
            ParamSpec {
                name: "cyans",
                default: ParamValue::Number(0.6),
                range: Some((-2.0, 3.0)),
                choices: &[],
                doc: "the grey cyans turn into, as a share of their level",
            },
            ParamSpec {
                name: "blues",
                default: ParamValue::Number(0.2),
                range: Some((-2.0, 3.0)),
                choices: &[],
                doc: "the grey blues turn into, as a share of their level",
            },
            ParamSpec {
                name: "magentas",
                default: ParamValue::Number(0.8),
                range: Some((-2.0, 3.0)),
                choices: &[],
                doc: "the grey magentas turn into, as a share of their level",
            },
            ParamSpec {
                name: "tint",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "how much of `tint-color` colours the grey",
            },
            ParamSpec {
                name: "tint-color",
                default: ParamValue::Color(Color::rgba(0.882_353, 0.827_451, 0.701_961, 1.0)),
                range: None,
                choices: &[],
                doc: "the colour the grey takes",
            },
        ],
        doc: "turns colours to grey, each hue as light as its share says",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::black_white,
        },
    },
    EffectSpec {
        name: "curves",
        params: &[
            ParamSpec {
                name: "rgb",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the curve of red, green and blue alike, after their own",
            },
            ParamSpec {
                name: "red",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the curve of red",
            },
            ParamSpec {
                name: "green",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the curve of green",
            },
            ParamSpec {
                name: "blue",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the curve of blue",
            },
            ParamSpec {
                name: "alpha",
                default: ParamValue::Curve(Curve::IDENTITY),
                range: None,
                choices: &[],
                doc: "the curve of alpha",
            },
        ],
        doc: "maps each channel's levels through a curve: first its own, then `rgb`",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::curves,
        },
    },
    EffectSpec {
        name: "echo",
        params: &[
            ParamSpec {
                name: "count",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 30_000.0)),
                choices: &[],
                doc: "how many copies at offset times are combined with the current moment",
            },
            ParamSpec {
                name: "time",
                default: ParamValue::Number(-1.0 / 30.0),
                range: Some((-30_000.0, 30_000.0)),
                choices: &[],
                doc: "seconds between successive echoes; negative samples earlier moments, positive samples later ones",
            },
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "weight of the current moment and base weight for geometric decay",
            },
            ParamSpec {
                name: "decay",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "ratio between each echo's weight and the one before it",
            },
            ParamSpec {
                name: "operator",
                default: ParamValue::Choice(0),
                range: None,
                choices: echo::ECHO_OPERATORS,
                doc: "how the current moment and its echoes combine",
            },
        ],
        doc: "combines the layer at offset moments in time to create motion trails and ghosts",
        reach: stays,
        apply: Apply::Echo,
    },
    EffectSpec {
        name: "time-displace",
        params: &[
            ParamSpec {
                name: "max-time",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "the most a pixel is moved in time, in seconds either way",
            },
            ParamSpec {
                name: "resolution",
                default: ParamValue::Number(60.0),
                range: Some((1.0, 120.0)),
                choices: &[],
                doc: "how many steps a second the moments a pixel is moved to lie on",
            },
            ParamSpec {
                name: "placement",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["stretch", "center"],
                doc: "how the map's box lies on the layer's",
            },
        ],
        doc: "draws each pixel as the layer was or will be at another moment, by a map's luminance",
        reach: stays,
        apply: Apply::TimeDisplace,
    },
    EffectSpec {
        name: "channel-combiner",
        params: &[
            ParamSpec {
                name: "from",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "rgb-to-hls",
                    "hls-to-rgb",
                    "rgb-to-yuv",
                    "yuv-to-rgb",
                    "straight-to-premultiplied",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "hue",
                    "lightness",
                    "luminance",
                    "saturation",
                    "saturation-multiplied",
                    "min-rgb",
                    "max-rgb",
                ],
                doc: "source colour-space conversion or scalar channel/level",
            },
            ParamSpec {
                name: "to",
                default: ParamValue::Choice(0),
                range: None,
                choices: &[
                    "lightness",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "hue",
                    "saturation",
                    "red-only",
                    "green-only",
                    "blue-only",
                    "alpha-only",
                    "hue-only",
                    "lightness-only",
                    "saturation-only",
                ],
                doc: "destination channel for scalar sources",
            },
            ParamSpec {
                name: "inverted",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether the combined value is inverted before writing",
            },
            ParamSpec {
                name: "solid-alpha",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether output alpha is forced to 1 inside the layer's box",
            },
        ],
        doc: "converts colour spaces or copies a channel/level into another channel",
        reach: channel_combiner_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: channel::channel_combiner,
        },
    },
    EffectSpec {
        name: "remove-color-matting",
        params: &[
            ParamSpec {
                name: "background",
                default: ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
                range: None,
                choices: &[],
                doc: "the matte background colour to un-premultiply",
            },
            ParamSpec {
                name: "clipping",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether un-premultiplied channel values clamp to `[0, 1]`",
            },
        ],
        doc: "un-premultiplies a background matte colour from semi-transparent pixels",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: colour::remove_color_matting,
        },
    },
    EffectSpec {
        name: "cross-blur",
        params: &[
            ParamSpec {
                name: "radius-x",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "horizontal blur radius, in px",
            },
            ParamSpec {
                name: "radius-y",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 10_000.0)),
                choices: &[],
                doc: "vertical blur radius, in px",
            },
            ParamSpec {
                name: "transfer",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["blend", "add", "screen", "multiply", "lighten", "darken"],
                doc: "how the horizontal and vertical blur passes combine",
            },
            ParamSpec {
                name: "edges",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["transparent", "repeat"],
                doc: "whether pixels beyond the layer's edge read transparent or repeat",
            },
        ],
        doc: "combines independent horizontal and vertical blurs into a cross-shaped bloom",
        reach: cross_blur_reach,
        apply: Apply::Pixels {
            over: None,
            pixels: blur::cross_blur,
        },
    },
    EffectSpec {
        name: "spotlight",
        params: &[
            ParamSpec {
                name: "from",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "light source position on the layer plane, in px",
            },
            ParamSpec {
                name: "to",
                default: ParamValue::Point([100.0, 100.0]),
                range: None,
                choices: &[],
                doc: "target point on the layer plane aimed at by the cone, in px",
            },
            ParamSpec {
                name: "height",
                default: ParamValue::Number(50.0),
                range: Some((0.0, 100.0)),
                choices: &[],
                doc: "elevation of the light above the layer plane, 0 to 100",
            },
            ParamSpec {
                name: "cone-angle",
                default: ParamValue::Number(10.0),
                range: Some((0.0, 360.0)),
                choices: &[],
                doc: "half-angle of the spotlight cone, in degrees",
            },
            ParamSpec {
                name: "edge-softness",
                default: ParamValue::Number(0.25),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "softness share of the cone edge, 0 to 1",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "spotlight light colour",
            },
            ParamSpec {
                name: "intensity",
                default: ParamValue::Number(0.75),
                range: Some((0.0, 2.0)),
                choices: &[],
                doc: "spotlight intensity multiplier, 0 to 2",
            },
            ParamSpec {
                name: "render",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["light-shadow", "light-only", "light-add", "light-add-plus"],
                doc: "how the cone illumination combines with the layer",
            },
        ],
        doc: "illuminates the layer with a 3D cone spotlight",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: stylize::spotlight,
        },
    },
    EffectSpec {
        name: "vignette",
        params: &[
            ParamSpec {
                name: "amount",
                default: ParamValue::Number(1.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "vignette darkening strength (negative brightens edges)",
            },
            ParamSpec {
                name: "angle-of-view",
                default: ParamValue::Number(45.0),
                range: Some((0.0, 120.0)),
                choices: &[],
                doc: "virtual lens angle of view controlling falloff steepness, in degrees",
            },
            ParamSpec {
                name: "center",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "optical axis centre on the layer, in px",
            },
            ParamSpec {
                name: "pin-highlights",
                default: ParamValue::Number(0.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "share by which bright highlights resist vignetting, 0 to 1",
            },
            ParamSpec {
                name: "midpoint",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "in the frame falloff, how far out its middle lies",
            },
            ParamSpec {
                name: "roundness",
                default: ParamValue::Number(0.0),
                range: Some((-1.0, 1.0)),
                choices: &[],
                doc: "in the frame falloff, 1 a circle, -1 the box's own corners",
            },
            ParamSpec {
                name: "feather",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "in the frame falloff, how wide it is, 0 a hard edge",
            },
            ParamSpec {
                name: "falloff",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["lens", "frame"],
                doc: "whether light falls as through a lens or along the layer's box",
            },
        ],
        doc: "darkens or brightens the layer away from its middle",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: stylize::vignette,
        },
    },
    EffectSpec {
        name: "cartoon",
        params: &[
            ParamSpec {
                name: "detail-radius",
                default: ParamValue::Number(8.0),
                range: Some((0.001, 40.0)),
                choices: &[],
                doc: "pre-smoothing radius before shading and edge detection, in px",
            },
            ParamSpec {
                name: "detail-threshold",
                default: ParamValue::Number(10.0),
                range: Some((0.001, 100.0)),
                choices: &[],
                doc: "detail threshold separating flat fills from preserved edges",
            },
            ParamSpec {
                name: "shading-steps",
                default: ParamValue::Number(8.0),
                range: Some((2.0, 30.0)),
                choices: &[],
                doc: "number of quantised luminance shading bands",
            },
            ParamSpec {
                name: "shading-smoothness",
                default: ParamValue::Number(0.7),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "softness of transitions between shading bands, 0 to 1",
            },
            ParamSpec {
                name: "edge-threshold",
                default: ParamValue::Number(1.6),
                range: Some((1.0, 10.0)),
                choices: &[],
                doc: "gradient threshold for drawing ink outlines",
            },
            ParamSpec {
                name: "edge-width",
                default: ParamValue::Number(1.5),
                range: Some((0.001, 20.0)),
                choices: &[],
                doc: "thickness scale of detected ink outlines",
            },
            ParamSpec {
                name: "edge-softness",
                default: ParamValue::Number(0.6),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "edge transition softness, 0 to 1",
            },
            ParamSpec {
                name: "edge-opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "opacity of detected ink outlines, 0 to 1",
            },
            ParamSpec {
                name: "edge-enhancement",
                default: ParamValue::Number(1.0),
                range: Some((-100.0, 100.0)),
                choices: &[],
                doc: "percentage boost or suppression of edge gradients",
            },
            ParamSpec {
                name: "edge-black-level",
                default: ParamValue::Number(0.0),
                range: Some((-10.0, 10.0)),
                choices: &[],
                doc: "offset added to detected edge strength",
            },
            ParamSpec {
                name: "edge-contrast",
                default: ParamValue::Number(0.5),
                range: Some((0.0, 5.0)),
                choices: &[],
                doc: "contrast gain applied to detected edge strength",
            },
            ParamSpec {
                name: "render",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["fill-and-edges", "fill", "edges"],
                doc: "whether to draw posterised fill, ink edges, or both",
            },
        ],
        doc: "simplifies detail into cel-shaded bands and overlays Sobel ink outlines",
        reach: stays,
        apply: Apply::Pixels {
            over: None,
            pixels: stylize::cartoon,
        },
    },
    EffectSpec {
        name: "timecode",
        params: &[
            ParamSpec {
                name: "time-units",
                default: ParamValue::Number(30.0),
                range: Some((1.0, 1000.0)),
                choices: &[],
                doc: "timebase in frames per second",
            },
            ParamSpec {
                name: "starting-frame",
                default: ParamValue::Number(0.0),
                range: Some((-100_000.0, 10_000_000.0)),
                choices: &[],
                doc: "frame number added at time 0",
            },
            ParamSpec {
                name: "position",
                default: ParamValue::Point([0.0, 0.0]),
                range: None,
                choices: &[],
                doc: "centre of the timecode overlay in layer coordinates, in px",
            },
            ParamSpec {
                name: "size",
                default: ParamValue::Number(36.0),
                range: Some((8.0, 128.0)),
                choices: &[],
                doc: "character height in px of the layer",
            },
            ParamSpec {
                name: "color",
                default: ParamValue::Color(Color::WHITE),
                range: None,
                choices: &[],
                doc: "timecode digit colour",
            },
            ParamSpec {
                name: "box-color",
                default: ParamValue::Color(Color::BLACK),
                range: None,
                choices: &[],
                doc: "backing box colour when `show-box` is `on`",
            },
            ParamSpec {
                name: "opacity",
                default: ParamValue::Number(1.0),
                range: Some((0.0, 1.0)),
                choices: &[],
                doc: "overlay opacity, 0 to 1",
            },
            ParamSpec {
                name: "display",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["smpte", "frames", "feet-35mm", "feet-16mm"],
                doc: "timecode formatting mode",
            },
            ParamSpec {
                name: "source",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["layer", "composition", "custom"],
                doc: "time source selection",
            },
            ParamSpec {
                name: "drop-frame",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["off", "on"],
                doc: "whether SMPTE drop-frame punctuation is shown",
            },
            ParamSpec {
                name: "show-box",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether a solid backing box is drawn behind the digits",
            },
            ParamSpec {
                name: "composite",
                default: ParamValue::Choice(0),
                range: None,
                choices: &["on", "off"],
                doc: "whether the overlay composites over the layer's original pixels",
            },
        ],
        doc: "renders a formatted timecode or frame counter driven by the layer's time",
        reach: anywhere,
        apply: Apply::Pixels {
            over: None,
            pixels: stylize::timecode,
        },
    },
];

/// An effect with its parameter values, checked against its row.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    spec: &'static EffectSpec,
    values: Vec<ParamValue>,
    mix: f32,
    input: Option<std::sync::Arc<Node>>,
    echoes: Vec<echo::EchoSample>,
    sound: Option<std::sync::Arc<crate::sound::Heard>>,
    outline: Option<std::sync::Arc<BezPath>>,
    totals: Vec<(usize, std::sync::Arc<Total>)>,
    rest: Option<Rect>,
    moments: Vec<Vec<ParamValue>>,
}

/// The effects that read their layer's own time ([`Space::time`]): only
/// these make a layer's time part of what it draws, so a layer otherwise
/// still draws the same at every time and its frames are known to repeat.
/// A test runs every effect at two times and fails for one that changes
/// without being here.
pub(crate) const READS_TIME: &[&str] = &[
    "particles",
    "grain",
    "add-noise",
    "starfield",
    "wave-warp",
    "ripple",
    "pixel-scatter",
    "pixel-polly",
    "particle-world",
    "timecode",
];

impl Effect {
    /// Writes what the effect is into `h`, for its layer's identity: its
    /// name, values and everything it was given, with `input` the identity
    /// of the layer it reads ([`crate::identity`]) and `echoes` the
    /// identities of any time-echo sample nodes.
    pub(crate) fn ident(
        &self,
        h: &mut crate::identity::Hasher,
        input: Option<crate::identity::Id>,
        echoes: &[Option<crate::identity::Id>],
    ) {
        let Effect {
            spec,
            values,
            mix,
            input: _,
            echoes: _,
            sound,
            outline,
            totals,
            rest,
            moments,
        } = self;
        h.text(spec.name);
        h.all(values, |h, v| v.ident(h));
        h.f32(*mix);
        h.option(input.as_ref(), |h, id| h.id_of(*id));
        h.u64(self.echoes.len() as u64);
        for (sample, id) in self.echoes.iter().zip(echoes.iter().copied()) {
            match (sample, id) {
                (echo::EchoSample::Empty, _) => h.u8(0),
                (echo::EchoSample::Current, _) => h.u8(1),
                (echo::EchoSample::Node(_), Some(id)) => {
                    h.u8(2);
                    h.id_of(id);
                }
                (echo::EchoSample::Node(_), None) => h.u8(2),
            }
        }
        h.option(sound.as_deref(), |h, heard| {
            let crate::sound::Heard { left, right, rate } = heard;
            h.all(left, |h, v| h.f32(*v));
            h.all(right, |h, v| h.f32(*v));
            h.f32(*rate);
        });
        h.option(outline.as_deref(), |h, path| h.path(path));
        h.all(totals, |h, (at, total)| {
            h.u64(*at as u64);
            total.ident(h);
        });
        h.option(rest.as_ref(), |h, r| h.rect(*r));
        h.all(moments, |h, values| h.all(values, |h, v| v.ident(h)));
    }

    /// Whether it reads its layer's own time ([`READS_TIME`]).
    pub(crate) fn reads_time(&self) -> bool {
        READS_TIME.contains(&self.spec.name)
    }
}

impl ParamValue {
    /// Writes the value into `h`, numbers by their bits.
    fn ident(&self, h: &mut crate::identity::Hasher) {
        match *self {
            ParamValue::Number(n) => {
                h.u8(0);
                h.f32(n);
            }
            ParamValue::Color(c) => {
                h.u8(1);
                h.color(c);
            }
            ParamValue::Point([x, y]) => {
                h.u8(2);
                h.f32(x);
                h.f32(y);
            }
            ParamValue::Choice(c) => {
                h.u8(3);
                h.u8(c);
            }
            ParamValue::Curve(Curve { len, points }) => {
                h.u8(4);
                h.u8(len);
                // Every point, those past `len` too: they are part of the
                // value as it compares.
                for [x, y] in points {
                    h.f32(x);
                    h.f32(y);
                }
            }
        }
    }
}

impl Effect {
    /// The effect called `name` with the parameters given by name; the
    /// others take their defaults.
    ///
    /// # Errors
    /// A diagnostic for an unknown effect or parameter, a value of the wrong
    /// type, or a number outside its range; its path names the parameter.
    pub fn new(name: &str, params: &[(&str, ParamValue)]) -> Result<Effect> {
        let spec = EFFECTS
            .iter()
            .find(|spec| spec.name == name)
            .ok_or_else(|| Diagnostic::unknown("effect", name, EFFECTS.iter().map(|s| s.name)))?;
        let mut values: Vec<ParamValue> = spec.params.iter().map(|p| p.default).collect();
        for &(param, value) in params {
            let i = index(spec, param)?;
            values[i] = checked(&spec.params[i], value).map_err(|e| e.at(param))?;
        }
        Ok(Effect {
            spec,
            values,
            mix: 1.0,
            input: None,
            echoes: Vec::new(),
            sound: None,
            outline: None,
            totals: Vec::new(),
            rest: None,
            moments: Vec::new(),
        })
    }

    /// How much of the effect's result replaces what came before it, from 0
    /// (unchanged) to 1 (full effect).
    ///
    /// # Errors
    /// A [`Kind::OutOfRange`] diagnostic at `mix` for a value outside 0 to 1.
    pub fn with_mix(mut self, mix: f32) -> Result<Effect> {
        if !(0.0..=1.0).contains(&mix) {
            return Err(
                Diagnostic::new(Kind::OutOfRange, format!("{mix} is outside 0..=1"))
                    .at("mix")
                    .expected("a number from 0 to 1"),
            );
        }
        self.mix = mix;
        Ok(self)
    }

    /// How much of the effect's result replaces what came before it, 0 to 1.
    pub fn mix(&self) -> f32 {
        self.mix
    }

    /// The effect pinning the box `rest` ([`Apply::Pin`]): the box its
    /// corners rest on, in the layer's own coordinates, in place of the
    /// layer's own box. A producer gives it for content without a box of
    /// its own, such as shapes or text, so the pin does not depend on
    /// where the layer is drawn.
    pub fn with_rest(mut self, rest: Rect) -> Effect {
        self.rest = Some(rest);
        self
    }

    /// The box it pins, if a producer gave one ([`Effect::with_rest`]).
    pub fn rest(&self) -> Option<Rect> {
        self.rest
    }

    /// The effect with its values at each moment of a shutter, for motion
    /// blur of what it moves ([D57]): each moment an effect of the same
    /// row, in the order of the layer's moves. Only a pin reads them; it
    /// lays its drawing through its map at each moment.
    ///
    /// # Errors
    /// A [`Kind::Conflict`] diagnostic when a moment is another effect.
    ///
    /// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
    pub fn with_moments(mut self, moments: impl IntoIterator<Item = Effect>) -> Result<Effect> {
        let mut values = Vec::new();
        for moment in moments {
            if moment.spec != self.spec {
                return Err(Diagnostic::new(
                    Kind::Conflict,
                    format!(
                        "a moment of `{}` is a `{}`",
                        self.spec.name, moment.spec.name
                    ),
                )
                .expected(format!("every moment a `{}`", self.spec.name)));
            }
            values.push(moment.values);
        }
        self.moments = values;
        Ok(self)
    }

    /// Whether its row lays its layer onto four corners (`Apply::Pin`).
    fn is_pin(&self) -> bool {
        matches!(self.spec.apply, Apply::Pin(_))
    }

    /// Whether it pins its layer onto four corners at full `mix` ([`Apply::Pin`]).
    pub fn pins(&self) -> bool {
        self.is_pin() && self.mix == 1.0
    }

    /// The box a pin lays, given the layer's own: the one it was given
    /// ([`Effect::with_rest`]), else the layer's. `None` for an effect that
    /// does not pin.
    pub fn pin_box(&self, bounds: Option<Rect>) -> Option<Rect> {
        self.is_pin().then_some(self.rest.or(bounds)).flatten()
    }

    /// The map a pin lays `from` through at the frame; `None` when its
    /// corners make no quad, or it does not pin.
    pub fn pin_map(&self, from: Rect) -> Option<Homography> {
        match self.spec.apply {
            Apply::Pin(map) => map(&self.values, from),
            _ => None,
        }
    }

    /// A pin's map on the `width` by `height` grid its layer's pixels are
    /// drawn on in `space`, from px of the grid to px of the grid, pinning
    /// its box, the layer's or, for a layer without one, the frame's seen
    /// from the layer; `None` when its corners make no quad, or it does
    /// not pin.
    pub fn pin_on_grid(&self, space: &Space, width: u16, height: u16) -> Option<Homography> {
        let from = self
            .pin_box(space.bounds)
            .unwrap_or_else(|| crate::distort::distortion_box(space, width, height));
        let map = self.pin_map(from)?;
        let grid = Homography::from(space.transform);
        Some(grid * map * Homography::from(space.transform.inverse()))
    }

    /// The maps a pin lays `from` through at each moment of a shutter
    /// ([`Effect::with_moments`]), empty when it has none; each `None`
    /// where the corners make no quad then.
    pub fn pin_moments(&self, from: Rect) -> Vec<Option<Homography>> {
        match self.spec.apply {
            Apply::Pin(map) => self.moments.iter().map(|v| map(v, from)).collect(),
            _ => Vec::new(),
        }
    }

    /// The effect reading `total` as the running total of its number
    /// parameter `param` over the layer's own time, so a value that
    /// changes acts only from then on: what particles have been born
    /// stays born.
    ///
    /// # Errors
    /// A diagnostic at `param` for an unknown parameter or one that is not
    /// a number.
    pub fn with_total(mut self, param: &str, total: Total) -> Result<Effect> {
        let i = index(self.spec, param)?;
        if self.spec.params[i].default.param_type() != ParamType::Number {
            return Err(Diagnostic::new(
                Kind::WrongType,
                "only a number parameter has a running total",
            )
            .at(param)
            .expected("a number parameter"));
        }
        self.totals.retain(|(j, _)| *j != i);
        self.totals.push((i, std::sync::Arc::new(total)));
        Ok(self)
    }

    /// The running totals it reads, each by its parameter's index.
    pub fn totals(&self) -> &[(usize, std::sync::Arc<Total>)] {
        &self.totals
    }

    /// The effect reading `node`'s drawing: a layer drawn in its own
    /// coordinates, which the renderer lays on those of the layer the
    /// effect is on.
    pub fn with_input(mut self, node: impl Into<std::sync::Arc<Node>>) -> Effect {
        self.input = Some(node.into());
        self
    }

    /// Attaches time-offset echo samples (`k = 1..=count`) for an `echo` effect.
    pub fn with_echoes(mut self, echoes: impl IntoIterator<Item = echo::EchoSample>) -> Effect {
        self.echoes = echoes.into_iter().collect();
        self
    }

    /// Time-offset echo samples attached to this effect.
    pub fn echoes(&self) -> &[echo::EchoSample] {
        &self.echoes
    }

    /// Whether this effect reads time-offset samples (`Apply::Echo` or
    /// `Apply::TimeDisplace`).
    pub fn is_echo(&self) -> bool {
        matches!(self.spec.apply, Apply::Echo | Apply::TimeDisplace)
    }

    /// Whether this effect picks each pixel from one of its time-offset
    /// samples (`Apply::TimeDisplace`).
    pub fn is_time_displace(&self) -> bool {
        matches!(self.spec.apply, Apply::TimeDisplace)
    }

    /// The effect reading `heard`, the window of sound it asked for.
    pub fn with_sound(mut self, heard: crate::sound::Heard) -> Effect {
        self.sound = Some(std::sync::Arc::new(heard));
        self
    }

    /// The effect following `outline`, in the layer's own coordinates,
    /// in place of the line or circle its parameters give.
    pub fn with_outline(mut self, outline: BezPath) -> Effect {
        self.outline = Some(std::sync::Arc::new(outline));
        self
    }

    /// Its point parameters moved by `by`, for effects run in other
    /// coordinates than those their points are given in, as a collapsed
    /// shape or text layer's are (D120). A point that places something is
    /// moved by all of `by`; `bezier-warp`'s handles, which are how far each
    /// moves from where it rests, only by its linear part; `transform`'s
    /// `scale`, a pair of factors, not at all.
    pub fn with_points_moved(mut self, by: kurbo::Affine) -> Effect {
        let [a, b, c, d, _, _] = by.as_coeffs();
        let linear = kurbo::Affine::new([a, b, c, d, 0.0, 0.0]);
        for (i, p) in self.spec.params.iter().enumerate() {
            let by = match p.name {
                "scale" => continue,
                "camera-offset" | "light-offset" => linear,
                name if name.contains("-handle-") => linear,
                _ => by,
            };
            if let ParamValue::Point([x, y]) = self.values[i] {
                let q = by * kurbo::Point::new(f64::from(x), f64::from(y));
                self.values[i] = ParamValue::Point([q.x as f32, q.y as f32]);
            }
        }
        self
    }

    /// The outline it follows, if any.
    pub fn outline(&self) -> Option<&std::sync::Arc<BezPath>> {
        self.outline.as_ref()
    }

    /// The sound it reads, if any.
    pub fn sound(&self) -> Option<&std::sync::Arc<crate::sound::Heard>> {
        self.sound.as_ref()
    }

    /// The node whose drawing it reads, if any: shared, so the effects of
    /// one frame that read the same layer hold the same node.
    pub fn input(&self) -> Option<&std::sync::Arc<Node>> {
        self.input.as_ref()
    }

    /// The effect's row.
    pub fn spec(&self) -> &'static EffectSpec {
        self.spec
    }

    /// The value of every parameter, in the order of the row's `params`.
    pub fn values(&self) -> &[ParamValue] {
        &self.values
    }

    /// Paints the effect over the content drawn so far in `ctx`'s layer, if
    /// it can without reading it.
    pub(crate) fn paint_over(&self, ctx: &mut EffectContext<'_>) {
        if self.mix == 0.0 {
            return;
        }
        if let Apply::Pixels {
            over: Some(over), ..
        } = self.spec.apply
        {
            over(ctx, &self.values);
        }
    }

    /// Whether it needs the pixels its layer drew.
    pub fn reads_pixels(&self) -> bool {
        if self.mix == 0.0 {
            return false;
        }
        if self.spec.name == "fill" && matches!(self.values.get(4), Some(ParamValue::Choice(1))) {
            return true;
        }
        self.mix < 1.0
            || matches!(
                self.spec.apply,
                Apply::Pixels { over: None, .. }
                    | Apply::WithOriginal(_)
                    | Apply::Echo
                    | Apply::TimeDisplace
            )
    }

    /// Whether the paint it lays over its content in 8 bits is the colour
    /// it means ([D311]): an opaque paint is, but a translucent one is
    /// premultiplied by its alpha and rounded to a level, colour and alpha
    /// both, before it is composed, and its compose rounds each product
    /// again. A `fill` at 46 % lays an alpha of 117 for 117.3 and a red of
    /// 34 for 33.58, both moving the content the same way: 3 levels from
    /// the float pipeline once its layer is laid. Such an effect runs on
    /// its layer's pixels in floats on an 8-bit canvas, rounded once.
    ///
    /// [D311]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D311-a-translucent-fill-runs-on-floats-at-fast.md
    pub fn paints_exactly_in_8_bits(&self) -> bool {
        match self.spec.apply {
            Apply::Pixels { over: Some(_), .. } if self.spec.name == "fill" => {
                let [
                    ParamValue::Color(color),
                    ParamValue::Number(opacity),
                    ParamValue::Number(fade),
                    ..,
                ] = self.values.as_slice()
                else {
                    return true;
                };
                let share = color.a * opacity;
                (share <= 0.0 || share >= 1.0) && *fade >= 1.0
            }
            _ => true,
        }
    }

    /// Whether it reads the layer's pixels from before any of its effects ran.
    pub fn reads_original(&self) -> bool {
        self.mix > 0.0 && matches!(self.spec.apply, Apply::WithOriginal(_))
    }

    /// Whether this effect blends, thresholds, raises alpha, or amplifies its
    /// input pixels steeply enough that 8-bit input rounding at `fast` quality
    /// can exceed two levels ([D397], [D497], [D502]).
    ///
    /// [D397]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D397-steep-blending-effects-draw-their-input-in-floats-at-fast-quality.md
    /// [D497]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D497-steep-colour-and-channel-effects-draw-their-input-in-floats.md
    /// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
    pub fn steep(&self) -> bool {
        if self.mix <= 0.0 {
            return false;
        }
        let num = |i: usize| match self.values.get(i) {
            Some(ParamValue::Number(v)) => *v,
            _ => 0.0,
        };
        let ch = |i: usize| match self.values.get(i) {
            Some(ParamValue::Choice(c)) => usize::from(*c),
            _ => 0,
        };
        let op = |modes: &[&str], i: usize| {
            modes
                .get(ch(i))
                .and_then(|name| composite::Operation::named(name).ok())
        };
        match self.spec.name {
            "composite-original" => {
                num(0) > 0.0
                    && composite::COMPOSITE_MODES
                        .get(ch(1))
                        .is_some_and(|mode| composite::composite_original_steep(mode, ch(2) == 0))
            }
            "solid-composite" => {
                num(0) > 0.0
                    && num(2) > 0.0
                    && op(composite::SOLID_COMPOSITE_MODES, 3)
                        .is_some_and(|operation| operation.over_slope() > 1.0)
            }
            "four-color" => {
                num(9) > 0.0
                    && op(generate::GENERATOR_MODES, 10)
                        .is_some_and(|operation| operation.under_slope() > 1.0)
            }
            "grid" => {
                num(6) > 0.0
                    && op(generate::GENERATOR_MODES, 9)
                        .is_some_and(|operation| operation.under_slope() > 1.0)
            }
            "fractal-noise" => {
                num(14) > 0.0
                    && op(generate::NOISE_MODES, 19)
                        .is_some_and(|operation| operation.under_slope() > 1.0)
            }
            "inner-shadow" => {
                num(1) > 0.0
                    && op(blur::INNER_SHADOW_MODES, 5)
                        .is_some_and(|operation| operation.under_slope() > 1.0)
            }
            "glow" => {
                let threshold = num(0);
                let intensity = num(2);
                let glow_only = ch(9) == 1;
                intensity > 0.0
                    && (threshold > 0.0
                        || intensity > 1.0
                        || (!glow_only
                            && op(blur::GLOW_OPERATIONS, 10)
                                .is_some_and(composite::Operation::steep_self)))
            }
            "brightness-contrast" => colour::brightness_contrast_steep(&self.values),
            "levels" => colour::levels_steep(&self.values),
            "exposure" => colour::exposure_steep(&self.values),
            "curves" => colour::curves_steep(&self.values),
            "posterize" => colour::posterize_steep(&self.values),
            "color-threshold" => colour::color_threshold_steep(&self.values),
            "hue-saturation" => colour::hue_saturation_steep(&self.values),
            "tritone" => colour::tritone_steep(&self.values),
            "toner" => colour::toner_steep(&self.values),
            "black-white" => colour::black_white_steep(&self.values),
            "invert" => colour::invert_steep(&self.values),
            "broadcast-colors" => colour::broadcast_colors_steep(&self.values),
            "remove-color-matting" => true,
            "color-key" => key::color_key_steep(&self.values),
            "extract" => extract::extract_steep(&self.values),
            "color-cycle" => cycle::color_cycle_steep(&self.values),
            "shift-channels" => channel::shift_channels_steep(&self.values),
            "channel-combiner" => channel::channel_combiner_steep(&self.values),
            "set-matte" => channel::set_matte_steep(&self.values),
            "light-sweep" => light_sweep::light_sweep_steep(&self.values),
            "spotlight" => stylize::spotlight_steep(&self.values),
            "vignette" => stylize::vignette_steep(&self.values),
            "emboss" => emboss::emboss_steep(&self.values),
            "cartoon" => stylize::cartoon_steep(&self.values),
            "blob" => true,
            "find-edges" => blur::find_edges_steep(&self.values),
            "matte-choker" => blur::matte_choker_steep(&self.values),
            "roughen-edges" => roughen::roughen_edges_steep(&self.values),
            "minimax" => blur::minimax_steep(&self.values),
            "median" => blur::median_steep(&self.values),
            "add-noise" => noise::add_noise_steep(&self.values),
            "echo" => echo::echo_steep(&self.values),
            "displacement-map" => distort::displacement_map_steep(&self.values),
            "image-wipe" => blur::image_wipe_steep(&self.values),
            "vector-blur" => vector::vector_blur_steep(&self.values),
            "compound-blur" | "lens-blur" => {
                let amount = num(0);
                self.input.is_some() && amount.is_finite() && amount > 0.0
            }
            _ => false,
        }
    }

    /// How far what it draws reaches from what its layer drew, see
    /// [`Reach`]; a moving effect's is its move's.
    pub fn reach(&self) -> Reach {
        if self.mix == 0.0 {
            return Reach::Within(0.0);
        }
        (self.spec.reach)(&self.values)
    }

    /// How far it draws past its layer's box, in px of the layer's own
    /// coordinates, for an effect that spreads what the layer drew: `glow`,
    /// `drop-shadow`, and `gaussian-blur` and `box-blur` with `transparent`
    /// edges. The reference renderer grows such an effect's output beyond the layer's
    /// bounds rather than cutting it there, so the glow of a nested
    /// composition's text near its edge shows past the composition's box
    /// (m786, D116). `None` for every other effect, whose drawing stays in
    /// the box, and for a blur that repeats its edges, which spreads nothing
    /// past them.
    pub fn spills(&self) -> Option<f32> {
        let Reach::Within(by) = self.reach() else {
            return None;
        };
        let transparent = |i: usize| matches!(self.values[i], ParamValue::Choice(0));
        let spills = match self.spec.name {
            "glow" | "drop-shadow" | "directional-blur" | "matte-choker" => true,
            "gaussian-blur" => transparent(2),
            "channel-blur" => transparent(4),
            "box-blur" => transparent(3),
            _ => false,
        };
        (spills && by > 0.0).then_some(by)
    }

    /// How far this effect may read pixels outside its working grid as
    /// transparent, in px of the layer's own coordinates: every spilling effect
    /// ([`Effect::spills`]) plus local spatial distortions whose `reach()` is
    /// `Reach::Within(by)` and that sample outside the grid as clear
    /// (`displacement-map` without `wrap`, `turbulent-displace`, `wave-warp`,
    /// `ripple`, `roughen-edges`). `None` for pointwise effects, edge-clamping
    /// effects (`edges: repeat`, `sharpen`, `minimax`, `lens-blur`, etc.), and
    /// whole-box / growing / moving effects ([D515]).
    ///
    /// [D515]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D515-adjusting-layer-widens-below-for-off-frame-reads.md
    pub(crate) fn reads_past_edges(&self) -> Option<f32> {
        if self.mix == 0.0 {
            return None;
        }
        if let Some(by) = self.spills() {
            return Some(by);
        }
        let Reach::Within(by) = self.reach() else {
            return None;
        };
        let reads = match self.spec.name {
            "displacement-map" => matches!(self.values[9], ParamValue::Choice(0)),
            "turbulent-displace" | "wave-warp" | "ripple" | "roughen-edges" => true,
            _ => false,
        };
        (reads && by > 0.0).then_some(by)
    }

    /// Whether this effect transforms each pixel independently of neighbouring
    /// pixels and of the working grid's origin and dimensions, so running it on
    /// a widened grid padded with off-frame pixels ([D515], [D516]) produces
    /// the exact same pixels inside the composition frame as running it on the
    /// frame grid alone.
    ///
    /// `has_layer_box` is true when the layer carries a fixed box
    /// (`layer.bounds.or(layer.frame).is_some()`), allowing effects that fall
    /// back to grid dimensions only when boxless (`venetian-blinds`,
    /// `linear-wipe`, `vignette`, `spotlight`) to stay grid-invariant.
    pub(crate) fn is_pointwise_grid_invariant(&self, has_layer_box: bool) -> bool {
        if self.mix == 0.0 {
            return true;
        }
        if !matches!(self.reach(), Reach::Within(by) if by <= 0.0) {
            return false;
        }
        if self.reads_original()
            || self.is_echo()
            || self.is_time_displace()
            || self.pins()
            || self.movement().is_some()
            || self.input.is_some()
        {
            return false;
        }
        match self.spec.name {
            "fill"
            | "tint"
            | "tritone"
            | "posterize"
            | "add-noise"
            | "hue-saturation"
            | "color-cycle"
            | "exposure"
            | "grade"
            | "brightness-contrast"
            | "photo-filter"
            | "levels"
            | "invert"
            | "extract"
            | "color-key"
            | "black-white"
            | "curves"
            | "remove-color-matting"
            | "shift-channels"
            | "channel-combiner"
            | "ramp"
            | "four-color"
            | "grid"
            | "fractal-noise"
            | "block-dissolve"
            | "iris-wipe"
            | "radial-wipe" => true,
            "venetian-blinds" | "linear-wipe" | "vignette" | "spotlight" => has_layer_box,
            "light-sweep" => {
                let edge_intensity = match self.values[4] {
                    ParamValue::Number(v) => v,
                    _ => 0.0,
                };
                let edge_thickness = match self.values[5] {
                    ParamValue::Number(v) => v,
                    _ => 0.0,
                };
                !(edge_intensity > 0.0 && edge_thickness > 0.0)
            }
            // Spatial effects whose `reach()` collapsed to `Within(0.0)` because
            // their radius/amount is zero (true no-ops / pointwise at 0 reach).
            "gaussian-blur" | "channel-blur" | "cross-blur" | "displacement-map"
            | "turbulent-displace" | "ripple" | "minimax" | "roughen-edges" | "glow"
            | "drop-shadow" | "matte-choker" => true,
            // Excludes `cartoon` (`Edges::Repeat` pre-blur + Sobel), `grain`
            // (grid-indexed noise), and any unverified effect.
            _ => false,
        }
    }

    /// How a spilling effect propagates pixels through intermediate passes
    /// inside its single working buffer ([D500]).
    ///
    /// [D500]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D500-projected-buffers-bound-spilling-effects-step-by-step.md
    pub(crate) fn spill_passes(&self) -> SpillPasses {
        if self.mix == 0.0 {
            return SpillPasses::Single;
        }
        let transparent = |i: usize| matches!(self.values[i], ParamValue::Choice(0));
        let gauss = |sigma: f32, offset: Vec2| {
            let sigma = sigma.max(0.0);
            if !sigma.is_finite() || sigma <= 0.0 {
                return SpillPasses::Single;
            }
            SpillPasses::ShiftedBlur {
                offset,
                step: f64::from(blur::gaussian_radius(sigma)) + 2.0,
                passes: 3,
            }
        };
        match self.spec.name {
            "directional-blur" => SpillPasses::Single,
            "box-blur" if transparent(3) => {
                let radius = number_at(&self.values, 0).max(0.0);
                let passes = number_at(&self.values, 1).round().max(1.0) as usize;
                if !radius.is_finite() || radius <= 0.0 || passes <= 1 {
                    SpillPasses::Single
                } else {
                    SpillPasses::ShiftedBlur {
                        offset: Vec2::ZERO,
                        step: f64::from(radius) + 2.0,
                        passes,
                    }
                }
            }
            "gaussian-blur" if transparent(2) => gauss(
                number_at(&self.values, 0) * blur::SIGMA_PER_BLURRINESS,
                Vec2::ZERO,
            ),
            "channel-blur" if transparent(4) => {
                let widest = (0..4)
                    .map(|i| number_at(&self.values, i))
                    .fold(0.0f32, f32::max);
                gauss(widest * blur::SIGMA_PER_BLURRINESS, Vec2::ZERO)
            }
            "glow" => gauss(
                number_at(&self.values, 1) * blur::SIGMA_PER_GLOW_RADIUS,
                Vec2::ZERO,
            ),
            "drop-shadow" => {
                let offset = blur::shadow_towards(
                    number_at(&self.values, 2),
                    number_at(&self.values, 3),
                    self.values.get(6) == Some(&ParamValue::Choice(1))
                        && number_at(&self.values, 4) <= 0.0,
                );
                gauss(
                    number_at(&self.values, 4) * blur::SIGMA_PER_SOFTNESS,
                    offset,
                )
            }
            "matte-choker" => {
                let iters = number_at(&self.values, 6).round().clamp(0.0, 5.0) as usize;
                let s1 = number_at(&self.values, 0).max(0.0);
                let s2 = number_at(&self.values, 3).max(0.0);
                if iters == 0 || (s1 <= 0.0 && s2 <= 0.0) {
                    SpillPasses::Single
                } else {
                    SpillPasses::Whole
                }
            }
            _ => SpillPasses::Whole,
        }
    }

    /// The layer's box once it has run: `bounds` grown as far as it draws
    /// beyond them ([`Reach::Grows`], [`Effect::spills`]).
    pub fn grown(&self, bounds: Rect) -> Rect {
        if let Some(by) = self.spills() {
            return bounds.inflate(f64::from(by), f64::from(by));
        }
        match self.reach() {
            Reach::Grows(Growth::By([left, top, right, bottom])) => Rect::new(
                bounds.x0 - f64::from(left),
                bounds.y0 - f64::from(top),
                bounds.x1 + f64::from(right),
                bounds.y1 + f64::from(bottom),
            ),
            // A move mixed with what it moved shows both.
            Reach::Grows(Growth::To(grow)) => match self.movement() {
                None if matches!(self.spec.apply, Apply::Move(_)) => {
                    grow(bounds, &self.values).union(bounds)
                }
                _ => grow(bounds, &self.values),
            },
            _ => bounds,
        }
    }

    /// How it moves the content, if it is a moving one at full `mix`.
    pub fn movement(&self) -> Option<Move> {
        if self.mix < 1.0 {
            return None;
        }
        match self.spec.apply {
            Apply::Move(movement) => Some(movement(&self.values)),
            Apply::Pin(_)
            | Apply::Pixels { .. }
            | Apply::WithOriginal(_)
            | Apply::Echo
            | Apply::TimeDisplace => None,
        }
    }

    /// Applies the effect to `pixels`, a layer's drawn in `space`: a move
    /// resamples them, any other changes them in place, mixed with what came
    /// before by `self.mix` in premultiplied RGBA.
    ///
    /// Each application is logged at debug level under the target
    /// `nakkash::effect`, with the effect's name, its time in milliseconds
    /// and the size of the pixels, so a slow frame can be read effect by
    /// effect (`--log debug`, or `NAKKASH_LOG=nakkash::effect=debug`).
    pub fn apply(&self, pixels: &mut Pixels, space: &Space) {
        if self.mix == 0.0 {
            return;
        }
        let started = std::time::Instant::now();
        let (width, height) = (pixels.width(), pixels.height());
        if self.mix < 1.0 {
            let before = pixels.clone();
            self.applied(pixels, space);
            let keep = 1.0 - self.mix;
            for (dst, src) in pixels.data_mut().iter_mut().zip(before.data()) {
                for c in 0..4 {
                    dst[c] = src[c] * keep + dst[c] * self.mix;
                }
            }
        } else {
            self.applied(pixels, space);
        }
        tracing::debug!(
            target: "nakkash::effect",
            effect = self.spec.name,
            ms = started.elapsed().as_secs_f64() * 1000.0,
            width,
            height,
        );
    }

    /// [`Effect::apply`] without its log line.
    fn applied(&self, pixels: &mut Pixels, space: &Space) {
        match self.spec.apply {
            Apply::Move(movement) => {
                let Move { transform, opacity } = movement(&self.values);
                let inside = space.transform * transform * space.transform.inverse();
                if inside != Affine::IDENTITY {
                    *pixels = pixels.transformed(inside);
                }
                if opacity < 1.0 {
                    for pixel in pixels.data_mut() {
                        *pixel = pixel.map(|c| c * opacity);
                    }
                }
            }
            Apply::Pin(_) => {
                let (width, height) = (pixels.width(), pixels.height());
                *pixels = match self.pin_on_grid(space, width, height) {
                    Some(map) => crate::projected::warp(pixels, &[map], 1.0),
                    None => Pixels::transparent(width, height),
                };
            }
            Apply::Pixels { pixels: change, .. } => change(pixels, &self.values, space),
            Apply::WithOriginal(change) => {
                let owned;
                let original = match &space.original {
                    Some(Drawing::Cpu(orig)) => orig,
                    Some(Drawing::Held(_)) => {
                        panic!("an effect on the CPU reads its original on the CPU")
                    }
                    None => {
                        owned = pixels.clone();
                        &owned
                    }
                };
                change(pixels, original, &self.values, space);
            }
            Apply::Echo => echo::apply_without_painter(pixels, &self.values, &self.echoes),
            // Without a painter no sample can be drawn: where a pixel is
            // moved in time it shows nothing, else the moment as it is.
            Apply::TimeDisplace => {
                echo::time_displace_without_painter(pixels, &self.values, &self.echoes, space)
            }
        }
    }
}

/// The index of `spec`'s parameter called `param`.
///
/// # Errors
/// A diagnostic at `param` listing the parameters, when it has none of
/// that name.
fn index(spec: &EffectSpec, param: &str) -> Result<usize> {
    spec.params
        .iter()
        .position(|p| p.name == param)
        .ok_or_else(|| {
            Diagnostic::unknown(
                "effect parameter",
                param,
                spec.params.iter().map(|p| p.name),
            )
            .at(param)
        })
}

/// `value` if it has the parameter's type and lies in its range.
fn checked(spec: &ParamSpec, value: ParamValue) -> Result<ParamValue> {
    let expected = spec.default.param_type();
    if value.param_type() != expected {
        return Err(Diagnostic::new(
            Kind::WrongType,
            format!(
                "`{}` takes a {expected:?}, not a {:?}",
                spec.name,
                value.param_type()
            ),
        )
        .expected(format!("{expected:?}").to_lowercase()));
    }
    match (value, spec.range) {
        (ParamValue::Number(n), Some((lo, hi))) if !(lo..=hi).contains(&n) => Err(Diagnostic::new(
            Kind::OutOfRange,
            format!("{n} is outside {lo}..={hi}"),
        )
        .expected(format!("a number from {lo} to {hi}"))),
        (ParamValue::Choice(i), _) if usize::from(i) >= spec.choices.len() => Err(Diagnostic::new(
            Kind::OutOfRange,
            format!("choice {i} of {}", spec.choices.len()),
        )
        .expected(format!("one of {}", spec.choices.join(", ")))),
        _ => Ok(value),
    }
}

/// What an effect may draw with: the render context, inside the isolated
/// layer it applies to, and the size of the frame.
pub struct EffectContext<'a> {
    pub(crate) ctx: &'a mut RenderContext,
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// The layer's box on the frame's grid, when its content has one.
    pub(crate) bounds: Option<BezPath>,
}

impl EffectContext<'_> {
    /// Paints `color` over the whole frame, combined with the layer's content
    /// by `compose`. Leaves the context's transform, paint and blend mode as
    /// it found them.
    pub fn cover(&mut self, color: Color, compose: Compose) {
        let frame = Rect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height));
        self.paint(color, compose, |ctx| ctx.fill_rect(&frame));
    }

    /// Paints `color` over the layer's box, or the whole frame for a layer
    /// without one, as [`EffectContext::cover`] does.
    pub fn cover_box(&mut self, color: Color, compose: Compose) {
        match self.bounds.take() {
            Some(bounds) => {
                self.paint(color, compose, |ctx| ctx.fill_path(&bounds));
                self.bounds = Some(bounds);
            }
            None => self.cover(color, compose),
        }
    }

    /// Runs `fill` on the grid with `color` as the paint, combined by
    /// `compose`, then puts back the transform, paint and blend mode.
    fn paint(&mut self, color: Color, compose: Compose, fill: impl FnOnce(&mut RenderContext)) {
        let ctx = &mut *self.ctx;
        let (transform, paint, blend) = (*ctx.transform(), ctx.paint().clone(), ctx.blend_mode());
        ctx.set_transform(Affine::IDENTITY);
        ctx.set_paint(color.to_vello());
        ctx.set_blend_mode(BlendMode {
            mix: Mix::Normal,
            compose,
        });
        fill(ctx);
        ctx.set_transform(transform);
        ctx.set_paint(paint);
        ctx.set_blend_mode(blend);
    }
}

/// The `fill` effect: the content's colour moves towards `color` by
/// `opacity`, and its alpha stays.
///
/// Painting the colour with alpha `opacity` "source-atop" the content gives,
/// per premultiplied pixel, `opacity * color * a + (1 - opacity) * content`,
/// with alpha `a` unchanged: exactly that mix, done by the rasteriser's own
/// compositing rather than a pass over the pixels.
///
/// Inverted, the colour takes `1 - a` as its alpha, and the content moves
/// towards it by `opacity`: painting it with alpha `opacity` "xor" the
/// content, over the layer's box, gives `opacity * color * (1 - a) +
/// (1 - opacity) * content`, alpha `opacity * (1 - a) + (1 - opacity) * a`,
/// that mix again.
fn fill(ctx: &mut EffectContext<'_>, values: &[ParamValue]) {
    let [
        ParamValue::Color(color),
        ParamValue::Number(opacity),
        ParamValue::Number(layer_opacity),
        ParamValue::Choice(invert),
        ParamValue::Choice(_masks),
    ] = values
    else {
        unreachable!("`Effect::new` checks the fill parameters");
    };
    match invert {
        0 => ctx.cover(color.with_opacity(*opacity), Compose::SrcAtop),
        _ => ctx.cover_box(color.with_opacity(*opacity), Compose::Xor),
    }
    // Faded: "destination-in" a colour of alpha `layer_opacity` multiplies
    // every premultiplied channel of every pixel by it.
    if *layer_opacity < 1.0 {
        ctx.cover(Color::rgba(0.0, 0.0, 0.0, *layer_opacity), Compose::DestIn);
    }
}

/// The `fill` effect on pixels: the colour, at its alpha times `opacity`,
/// laid "source-atop" each pixel, or "xor" each pixel of the layer's box
/// when inverted, as [`fill`] paints it; see [`Fill`](crate::colour::Fill).
/// When `masks` is `all` and the layer carries masks in `space.outline`, fills
/// inside (or outside, when `inverted`) the union of those masks instead.
fn fill_pixels(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let crate::colour::Fill {
        rgb,
        share,
        fade,
        inverted,
        inside,
    } = crate::colour::fill_plan(values, space);
    let all_masks = matches!(values.get(4), Some(ParamValue::Choice(1)));
    let width = usize::from(pixels.width());
    if all_masks
        && let Some(outline) = space.outline.as_deref()
        && !outline.elements().is_empty()
    {
        let mut ctx = vello_cpu::RenderContext::new(pixels.width(), pixels.height());
        let mut resources = vello_cpu::Resources::new();
        ctx.set_paint(Color::WHITE.to_vello());
        crate::fine::fill(&mut ctx, outline, space.transform);
        ctx.flush();
        let mut pixmap = vello_cpu::Pixmap::new(pixels.width(), pixels.height());
        ctx.render_with(
            &mut pixmap,
            &mut resources,
            vello_cpu::RasterizerSettings::default(),
        );
        let mask_pixels = pixmap.data();
        for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
            let m = f32::from(mask_pixels[i].a) / 255.0;
            let cov = if !inverted {
                m
            } else if inside.is_none_or(|inside| inside.contains(i % width, i / width)) {
                1.0 - m
            } else {
                0.0
            };
            for c in 0..3 {
                pixel[c] = rgb[c] * share * cov + pixel[c] * (1.0 - share);
            }
            pixel[3] = share * cov + pixel[3] * (1.0 - share);
            if fade < 1.0 {
                *pixel = pixel.map(|c| c * fade);
            }
        }
        return;
    }
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        if !inverted {
            let alpha = pixel[3];
            for c in 0..3 {
                pixel[c] = rgb[c] * share * alpha + pixel[c] * (1.0 - share);
            }
        } else if inside.is_none_or(|inside| inside.contains(i % width, i / width)) {
            let clear = 1.0 - pixel[3];
            for c in 0..3 {
                pixel[c] = rgb[c] * share * clear + pixel[c] * (1.0 - share);
            }
            pixel[3] = share * clear + pixel[3] * (1.0 - share);
        }
        if fade < 1.0 {
            *pixel = pixel.map(|c| c * fade);
        }
    }
}

/// The `transform` effect: the content's anchor goes to `position`, scaled
/// and turned about it, as a shape group's transform places its items, then
/// sheared by its skew ([`nakkash_format::property::shear`]).
fn transform(values: &[ParamValue]) -> Move {
    let [
        ParamValue::Point(position),
        ParamValue::Point(anchor),
        ParamValue::Point(scale),
        ParamValue::Number(rotate),
        ParamValue::Number(opacity),
        ParamValue::Number(skew),
        ParamValue::Number(skew_axis),
    ] = values
    else {
        unreachable!("`Effect::new` checks the transform parameters");
    };
    let point = |[x, y]: [f32; 2]| Vec2::new(f64::from(x), f64::from(y));
    Move {
        transform: Affine::translate(point(*position))
            * nakkash_format::property::shear(f64::from(*skew), f64::from(*skew_axis))
            * Affine::rotate(f64::from(*rotate).to_radians())
            * Affine::scale_non_uniform(f64::from(scale[0]), f64::from(scale[1]))
            * Affine::translate(-point(*anchor)),
        opacity: *opacity,
    }
}

/// The reach of the `transform` effect: the layer's box goes where the
/// move takes it, as the original draws a moved layer past its own box
/// rather than cutting it there: a nested composition scaled up by the
/// effect shows taller than the composition (m592, [D224]). Its content is
/// cut to its box first ([`Layer::cut_to_clip_first`]), and the clip it
/// shows within is that box moved ([`Layer::shown_clip`]). A move that
/// leaves the content where it is reaches nowhere.
///
/// [`Layer::cut_to_clip_first`]: crate::Layer
/// [`Layer::shown_clip`]: crate::Layer::shown_clip
/// [D224]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D224-a-transform-effect-takes-the-layer-box-where-it-moves.md
fn moved_box(values: &[ParamValue]) -> Reach {
    match transform(values).transform == Affine::IDENTITY {
        true => Reach::Within(0.0),
        false => Reach::Grows(Growth::To(moved_bounds)),
    }
}

/// The box `bounds` once the `transform` effect with `values` has moved it.
fn moved_bounds(bounds: Rect, values: &[ParamValue]) -> Rect {
    transform(values).transform.transform_rect_bbox(bounds)
}

/// The reach of an effect that changes pixels only where they are.
fn stays(_: &[ParamValue]) -> Reach {
    Reach::Within(0.0)
}

/// The reach of an effect that reads the pixels next to each.
fn one_pixel(_: &[ParamValue]) -> Reach {
    Reach::Within(1.0)
}

/// The reach of an effect that draws and reads within the layer's box.
fn in_box(_: &[ParamValue]) -> Reach {
    Reach::Bounds
}

/// The reach of an effect that may draw anywhere.
fn anywhere(_: &[ParamValue]) -> Reach {
    Reach::Anywhere
}

/// The number in `values[i]`.
fn number_at(values: &[ParamValue], i: usize) -> f32 {
    match values[i] {
        ParamValue::Number(n) => n,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// How far a Gaussian of standard deviation `sigma` reaches: four of
/// them, where less than a 30,000th of it is left.
fn gaussian_span(sigma: f32) -> f32 {
    4.0 * sigma
}

/// `displacement-map` moves a pixel at most its larger distance; wrapping
/// reads across the whole box.
/// The reach of a kernel one px of its grid round each pixel, taken as
/// one unit of the layer's.
fn one_px(_: &[ParamValue]) -> Reach {
    Reach::Within(1.0)
}

fn displacement_reach(values: &[ParamValue]) -> Reach {
    // Each axis goes as far as the farther end of its levels is from the
    // one at rest.
    let far = |most: usize, rest: usize| {
        let rest = number_at(values, rest);
        number_at(values, most).abs() * 2.0 * rest.abs().max((1.0 - rest).abs())
    };
    match values[9] {
        _ if number_at(values, 4) != 0.0 => Reach::Anywhere,
        ParamValue::Choice(1) => Reach::Bounds,
        _ => Reach::Within(far(0, 2).max(far(1, 3))),
    }
}

/// `set-matte` changes pixels only where they are, unless it replaces the
/// layer's alpha, which it may raise anywhere in the layer's box.
fn matte_reach(values: &[ParamValue]) -> Reach {
    match values[3] {
        ParamValue::Choice(1) => Reach::Bounds,
        _ => Reach::Within(0.0),
    }
}

/// `shift-channels` changes pixels only where they are, unless its alpha
/// is full, which it is in the whole of the layer's box.
fn shift_reach(values: &[ParamValue]) -> Reach {
    match values[0] {
        ParamValue::Choice(8) => Reach::Bounds,
        _ => Reach::Within(0.0),
    }
}

/// `channel-combiner` fills empty pixels inside the layer's box when
/// `solid-alpha` is `on` or an inverted value is written to alpha.
fn channel_combiner_reach(values: &[ParamValue]) -> Reach {
    let solid = matches!(values.get(3), Some(ParamValue::Choice(1)));
    let inv_alpha = matches!(values.get(2), Some(ParamValue::Choice(1)))
        && matches!(values.get(1), Some(ParamValue::Choice(4 | 10)));
    if solid || inv_alpha {
        Reach::Bounds
    } else {
        Reach::Within(0.0)
    }
}

/// `cross-blur` spreads up to three Gaussian standard deviations along its
/// larger axis.
fn cross_blur_reach(values: &[ParamValue]) -> Reach {
    let max_r = number_at(values, 0).max(number_at(values, 1)).max(0.0);
    if max_r <= 0.0 {
        Reach::Within(0.0)
    } else {
        Reach::Within((3.0 * max_r * blur::SIGMA_PER_BLURRINESS).ceil() + 1.0)
    }
}

/// `turbulent-displace` moves a pixel up to `amount`/100 of `size` along
/// each axis; bulges and twists follow the noise's slope, which may be
/// steeper, so twice that.
fn turbulent_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(2.0 * (number_at(values, 0) / 100.0 * number_at(values, 1)).abs())
}

/// `ripple` moves each pixel up to half `wave-height` px plus one px for
/// bilinear sampling when `radius > 0`.
fn ripple_reach(values: &[ParamValue]) -> Reach {
    if number_at(values, 0) <= 0.0 {
        return Reach::Within(0.0);
    }
    Reach::Within((number_at(values, 4).abs() * 0.5).ceil() + 1.0)
}

/// `wave-warp` moves each pixel up to half its peak-to-trough `height` px,
/// plus one px for bilinear sampling.
fn wave_warp_reach(values: &[ParamValue]) -> Reach {
    Reach::Within((number_at(values, 0).abs() * 0.5).ceil() + 1.0)
}

/// `emboss` samples `relief` px either side along the relief direction plus one
/// px for bilinear interpolation.
fn emboss_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(number_at(values, 0).abs().ceil() + 1.0)
}

/// `motion-tile` draws its tiles over its output box, which its layer's
/// box and clip become ([D205]).
///
/// [D205]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D205-motion-tile-draws-past-its-layer-box.md
fn motion_tile_reach(_: &[ParamValue]) -> Reach {
    Reach::Grows(Growth::To(distort::motion_tile_box))
}

/// `lens-distortion` draws within the layer's box, or grows it to hold
/// what the lens draws beyond it.
fn lens_reach(values: &[ParamValue]) -> Reach {
    match values[4] {
        ParamValue::Choice(0) => Reach::Bounds,
        _ => Reach::Grows(Growth::To(distort::lens_box)),
    }
}

/// `bezier-warp` grows the box by as far as any of its points moves past
/// it, and a pixel for its smoothed outline: each side of its patch lies
/// within the hull of its control points.
fn warp_reach(values: &[ParamValue]) -> Reach {
    let [mut left, mut top, mut right, mut bottom] = [0.0f32; 4];
    for value in &values[..12] {
        let ParamValue::Point([dx, dy]) = *value else {
            unreachable!("`Effect::new` checks the parameter types");
        };
        left = left.max(-dx);
        right = right.max(dx);
        top = top.max(-dy);
        bottom = bottom.max(dy);
    }
    Reach::Grows(Growth::By([
        left + 1.0,
        top + 1.0,
        right + 1.0,
        bottom + 1.0,
    ]))
}

/// `corner-pin` grows the box by as far as any corner moves past it: its
/// quad lies within the box of its corners, and each corner within the box
/// grown by the most any corner moves out each way.
fn pin_reach(values: &[ParamValue]) -> Reach {
    let [mut left, mut top, mut right, mut bottom] = [0.0f32; 4];
    for value in &values[..4] {
        let ParamValue::Point([dx, dy]) = *value else {
            unreachable!("`Effect::new` checks the parameter types");
        };
        left = left.max(-dx);
        right = right.max(dx);
        top = top.max(-dy);
        bottom = bottom.max(dy);
    }
    // A px more for the edge its sampling reaches past the quad.
    Reach::Grows(Growth::By([
        left + 1.0,
        top + 1.0,
        right + 1.0,
        bottom + 1.0,
    ]))
}

/// The map a `corner-pin` lays the box `from` through: each of its corners
/// moved by its value, top left first and clockwise.
fn pin_map(values: &[ParamValue], from: Rect) -> Option<Homography> {
    let rest = [
        (from.x0, from.y0),
        (from.x1, from.y0),
        (from.x1, from.y1),
        (from.x0, from.y1),
    ];
    let to = std::array::from_fn(|k| {
        let ParamValue::Point([dx, dy]) = values[k] else {
            unreachable!("`Effect::new` checks the parameter types");
        };
        Point::new(rest[k].0 + f64::from(dx), rest[k].1 + f64::from(dy))
    });
    Homography::from_quad(from, to)
}

/// Where `swivel-tilt` lays the corners of the box `from`, top left first
/// and clockwise ([D177]): the box turned about its middle, by `swivel`
/// about the upright line (its right side coming nearer) and then by
/// `tilt` about the level one (its top coming nearer), both right-handed
/// with x right, y down and depth away from the eye, seen from the default
/// camera's distance for a canvas as wide as the box, so the unturned box
/// lies where it was. `None` when a corner reaches the eye or behind it.
///
/// [D177]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D177-swivel-tilt-turns-the-layer-plane-before-a-default-camera.md
fn swivel_tilt_corners(values: &[ParamValue], from: Rect) -> Option<[Point; 4]> {
    let [ParamValue::Number(swivel), ParamValue::Number(tilt)] = values[..2] else {
        unreachable!("`Effect::new` checks the parameter types");
    };
    let (ss, cs) = f64::from(swivel).to_radians().sin_cos();
    let (st, ct) = f64::from(tilt).to_radians().sin_cos();
    let eye = nakkash_format::property::default_zoom(from.width().abs());
    let middle = from.center();
    let rest = [
        (from.x0, from.y0),
        (from.x1, from.y0),
        (from.x1, from.y1),
        (from.x0, from.y1),
    ];
    let mut to = [Point::ZERO; 4];
    for (k, (x, y)) in rest.into_iter().enumerate() {
        let (x, y) = (x - middle.x, y - middle.y);
        // Right-handed turns about y (down) and then x (right), depth
        // growing away from the eye: a positive swivel brings the right
        // side nearer, a positive tilt the top.
        let (x, z) = (x * cs, -x * ss);
        let (y, z) = (y * ct - z * st, y * st + z * ct);
        let w = eye + z;
        // A corner within a thousandth of the distance to the eye would
        // land beyond any frame.
        if w.is_nan() || w <= eye * 1e-3 {
            return None;
        }
        let scale = eye / w;
        to[k] = Point::new(middle.x + x * scale, middle.y + y * scale);
    }
    Some(to)
}

/// The map `swivel-tilt` lays the box `from` through ([`swivel_tilt_corners`]).
fn swivel_tilt_map(values: &[ParamValue], from: Rect) -> Option<Homography> {
    Homography::from_quad(from, swivel_tilt_corners(values, from)?)
}

/// `swivel-tilt` grows the box as [`swivel_tilt_box`] works it out.
fn swivel_tilt_reach(_: &[ParamValue]) -> Reach {
    Reach::Grows(Growth::To(swivel_tilt_box))
}

/// `swivel-tilt` grows the box to the box of the corners it lays it on,
/// and a px for the edge its sampling reaches past them; the box as it is
/// when they make no quad.
fn swivel_tilt_box(from: Rect, values: &[ParamValue]) -> Rect {
    match swivel_tilt_corners(values, from).filter(|to| Homography::from_quad(from, *to).is_some())
    {
        Some(to) => to
            .iter()
            .fold(Rect::from_points(to[0], to[0]), |r, p| r.union_pt(*p))
            .inflate(1.0, 1.0)
            .union(from),
        None => from,
    }
}

/// Where `slant` lays the corners of the box `from`, top left first and
/// clockwise ([D178]): each row moved right by `lean` px for each px it
/// stands above the floor line, `floor` of the box's height down from its
/// top, which stays put; a parallelogram, so the map is affine.
///
/// [D178]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D178-slant-shears-the-box-above-its-floor.md
fn slant_corners(values: &[ParamValue], from: Rect) -> [Point; 4] {
    let [ParamValue::Number(lean), ParamValue::Number(floor)] = values[..2] else {
        unreachable!("`Effect::new` checks the parameter types");
    };
    let (lean, floor) = (f64::from(lean), f64::from(floor));
    let floor = from.y0 + floor * (from.y1 - from.y0);
    let at = |x: f64, y: f64| Point::new(x + lean * (floor - y), y);
    [
        at(from.x0, from.y0),
        at(from.x1, from.y0),
        at(from.x1, from.y1),
        at(from.x0, from.y1),
    ]
}

/// The map `slant` lays the box `from` through ([`slant_corners`]).
fn slant_map(values: &[ParamValue], from: Rect) -> Option<Homography> {
    Homography::from_quad(from, slant_corners(values, from))
}

/// `slant` grows the box as [`slant_box`] works it out.
fn slant_reach(_: &[ParamValue]) -> Reach {
    Reach::Grows(Growth::To(slant_box))
}

/// `slant` grows the box to the box of the corners it lays it on, and a px
/// for the edge its sampling reaches past them.
fn slant_box(from: Rect, values: &[ParamValue]) -> Rect {
    let to = slant_corners(values, from);
    to.iter()
        .fold(Rect::from_points(to[0], to[0]), |r, p| r.union_pt(*p))
        .inflate(1.0, 1.0)
        .union(from)
}

/// `repeat-tile` grows the box by how far its tiles reach each way.
fn repeat_tile_reach(values: &[ParamValue]) -> Reach {
    let [right, left, down, up] = std::array::from_fn(|i| number_at(values, i));
    Reach::Grows(Growth::By([left, up, right, down]))
}

/// `gaussian-blur` spreads by its Gaussian.
fn gaussian_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(gaussian_span(
        number_at(values, 0) * blur::SIGMA_PER_BLURRINESS,
    ))
}

/// `channel-blur` spreads by the widest channel's Gaussian.
fn channel_blur_reach(values: &[ParamValue]) -> Reach {
    let widest = (0..4).map(|i| number_at(values, i)).fold(0.0f32, f32::max);
    Reach::Within(gaussian_span(widest * blur::SIGMA_PER_BLURRINESS))
}

/// `matte-choker` spreads by the sum of its two softness passes per iteration.
fn matte_choker_reach(values: &[ParamValue]) -> Reach {
    let iters = number_at(values, 6).round().clamp(0.0, 5.0);
    let s1 = number_at(values, 0).max(0.0);
    let s2 = number_at(values, 3).max(0.0);
    Reach::Within(gaussian_span(
        (s1 + s2) * iters * blur::SIGMA_PER_BLURRINESS,
    ))
}

/// `box-blur` spreads by its radius and the pixel beyond it, once per
/// pass.
fn box_reach(values: &[ParamValue]) -> Reach {
    Reach::Within((number_at(values, 0) + 1.0) * number_at(values, 1).round().max(1.0))
}

/// `directional-blur` reads half its length either way along its
/// direction, and the px beyond that a bilinear sample reaches.
fn directional_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(number_at(values, 0).abs() / 2.0 + 1.0)
}

/// `vector-blur` reads up to its amount from each pixel.
fn vector_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(number_at(values, 0).abs() + 1.0)
}

/// `lens-blur` spreads by its radius, as far as the iris's corners at
/// its widest.
fn lens_blur_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(number_at(values, 0) * number_at(values, 2).max(1.0) + 1.0)
}

/// `compound-blur` reads as far as its square's sides, `blurriness` each
/// way.
fn compound_blur_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(number_at(values, 0).max(0.0) + 1.0)
}

/// `drop-shadow` falls `distance` away and spreads by its softness.
fn shadow_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(
        number_at(values, 3) + gaussian_span(number_at(values, 4) * blur::SIGMA_PER_SOFTNESS),
    )
}

/// `bevel` changes pixels only where they are, from what lies within its
/// thickness of each.
fn bevel_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(number_at(values, 0))
}

/// `blob` only keeps or cuts and shades pixels where they are; with no
/// blob layer it reads its own pixels as far as its softening reaches.
fn blob_reach(values: &[ParamValue]) -> Reach {
    Reach::Within((number_at(values, 0) * blur::SIGMA_PER_SOFTNESS * 3.0).ceil() + 1.0)
}

/// A choke reads as far as its blur; a spread reaches as far as its disc's
/// radius, half the choke.
fn choker_reach(values: &[ParamValue]) -> Reach {
    let choke = number_at(values, 0);
    Reach::Within(match choke < 0.0 {
        true => (-choke / 2.0).ceil() + 1.0,
        false => gaussian_span(choke * blur::SIGMA_PER_CHOKE) + 1.0,
    })
}

/// `minimax` reads up to `radius` px each pass along each active axis (two
/// sequential passes for opening and closing).
fn minimax_reach(values: &[ParamValue]) -> Reach {
    let radius = number_at(values, 0);
    if !radius.is_finite() || radius <= 0.0 {
        return Reach::Within(0.0);
    }
    let passes = match values[1] {
        ParamValue::Choice(2 | 3) => 2.0,
        _ => 1.0,
    };
    Reach::Within(radius.ceil() * passes)
}

/// `roughen-edges` blurs the alpha edge by `border * SIGMA_PER_BORDER`.
fn roughen_reach(values: &[ParamValue]) -> Reach {
    let border = number_at(values, 0);
    if !border.is_finite() || border <= 0.0 {
        return Reach::Within(0.0);
    }
    Reach::Within(gaussian_span(border * roughen::SIGMA_PER_BORDER))
}

/// `glow` spreads by its radius, at [`blur::SIGMA_PER_GLOW_RADIUS`].
fn glow_reach(values: &[ParamValue]) -> Reach {
    Reach::Within(gaussian_span(
        number_at(values, 1) * blur::SIGMA_PER_GLOW_RADIUS,
    ))
}

#[cfg(test)]
#[path = "../tests/unit/effect.rs"]
mod tests;
