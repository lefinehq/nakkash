//! How a leaf is painted: its colour ([`Paint`]), and whether its outline is
//! filled or stroked ([`DrawStyle`]). Caps, joins and fill rules are looked up
//! by name in tables, so an importer maps names, never branches on them.

use nakkash_format::{Diagnostic, Result};

use crate::taper::Taper;
use vello_cpu::kurbo;
use vello_cpu::peniko;

/// A colour in gamma-encoded sRGB, each channel 0 to 1, alpha not premultiplied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Alpha: 0 is transparent, 1 opaque.
    pub a: f32,
}

impl Color {
    /// Fully transparent black.
    pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);
    /// Opaque black.
    pub const BLACK: Color = Color::rgba(0.0, 0.0, 0.0, 1.0);
    /// Opaque white.
    pub const WHITE: Color = Color::rgba(1.0, 1.0, 1.0, 1.0);

    /// A colour from its four channels.
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
        Color { r, g, b, a }
    }

    /// The same colour with its alpha multiplied by `opacity`.
    pub fn with_opacity(self, opacity: f32) -> Color {
        Color {
            a: self.a * opacity,
            ..self
        }
    }

    pub(crate) fn to_vello(self) -> peniko::Color {
        peniko::Color::new([self.r, self.g, self.b, self.a])
    }
}

/// What a leaf is painted with.
///
/// A picture is a leaf of its own, [`ImageDraw`](crate::ImageDraw), placed
/// by its rectangle; the renderer maps each variant to a vello paint in one
/// place.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// One colour everywhere.
    Solid(Color),
    /// Colours that change along a line or between two circles.
    Gradient(Box<Gradient>),
}

/// A gradient: colour stops laid along a line or between two circles, in
/// coordinates of its own that [`Gradient::transform`] places, and past its
/// ends as [`Gradient::past`] says. Colours mix in
/// gamma-encoded sRGB between stops, so a smooth ramp in another space is
/// written as enough stops to follow it.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// Where the colours run.
    pub shape: GradientShape,
    /// The colours, by offset from 0 at the start to 1 at the end, in
    /// increasing order.
    pub stops: Vec<Stop>,
    /// From the gradient's own coordinates, those of `shape`, to those of
    /// the leaf it paints.
    pub transform: kurbo::Affine,
    /// Colour and opacity mix apart between stops, so the colour of a clear
    /// stop shows near it ([D447]). Otherwise a colour weighs as much as it
    /// is opaque.
    ///
    /// [D447]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D447-a-gradient-may-mix-colour-and-opacity-apart.md
    pub straight: bool,
    /// What it shows before its start and after its end ([D480]).
    ///
    /// [D480]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D480-a-gradient-may-go-on-past-its-ends.md
    pub past: PastEnds,
}

/// What a gradient shows before its start and after its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PastEnds {
    /// The colour of its first stop and of its last.
    #[default]
    Hold,
    /// Itself again, from its start.
    Repeat,
    /// Itself again, every other time backwards, so its ends meet.
    Mirror,
}

/// What a gradient shows past its ends, by name.
pub const PAST_ENDS: &[(&str, PastEnds, peniko::Extend)] = &[
    ("hold", PastEnds::Hold, peniko::Extend::Pad),
    ("repeat", PastEnds::Repeat, peniko::Extend::Repeat),
    ("mirror", PastEnds::Mirror, peniko::Extend::Reflect),
];

impl PastEnds {
    /// The choice called `name` in [`PAST_ENDS`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the choices.
    pub fn named(name: &str) -> Result<PastEnds> {
        named(PAST_ENDS, "`past-ends`", name)
    }

    /// The choice's name.
    pub fn name(self) -> &'static str {
        row(PAST_ENDS, &self).0
    }
}

/// Where a gradient's colours run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientShape {
    /// Along the line from `start` (offset 0) to `end` (offset 1), the same
    /// across it.
    Linear {
        /// Where offset 0 lies.
        start: kurbo::Point,
        /// Where offset 1 lies.
        end: kurbo::Point,
    },
    /// Between two circles: offset `t` is the circle whose centre and
    /// radius are `t` of the way from the first circle's to the second's.
    Radial {
        /// The centre of the circle at offset 0.
        start: kurbo::Point,
        /// Its radius.
        start_radius: f32,
        /// The centre of the circle at offset 1.
        end: kurbo::Point,
        /// Its radius.
        end_radius: f32,
    },
}

/// One colour of a gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// Where it lies, 0 to 1.
    pub offset: f32,
    /// Its colour.
    pub color: Color,
}

