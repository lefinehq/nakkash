//! Motion blur ([D408]). Each tool of a file blurs its own motion or does
//! not, while a layer of a scene blurs all of it, what it hangs from
//! included. So motions that are blurred and ones that are not are kept
//! apart, by a composition between them.
//!
//! [D408]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D408-each-tool-of-a-composition-of-nodes-blurs-its-own-motion.md

use super::{Lowering, Picture};
use crate::layered::groups;
use crate::model::{Child, Group, Layer, MotionBlur, Stream, Value};
use crate::nodes::graph::Id;

/// How long a shutter is open that the file leaves out, in degrees.
const ANGLE: f64 = 180.0;
/// How long a scene's may be.
const WIDEST: f64 = 720.0;
/// The quality the file leaves out: how many moments lie to a side.
const QUALITY: f64 = 2.0;
/// The moments a scene's frame may take.
const MOMENTS: [f64; 2] = [2.0, 64.0];

/// The settings of a motion blur.
const SETTINGS: [&str; 4] = ["Quality", "ShutterAngle", "CenterBias", "SampleSpread"];

/// The properties that change how a layer looks, and move nothing of it.
const STILL: [&str; 4] = [
    "ADBE Mask Opacity",
    "ADBE Opacity",
    "ADBE Text Document",
    "ADBE Vector Group Opacity",
];

impl Lowering<'_> {
    /// How the tool `id` blurs its motion, when it does.
    pub(super) fn shutter(&mut self, id: Id) -> Option<MotionBlur> {
        let on = self.number(id, "MotionBlur", 0.0);
        if on.still() == Some(0.0) {
            // What a blur would be that is switched off.
            self.seen(id, &SETTINGS);
            return None;
        }
        if on.still().is_none() {
            self.note(id, "motion blur that is switched on and off (on all along)");
        }
        if self.graph.input(id, "ShutterAngle").is_none() {
            self.stated_once(ANGLE_GUESSED);
        }
        let angle = self.fixed(id, "ShutterAngle", ANGLE).clamp(0.0, WIDEST);
        let quality = self.fixed(id, "Quality", QUALITY);
        self.unless(id, &[("CenterBias", 0.0), ("SampleSpread", 1.0)]);
        (angle > 0.0).then(|| MotionBlur {
            on: true,
            angle,
            // It opens as long before the frame as it closes after it.
            phase: -angle / 2.0,
            samples: (quality * 2.0).round().clamp(MOMENTS[0], MOMENTS[1]) as u32,
        })
    }

    /// `picture`, which a tool is about to move with the blur `blur`, or with
    /// none: as a layer of its own where what moves in it already is not
    /// blurred alike.
    pub(super) fn unblurred(
        &mut self,
        id: Id,
        picture: Picture,
        blur: Option<MotionBlur>,
    ) -> Picture {
        let alike = match blur {
            None => picture
                .layers
                .iter()
                .all(|layer| !self.blurs.contains_key(&layer.id)),
            // Several layers are blurred as the one picture they are.
            Some(_) => {
                picture.single.is_some()
                    && picture
                        .layers
                        .iter()
                        .all(|layer| !moves(layer) || self.blurs.get(&layer.id) == blur.as_ref())
            }
        };
        if alike || picture.layers.is_empty() {
            return picture;
        }
        let apart = Picture {
            single: None,
            ..picture
        };
        self.whole(id, apart, false)
    }

    /// Blurs the motion of `layers`, one and the nulls it hangs from.
    pub(super) fn blur_motion(&mut self, layers: &mut [Layer], blur: MotionBlur) {
        for layer in layers {
            layer.switches.motion_blur = !layer.switches.null;
            self.blurs.insert(layer.id, blur);
        }
    }

    /// The shutter of a composition of `layers`: that of those which are
    /// blurred, the longest where they differ.
    pub(super) fn shutter_of(&mut self, layers: &[Layer]) -> MotionBlur {
        let mut found: Option<MotionBlur> = None;
        let mut several = false;
        for blur in layers.iter().filter_map(|layer| self.blurs.get(&layer.id)) {
            several |= found.is_some_and(|found| found.angle != blur.angle);
            found = match found {
                Some(found) if found.angle >= blur.angle => Some(MotionBlur {
                    samples: found.samples.max(blur.samples),
                    ..found
                }),
                _ => Some(*blur),
            };
        }
        if several {
            self.note(
                None,
                "motion blurs of several lengths in one picture (the longest)",
            );
        }
        found.unwrap_or_default()
    }
}

/// Whether anything of `layer` moves by itself.
pub(super) fn moves(layer: &Layer) -> bool {
    layer.properties.children.iter().any(|child| match child {
        // An effect draws the frame it is at, whatever moves.
        Child::Group(group) => group.match_name != groups::EFFECTS && moves_in(group),
        Child::Property(_) => false,
    })
}

/// Whether anything in `group` moves.
pub(super) fn moves_in(group: &Group) -> bool {
    group.properties().any(|property| {
        let Stream::Animated(keys) = &property.value else {
            return false;
        };
        let painted = |value: &Value| matches!(value, Value::Color(_));
        !STILL.contains(&property.match_name.as_str())
            && keys.first().is_some_and(|key| !painted(&key.value))
    })
}

/// What of a motion blur is a choice of ours.
const ANGLE_GUESSED: &str = "how long the shutter of its motion blur is open, which the file does \
                             not state (taken as half a frame)";

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/motion.rs"]
mod tests;
