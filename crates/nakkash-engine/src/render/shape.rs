//! A shape layer's draws as outlines filled or stroked under each paint's
//! group transform. Paint kinds are joined by name to a table of what each
//! one draws, as geometry kinds are to their outlines in `nakkash-scene`, and
//! settings such as a fill's `rule` or a stroke's `cap` are looked up by name
//! in the rasteriser's tables, so neither side lists the other's names.

use nakkash_format::item::props;
use nakkash_format::property::Prop;
use nakkash_raster::kurbo::{Point, Vec2};
use nakkash_raster::{
    Cap, Color, Dashes, DrawStyle, FillRule, Gradient, GradientShape, Join, Node, Paint, PastEnds,
    PathDraw, Stop, StrokeStyle, Taper, TaperEnd, TaperUnits, Wave, WaveUnits, WidthSpace,
};
use nakkash_scene::{ItemState, ShapeDraw};

use super::{color, moved};

/// Draws one paint's outline, or nothing when the paint leaves no mark.
type Painter = fn(&ShapeDraw) -> Option<PathDraw>;

/// What each paint kind draws, by name; every paint kind has a row, which a
/// test checks against `nakkash_format::item::SHAPES`.
pub(super) const PAINTS: [(&str, Painter); 4] = [
    ("fill", fill),
    ("stroke", stroke),
    ("gradient-fill", gradient_fill),
    ("gradient-stroke", gradient_stroke),
];

/// Every draw, back to front, each under its group transform.
pub(super) fn draws(draws: &[ShapeDraw]) -> Vec<Node> {
    draws
        .iter()
        .filter_map(|draw| {
            let (_, paint) = PAINTS
                .iter()
                .find(|(name, _)| *name == draw.paint.kind.name)
                .expect("every paint kind has a row");
            let leaf = paint(draw)?;
            // A path is stroked in the space it is drawn in, so a stroke under
            // a non-uniform scale keeps its shape: the transform stays a layer
            // rather than being applied to the outline.
            Some(moved(draw.transform, vec![Node::Path(leaf)]))
        })
        .flatten()
        .collect()
}

/// The paint's colour with its own and its groups' opacity, or `None` when
/// that leaves nothing to see. A paint is one drawing operation, so opacity
/// folds into its colour exactly.
fn ink(draw: &ShapeDraw, rgba: [f64; 4], opacity: f64) -> Option<Paint> {
    let color: Color = color(rgba).with_opacity((opacity * draw.opacity) as f32);
    (color.a > 0.0).then_some(Paint::Solid(color))
}

fn fill(draw: &ShapeDraw) -> Option<PathDraw> {
    let paint = &draw.paint;
    Some(PathDraw {
        path: draw.outline.clone(),
        paint: ink(
            draw,
            paint.color(props::FILL_COLOR),
            paint.number(props::FILL_OPACITY),
        )?,
        style: DrawStyle::Fill(
            FillRule::named(paint.setting("rule")).expect("the scene's rules are the rasteriser's"),
        ),
    })
}

fn stroke(draw: &ShapeDraw) -> Option<PathDraw> {
    let paint = &draw.paint;
    let lines = Lines {
        width: props::STROKE_WIDTH,
        miter: props::STROKE_MITER,
        dashes: props::STROKE_DASHES,
        dash_offset: props::STROKE_DASH_OFFSET,
        taper: props::STROKE_TAPER,
    };
    let style = lines.style(paint)?;
    Some(PathDraw {
        path: draw.outline.clone(),
        paint: ink(
            draw,
            paint.color(props::STROKE_COLOR),
            paint.number(props::STROKE_OPACITY),
        )?,
        style,
    })
}

fn gradient_fill(draw: &ShapeDraw) -> Option<PathDraw> {
    let paint = &draw.paint;
    let run = Run {
        start: props::GRADIENT_FILL_START,
        end: props::GRADIENT_FILL_END,
        highlight: props::GRADIENT_FILL_HIGHLIGHT,
        highlight_angle: props::GRADIENT_FILL_HIGHLIGHT_ANGLE,
    };
    Some(PathDraw {
        path: draw.outline.clone(),
        paint: run.paint(draw, paint.number(props::GRADIENT_FILL_OPACITY))?,
        style: DrawStyle::Fill(
            FillRule::named(paint.setting("rule")).expect("the scene's rules are the rasteriser's"),
        ),
    })
}

fn gradient_stroke(draw: &ShapeDraw) -> Option<PathDraw> {
    let paint = &draw.paint;
    let lines = Lines {
        width: props::GRADIENT_STROKE_WIDTH,
        miter: props::GRADIENT_STROKE_MITER,
        dashes: props::GRADIENT_STROKE_DASHES,
        dash_offset: props::GRADIENT_STROKE_DASH_OFFSET,
        taper: props::GRADIENT_STROKE_TAPER,
    };
    let run = Run {
        start: props::GRADIENT_STROKE_START,
        end: props::GRADIENT_STROKE_END,
        highlight: props::GRADIENT_STROKE_HIGHLIGHT,
        highlight_angle: props::GRADIENT_STROKE_HIGHLIGHT_ANGLE,
    };
    let style = lines.style(paint)?;
    Some(PathDraw {
        path: draw.outline.clone(),
        paint: run.paint(draw, paint.number(props::GRADIENT_STROKE_OPACITY))?,
        style,
    })
}

