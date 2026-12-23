//! The sound of a sequence: which layer plays each clip of it, how loud, and
//! its transitions as levels that rise and fall.

use std::collections::HashMap;

use super::stream::Clock;
use super::{Lowering, Part, Place, stream};
use crate::layered::groups;
use crate::model::{Child, Group, Layer, LayerKind, Property, Stream, Value};
use crate::prproj::model::{
    Clip, Sequence, Source as Shown, Stream as Param, Track, Value as Stored,
};
use crate::timeline::{Curve, Fades, decibels};

/// The components of a sound: how loud it is, and each of its channels.
const VOLUME: &str = "Internal Volume";
const CHANNELS: &str = "Internal Channel Volume";
/// What a level that changes nothing is stored as: 15 dB below the loudest,
/// and half of it in older files, whose first parameter is named [`OLDER`].
const UNITY: f64 = 0.177_827_939_391;
const OLDER_UNITY: f64 = 0.5;
const OLDER: &str = "Bypass";

/// The transitions of sound, by match name: how each rises and falls, and
/// what of it is not carried over.
const SWELLS: [(&str, Curve, Option<&str>); 4] = [
    ("Constant Gain", Curve::Even, None),
    ("Constant Power", Curve::Power, None),
    (
        "Exponential Fade",
        Curve::Power,
        Some("the curve of an exponential fade (one of constant power)"),
    ),
    (
        "Custom Fade",
        Curve::Power,
        Some("the curve of a custom fade (one of constant power)"),
    ),
];

impl<'p> Lowering<'p> {
    /// How each clip of the track of sound `track` comes in and goes out.
    pub(super) fn swells(&mut self, track: &Track, at: &str) -> Vec<Fades> {
        let mut fades = vec![Fades::default(); track.clips.len()];
        for transition in &track.transitions {
            let match_name = transition.match_name.as_str();
            let (out, into) = track.joined(transition);
            let known = SWELLS.iter().find(|(known, ..)| *known == match_name);
            let Some((_, curve, lost)) = known.filter(|_| out.is_some() || into.is_some()) else {
                self.note(
                    at,
                    format!("the transition of sound `{match_name}` (a cut in its place)"),
                );
                continue;
            };
            if let Some(lost) = lost {
                self.note(&format!("{at}/{match_name}"), *lost);
            }
            if let Some(into) = into {
                fades[into].comes_in(
                    [transition.start, transition.end],
                    transition.progress,
                    *curve,
                );
            }
            if let Some(out) = out {
                fades[out].goes_out(
                    [transition.start, transition.end],
                    transition.progress,
                    *curve,
                );
            }
        }
        fades
    }

    /// Sets how loud `layer`, of the clip of picture at `place`, plays the
    /// clip of its sound, if it does.
    pub(super) fn voice(&mut self, layer: &mut Layer, sound: Option<&'p Clip>, place: &Place<'p>) {
        if let Some(sound) = sound {
            let at = format!("{}/{}", place.sequence.name, sound.name);
            self.volume(
                layer,
                &Place {
                    clip: sound,
                    at,
                    fades: Fades::default(),
                    ..*place
                },
            );
        }
    }

    /// Sets how loud `layer` plays the sound of the clip at `place`, and
    /// notes what else changes that.
    pub(super) fn volume(&mut self, layer: &mut Layer, place: &Place<'_>) {
        let clip = place.clip;
        let clock = Clock {
            start: clip.start,
            in_point: clip.in_point,
            speed: clip.speed,
            backwards: clip.reversed,
        };
        let older = clip.components.iter().any(|component| {
            component.match_name.starts_with(VOLUME)
                && component.param(0).and_then(|param| param.name.as_deref()) == Some(OLDER)
        });
        let unity = if older { OLDER_UNITY } else { UNITY };
        let mut loud = Stream::Static(Value::Number(1.0));
        for component in clip.components.iter().filter(|component| component.enabled) {
            let name = component.match_name.as_str();
            let at = format!("{}/{name}", place.at);
            if name.starts_with(CHANNELS) {
                let even =
                    |value: &Stored| matches!(value, Stored::Number(n) if (n - unity).abs() < 1e-6);
                let levels = component.params.iter().skip(1);
                if levels
                    .into_iter()
                    .any(|param| !matches!(&param.value, Param::Still(value) if even(value)))
                {
                    self.note(&at, "channels at levels of their own (played alike)");
                }
                continue;
            }
            if !name.starts_with(VOLUME) {
                self.note(&at, "an effect on a sound (played without it)");
                continue;
            }
            if let Some(Param::Still(Stored::Number(mute))) =
                component.param(0).map(|param| &param.value)
                && *mute != 0.0
            {
                layer.switches.audio = false;
            }
            let Some(level) = component
                .param(1)
                .and_then(|param| stream::numbers(&param.value, 1.0 / unity, clock))
            else {
                continue;
            };
            loud = level;
        }
        let rate = place.sequence.frame_rate;
        let loud = place.fades.swell(loud, place.span, rate, &mut self.frames);
        if loud != Stream::Static(Value::Number(1.0)) {
            let levels = Property::new("ADBE Audio Levels", decibels(loud));
            layer
                .properties
                .children
                .push(Child::Group(Group::new(groups::AUDIO, vec![levels.into()])));
        }
    }

