//! What cuts a clip: the masks of its opacity, as its layer's masks, and a
//! crop, as a wipe from each side it takes something off.

use super::Lowering;
use super::stream::{self, Clock};
use crate::model::{Child, Group, MaskSettings, Property, Stream, Value};
use crate::prproj::model::{Component, Stream as Param, Value as Stored};
use crate::timeline::{doubled, property};

/// The effect that crops.
pub(super) const CROP: &str = "ADBE AECrop";

/// The sides a crop takes off, by the number of its parameter, and the
/// direction a wipe that starts at that side runs in, in degrees clockwise
/// from up.
const SIDES: [(u32, f64); 4] = [(1, 90.0), (2, 180.0), (3, 270.0), (4, 0.0)];
/// Whether what is left is scaled to fill the frame, and how soft its edges
/// are, in px.
const ZOOM: u32 = 5;
const EDGE: u32 = 6;

/// The numbers of a mask's parameters.
struct Masked {
    match_name: &'static str,
    outline: u32,
    feather: u32,
    opacity: u32,
    expansion: u32,
    inverted: u32,
    /// What moves, turns and scales it, with its value at rest.
    moved: &'static [(u32, f64)],
    /// How it combines with the masks above it, and what draws it: a path,
    /// or a picture the tool keeps.
    combined: Option<[u32; 2]>,
}

/// The two generations of masks.
const MASKS: [Masked; 2] = [
    Masked {
        match_name: "ADBE AEMask",
        outline: 6,
        feather: 7,
        opacity: 8,
        expansion: 9,
        inverted: 10,
        moved: &[],
        combined: None,
    },
    Masked {
        match_name: "ADBE AEMask2",
        outline: 7,
        feather: 14,
        opacity: 15,
        expansion: 16,
        inverted: 17,
        moved: &[(26, 100.0), (27, 100.0), (12, 0.0)],
        combined: Some([21, 22]),
    },
];

impl Lowering<'_> {
    /// The masks of `component` as a layer's, in fractions of it.
    pub(super) fn masks(&mut self, component: &Component, clock: Clock, at: &str) -> Vec<Child> {
        let masks: Vec<&Component> = component.masks.iter().filter(|mask| mask.enabled).collect();
        let mut made = Vec::new();
        for (index, mask) in masks.iter().enumerate() {
            let at = format!("{at}/{}/{}", component.match_name, mask.match_name);
            made.extend(self.mask(mask, index, clock, &at).map(Child::Group));
        }
        made
    }

    fn mask(&mut self, mask: &Component, index: usize, clock: Clock, at: &str) -> Option<Group> {
        let ids = MASKS.iter().find(|ids| ids.match_name == mask.match_name);
        let outline = ids.and_then(|ids| stream::outline(&mask.param(ids.outline)?.value, clock));
        let (Some(ids), Some(outline)) = (ids, outline) else {
            self.note(at, "a mask the reader does not know (left out)");
            return None;
        };
        let first = |id: u32| mask.param(id).and_then(|param| param.value.first());
        let number = |id: u32| match first(id) {
            Some(Stored::Number(n)) => Some(*n),
            Some(Stored::Choice(choice)) => Some(*choice as f64),
            _ => None,
        };
        let keyed = |id: u32| {
            mask.param(id)
                .is_some_and(|param| matches!(param.value, Param::Keyed(_)))
        };
        if ids
            .moved
            .iter()
            .any(|(id, rest)| keyed(*id) || number(*id).is_some_and(|n| n != *rest))
        {
            self.note(
                at,
                "a mask turned or scaled as a whole (its outline as drawn)",
            );
        }
        if let Some([combined, drawn]) = ids.combined {
            if number(combined).is_some_and(|mode| mode != 0.0) {
                self.note(
                    at,
                    "how a mask combines with those above it (added to them)",
                );
            }
            if number(drawn).is_some_and(|kind| kind != 0.0) {
                self.note(at, "a mask drawn as a picture (its outline in its place)");
            }
        }
        let mut children = vec![Child::Property(Property::new("ADBE Mask Shape", outline))];
        let scalar = |id: u32, factor: f64| {
            mask.param(id)
                .and_then(|param| stream::numbers(&param.value, factor, clock))
        };
        // A layer's mask is softened across and down apart.
        if let Some(feather) = scalar(ids.feather, 1.0) {
            children.push(Child::Property(Property::new(
                "ADBE Mask Feather",
                doubled(feather),
            )));
        }
        for (name, id, factor) in [
            ("ADBE Mask Opacity", ids.opacity, 0.01),
            ("ADBE Mask Offset", ids.expansion, 1.0),
        ] {
            children.extend(
                scalar(id, factor).map(|stream| Child::Property(Property::new(name, stream))),
            );
        }
        Some(Group {
            name: mask.name.clone(),
            mask: Some(MaskSettings {
                inverted: matches!(first(ids.inverted), Some(Stored::Switch(true))),
                motion_blur: 0,
                linear_falloff: false,
                mode: 1,
                id: u32::try_from(index).unwrap_or(u32::MAX).saturating_add(1),
            }),
            ..Group::new("ADBE Mask Atom", children)
        })
    }

    /// The crop `component` as a wipe from each side it takes something off.
    pub(super) fn crop(&mut self, component: &Component, clock: Clock, at: &str) -> Vec<Child> {
        let still = |id: u32| match component.param(id).map(|param| &param.value) {
            Some(Param::Still(Stored::Number(n))) => Some(*n),
            Some(Param::Still(Stored::Switch(on))) => Some(f64::from(u8::from(*on))),
            _ => None,
        };
        if component.param(ZOOM).is_some() && still(ZOOM) != Some(0.0) {
            self.note(at, "a crop that fills the frame again (left at its size)");
        }
        let edge = component
            .param(EDGE)
            .and_then(|param| stream::numbers(&param.value, 1.0, clock));
        SIDES
            .into_iter()
            .filter(|(side, _)| still(*side) != Some(0.0))
            .filter_map(|(side, angle)| {
                let taken = stream::numbers(&component.param(side)?.value, 1.0, clock)?;
                let mut children = vec![
                    Child::Property(Property::new("ADBE Linear Wipe-0001", taken)),
                    property("ADBE Linear Wipe-0002", Value::Number(angle)),
                ];
                let edge = edge.clone().unwrap_or(Stream::Static(Value::Number(0.0)));
                children.push(Child::Property(Property::new(
                    "ADBE Linear Wipe-0003",
                    edge,
                )));
                Some(Child::Group(Group {
                    name: component.name.clone(),
                    enabled: component.enabled,
                    ..Group::new("ADBE Linear Wipe", children)
                }))
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/layers/cut.rs"]
mod tests;
