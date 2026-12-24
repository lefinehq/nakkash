//! Masks: the outline a tool's picture is cut to. A filled one is a mask of
//! the layer, so it stays an outline; one that is only a line is a shape the
//! layer is matted by, and so is the alpha of a picture. Masks wired one
//! behind the other cut one after the other, as their paint modes say.

use super::computed::Wants;
use super::effect::{affect, is_blurred, softened};
use super::motion::{moves, moves_in};
use super::place::number;
use super::shape::{Drawn, Lines};
use super::{LARGEST, Lowering, Picture, Single, group_of};
use crate::channel::{Channel, Kind};
use crate::layered::groups;
use crate::model::{
    Child, Color, Group, MaskSettings, Path, Property, TrackMatte, Value as Kept, Vertex,
};
use crate::nodes::graph::{Id, Source};
use crate::outline::{ellipse, rounded};

/// The most masks wired behind one another that are followed.
const MAX_MASKS: usize = 64;
/// How the model counts the ways a mask combines with those before it.
pub(super) const ADD: u32 = 1;
const SUBTRACT: u32 = 2;
const INTERSECT: u32 = 3;
const DIFFERENCE: u32 = 6;

/// The tools whose picture is nothing where their mask is: the others give
/// what they were wired to there.
const CUT: [&str; 7] = [
    "Background",
    "Dissolve",
    "Loader",
    "MediaIn",
    "Merge",
    "TextPlus",
    "sRender",
];

/// The masks that are an outline here.
pub(super) const OUTLINES: [&str; 4] = [
    "EllipseMask",
    "PolylineMask",
    "RectangleMask",
    "TriangleMask",
];
/// The corners of a `TriangleMask`, which leaves out those at their usual
/// places.
const CORNERS: [&str; 3] = ["Point1", "Point2", "Point3"];

impl<'c> Lowering<'c> {
    /// The mask `id` as a picture, which is what a tool that moves, joins
    /// or shows one takes: white where the mask lets a picture through.
    pub(super) fn mask_picture(&mut self, id: Id) -> Picture {
        let size = match self.fixed(id, "UseFrameFormatSettings", 0.0) != 0.0 {
            true => self.frame,
            false => [("MaskWidth", 0), ("MaskHeight", 1)].map(|(side, axis)| {
                match self.graph.input(id, side).is_some() {
                    true => self
                        .fixed(id, side, self.frame[axis])
                        .round()
                        .clamp(1.0, LARGEST),
                    false => self.frame[axis],
                }
            }),
        };
        let white = Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let span = self.span();
        let picture = self.plain(id, size, white, span);
        self.cut_to(id, picture, id, false)
    }

    /// `picture`, one that `id` draws or puts over another, cut to the mask
    /// on `id`.
    pub(super) fn masked_by(&mut self, id: Id, picture: Picture) -> Picture {
        let port = match self.read(id, "EffectMask", Wants::Other) {
            Source::Tool(port) => port,
            Source::Missing(link) => {
                let what = format!(
                    "the mask `{}`, which the file does not hold (drawn whole)",
                    link.tool
                );
                self.note(id, what);
                return picture;
            }
            _ => return picture,
        };
        if !CUT.contains(&self.graph.tool(id).kind.as_str()) {
            self.note(id, "a mask on what it does (done everywhere)");
            return picture;
        }
        let inverted = self.fixed(id, "ApplyMaskInverted", 0.0) != 0.0;
        self.cut_to(id, picture, port.tool, inverted)
    }

    /// `picture` of `id` cut to what the tool `mask` gives, a mask or the
    /// alpha of a picture; or to all but that, where `inverted`.
    pub(super) fn cut_to(&mut self, id: Id, picture: Picture, mask: Id, inverted: bool) -> Picture {
        let mask = self.past_routers(mask);
        if !self.graph.tool(mask).off
            && let Some((matte, inside_out)) = self.picture_mask(mask, picture.size)
        {
            return self.matted_with(id, picture, matte, inverted != inside_out);
        }
        let Some(mut masks) = self.masks(mask) else {
            return picture;
        };
        if inverted {
            match masks.as_mut_slice() {
                [only] => only.inverted = !only.inverted,
                _ => self.note(id, "a mask of several turned inside out (used as it is)"),
            }
        }
        match masks.as_slice() {
            [] => picture,
            [line] if line.is_line => self.matted(id, picture, line),
            _ => self.cut(id, picture, &masks),
        }
    }

