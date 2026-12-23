//! Transitions: how the clips of a spine come in and go out where the file
//! joins two of them, pictures and sounds apart. A dissolve shows the clip
//! that comes in over the one that goes out, a fade to a colour lays black
//! over both. The file names any other by its template, which it does not
//! hold; those are cuts, and noted.

use super::{Lowering, NEAR, Place, Stage};
use crate::fcpxml::model::{
    Clip, Content, Crop, Filter, Fit, Sides, Spine, Stream as Stated, Transition,
};
use crate::model::Span;
use crate::timeline::{self, Curve, Dip, Fades};

/// What the application knows its dissolve by.
const DISSOLVE: &str = "4731E73A-8DAC-4113-9A30-AE85B1761265";

/// How the path of the template that fades through a colour ends.
const FADE: &str = "/Fade To Color.motn";

/// The names of the two, for a transition that names no effect.
const NAMES: [(&str, Kind); 3] = [
    ("Cross Dissolve", Kind::Dissolve),
    ("Fade To Black", Kind::Dip),
    ("Fade To Color", Kind::Dip),
];

/// What a dissolve's values are when it is an even, plain one, by the names
/// the file gives them.
const PLAIN: [(&str, f64); 3] = [("Look", 11.0), ("Amount", 50.0), ("Ease Amount", 0.0)];

const LOOKS: &str = "the look or the ease of a dissolve (an even, plain one)";
const CROSSED: &str =
    "the curves by which two sounds cross, which the file does not state (a sine of each)";
const APART: &str = "a crossfade of a sound cut apart from its picture (a cut in its place)";

/// What a transition does to the pictures.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// The one into the other.
    Dissolve,
    /// Through black.
    Dip,
}

/// How a clip comes in and goes out by the transitions at its ends.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Joins {
    pub(super) picture: Fades,
    pub(super) sound: Fades,
}

impl Joins {
    /// How it does as `place` plays its sound: one cut apart from its
    /// picture ends where the file says.
    pub(super) fn heard(place: &Place<'_>) -> Fades {
        match place.clip.heard {
            Some(_) => Fades::default(),
            None => place.joins.sound,
        }
    }
}

impl<'p> Lowering<'p> {
    /// How each clip of `spine`, whose clock shows zero at `zero`, comes in
    /// and goes out, and what is laid over them.
    pub(super) fn joins(
        &mut self,
        stage: &Stage<'p>,
        spine: &'p Spine,
        zero: f64,
        at: &str,
    ) -> (Vec<Joins>, Vec<Dip>) {
        let mut joins = vec![Joins::default(); spine.clips.len()];
        let mut dips = Vec::new();
        let spans: Vec<Span> = spine.clips.iter().map(|clip| clip.span(zero)).collect();
        for transition in &spine.transitions {
            let start = zero + transition.offset;
            let over = [start, start + transition.duration];
            let (out, into) = timeline::joined(&spans, over);
            let at = format!("{at}/{}", transition.name);
            if transition.sound.is_some() {
                let clips = [out, into].into_iter().flatten();
                let (apart, own): (Vec<&Clip>, Vec<&Clip>) = clips
                    .map(|clip| &spine.clips[clip])
                    .filter(|clip| clip.is_heard())
                    .partition(|clip| clip.heard.is_some());
                if !apart.is_empty() {
                    self.note(&at, APART);
                }
                if !own.is_empty() {
                    self.note_once(stage, CROSSED);
                }
                if let Some(out) = out {
                    joins[out].sound.goes_out(over, [0.0, 1.0], Curve::Power);
                }
                if let Some(into) = into {
                    joins[into].sound.comes_in(over, [0.0, 1.0], Curve::Power);
                }
            }
            // One of sounds alone, or in a composition of nothing else.
            if stage.deaf || transition.picture.is_none() && transition.sound.is_some() {
                continue;
            }
            match self.kind(transition) {
                Some(Kind::Dissolve) if out.or(into).is_some() => {
                    if transition.picture.as_ref().is_some_and(|by| !is_plain(by)) {
                        self.note(&at, LOOKS);
                    }
                    // Under a picture that covers the frame a clip stays
                    // whole; under one that does not, it has to go.
                    let covered = into.is_some_and(|into| self.covers(stage, &spine.clips[into]));
                    if let Some(out) = out {
                        let gone = if covered { [0.0; 2] } else { [0.0, 1.0] };
                        joins[out].picture.goes_out(over, gone, Curve::Even);
                    }
                    if let Some(into) = into {
                        joins[into].picture.comes_in(over, [0.0, 1.0], Curve::Even);
                    }
                }
                Some(Kind::Dip) if out.or(into).is_some() => {
                    let cut = match (out, into) {
                        (Some(out), Some(_)) => spans[out].end.clamp(over[0], over[1]),
                        (Some(_), None) => over[1],
                        (None, _) => over[0],
                    };
                    dips.push(Dip::new(&transition.name, 0.0, [over[0], cut, over[1]]));
                }
                _ => self.note(&at, "a transition (a cut in its place)"),
            }
        }
        (joins, dips)
    }

