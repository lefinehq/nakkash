//! How a transition brings one picture in for another: the ways the
//! application has of its own, by the numbers its files give them, and the
//! shapes of its wipes and irises.
//!
//! Each was measured on the original's own frames of a transition nobody
//! changed, frame by frame, at 16 to 9 and at 9 to 16 ([D455]). A shape is of the frame, not
//! of a picture in it, and grows by the same step in every frame, from
//! nothing on the first to the whole frame past the last.
//!
//! [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use crate::model::Vertex;

/// How a transition gets from one picture to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// Mixes them.
    Mix,
    /// Adds the second to the first, then takes the first away.
    Add,
    /// The same, with the lighter of both in place of their sum.
    Lighter,
    /// Mixes them while they are blurred sideways.
    Blur,
    /// Goes through black.
    Dip,
    /// The second shows inside a shape that grows.
    Wipe(Shape),
    /// The second pushes the first out to the right.
    Push,
    /// The second slides over the first from the left.
    Slide,
    /// The first parts in the middle: into its left and right half, or its
    /// quarters.
    Part { quarters: bool },
}

/// The shape the second picture of a wipe shows in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// An upright band from the middle.
    Middle,
    /// The sector a hand leaves that turns with the clock from the top.
    Clock,
    /// A band from the bottom.
    Edge,
    /// The sectors four hands leave.
    Radial,
    /// The arm of a spiral, which widens.
    Spiral,
    /// Five lying bands, each from its own bottom.
    Blinds,
    /// The two diagonals.
    Diagonals,
    /// Ten lying bands, in turn from the left and from the right.
    Bands,
    /// An upright and a lying band from the middle.
    Cross,
    Diamond,
    /// What two circles share.
    Eye,
    Circle,
    Hexagon,
    Pentagon,
    Square,
    Triangle,
    Arrow,
}

/// The ways, by the number of the filter a file keeps for each and by what
/// the application calls it.
const WAYS: [(u64, &str, Way); 26] = [
    (18, "Cross Dissolve", Way::Mix),
    (20, "Additive Dissolve", Way::Add),
    (22, "Dip To Color Dissolve", Way::Dip),
    (24, "Center Wipe", Way::Wipe(Shape::Middle)),
    (26, "Edge Wipe", Way::Wipe(Shape::Edge)),
    (28, "Venetian Blind Wipe", Way::Wipe(Shape::Blinds)),
    (30, "Clock Wipe", Way::Wipe(Shape::Clock)),
    (32, "Cross Iris", Way::Wipe(Shape::Cross)),
    (34, "Diamond Iris", Way::Wipe(Shape::Diamond)),
    (36, "Oval Iris", Way::Wipe(Shape::Circle)),
    (88, "Triangle Iris", Way::Wipe(Shape::Triangle)),
    (90, "Pentagon Iris", Way::Wipe(Shape::Pentagon)),
    (92, "Hexagon Iris", Way::Wipe(Shape::Hexagon)),
    (94, "Arrow Iris", Way::Wipe(Shape::Arrow)),
    (96, "Barn Door", Way::Part { quarters: false }),
    (98, "Slide", Way::Slide),
    (100, "Push", Way::Push),
    (104, "Non-Additive Dissolve", Way::Lighter),
    (106, "Band Wipe", Way::Wipe(Shape::Bands)),
    (108, "Radial Wipe", Way::Wipe(Shape::Radial)),
    (110, "X Wipe", Way::Wipe(Shape::Diagonals)),
    (112, "Eye Iris", Way::Wipe(Shape::Eye)),
    (114, "Split", Way::Part { quarters: true }),
    (116, "Spiral Wipe", Way::Wipe(Shape::Spiral)),
    (120, "Blur Dissolve", Way::Blur),
    (156, "Square Iris", Way::Wipe(Shape::Square)),
];

/// The way of the transition called `name`, whose filter has the number
/// `kind`, which counts where a file keeps it.
pub(super) fn way(kind: Option<u64>, name: &str) -> Option<Way> {
    let found = WAYS.iter().find(|(number, called, _)| match kind {
        Some(kind) => *number == kind,
        None => *called == name,
    });
    found.map(|(.., way)| *way)
}