    /// The tool a wire to `id` comes from, past those that only pass it on.
    pub(super) fn past_routers(&mut self, id: Id) -> Id {
        let mut at = id;
        for _ in 0..MAX_MASKS {
            if self.graph.tool(at).kind != "PipeRouter" {
                break;
            }
            match self.read(at, "Input", Wants::Other) {
                Source::Tool(port) => at = port.tool,
                _ => break,
            }
        }
        at
    }

    /// The masks `id` is made of, the first applied first; `None` when one
    /// has no outline, which is noted.
    fn masks(&mut self, id: Id) -> Option<Vec<Cut>> {
        let mut chain = Vec::new();
        let mut at = id;
        loop {
            if chain.contains(&at) || chain.len() >= MAX_MASKS {
                self.note(at, "masks wired in a circle, or too many (left out)");
                break;
            }
            chain.push(at);
            match self.read(at, "EffectMask", Wants::Other) {
                Source::Tool(port) => at = self.past_routers(port.tool),
                _ => break,
            }
        }
        let mut masks: Vec<Cut> = Vec::new();
        for id in chain.into_iter().rev() {
            let tool = self.graph.tool(id);
            let kind = tool.kind.as_str();
            if tool.off {
                self.asked.remove(&id);
                continue;
            }
            if !OUTLINES.contains(&kind) || kind == "TriangleMask" && !self.has_corners(id) {
                self.note(id, format!("a `{kind}` as a mask (drawn whole)"));
                self.asked.remove(&id);
                return None;
            }
            let mode = match self.choice(id, "PaintMode").as_deref().unwrap_or("Merge") {
                _ if masks.is_empty() => ADD,
                "Merge" | "Add" | "Maximum" => ADD,
                "Subtract" => SUBTRACT,
                "Minimum" | "Multiply" => INTERSECT,
                // Turns those before it inside out where it is.
                "Invert" => DIFFERENCE,
                other => {
                    self.note(
                        id,
                        format!("the paint mode `{other}` (added to the others)"),
                    );
                    ADD
                }
            };
            let inverted = self.fixed(id, "Invert", 0.0) != 0.0;
            if inverted && !masks.is_empty() {
                self.note(
                    id,
                    "`Invert` over another mask (it alone is turned inside out)",
                );
            }
            // The size a mask is drawn at is that of what it cuts.
            self.seen(
                id,
                &[
                    "MaskWidth",
                    "MaskHeight",
                    "UseFrameFormatSettings",
                    "ClippingMode",
                ],
            );
            masks.push(Cut {
                id,
                mode,
                inverted,
                is_line: self.fixed(id, "Solid", 1.0) == 0.0,
            });
        }
        // An outline whose ends are apart has no inside.
        if let [only] = masks.as_mut_slice()
            && !only.is_line
            && self.is_stroke(only.id)
        {
            only.is_line = true;
        }
        if masks.len() > 1 && masks.iter().any(|mask| mask.is_line) {
            self.note(id, "a mask that is a line among others (drawn whole)");
            return None;
        }
        Some(masks)
    }

    /// Whether the file states every corner of the triangle `id`: where one
    /// is that it does not state is not known.
    fn has_corners(&self, id: Id) -> bool {
        CORNERS
            .iter()
            .all(|corner| self.graph.input(id, corner).is_some())
    }

    /// Whether the mask `id` is drawn by hand from one end to another, with
    /// a line along it.
    fn is_stroke(&mut self, id: Id) -> bool {
        self.graph.tool(id).kind == "PolylineMask"
            && self.graph.input(id, "BorderWidth").is_some()
            && self
                .lines(id, "Polyline")
                .is_some_and(|lines| !lines.closed())
    }

    /// How far the edge of the mask `id` fades in a picture `width` px wide,
    /// as the model's feather and blurriness; `None` where it is hard. The
    /// file blurs the mask by a size in widths of the picture.
    fn softness(&mut self, id: Id, width: f64) -> Option<Channel> {
        let soft = self.number(id, "SoftEdge", 0.0);
        if soft.still().is_some_and(|soft| soft <= 0.0) {
            self.seen(id, &["Filter", "Passes"]);
            return None;
        }
        self.filtered(id);
        Some(softened(&soft, width))
    }