    /// What `transition` does to the pictures, where that is known.
    fn kind(&self, transition: &Transition) -> Option<Kind> {
        let effect = transition
            .picture
            .as_ref()
            .and_then(|by| self.project.effects.get(by.effect.as_ref()?));
        match effect {
            Some(effect) if effect.uid.contains(DISSOLVE) => Some(Kind::Dissolve),
            Some(effect) if effect.uid.ends_with(FADE) => Some(Kind::Dip),
            Some(_) => None,
            None => NAMES
                .iter()
                .find(|(name, _)| *name == transition.name)
                .map(|(_, kind)| *kind),
        }
    }

    /// Whether the picture of `clip` leaves nothing of the frame uncovered,
    /// as far as the file shows: it is a file or a colour, and nothing makes
    /// it smaller than the frame, moves it, or lets it be seen through.
    fn covers(&self, stage: &Stage<'_>, clip: &Clip) -> bool {
        let size = match &clip.content {
            Content::Asset { id } => match self.project.assets.get(id) {
                Some(asset) if asset.picture => asset.size.map(f64::from),
                _ => return false,
            },
            Content::Generator(template) if template.color().is_some() => stage.size,
            _ => return false,
        };
        let cut = match clip.crop {
            None | Some(Crop::Fill(_) | Crop::Pan(_)) => false,
            Some(Crop::Trim(sides)) => sides != Sides::default(),
        };
        let seen_through = clip.blend.as_ref().is_some_and(|blend| {
            blend.amount.value != Stated::Still(1.0)
                || blend.amount.fade_in.is_some()
                || blend.amount.fade_out.is_some()
                || blend.mode.is_some()
        });
        if !clip.enabled || !clip.picture || cut || seen_through || clip.corners.is_some() {
            return false;
        }
        let scale = match &clip.transform {
            None => 1.0,
            Some(transform) => match transform.scale {
                Stated::Still([x, y])
                    if transform.position == Stated::Still([0.0; 2])
                        && transform.anchor == Stated::Still([0.0; 2])
                        && transform.rotation == Stated::Still(0.0) =>
                {
                    x.min(y)
                }
                _ => return false,
            },
        };
        let [width, height] = [size[0] / stage.size[0], size[1] / stage.size[1]];
        let filled = matches!(clip.crop, Some(Crop::Fill(_) | Crop::Pan(_)));
        let least = match clip.fit {
            _ if filled => 1.0,
            Fit::Fill => 1.0,
            Fit::Fit => width.min(height) / width.max(height),
            Fit::None => width.min(height),
        };
        // A pixel's worth of a frame of nearly the same shape shows nothing.
        least * scale >= 1.0 - NEAR
    }
}

impl Clip {
    /// When it plays, where the clock its offset is on shows zero at `zero`.
    pub(super) fn span(&self, zero: f64) -> Span {
        Span {
            start: zero + self.offset,
            end: zero + self.end(),
        }
    }

    /// Whether it may play a sound of its own.
    fn is_heard(&self) -> bool {
        self.sound
            && !matches!(
                self.content,
                Content::Gap | Content::Title { .. } | Content::Generator(_)
            )
    }
}

/// Whether the dissolve `by` is one share more in the same time, and mixes
/// the pictures as they are.
fn is_plain(by: &Filter) -> bool {
    by.params.iter().all(|param| {
        let rest = PLAIN.iter().find(|(name, _)| *name == param.name);
        // A choice is its number and its name.
        let number = |text: &str| text.split_whitespace().next()?.parse::<f64>().ok();
        let stated = param.value.as_deref().and_then(number);
        rest.is_none_or(|(_, rest)| param.keys == 0 && stated.is_none_or(|n| n == *rest))
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/join.rs"]
mod tests;