/// How far a shape goes past the edge of the frame, in frames, where the
/// frame is what ends it.
const PAST: f64 = 0.25;
/// How far right and down of its place a slanted or a round edge is, in px:
/// the application takes a px as in a shape where its top left corner is.
const ASIDE: f64 = 0.5;
/// How far above and below the middle the circles of an eye have theirs, in
/// heights of the frame.
const EYE: f64 = 0.225;
/// How many times the arm of a spiral goes round before the turn in which it
/// meets the corner at the lower right, and how much of a turn after the top
/// it starts in the middle.
const ARMS: f64 = 5.0;
const ARM_STARTS: f64 = 0.25;
/// The corners of an arrow, whose tip is 1 above the middle: its wings, how
/// far beside and below it, and the notch between them. They are three
/// points of a star of five, and what is between two of them.
const WINGS: [f64; 2] = [0.587_785_252_292_473_1, 0.809_016_994_374_947_5];
const NOTCH: f64 = 0.381_966_011_250_105_1;

/// An outline, in px of the frame from its middle.
type Outline = Vec<Vertex>;

impl Shape {
    /// Whether each corner of it goes straight and evenly from where it
    /// starts to where it ends.
    pub(super) fn is_even(self) -> bool {
        !matches!(
            self,
            Shape::Clock | Shape::Radial | Shape::Spiral | Shape::Eye
        )
    }

    /// Its outlines in a frame of `size` px, `share` of the way through: as
    /// many, and each of as many corners, for every share.
    pub(super) fn outlines(self, size: [f64; 2], share: f64) -> Vec<Outline> {
        let mut outlines = self.about_the_middle(size, share);
        if !self.is_upright() {
            for vertex in outlines.iter_mut().flatten() {
                vertex.point = vertex.point.map(|side| side + ASIDE);
            }
        }
        outlines
    }

    /// Whether every edge of it goes along the rows or the columns of px.
    fn is_upright(self) -> bool {
        matches!(
            self,
            Shape::Middle
                | Shape::Edge
                | Shape::Blinds
                | Shape::Bands
                | Shape::Cross
                | Shape::Square
        )
    }