    /// `picture` with `masks` on its layer.
    fn cut(&mut self, id: Id, picture: Picture, masks: &[Cut]) -> Picture {
        let size = picture.size;
        let mut blur = None;
        for mask in masks {
            blur = self.shutter(mask.id).or(blur);
        }
        let picture = match blur.is_some() && picture.layers.iter().any(moves) {
            true => self.unblurred(id, picture, blur),
            false => picture,
        };
        let mut picture = self.outlined(id, picture, |lowering, single| {
            let unit = single.unit.unwrap_or([1.0; 2]);
            let mut atoms = Vec::new();
            for (at, mask) in masks.iter().enumerate() {
                lowering.unless(mask.id, &[("WritePosition", 0.0), ("WriteLength", 1.0)]);
                // Only a line has ends and corners of its own.
                lowering.seen(mask.id, &["CapStyle", "JoinStyle"]);
                let Some(outline) = lowering.mask_outline(mask.id, size, |[x, y]| {
                    [
                        (x - single.origin[0]) / unit[0],
                        (y - single.origin[1]) / unit[1],
                    ]
                }) else {
                    continue;
                };
                let level = lowering.number(mask.id, "Level", 1.0);
                let level = lowering.stream(&[&level], Kind::Numbers, number);
                let mut atom = atom(at, mask.mode, mask.inverted, outline);
                atom.children
                    .push(lowering.driven(mask.id, "Level", "ADBE Mask Opacity", level));
                let border = lowering.number(mask.id, "BorderWidth", 0.0);
                if border.still() != Some(0.0) {
                    lowering.note(mask.id, BORDER_GUESSED);
                    let grown = border.scaled(size[0] / 2.0, 0.0);
                    let grown = lowering.stream(&[&grown], Kind::Numbers, number);
                    atom.children
                        .push(Property::new("ADBE Mask Offset", grown).into());
                }
                if let Some(feather) = lowering.softness(mask.id, size[0]) {
                    let feather = lowering.stream(&[&feather], Kind::Numbers, |v| {
                        let fade = v.first().copied().unwrap_or_default().max(0.0);
                        Kept::Vector2([fade, fade])
                    });
                    atom.children
                        .push(Property::new("ADBE Mask Feather", feather).into());
                }
                atom.name = Some(lowering.graph.tool(mask.id).name.clone());
                atoms.push(atom.into());
            }
            atoms
        });
        if let Some(blur) = blur
            && let Some(layer) = picture.layers.first_mut()
            && moves_in(group_of(layer, groups::MASKS))
        {
            self.blur_motion(&mut picture.layers, blur);
        }
        picture
    }

    /// `picture` as one layer that has not moved, with the masks `make`
    /// gives for it.
    pub(super) fn outlined(
        &mut self,
        id: Id,
        picture: Picture,
        make: impl FnOnce(&mut Self, Single) -> Vec<Child>,
    ) -> Picture {
        let masked = picture.layers.first().is_some_and(|layer| {
            layer
                .properties
                .children
                .iter()
                .any(|child| matches!(child, Child::Group(g) if g.match_name == groups::MASKS))
        });
        let blurred = picture.layers.first().is_some_and(is_blurred);
        let picture = match masked || blurred {
            true => Picture {
                single: None,
                ..picture
            },
            false => picture,
        };
        let mut picture = self.whole(id, picture, true);
        let Some(single) = picture.single else {
            return picture;
        };
        let atoms = make(self, single);
        if let Some(layer) = picture.layers.first_mut()
            && !atoms.is_empty()
        {
            group_of(layer, groups::MASKS).children = atoms;
        }
        picture
    }