    /// The layer a clip of sound becomes, or `None` where the layer of its
    /// picture plays it, or nothing can.
    pub(super) fn sound(&mut self, place: &Place<'p>) -> Option<Layer> {
        let clip = place.clip;
        let source = match &clip.source {
            Shown::Media(id) if self.project.media.contains_key(id) => {
                self.footage(id, true, place)
            }
            Shown::Sequence(_) if self.voiced.contains(&std::ptr::from_ref(clip)) => return None,
            Shown::Sequence(id) => {
                let shown = self.nested(id, place)?;
                self.part(shown, Part::Sound)
            }
            Shown::Media(_) | Shown::Missing => return None,
        };
        let mut layer = Layer::new(self.numbers.next(), &clip.name, LayerKind::Av, place.span);
        layer.source = Some(source);
        layer.switches.enabled = clip.enabled;
        layer.switches.audio = clip.enabled;
        if let Some(remap) = self.timing(&mut layer, clip) {
            layer.properties.children.push(remap);
        }
        self.volume(&mut layer, place);
        Some(layer)
    }
}

/// For each clip of picture the `part` of `sequence` draws, the clip with
/// the sound of the sequence it shows, where it plays the same of it over
/// the same time: one layer can be both.
pub(super) fn voices<'p>(
    sequence: &'p Sequence,
    part: Part,
    swells: &[Vec<Fades>],
) -> HashMap<*const Clip, &'p Clip> {
    let place = |clip: &'p Clip| match &clip.source {
        Shown::Sequence(id) => Some((id.as_str(), clip.start.to_bits())),
        Shown::Media(_) | Shown::Missing => None,
    };
    let mut heard: HashMap<(&str, u64), Vec<&'p Clip>> = HashMap::new();
    let tracks = sequence.audio.iter().zip(swells);
    // A sound that fades does so by itself, for longer than its picture or
    // not as that does.
    for (clip, _) in tracks
        .filter(|(track, _)| !track.muted)
        .flat_map(|(track, swells)| track.clips.iter().zip(swells))
        .filter(|(clip, fades)| clip.enabled && **fades == Fades::default())
    {
        if let Some(place) = place(clip) {
            heard.entry(place).or_default().push(clip);
        }
    }
    let mut voices = HashMap::new();
    for (number, track) in sequence.video.iter().enumerate() {
        if track.muted || !part.shows(number) {
            continue;
        }
        // A picture that is off plays nothing.
        for clip in track.clips.iter().filter(|clip| clip.enabled) {
            let sounds = place(clip).and_then(|place| heard.get_mut(&place));
            // The last put in is the likeliest, and the only one looked at,
            // so no file can make the search long.
            if let Some(sound) =
                sounds.and_then(|sounds| sounds.pop_if(|sound| as_one(clip, sound)))
            {
                voices.insert(std::ptr::from_ref(clip), sound);
            }
        }
    }
    voices
}

/// Whether two clips play the same of their source over the same time.
fn as_one(a: &Clip, b: &Clip) -> bool {
    a.start == b.start
        && a.end == b.end
        && a.in_point == b.in_point
        && a.speed == b.speed
        && a.reversed == b.reversed
        && a.hold == b.hold
        && a.remap == b.remap
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/layers/sound.rs"]
mod tests;