impl Paint {
    /// The same paint with every colour's alpha multiplied by `opacity`.
    pub fn with_opacity(&self, opacity: f32) -> Paint {
        match self {
            Paint::Solid(color) => Paint::Solid(color.with_opacity(opacity)),
            Paint::Gradient(gradient) => {
                let mut gradient = gradient.clone();
                for stop in &mut gradient.stops {
                    stop.color = stop.color.with_opacity(opacity);
                }
                Paint::Gradient(gradient)
            }
        }
    }

    /// The vello paint, and the transform that places it in the leaf's
    /// coordinates: the identity for a colour.
    pub(crate) fn to_vello(&self) -> (vello_cpu::PaintType, kurbo::Affine) {
        match self {
            Paint::Solid(color) => (color.to_vello().into(), kurbo::Affine::IDENTITY),
            Paint::Gradient(gradient) => (gradient.to_vello().into(), gradient.transform),
        }
    }
}

impl Gradient {
    fn to_vello(&self) -> peniko::Gradient {
        let gradient = match self.shape {
            GradientShape::Linear { start, end } => peniko::Gradient::new_linear(start, end),
            GradientShape::Radial {
                start,
                start_radius,
                end,
                end_radius,
            } => peniko::Gradient::new_two_point_radial(start, start_radius, end, end_radius),
        };
        let stops: Vec<peniko::ColorStop> = self
            .stops
            .iter()
            .map(|stop| peniko::ColorStop {
                offset: stop.offset,
                color: peniko::color::DynamicColor::from_alpha_color(stop.color.to_vello()),
            })
            .collect();
        gradient
            .with_extend(row(PAST_ENDS, &self.past).2)
            .with_stops(stops.as_slice())
            .with_interpolation_alpha_space(match self.straight {
                true => peniko::InterpolationAlphaSpace::Unpremultiplied,
                false => peniko::InterpolationAlphaSpace::Premultiplied,
            })
    }
}

/// Which parts of a self-overlapping outline count as inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FillRule {
    /// Inside where the outline winds around a point a non-zero number of times.
    NonZero,
    /// Inside where it winds an odd number of times.
    EvenOdd,
}

/// The fill rules by name.
pub const FILL_RULES: &[(&str, FillRule, peniko::Fill)] = &[
    ("nonzero", FillRule::NonZero, peniko::Fill::NonZero),
    ("evenodd", FillRule::EvenOdd, peniko::Fill::EvenOdd),
];

/// The shape drawn at the open ends of a stroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cap {
    /// Flat, ending exactly at the end point.
    Butt,
    /// A half circle around the end point.
    Round,
    /// A half square around the end point.
    Square,
}

/// The caps by name.
pub const CAPS: &[(&str, Cap, kurbo::Cap)] = &[
    ("butt", Cap::Butt, kurbo::Cap::Butt),
    ("round", Cap::Round, kurbo::Cap::Round),
    ("square", Cap::Square, kurbo::Cap::Square),
];

/// The shape drawn where two segments of a stroke meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Join {
    /// A sharp corner, cut off past the miter limit.
    Miter,
    /// A rounded corner.
    Round,
    /// A corner cut straight across.
    Bevel,
}

/// The joins by name.
pub const JOINS: &[(&str, Join, kurbo::Join)] = &[
    ("miter", Join::Miter, kurbo::Join::Miter),
    ("round", Join::Round, kurbo::Join::Round),
    ("bevel", Join::Bevel, kurbo::Join::Bevel),
];

/// The space a stroke's lengths are measured in ([D128]).
///
/// [D128]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D128-a-stroke-width-may-be-measured-on-the-screen.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WidthSpace {
    /// The leaf's own units: the line scales with every transform above
    /// it, a camera's included.
    #[default]
    Layer,
    /// Px of the frame, after every transform and projection: the line is
    /// as wide on the screen at any scale or distance, and its dashes and
    /// taper lengths are measured along it there.
    Screen,
    /// Px of the canvas its layer sits on, as the camera sees it ([D481]):
    /// on a layer in space the line is as wide near as far, and grows with
    /// the canvas. On a flat layer it is as [`WidthSpace::Layer`].
    ///
    /// [D481]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D481-a-stroke-may-be-measured-on-its-canvas.md
    Canvas,
}

/// The width spaces by the scene's names.
pub const WIDTH_SPACES: &[(&str, WidthSpace, ())] = &[
    ("layer", WidthSpace::Layer, ()),
    ("screen", WidthSpace::Screen, ()),
    ("canvas", WidthSpace::Canvas, ()),
];

impl WidthSpace {
    /// The space called `name` in [`WIDTH_SPACES`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the spaces.
    pub fn named(name: &str) -> Result<WidthSpace> {
        named(WIDTH_SPACES, "width space", name)
    }

