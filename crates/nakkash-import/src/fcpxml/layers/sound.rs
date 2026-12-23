//! What a clip plays, as a layer of sound, and how loud.

use super::flow::Flow;
use super::join::Joins;
use super::stream::{self, Clock};
use super::{Lowering, Part, Place, Stage};
use crate::fcpxml::model::{Clip, Content};
use crate::layered::groups;
use crate::model::{Group, Keyframe, Layer, LayerKind, Property, Stream, Value};
use crate::timeline::{Fades, decibels, doubled, every_frame, straight};

impl<'p> Lowering<'p> {
    /// Plays the sound of `clip`, which plays at `place` by the clock
    /// `flow`, on `stage`.
    pub(super) fn sound(
        &mut self,
        stage: &mut Stage<'p>,
        place: &Place<'p>,
        clip: &'p Clip,
        flow: &Flow,
    ) {
        let (item, flow) = match &clip.content {
            Content::Asset { id } => {
                let Some(asset) = self.project.assets.get(id).filter(|asset| asset.sound) else {
                    return;
                };
                let first = asset.start;
                let flow = flow.clone().read(|shows| shows - first);
                (self.file(id, [0; 2]), flow)
            }
            Content::Compound { id } => {
                let Ok(shown) = self.nested(stage, id) else {
                    return;
                };
                let flow = self.of_sequence(shown, place, flow);
                (self.part(shown, Part::Sound(0)), flow)
            }
            Content::Multicam { id, sound, .. } => {
                let Ok(shown) = self.nested(stage, id) else {
                    return;
                };
                let angle = sound.as_deref().and_then(|angle| self.angle(shown, angle));
                let Some(angle) = angle else {
                    return;
                };
                let flow = self.of_sequence(shown, place, flow);
                (self.part(shown, Part::Sound(angle)), flow)
            }
            Content::Joined { clips } if clips.iter().any(sounds) => {
                let (item, first) = self.joined(stage, place, clips, true);
                (item, flow.clone().read(|shows| shows - first))
            }
            _ => return,
        };
        let mut layer = Layer::new(
            self.numbers.next(),
            &place.clip.name,
            LayerKind::Av,
            place.plays(),
        );
        layer.source = Some(item);
        layer.switches.enabled = place.clip.enabled;
        layer.switches.audio = place.clip.enabled;
        flow.drive(&mut layer);
        self.volume(stage, &mut layer, place, clip);
        stage.layers.push((place.lanes.clone(), layer));
    }

    /// Sets how loud `layer` plays the sound of the clip at `place`.
    pub(super) fn volume(
        &mut self,
        stage: &Stage<'p>,
        layer: &mut Layer,
        place: &Place<'p>,
        clip: &'p Clip,
    ) {
        // Of a joined clip that plays as the one in it, only the outer has
        // a level.
        debug_assert!(std::ptr::eq(place.clip, clip) || clip.volume.is_none());
        let clock = Clock {
            at: place.span.start,
            shows: place.start,
        };
        let span = place.plays();
        // Its own fades are at the edges of the clip, or of a sound cut
        // apart from it, whatever a transition adds.
        let heard = Place {
            span: place.clip.heard.map_or(place.span, |own| place.heard(own)),
            at: String::new(),
            lanes: Vec::new(),
            ..*place
        };
        let level = place.clip.volume.as_ref();
        let fades = level.map_or_else(Fades::default, |level| self.fades(stage, &heard, level));
        let joins = Joins::heard(place);
        let own = level.map_or(Stream::Static(Value::Number(0.0)), |level| {
            let quietest = |level: f64| level.max(crate::timeline::SILENCE);
            stream::numbers(&level.value, clock, quietest)
        });
        let levels = if fades == Fades::default() && joins == Fades::default() {
            if own == Stream::Static(Value::Number(0.0)) {
                return;
            }
            // Two keys of a level are straight in decibels, as it is.
            doubled(own)
        } else {
            let loud = factors(own, stage.rate, &mut self.frames);
            let loud = fades.swell(loud, span, stage.rate, &mut self.frames);
            decibels(joins.swell(loud, span, stage.rate, &mut self.frames))
        };
        layer.properties.children.push(
            Group::new(
                groups::AUDIO,
                vec![Property::new("ADBE Audio Levels", levels).into()],
            )
            .into(),
        );
    }
}

/// `level`, in decibels, as factors: keyed at every frame where it changes,
/// since what is straight in the one is not in the other.
fn factors(level: Stream, rate: f64, frames: &mut usize) -> Stream {
    let factor = |value: &Value| match value {
        Value::Number(level) => 10_f64.powf(level / 20.0),
        _ => 1.0,
    };
    let ends = match &level {
        Stream::Static(value) => return Stream::Static(Value::Number(factor(value))),
        Stream::Animated(keys) => keys.first().zip(keys.last()),
    };
    let Some((first, last)) = ends else {
        return Stream::Static(Value::Number(1.0));
    };
    let keys: Vec<Keyframe> = every_frame(first.time, last.time, rate, frames)
        .into_iter()
        .map(|time| straight(time, Value::Number(factor(&level.value_at(time)))))
        .collect();
    Stream::Animated(keys)
}

/// Whether anything in or on `clip` may play a sound.
fn sounds(clip: &Clip) -> bool {
    let inner = match &clip.content {
        Content::Gap | Content::Title { .. } | Content::Generator(_) => false,
        _ => clip.sound,
    };
    inner || clip.connected.iter().any(sounds)
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/sound.rs"]
mod tests;
