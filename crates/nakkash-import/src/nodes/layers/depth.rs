//! Texts that stand in space: turned about an axis in the picture, moved
//! towards the eye or away from it, whole or letter by letter ([D456]). Such
//! a text is a layer in space of a composition of its own, seen by a camera
//! as far from it as the file's perspective says.
//!
//! [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md

use super::Lowering;
use super::{Picture, transform_of};
use crate::channel::{Channel, Kind};
use crate::layered::groups;
use crate::model::{Child, Group, LayerKind, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// How far the eye is from a text without perspective, in widths of the
/// picture: so far that depth changes nothing.
const FAR: f64 = 1000.0;
/// What moves or turns a whole text in depth.
const WHOLE: [&str; 3] = ["CenterZ", "AngleX", "AngleY"];
/// What turns its letters.
const LETTERS: [&str; 6] = [
    "CharacterAngleX",
    "CharacterAngleY",
    "WordAngleX",
    "WordAngleY",
    "LineAngleX",
    "LineAngleY",
];
/// What moves or turns the letters as one shading element has them.
const ELEMENT: [&str; 3] = ["OffsetZ", "AngleX", "AngleY"];

impl Lowering<'_> {
    /// Whether the shading element `element` of the text `id` leaves the
    /// plane of the picture.
    pub(super) fn is_deep(&mut self, id: Id, element: usize) -> bool {
        let mut inputs: Vec<(Id, String)> =
            WHOLE.iter().map(|name| (id, (*name).to_owned())).collect();
        for tool in self.followers(id).into_iter().chain([id]) {
            inputs.extend(LETTERS.iter().map(|name| (tool, (*name).to_owned())));
            inputs.extend(
                ELEMENT
                    .iter()
                    .map(|name| (tool, format!("{name}{element}"))),
            );
        }
        inputs.iter().any(|(tool, name)| {
            self.graph.input(*tool, name).is_some()
                && self.number(*tool, name, 0.0).still() != Some(0.0)
        })
    }

    /// `picture`, layers in space of the text `id`, as its eye sees it: from
    /// as many widths of the picture away as its perspective goes into one,
    /// straight before the middle.
    pub(super) fn before_eye(&mut self, id: Id, picture: Picture) -> Picture {
        let [width, _] = picture.size;
        let perspective = self.fixed(id, "Perspective", 1.0);
        let away = match perspective > 1.0 / FAR {
            true => width / perspective,
            false => width * FAR,
        };
        // The eye comes nearer as the text does.
        let depth = self.number(id, "CenterZ", 0.0).scaled(-width, -away);
        self.seen_from(id, picture, away, &depth)
    }

    /// `picture`, layers in space, as a camera straight before its middle
    /// sees it, `depth` behind the picture's plane: one that shows what is
    /// `away` px off as large as it is.
    fn seen_from(&mut self, id: Id, mut picture: Picture, away: f64, depth: &Channel) -> Picture {
        for layer in &mut picture.layers {
            layer.switches.three_d = true;
        }
        let [width, height] = picture.size;
        // Only its depth moves, so that eases as the file's keys do.
        let depth = self.stream(&[depth], Kind::Numbers, |v| Kept::Number(v[0]));
        let side = |side: f64| Stream::Static(Kept::Number(side / 2.0));
        let sides = [side(width), side(height), depth];
        let middle = [width / 2.0, height / 2.0, -away];
        let mut whole = Property::new("ADBE Position", Stream::Static(Kept::Vector3(middle)));
        whole.separated = true;
        whole.hidden = true;
        let mut at = Group::new(groups::TRANSFORM, vec![whole.into()]);
        for (name, value) in ["ADBE Position_0", "ADBE Position_1", "ADBE Position_2"]
            .into_iter()
            .zip(sides)
        {
            at.children.push(Property::new(name, value).into());
        }
        let zoom = Property::new("ADBE Camera Zoom", Stream::Static(Kept::Number(away)));
        let span = self.span();
        let mut eye = self.layer("Camera", LayerKind::Camera, span);
        let options = Group::new("ADBE Camera Options Group", vec![zoom.into()]);
        eye.properties.children = vec![at.into(), options.into()];
        picture.layers.push(eye);
        picture.single = None;
        self.whole(id, picture, false)
    }

    /// The picture of `id` as a plane that turns in space: about the axis
    /// towards the eye, then the one up, then the one across, all through
    /// its pivot, seen from `ZMove` times as far as `Perspective` widths of
    /// the picture ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    pub(super) fn spun(&mut self, id: Id) -> Option<Picture> {
        self.unless(id, &[("XMove", 0.0), ("YMove", 0.0)]);
        self.seen(id, &["AlphaMode"]);
        let picture = self.taken(id)?;
        let [width, height] = picture.size;
        let mut picture = self.single(id, picture);
        let (origin, unit) = match picture.single {
            Some(single) => (single.origin, single.unit.unwrap_or([1.0; 2])),
            None => ([0.0; 2], [1.0; 2]),
        };
        let turns = [
            ("ADBE Rotate X", "XRotation", 1.0),
            ("ADBE Rotate Y", "YRotation", -1.0),
            ("ADBE Rotate Z", "ZRotation", -1.0),
        ];
        let [x, y, z] = ["XPivot", "YPivot", "ZPivot"].map(|name| self.number(id, name, 0.0));
        let pivot = [
            x.scaled(width / unit[0], (width / 2.0 - origin[0]) / unit[0]),
            y.scaled(-width / unit[1], (height / 2.0 - origin[1]) / unit[1]),
            // In shares of the height, as the side down is ([D507]).
            z.scaled(-width / unit[1], 0.0),
        ];
        let pivot = self.stream(&pivot.each_ref(), Kind::Straight, |v| {
            Kept::Vector3([v[0], v[1], v[2]])
        });
        let middle = Kept::Vector3([width / 2.0, height / 2.0, 0.0]);
        let mut stands = vec![
            Property::new("ADBE Anchor Point", pivot).into(),
            Property::new("ADBE Position", Stream::Static(middle)).into(),
        ];
        for (name, input, way) in turns {
            let turn = self.number(id, input, 0.0).scaled(way, 0.0);
            let turn = self.stream(&[&turn], Kind::Numbers, |v| Kept::Number(v[0]));
            stands.push(Property::new(name, turn).into());
        }
        if let Some(layer) = picture.layers.first_mut() {
            transform_of(layer).children = stands;
        }
        let away = width * self.fixed(id, "Perspective", 1.0).clamp(1.0 / FAR, FAR);
        let depth = self.number(id, "ZMove", 1.0).scaled(-away, 0.0);
        let picture = self.seen_from(id, picture, away, &depth);
        Some(self.where_masked(id, picture))
    }

    /// How the text `id` is turned: about the axis across, then the one up,
    /// then the one towards the eye. A layer turns the other way round, so
    /// what turns about several is the three angles that stand it alike.
    pub(super) fn in_space(&mut self, id: Id) -> Vec<Child> {
        const NAMES: [&str; 3] = ["ADBE Rotate X", "ADBE Rotate Y", "ADBE Rotate Z"];
        // The file turns the other way about the first and the last.
        let [x, y, z] = ["AngleX", "AngleY", "AngleZ"].map(|name| self.number(id, name, 0.0));
        let angles = [x.scaled(-1.0, 0.0), y, z.scaled(-1.0, 0.0)];
        let mut found = Vec::new();
        for (axis, turn) in self.stood(&angles).into_iter().enumerate() {
            let Some(turn) = turn else { continue };
            let name = NAMES[axis];
            found.push(match axis {
                2 => self.driven(id, "AngleZ", name, turn),
                _ => Property::new(name, turn).into(),
            });
        }
        found
    }

    /// Whether the text `id` leaves the picture's plane, or turns out of it.
    pub(super) fn stands_in_space(&mut self, id: Id) -> bool {
        ["AngleX", "AngleY", "CenterZ"]
            .iter()
            .any(|name| self.number(id, name, 0.0).still() != Some(0.0))
    }

    /// The three angles of a layer or a letter that stand it as turning by
    /// `angles` about X first and Z last does; none for an axis it does not
    /// turn about.
    pub(super) fn stood(&mut self, angles: &[Channel; 3]) -> [Option<Stream>; 3] {
        let turning = |angle: &Channel| angle.still() != Some(0.0);
        let several = angles.iter().filter(|angle| turning(angle)).count() > 1;
        [0, 1, 2].map(|axis| match several {
            true => Some(self.stream(&angles.each_ref(), Kind::Bent, |v| {
                Kept::Number(stood([v[0], v[1], v[2]])[axis])
            })),
            false => turning(&angles[axis])
                .then(|| self.stream(&[&angles[axis]], Kind::Numbers, |v| Kept::Number(v[0]))),
        })
    }
}

/// The angles about X, Y and Z, in degrees, that turn a layer, which turns
/// about Z first and X last, as `angles` do about X first and Z last.
fn stood(angles: [f64; 3]) -> [f64; 3] {
    let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(|angle| libm::sincos(angle.to_radians()));
    // The turn's matrix by rows, of which these are needed.
    let first = [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx];
    let depth = [sz * sy * cx - cz * sx, cy * cx];
    let about_y = libm::asin(first[2].clamp(-1.0, 1.0));
    [
        libm::atan2(-depth[0], depth[1]),
        about_y,
        libm::atan2(-first[1], first[0]),
    ]
    .map(f64::to_degrees)
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/depth.rs"]
mod tests;