    fn about_the_middle(self, size: [f64; 2], share: f64) -> Vec<Outline> {
        let [x, y] = size.map(|side| side / 2.0);
        let past = |side: f64| side * (1.0 + 2.0 * PAST);
        let reach = x.hypot(y);
        let polygon = |normals: &[f64]| vec![covering(normals, [x, y], share)];
        match self {
            Shape::Middle => vec![area([-x * share, -past(y), x * share, past(y)])],
            Shape::Edge => vec![area([-past(x), y - 2.0 * y * share, past(x), past(y)])],
            Shape::Blinds => (0..5)
                .map(|band| {
                    let high = 2.0 * y / 5.0;
                    let foot = -y + high * f64::from(band + 1);
                    area([-past(x), foot - high * share, past(x), foot])
                })
                .collect(),
            Shape::Bands => (0..10)
                .map(|band| {
                    let high = y / 5.0;
                    let top = -y + high * f64::from(band);
                    let wide = 2.0 * x * share;
                    match band % 2 {
                        0 => area([-x, top, -x + wide, top + high]),
                        _ => area([x - wide, top, x, top + high]),
                    }
                })
                .collect(),
            Shape::Cross => {
                let ([a, b], [c, d]) = ([x * share, y * share], [past(x), past(y)]);
                let quarter = [[a, -d], [a, -b], [c, -b]];
                vec![mirrored(&quarter)]
            }
            Shape::Diagonals => {
                let quarter = [
                    [0.0, -y * share],
                    [x, -y * (1.0 + share)],
                    [x * (1.0 + share), -y],
                    [x * share, 0.0],
                ];
                vec![mirrored(&quarter)]
            }
            Shape::Diamond => {
                let [x, y] = [2.0 * x * share, 2.0 * y * share];
                vec![corners(&[[0.0, -y], [x, 0.0], [0.0, y], [-x, 0.0]])]
            }
            Shape::Circle => {
                let round = arc([0.0; 2], reach * share, [0.0, TAU], 4);
                vec![closed(round)]
            }
            Shape::Eye => {
                let off = 2.0 * y * EYE;
                let round = off + share * (x.hypot(y + off) - off);
                // How far round the circle below the middle the two meet.
                let half = (off / round).acos();
                let mut eye = arc([0.0, off], round, [-half, half], 4);
                let lower = arc([0.0, -off], round, [PI - half, PI + half], 4);
                let ([.., last], [first, ..]) = (eye.as_mut_slice(), lower.as_slice()) else {
                    return Vec::new();
                };
                last.out_tangent = first.out_tangent;
                eye.extend_from_slice(&lower[1..]);
                vec![closed(eye)]
            }
            Shape::Hexagon => polygon(&[0.0, 60.0, 120.0, 180.0, 240.0, 300.0]),
            Shape::Pentagon => polygon(&[36.0, 108.0, 180.0, 252.0, 324.0]),
            Shape::Triangle => polygon(&[60.0, 180.0, 300.0]),
            Shape::Square => vec![area(
                [-1.0, -1.0, 1.0, 1.0].map(|side| side * x.max(y) * share),
            )],
            Shape::Arrow => {
                // As large as has its sides reach the corners at the top.
                let [wide, down] = WINGS;
                let tall = (y + x * (1.0 + down) / wide) * share;
                vec![corners(&[
                    [0.0, -tall],
                    [wide * tall, down * tall],
                    [0.0, NOTCH * tall],
                    [-wide * tall, down * tall],
                ])]
            }
            Shape::Clock => vec![sector(reach, 0.0, TAU * share, 8)],
            Shape::Radial => (0..4)
                .map(|hand| sector(reach, FRAC_PI_2 * f64::from(hand), FRAC_PI_2 * share, 2))
                .collect(),
            Shape::Spiral => {
                let corner = y.atan2(x) / TAU;
                vec![spiral(reach, reach / (ARMS + corner), share)]
            }
        }
    }
}

/// A corner at `point`, straight on both sides.
fn corner(point: [f64; 2]) -> Vertex {
    Vertex {
        point,
        in_tangent: [0.0; 2],
        out_tangent: [0.0; 2],
    }
}

fn corners(points: &[[f64; 2]]) -> Outline {
    points.iter().map(|point| corner(*point)).collect()
}

/// The upright rectangle between `left`, `top`, `right` and `bottom`.
pub(super) fn area([left, top, right, bottom]: [f64; 4]) -> Outline {
    corners(&[[left, top], [right, top], [right, bottom], [left, bottom]])
}

/// The outline whose corners in the upper right are `quarter`, going with
/// the clock, and which is the same in the others.
fn mirrored(quarter: &[[f64; 2]]) -> Outline {
    let turn = |across: f64, down: f64| {
        move |point: &[f64; 2]| corner([point[0] * across, point[1] * down])
    };
    let mut outline: Outline = quarter.iter().map(turn(1.0, 1.0)).collect();
    outline.extend(quarter.iter().rev().map(turn(1.0, -1.0)));
    outline.extend(quarter.iter().map(turn(-1.0, -1.0)));
    outline.extend(quarter.iter().rev().map(turn(-1.0, 1.0)));
    outline
}

/// `share` of the smallest polygon about the middle that covers a frame of
/// `half` its sides, its sides facing `normals`, in degrees with the clock
/// from the top, all as far away.
fn covering(normals: &[f64], half: [f64; 2], share: f64) -> Outline {
    let facing = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [sin, -cos]
    };
    let away = normals
        .iter()
        .map(|normal| {
            let [x, y] = facing(*normal);
            x.abs() * half[0] + y.abs() * half[1]
        })
        .fold(0.0, f64::max);
    let step = PI / normals.len() as f64;
    normals
        .iter()
        .map(|normal| {
            let [x, y] = facing(normal + step.to_degrees());
            let out = away * share / step.cos();
            corner([x * out, y * out])
        })
        .collect()
}