    /// The space's name.
    pub fn name(self) -> &'static str {
        row(WIDTH_SPACES, &self).0
    }
}

/// Finds the row of `value` in a table of `(name, value, vello value)`.
pub(crate) fn row<'t, T: PartialEq, V>(
    table: &'t [(&'static str, T, V)],
    value: &T,
) -> &'t (&'static str, T, V) {
    table
        .iter()
        .find(|(_, v, _)| v == value)
        .expect("every variant has a row in its table")
}

/// Looks `name` up in a table, or reports it with the names the table holds.
pub(crate) fn named<T: Copy, V>(
    table: &[(&'static str, T, V)],
    what: &str,
    name: &str,
) -> Result<T> {
    table
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, v, _)| *v)
        .ok_or_else(|| Diagnostic::unknown(what, name, table.iter().map(|(n, _, _)| *n)))
}

impl FillRule {
    /// The rule called `name` in [`FILL_RULES`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the rules.
    pub fn named(name: &str) -> Result<FillRule> {
        named(FILL_RULES, "fill rule", name)
    }

    /// The rule's name.
    pub fn name(self) -> &'static str {
        row(FILL_RULES, &self).0
    }

    pub(crate) fn to_vello(self) -> peniko::Fill {
        row(FILL_RULES, &self).2
    }
}

impl Cap {
    /// The cap called `name` in [`CAPS`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the caps.
    pub fn named(name: &str) -> Result<Cap> {
        named(CAPS, "cap", name)
    }

    /// The cap's name.
    pub fn name(self) -> &'static str {
        row(CAPS, &self).0
    }

    fn to_vello(self) -> kurbo::Cap {
        row(CAPS, &self).2
    }
}

impl Join {
    /// The join called `name` in [`JOINS`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the joins.
    pub fn named(name: &str) -> Result<Join> {
        named(JOINS, "join", name)
    }

    /// The join's name.
    pub fn name(self) -> &'static str {
        row(JOINS, &self).0
    }

    fn to_vello(self) -> kurbo::Join {
        row(JOINS, &self).2
    }
}

/// How an outline is stroked.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeStyle {
    /// The stroke's width, in the leaf's units or px of the frame, as
    /// `space` says.
    pub width: f64,
    /// The shape of open ends.
    pub cap: Cap,
    /// The shape of corners.
    pub join: Join,
    /// How far a miter corner may reach, in stroke widths, before it is bevelled.
    pub miter_limit: f64,
    /// Dashes, if the stroke is dashed.
    pub dashes: Option<Dashes>,
    /// How its width changes along each line it draws, if it does
    /// ([`crate::taper`]): a tapered stroke is drawn as a fill of the
    /// outline [`crate::taper::outline`] builds.
    pub taper: Option<Taper>,
    /// What its width, dash lengths, taper lengths in px and wavelength in
    /// px are measured in.
    pub space: WidthSpace,
}

impl StrokeStyle {
    /// A solid stroke of `width` with butt caps and miter joins limited at 4.
    pub fn new(width: f64) -> StrokeStyle {
        StrokeStyle {
            width,
            cap: Cap::Butt,
            join: Join::Miter,
            miter_limit: 4.0,
            dashes: None,
            taper: None,
            space: WidthSpace::Layer,
        }
    }

    pub(crate) fn to_vello_undashed(&self) -> kurbo::Stroke {
        kurbo::Stroke::new(self.width)
            .with_caps(self.cap.to_vello())
            .with_join(self.join.to_vello())
            .with_miter_limit(self.miter_limit)
    }

    pub(crate) fn to_vello(&self) -> kurbo::Stroke {
        let stroke = self.to_vello_undashed();
        match &self.dashes {
            None => stroke,
            Some(dashes) => stroke.with_dashes(dashes.offset, dashes.pattern.iter().copied()),
        }
    }
}

/// The shortest length, in px, a dash pattern may repeat in and still be
/// drawn dash by dash ([D188]). A finer pattern puts more than one dash on
/// a px, where the grid sees only how much of the line its dashes cover,
/// and cutting a line into its dashes would take work and memory in
/// proportion to the line's length over that pattern.
///
/// [D188]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D188-a-dash-pattern-finer-than-a-pixel-is-drawn-as-the-share-it-covers.md
pub const FINEST_DASH_PERIOD: f64 = 1.0;

/// How many lines across a stroke, from its centre to its edge, the mean
/// cover of a fine dash pattern is sampled at; and how many points along a
/// tapered dash its width is.
const COVER_SAMPLES: usize = 64;