    /// The outline of the mask `id` in a picture of `size`, each of its
    /// points put into the layer's own space by `into`.
    fn mask_outline(
        &mut self,
        id: Id,
        size: [f64; 2],
        into: impl Fn([f64; 2]) -> [f64; 2],
    ) -> Option<Property> {
        if self.graph.tool(id).kind == "TriangleMask" {
            return Some(self.triangle(id, size, into));
        }
        let [cx, cy] = self.mask_center(id, size);
        // From a point about the mask's middle, y up, to the layer's space.
        let placed = |vertices: Vec<Vertex>, turn: f64, x: f64, y: f64| {
            let (sin, cos) = turn.to_radians().sin_cos();
            let middle = [x * size[0], (1.0 - y) * size[1]];
            let put = |[x, y]: [f64; 2]| {
                into([
                    middle[0] + x * cos - y * sin,
                    middle[1] - (x * sin + y * cos),
                ])
            };
            let vertices = vertices
                .into_iter()
                .map(|vertex| {
                    let point = put(vertex.point);
                    // A handle is where it ends, less its point.
                    let handle = |by: [f64; 2]| {
                        let end = put([vertex.point[0] + by[0], vertex.point[1] + by[1]]);
                        [end[0] - point[0], end[1] - point[1]]
                    };
                    Vertex {
                        point,
                        in_tangent: handle(vertex.in_tangent),
                        out_tangent: handle(vertex.out_tangent),
                    }
                })
                .collect();
            Kept::Path(Path {
                closed: true,
                vertices,
            })
        };
        let kind_of = |straight: bool| match straight {
            true => Kind::Straight,
            false => Kind::Bent,
        };
        let value = match self.graph.tool(id).kind.as_str() {
            "PolylineMask" => {
                let lines = self.mask_lines(id)?;
                let scale = self.number(id, "Size", 1.0);
                let turn = self.number(id, "ZRotation", 0.0);
                let straight = turn.still().is_some()
                    && (scale.still().is_some() || lines.at.still().is_some());
                self.stream(
                    &[&lines.at, &scale, &turn, &cx, &cy],
                    kind_of(straight),
                    |v| {
                        let mut vertices = lines.between(v[0], v[1]);
                        for vertex in &mut vertices {
                            for point in [
                                &mut vertex.point,
                                &mut vertex.in_tangent,
                                &mut vertex.out_tangent,
                            ] {
                                *point = [point[0] * size[0], point[1] * size[1]];
                            }
                        }
                        placed(vertices, v[2], v[3], v[4])
                    },
                )
            }
            kind => {
                let [w, h] = self.mask_sides(id, size);
                let turn = self.number(id, "Angle", 0.0);
                let is_round = kind == "EllipseMask";
                let corner = match is_round {
                    true => Channel::Still(0.0),
                    false => self.number(id, "CornerRadius", 0.0),
                };
                let straight = turn.still().is_some() && corner.still() == Some(0.0);
                self.stream(
                    &[&w, &h, &corner, &turn, &cx, &cy],
                    kind_of(straight),
                    |v| {
                        let vertices = match is_round {
                            true => ellipse(v[0], v[1]),
                            false => {
                                let most = v[0].min(v[1]) / 2.0;
                                rounded(v[0], v[1], v[2].clamp(0.0, 1.0) * most)
                            }
                        };
                        placed(vertices, v[3], v[4], v[5])
                    },
                )
            }
        };
        Some(Property::new("ADBE Mask Shape", value))
    }

    /// The outline of the triangle `id`, as [`Self::mask_outline`].
    fn triangle(
        &mut self,
        id: Id,
        size: [f64; 2],
        into: impl Fn([f64; 2]) -> [f64; 2],
    ) -> Property {
        let sides = CORNERS.map(|corner| {
            let spot = self.spot(id, corner, [0.5, 0.5]);
            self.sides_of(spot, size)
        });
        let channels: Vec<&Channel> = sides.iter().flatten().collect();
        let value = self.stream(&channels, Kind::Straight, |v| {
            let corner = |at: &[f64]| Vertex {
                point: into([at[0] * size[0], (1.0 - at[1]) * size[1]]),
                in_tangent: [0.0; 2],
                out_tangent: [0.0; 2],
            };
            Kept::Path(Path {
                closed: true,
                vertices: v.chunks_exact(2).map(corner).collect(),
            })
        });
        Property::new("ADBE Mask Shape", value)
    }

    /// The width and height of the mask `id` in px of a picture of `size`:
    /// a rectangle's height is a share of the height, an ellipse's of the
    /// width.
    fn mask_sides(&mut self, id: Id, size: [f64; 2]) -> [Channel; 2] {
        let up = match self.graph.tool(id).kind.as_str() {
            "EllipseMask" => size[0],
            _ => size[1],
        };
        [("Width", size[0]), ("Height", up)]
            .map(|(name, side)| self.number(id, name, 0.5).scaled(side, 0.0))
    }