/// The arc of the circle of `radius` px about `middle` between the angles
/// `from` and `to`, with the clock from the top, as `pieces` curves.
fn arc(middle: [f64; 2], radius: f64, [from, to]: [f64; 2], pieces: u32) -> Outline {
    let step = (to - from) / f64::from(pieces);
    let long = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    (0..=pieces)
        .map(|piece| {
            let (sin, cos) = (from + step * f64::from(piece)).sin_cos();
            Vertex {
                point: [middle[0] + radius * sin, middle[1] - radius * cos],
                in_tangent: [-long * cos, -long * sin],
                out_tangent: [long * cos, long * sin],
            }
        })
        .collect()
}

/// `outline`, whose last corner is on its first, closed there.
fn closed(mut outline: Outline) -> Outline {
    if let Some(last) = outline.pop()
        && let Some(first) = outline.first_mut()
    {
        first.in_tangent = last.in_tangent;
    }
    outline
}

/// The sector of `wide` with the clock from the angle `from`, past `reach`
/// px everywhere, its far side in `pieces` lines.
fn sector(reach: f64, from: f64, wide: f64, pieces: u32) -> Outline {
    // A line of an eighth of a turn stays past what it goes round.
    let far = reach * (1.0 + PAST) / FRAC_PI_4.cos();
    let mut points = vec![[0.0; 2]];
    points.extend((0..=pieces).map(|piece| {
        let (sin, cos) = (from + wide * f64::from(piece) / f64::from(pieces)).sin_cos();
        [far * sin, -far * cos]
    }));
    corners(&points)
}

/// `share` of the arm of a spiral whose turns are `apart` px, until past
/// `reach` px.
fn spiral(reach: f64, apart: f64, share: f64) -> Outline {
    /// How many curves a turn is.
    const PIECES: f64 = 8.0;
    let step = TAU / PIECES;
    // The near edge of the arm is in the middle at this angle.
    let starts = TAU * ARM_STARTS;
    let last = ((reach / apart + PAST) * PIECES).ceil();
    // The far edge starts a turn earlier, and until the near one leaves the
    // middle the arm widens from nothing.
    let pieces = (last + PIECES) as u32;
    let edge = |wide: f64| -> Outline {
        (0..=pieces)
            .map(|piece| {
                let turned = f64::from(piece) - PIECES;
                let angle = starts + step * turned;
                let turns = turned / PIECES;
                let (sin, cos) = angle.sin_cos();
                let radius = apart * (wide * (1.0 + turns.min(0.0)) + turns.max(0.0));
                let along = |grows: f64| {
                    let grows = apart * grows / TAU;
                    [
                        (grows * sin + radius * cos) * step / 3.0,
                        (-grows * cos + radius * sin) * step / 3.0,
                    ]
                };
                let before = along(if turns > 0.0 { 1.0 } else { wide });
                Vertex {
                    point: [radius * sin, -radius * cos],
                    in_tangent: [-before[0], -before[1]],
                    out_tangent: along(if turns < 0.0 { wide } else { 1.0 }),
                }
            })
            .collect()
    };
    let mut outline = edge(share);
    let mut near = edge(0.0);
    near.reverse();
    for vertex in &mut near {
        std::mem::swap(&mut vertex.in_tangent, &mut vertex.out_tangent);
    }
    if let (Some(far), Some(end)) = (outline.last_mut(), near.first_mut()) {
        far.out_tangent = [0.0; 2];
        end.in_tangent = [0.0; 2];
    }
    outline.extend(near);
    if let Some(end) = outline.last_mut() {
        end.out_tangent = [0.0; 2];
    }
    if let Some(start) = outline.first_mut() {
        start.in_tangent = [0.0; 2];
    }
    outline
}

#[cfg(test)]
#[path = "../../tests/unit/drp/joins.rs"]
mod tests;