impl StrokeStyle {
    /// What this stroke is seen as where one of its units is `stretch` px,
    /// when its dash pattern repeats in less than [`FINEST_DASH_PERIOD`]
    /// there: the solid stroke as wide, with its caps and joins, and the
    /// share of it the dashes cover on average ([`StrokeStyle::dash_cover`]),
    /// which fades its paint. `None` when it is drawn as it is.
    pub fn seen_solid(&self, stretch: f64) -> Option<(StrokeStyle, f64)> {
        let dashes = self.dashes.as_ref()?;
        let period: f64 = dashes.lengths().iter().sum();
        let fine = period * stretch < FINEST_DASH_PERIOD;
        if !fine {
            return None;
        }
        let solid = StrokeStyle {
            dashes: None,
            taper: None,
            ..self.clone()
        };
        Some((solid, self.dash_cover()))
    }

    /// The share of a solid stroke's area that this dashed one covers, on
    /// average over a pattern, 0 to 1: 1 when it is not dashed.
    ///
    /// Each line across the stroke at a distance `y` from its centre is
    /// covered by each dash's body where the dash is at least that wide
    /// (each dash tapers along its own length, as [`crate::taper::outline`]
    /// draws it), and each gap is closed from its two ends by the caps as
    /// far as they reach at `y`: none for a butt cap, the cap's radius for
    /// a square one, the circle's half chord for a round one. A cap is
    /// taken to reach no further than across its own gap.
    pub fn dash_cover(&self) -> f64 {
        let Some(dashes) = &self.dashes else {
            return 1.0;
        };
        let lengths = dashes.lengths();
        let period: f64 = lengths.iter().sum();
        let half = self.width / 2.0;
        if !(period > 0.0 && period.is_finite() && half > 0.0) {
            return 0.0;
        }
        // Each dash's length, and the share of the full width it starts and
        // ends at.
        let dashes: Vec<(f64, f64, f64)> = lengths
            .iter()
            .step_by(2)
            .map(|&length| match &self.taper {
                Some(taper) => (
                    length,
                    taper.share(0.0, length),
                    taper.share(length, length),
                ),
                None => (length, 1.0, 1.0),
            })
            .collect();
        let gaps: Vec<f64> = lengths.iter().skip(1).step_by(2).copied().collect();
        let reach = |share: f64, y: f64| -> f64 {
            if y > share {
                return 0.0;
            }
            match self.cap {
                Cap::Butt => 0.0,
                Cap::Square => half * share,
                Cap::Round => half * (share * share - y * y).max(0.0).sqrt(),
            }
        };
        let body = |length: f64, y: f64| -> f64 {
            match &self.taper {
                None => length,
                Some(taper) => {
                    let wide = (0..COVER_SAMPLES)
                        .filter(|&k| {
                            let s = (k as f64 + 0.5) / COVER_SAMPLES as f64 * length;
                            taper.share(s, length) >= y
                        })
                        .count();
                    length * wide as f64 / COVER_SAMPLES as f64
                }
            }
        };
        let mut sum = 0.0;
        for k in 0..COVER_SAMPLES {
            let y = (k as f64 + 0.5) / COVER_SAMPLES as f64;
            let mut covered = 0.0;
            for (i, &(length, _, end)) in dashes.iter().enumerate() {
                let (_, next, _) = dashes[(i + 1) % dashes.len()];
                covered += body(length, y) + gaps[i].min(reach(end, y) + reach(next, y));
            }
            sum += (covered / period).min(1.0);
        }
        sum / COVER_SAMPLES as f64
    }
}

/// A dash pattern: lengths of dash, gap, dash, gap and so on, starting `offset` in.
#[derive(Debug, Clone, PartialEq)]
pub struct Dashes {
    /// How far into the pattern the stroke starts.
    pub offset: f64,
    /// Alternating dash and gap lengths.
    pub pattern: Vec<f64>,
}

impl Dashes {
    /// One whole repeat of the pattern as dash and gap pairs, none below 0:
    /// an odd count of lengths repeats twice, the second time with dashes
    /// and gaps swapped, as the rasteriser dashes it.
    pub(crate) fn lengths(&self) -> Vec<f64> {
        let mut lengths: Vec<f64> = self.pattern.iter().map(|l| l.max(0.0)).collect();
        if lengths.len() % 2 == 1 {
            lengths.extend_from_within(..);
        }
        lengths
    }
}

/// Whether a leaf's outline is filled or stroked.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawStyle {
    /// Filled, with this rule.
    Fill(FillRule),
    /// Stroked, with this style.
    Stroke(StrokeStyle),
}

#[cfg(test)]
#[path = "../tests/unit/style.rs"]
mod tests;