/// The properties a stroke kind draws its line by.
struct Lines {
    width: Prop,
    miter: Prop,
    dashes: [Prop; 6],
    dash_offset: Prop,
    /// Its taper and wave, as `props::STROKE_TAPER` lists them.
    taper: [Prop; 9],
}

impl Lines {
    /// How `paint` strokes, or `None` when its width leaves no line.
    fn style(&self, paint: &ItemState) -> Option<DrawStyle> {
        let width = paint.number(self.width);
        if width <= 0.0 {
            return None;
        }
        Some(DrawStyle::Stroke(StrokeStyle {
            cap: Cap::named(paint.setting("cap")).expect("the scene's caps are the rasteriser's"),
            join: Join::named(paint.setting("join"))
                .expect("the scene's joins are the rasteriser's"),
            miter_limit: paint.number(self.miter),
            dashes: dashes(
                self.dashes.map(|prop| paint.number(prop)),
                paint.number(self.dash_offset),
            ),
            taper: self.taper(paint),
            space: WidthSpace::named(paint.setting("width-space"))
                .expect("the scene's width spaces are the rasteriser's"),
            ..StrokeStyle::new(width)
        }))
    }

    /// How `paint`'s width changes along each line it draws, or `None`
    /// when it does not ([D124]): a stroke at its taper's and wave's rest
    /// is drawn as it was before either existed, bit for bit.
    ///
    /// [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md
    fn taper(&self, paint: &ItemState) -> Option<Taper> {
        let [
            start_length,
            end_length,
            start_width,
            end_width,
            start_ease,
            end_ease,
            amount,
            wavelength,
            phase,
        ] = self.taper.map(|prop| paint.number(prop));
        let taper = Taper {
            start: TaperEnd {
                length: start_length,
                width: start_width,
                ease: start_ease,
            },
            end: TaperEnd {
                length: end_length,
                width: end_width,
                ease: end_ease,
            },
            units: TaperUnits::named(paint.setting("taper-units"))
                .expect("the scene's taper units are the rasteriser's"),
            wave: Wave {
                amount,
                wavelength,
                units: WaveUnits::named(paint.setting("wave-units"))
                    .expect("the scene's wave units are the rasteriser's"),
                phase,
            },
        };
        taper.changes().then_some(taper)
    }
}

/// The dash pattern of a stroke's six lengths, dash and gap in turn, or
/// `None` for a solid line: every length 0. A trailing dash and gap that are
/// both 0 add nothing to the pattern and are left out.
fn dashes(lengths: [f64; 6], offset: f64) -> Option<Dashes> {
    if lengths.iter().sum::<f64>() <= 0.0 {
        return None;
    }
    let mut pattern = lengths.to_vec();
    while pattern.len() > 2 && pattern[pattern.len() - 2..].iter().all(|&l| l == 0.0) {
        pattern.truncate(pattern.len() - 2);
    }
    Some(Dashes { offset, pattern })
}

/// The gradient types the painters draw, by the scene's names.
pub(super) const GRADIENT_TYPES: [&str; 2] = ["linear", "radial"];

/// The properties a gradient paint lays its colours out by.
struct Run {
    start: Prop,
    end: Prop,
    highlight: Prop,
    highlight_angle: Prop,
}

/// How near the rim a radial gradient's focus may come, as a share of its
/// radius: a focus on the rim has no circle around it to draw from.
const MOST_HIGHLIGHT: f64 = 0.99;

impl Run {
    /// The gradient `draw`'s stops make, faded by `opacity` and its groups',
    /// or `None` when that leaves nothing to see. A gradient whose end is at
    /// its start draws its last colour, which lies all around it.
    fn paint(&self, draw: &ShapeDraw, opacity: f64) -> Option<Paint> {
        let paint = &draw.paint;
        let fade = (opacity * draw.opacity) as f32;
        let mut stops: Vec<Stop> = paint
            .items
            .iter()
            .map(|stop| Stop {
                offset: stop.number(props::STOP_OFFSET).clamp(0.0, 1.0) as f32,
                color: color(stop.color(props::STOP_COLOR))
                    .with_opacity(stop.number(props::STOP_OPACITY) as f32 * fade),
            })
            .collect();
        stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        if stops.iter().all(|stop| stop.color.a <= 0.0) {
            return None;
        }
        let [x, y] = paint.point(self.start);
        let start = Point::new(x, y);
        let [x, y] = paint.point(self.end);
        let end = Point::new(x, y);
        let along: Vec2 = end - start;
        let radius = along.hypot();
        if radius == 0.0 {
            return stops.last().map(|stop| Paint::Solid(stop.color));
        }
        let shape = match paint.setting("type") {
            radial if radial == GRADIENT_TYPES[1] => {
                let share = paint
                    .number(self.highlight)
                    .clamp(-MOST_HIGHLIGHT, MOST_HIGHLIGHT);
                let angle = along.atan2() + paint.number(self.highlight_angle).to_radians();
                GradientShape::Radial {
                    start: start + Vec2::from_angle(angle) * (share * radius),
                    start_radius: 0.0,
                    end: start,
                    end_radius: radius as f32,
                }
            }
            _ => GradientShape::Linear { start, end },
        };
        Some(Paint::Gradient(Box::new(Gradient {
            shape,
            stops,
            transform: nakkash_raster::kurbo::Affine::IDENTITY,
            straight: paint.setting("mix") == "straight",
            past: PastEnds::named(paint.setting("past-ends"))
                .expect("the format's and the rasteriser's tables are in step"),
        })))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/render/shape.rs"]
mod tests;