    /// The middle of the mask `id`, in fractions of a picture of `size`.
    fn mask_center(&mut self, id: Id, size: [f64; 2]) -> [Channel; 2] {
        let spot = self.spot(id, "Center", [0.5, 0.5]);
        self.sides_of(spot, size)
    }

    /// The outline of the mask `id` drawn by hand.
    fn mask_lines(&mut self, id: Id) -> Option<Lines<'c>> {
        let lines = self.lines(id, "Polyline");
        // A second outline is where a soft edge would end.
        self.seen(id, &["Polyline2"]);
        if lines.is_none() {
            self.note(id, "an outline that is not in the file (drawn whole)");
        }
        lines
    }

    /// `picture` where the line of the mask `line` is drawn.
    fn matted(&mut self, id: Id, picture: Picture, line: &Cut) -> Picture {
        let size = picture.size;
        let width = size[0];
        let up = size[1] / width;
        let trimmed = self.trim(line.id);
        let outline = match self.graph.tool(line.id).kind.as_str() {
            "PolylineMask" => {
                let Some(lines) = self.mask_lines(line.id) else {
                    return picture;
                };
                let scale = self.number(line.id, "Size", 1.0);
                self.drawn_by_hand(&lines, &scale, size)
            }
            kind => {
                let is_round = kind == "EllipseMask";
                let [w, h] = self
                    .mask_sides(line.id, size)
                    .map(|side| side.scaled(1.0 / width, 0.0));
                match is_round {
                    true => self.oval([&w, &h], width, trimmed.is_some()),
                    false => {
                        let corner = self.number(line.id, "CornerRadius", 0.0);
                        self.rectangle([&w, &h], &corner, width, trimmed.is_some())
                    }
                }
            }
        };
        let [x, y] = self.mask_center(line.id, size);
        let (x, y) = (x.scaled(1.0, -0.5), y.scaled(up, -up / 2.0));
        let turn = match self.graph.tool(line.id).kind.as_str() {
            "PolylineMask" => "ZRotation",
            _ => "Angle",
        };
        let drawn = self.painted(
            line.id,
            Drawn {
                outline,
                trimmed,
                solid: false,
            },
            [&x, &y],
            turn,
            width,
        );
        let span = self.span();
        let mut matte = self.drawn(line.id, size, span, vec![drawn]);
        if let Some(soft) = self.softness(line.id, width) {
            let blur = self.blur(&soft, 1.0);
            affect(&mut matte, blur);
        }
        self.unless(line.id, &[("Level", 1.0)]);
        if let Some(blur) = self.shutter(line.id)
            && matte.layers.iter().any(moves)
        {
            self.blur_motion(&mut matte.layers, blur);
        }
        self.matted_with(id, picture, matte, line.inverted)
    }

    /// `picture` where `matte`, one layer, is opaque; or where it is not,
    /// where `inverted`.
    pub(super) fn matted_with(
        &mut self,
        id: Id,
        picture: Picture,
        mut matte: Picture,
        inverted: bool,
    ) -> Picture {
        let mut picture = self.whole(id, picture, false);
        if let (Some(layer), Some(mut matte)) = (picture.layers.first_mut(), matte.layers.pop()) {
            // A matte is no picture of its own.
            matte.switches.enabled = false;
            layer.matte_layer = Some(matte.id);
            layer.track_matte = match inverted {
                true => TrackMatte::AlphaInverted,
                false => TrackMatte::Alpha,
            };
            picture.layers.insert(0, matte);
        }
        // What comes next moves both, or neither.
        picture.single = None;
        picture
    }
}

/// The `at`th mask of a layer, along `outline`, combined by `mode` with
/// those before it.
pub(super) fn atom(at: usize, mode: u32, inverted: bool, outline: Property) -> Group {
    let mut atom = Group::new("ADBE Mask Atom", vec![outline.into()]);
    atom.mask = Some(MaskSettings {
        inverted,
        motion_blur: 0,
        linear_falloff: false,
        mode,
        id: at as u32 + 1,
    });
    atom
}

/// What of a border around a filled mask is a choice of ours.
const BORDER_GUESSED: &str = "how far its border grows a mask that is filled, which no original \
                              confirms (half its width, as that of a line does)";

/// One mask of several.
struct Cut {
    id: Id,
    /// How it combines with those before it.
    mode: u32,
    inverted: bool,
    /// It is the line along its outline, not what is in it.
    is_line: bool,
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/mask.rs"]
mod tests;
